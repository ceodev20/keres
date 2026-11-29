// Provider adapter boundary (Stage 31A, ADR-060).
// Managed and BYO execution both cross this interface. Provider-specific API
// shapes never leak into handlers, jobs, or the scheduler.

import type { CloudMachine } from "./model.js";

export interface CreateMachineInput {
  machineId: string;
  accountId: string;
  region: string;
  size: string;
  volumeGb: number;
  imageVersion: string;
}

export interface CreatedMachine {
  providerMachineId: string;
  volumeId: string;
}

export interface CloudProvider {
  readonly name: string;
  createMachine(input: CreateMachineInput): Promise<CreatedMachine>;
  startMachine(
    machine: CloudMachine,
    machineToken: string,
    extraEnv?: Record<string, string>,
  ): Promise<void>;
  stopMachine(machine: CloudMachine): Promise<void>;
  /** Current provider state (`started`, `stopped`, ...), or null if unknown. */
  getMachineState(machine: CloudMachine): Promise<string | null>;
  updateImage(machine: CloudMachine, imageVersion: string): Promise<void>;
  resizeVolume(machine: CloudMachine, sizeGb: number): Promise<void>;
  destroyMachine(machine: CloudMachine): Promise<void>;
  destroyVolume(machine: CloudMachine): Promise<void>;
}

export interface FlyProviderConfig {
  apiToken: string;
  appName: string;
  image: string;
  controlUrl: string;
  volumeSizeGb: number;
}

/** Fly Machines API adapter. All calls are server-side; the token never
 * reaches the desktop or the runner. */
export class FlyProvider implements CloudProvider {
  readonly name = "fly";

  constructor(private config: FlyProviderConfig) {}

  private async call(path: string, init: RequestInit = {}): Promise<Response> {
    const res = await fetch(`https://api.machines.dev/v1${path}`, {
      ...init,
      headers: {
        authorization: `Bearer ${this.config.apiToken}`,
        "content-type": "application/json",
        ...(init.headers ?? {}),
      },
    });
    return res;
  }

  async createMachine(input: CreateMachineInput): Promise<CreatedMachine> {
    const volume = await this.call(`/apps/${this.config.appName}/volumes`, {
      method: "POST",
      body: JSON.stringify({
        name: `keres_${input.machineId}`.slice(0, 30),
        region: input.region,
        size_gb: input.volumeGb || this.config.volumeSizeGb,
      }),
    });
    if (!volume.ok) throw new Error(`fly volume create failed (${volume.status})`);
    const volumeBody = (await volume.json()) as { id: string };

    const machine = await this.call(`/apps/${this.config.appName}/machines`, {
      method: "POST",
      body: JSON.stringify({
        name: `keres_${input.machineId}`.slice(0, 30),
        region: input.region,
        config: {
          image: this.config.image,
          guest: flyGuest(input.size),
          restart: { policy: "no" },
          auto_destroy: false,
          env: {
            KERES_MACHINE_ID: input.machineId,
            KERES_ACCOUNT_ID: input.accountId,
            KERES_MODE: "scheduled",
          },
          mounts: [{ volume: volumeBody.id, path: "/data" }],
          services: [
            {
              protocol: "tcp",
              internal_port: 6080,
              autostart: false,
              autostop: false,
              ports: [{ port: 443, handlers: ["tls", "http"] }],
            },
          ],
        },
      }),
    });
    if (!machine.ok) throw new Error(`fly machine create failed (${machine.status})`);
    const machineBody = (await machine.json()) as { id: string };
    return { providerMachineId: machineBody.id, volumeId: volumeBody.id };
  }

  async startMachine(
    machine: CloudMachine,
    machineToken: string,
    extraEnv: Record<string, string> = {},
  ): Promise<void> {
    const path = `/apps/${this.config.appName}/machines/${encodeURIComponent(machine.providerMachineId)}`;
    const env = {
      KERES_MACHINE_ID: machine.machineId,
      KERES_MACHINE_TOKEN: machineToken,
      KERES_CONTROL_URL: this.config.controlUrl,
      KERES_IMAGE_VERSION: machine.imageVersion,
      KERES_MODE: "scheduled",
      ...extraEnv,
    };

    // A newly created Machine spends a short time in `created`/`starting`
    // (image pull + first boot) before it can be started with a fresh token.
    // Wait for `stopped`, then update the full config so image, mounts, and
    // guest settings are preserved.
    let updated = false;
    for (let attempt = 0; attempt < 45; attempt += 1) {
      const info = await this.call(path);
      if (info.ok) {
        const body = (await info.json()) as {
          state?: string;
          config?: Record<string, unknown> & { env?: Record<string, string> };
        };
        if (body.state === "stopped" && body.config) {
          if (!updated) {
            // Interactive launch data is scoped to one wake. Merging it
            // blindly would carry a PWA's mobile viewport (or an old profile
            // and bundle key) into the next desktop session.
            const ephemeral = new Set([
              "KERES_MODE",
              "KERES_PROFILE_ID",
              "KERES_LOGIN_URL",
              "KERES_INTERACTIVE_MOBILE",
              "KERES_INTERACTIVE_SCREEN",
              "KERES_BUNDLE_DOWNLOAD_PATH",
              "KERES_BUNDLE_KEY",
            ]);
            const retained = Object.fromEntries(
              Object.entries(body.config.env ?? {}).filter(([key]) => !ephemeral.has(key)),
            );
            const config = {
              ...body.config,
              env: { ...retained, ...env },
            };
            // Updating env replaces the Machine instance. Do it once, then
            // wait for the replacement to settle before starting it.
            const update = await this.call(path, {
              method: "POST",
              body: JSON.stringify({ config }),
            });
            if (update.ok) {
              updated = true;
            } else {
              const detail = await update.text();
              console.warn("fly_machine_update_failed", update.status, detail.slice(0, 240));
            }
            await new Promise((resolve) => setTimeout(resolve, 2000));
            continue;
          }
          const start = await this.call(`${path}/start`, { method: "POST" });
          if (start.ok || start.status === 409) return;
          console.warn("fly_machine_start_failed", start.status);
        }
      }
      await new Promise((resolve) => setTimeout(resolve, 4000));
    }
    throw new Error("fly machine did not reach a startable state in time");
  }

  async getMachineState(machine: CloudMachine): Promise<string | null> {
    const res = await this.call(
      `/apps/${this.config.appName}/machines/${encodeURIComponent(machine.providerMachineId)}`,
    );
    if (!res.ok) return null;
    const body = (await res.json()) as { state?: string };
    return body.state ?? null;
  }

  async stopMachine(machine: CloudMachine): Promise<void> {
    const res = await this.call(
      `/apps/${this.config.appName}/machines/${encodeURIComponent(machine.providerMachineId)}/stop`,
      {
        method: "POST",
        // Give the runner time to stop Chromium normally. Chromium flushes its
        // cookie database during a graceful exit; Fly's default short grace
        // would SIGKILL it and lose Cloudflare/login cookies.
        body: JSON.stringify({ signal: "SIGTERM", timeout: "45s" }),
      },
    );
    if (!res.ok && res.status !== 404 && res.status !== 409) {
      throw new Error(`fly stop failed (${res.status})`);
    }
  }

  async resizeVolume(machine: CloudMachine, sizeGb: number): Promise<void> {
    if (!machine.volumeId) return;
    const res = await this.call(
      `/apps/${this.config.appName}/volumes/${encodeURIComponent(machine.volumeId)}/extend`,
      {
        method: "PUT",
        body: JSON.stringify({ size_gb: Math.max(1, Math.floor(sizeGb)) }),
      },
    );
    if (!res.ok) throw new Error(`fly volume extend failed (${res.status})`);
  }

  async updateImage(machine: CloudMachine, imageVersion: string): Promise<void> {
    const path = `/apps/${this.config.appName}/machines/${encodeURIComponent(machine.providerMachineId)}`;
    const info = await this.call(path);
    if (!info.ok) {
      if (info.status === 404) return;
      throw new Error(`fly machine read failed (${info.status})`);
    }
    const body = (await info.json()) as { config?: Record<string, unknown> };
    if (!body.config) throw new Error("fly machine config missing");
    // Send the full config back with only the image replaced so mounts,
    // services, and guest size survive the update.
    const res = await this.call(path, {
      method: "POST",
      body: JSON.stringify({ config: { ...body.config, image: imageVersion } }),
    });
    if (!res.ok) throw new Error(`fly image update failed (${res.status})`);
  }

  async destroyMachine(machine: CloudMachine): Promise<void> {
    const res = await this.call(
      `/apps/${this.config.appName}/machines/${encodeURIComponent(machine.providerMachineId)}?force=true`,
      { method: "DELETE" },
    );
    if (!res.ok && res.status !== 404) {
      throw new Error(`fly destroy failed (${res.status})`);
    }
  }

  async destroyVolume(machine: CloudMachine): Promise<void> {
    if (!machine.volumeId) return;
    const res = await this.call(
      `/apps/${this.config.appName}/volumes/${encodeURIComponent(machine.volumeId)}?force=true`,
      { method: "DELETE" },
    );
    if (!res.ok && res.status !== 404) {
      throw new Error(`fly volume destroy failed (${res.status})`);
    }
  }
}

function flyGuest(size: string): { cpu_kind: string; cpus: number; memory_mb: number } {
  switch (size) {
    case "light":
      return { cpu_kind: "shared", cpus: 1, memory_mb: 1024 };
    case "heavy":
      return { cpu_kind: "shared", cpus: 2, memory_mb: 4096 };
    case "standard":
    default:
      return { cpu_kind: "shared", cpus: 1, memory_mb: 2048 };
  }
}

/** In-memory provider for hermetic tests. It records calls, never networks. */
export class MemoryProvider implements CloudProvider {
  readonly name = "memory";
  readonly calls: Array<{
    op: string;
    machineId: string;
    env?: Record<string, string>;
  }> = [];
  private counter = 0;

  async createMachine(input: CreateMachineInput): Promise<CreatedMachine> {
    this.calls.push({ op: "create", machineId: input.machineId });
    this.counter += 1;
    return {
      providerMachineId: `mem_machine_${this.counter}`,
      volumeId: `mem_volume_${this.counter}`,
    };
  }

  async startMachine(
    machine: CloudMachine,
    _machineToken?: string,
    extraEnv?: Record<string, string>,
  ): Promise<void> {
    this.calls.push({ op: "start", machineId: machine.machineId, env: extraEnv });
  }

  async stopMachine(machine: CloudMachine): Promise<void> {
    this.calls.push({ op: "stop", machineId: machine.machineId });
  }

  async getMachineState(_machine: CloudMachine): Promise<string | null> {
    return null;
  }

  async updateImage(machine: CloudMachine): Promise<void> {
    this.calls.push({ op: "update", machineId: machine.machineId });
  }

  async resizeVolume(machine: CloudMachine, _sizeGb: number): Promise<void> {
    this.calls.push({ op: "resize-volume", machineId: machine.machineId });
  }

  async destroyMachine(machine: CloudMachine): Promise<void> {
    this.calls.push({ op: "destroy", machineId: machine.machineId });
  }

  async destroyVolume(machine: CloudMachine): Promise<void> {
    this.calls.push({ op: "destroy-volume", machineId: machine.machineId });
  }
}
