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
  /** Ephemeral runs have no Fly Volume and destroy themselves on exit. */
  ephemeral?: boolean;
  /**
   * Ephemeral machines auto-start as soon as Fly creates them, so their
   * control URL, mode, and machine token must be present in the create call.
   */
  machineToken?: string;
  env?: Record<string, string>;
  /** Fly app that should own this machine. Defaults to the shared app. */
  appName?: string;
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
  /** Sends SIGTERM without waiting for the machine to stop (optional). */
  signalMachine?(machine: CloudMachine): Promise<void>;
  /** Current provider state (`started`, `stopped`, ...), or null if unknown. */
  getMachineState(machine: CloudMachine): Promise<string | null>;
  updateImage(machine: CloudMachine, imageVersion: string): Promise<void>;
  resizeVolume(machine: CloudMachine, sizeGb: number): Promise<void>;
  destroyMachine(machine: CloudMachine): Promise<void>;
  destroyVolume(machine: CloudMachine): Promise<void>;

  /** Fixed-IP support. Optional so the memory provider stays hermetic. */
  ensureApp?(appName: string, region: string): Promise<void>;
  allocateIngress?(appName: string): Promise<void>;
  allocateEgress?(appName: string, region: string): Promise<{ v4: string; v6: string }>;
  egressForApp?(appName: string, region: string): Promise<{ v4: string; v6: string } | null>;
  deleteApp?(appName: string): Promise<void>;
  appUsage?(appName: string, sinceMs: number): Promise<{ bytes: number }>;
  usageByInstance?(
    appName: string,
    sinceMs: number,
  ): Promise<Array<{ instance: string; bytes: number }>>;
  regions?(): Promise<CloudRegion[]>;
}

const EPHEMERAL_START_ENV_KEYS = new Set([
  "KERES_MODE",
  "KERES_PROFILE_ID",
  "KERES_LOGIN_URL",
  "KERES_INTERACTIVE_MOBILE",
  "KERES_INTERACTIVE_SCREEN",
  "KERES_BUNDLE_DOWNLOAD_PATH",
  "KERES_BUNDLE_KEY",
  "KERES_INTERACTIVE_X11",
  "KERES_INTERACTIVE_DPR",
  "KERES_CLOUD_TRANSPORT",
  "SELKIES_ALLOWED_ORIGINS",
]);

/** Merge one wake's launch env over the machine's retained env. */
export function mergeStartMachineEnv(
  existing: Record<string, string> | undefined,
  incoming: Record<string, string>,
): Record<string, string> {
  const retained = Object.fromEntries(
    Object.entries(existing ?? {}).filter(([key]) => !EPHEMERAL_START_ENV_KEYS.has(key)),
  );
  return { ...retained, ...incoming };
}

export interface CloudRegion {
  code: string;
  name: string;
  country: string;
  geoRegion: string;
  requiresPaidPlan: boolean;
}

export interface FlyProviderConfig {
  apiToken: string;
  appName: string;
  image: string;
  controlUrl: string;
  volumeSizeGb: number;
  orgSlug?: string;
}

/** Fly Machines API adapter. All calls are server-side; the token never
 * reaches the desktop or the runner. */
export class FlyProvider implements CloudProvider {
  readonly name = "fly";

  constructor(private config: FlyProviderConfig) {}

  private appFor(machineOrInput: { workspaceAppName?: string; appName?: string }): string {
    return machineOrInput.workspaceAppName || machineOrInput.appName || this.config.appName;
  }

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
    if (input.ephemeral) {
      const appName = this.appFor(input);
      const machine = await this.call(`/apps/${encodeURIComponent(appName)}/machines`, {
        method: "POST",
        body: JSON.stringify({
          name: `keres_${input.machineId}`.slice(0, 30),
          region: input.region,
          config: {
            image: this.config.image,
            guest: flyGuest(input.size),
            restart: { policy: "no" },
            auto_destroy: true,
            env: {
              KERES_MACHINE_ID: input.machineId,
              KERES_ACCOUNT_ID: input.accountId,
              KERES_CONTROL_URL: this.config.controlUrl,
              KERES_IMAGE_VERSION: input.imageVersion,
              KERES_MODE: "scheduled",
              ...(input.machineToken ? { KERES_MACHINE_TOKEN: input.machineToken } : {}),
              ...(input.env ?? {}),
            },
            mounts: [],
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
      if (!machine.ok) {
        const detail = (await machine.text().catch(() => "")).slice(0, 240);
        throw new Error(
          `fly machine create failed (${machine.status})${detail ? `: ${detail}` : ""}`,
        );
      }
      const machineBody = (await machine.json()) as { id: string };
      return { providerMachineId: machineBody.id, volumeId: "" };
    }
    const appName = this.appFor(input);
    const volume = await this.call(`/apps/${encodeURIComponent(appName)}/volumes`, {
      method: "POST",
      body: JSON.stringify({
        name: `keres_${input.machineId}`.slice(0, 30),
        region: input.region,
        size_gb: input.volumeGb || this.config.volumeSizeGb,
      }),
    });
    if (!volume.ok) {
      const detail = (await volume.text().catch(() => "")).slice(0, 240);
      throw new Error(`fly volume create failed (${volume.status})${detail ? `: ${detail}` : ""}`);
    }
    const volumeBody = (await volume.json()) as { id: string };

    const machine = await this.call(`/apps/${encodeURIComponent(appName)}/machines`, {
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
    if (!machine.ok) {
      const detail = (await machine.text().catch(() => "")).slice(0, 240);
      throw new Error(
        `fly machine create failed (${machine.status})${detail ? `: ${detail}` : ""}`,
      );
    }
    const machineBody = (await machine.json()) as { id: string };
    return { providerMachineId: machineBody.id, volumeId: volumeBody.id };
  }

  async startMachine(
    machine: CloudMachine,
    machineToken: string,
    extraEnv: Record<string, string> = {},
  ): Promise<void> {
    const path = `/apps/${encodeURIComponent(this.appFor(machine))}/machines/${encodeURIComponent(machine.providerMachineId)}`;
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
            const config = {
              ...body.config,
              env: mergeStartMachineEnv(body.config.env, env),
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
      `/apps/${encodeURIComponent(this.appFor(machine))}/machines/${encodeURIComponent(machine.providerMachineId)}`,
    );
    if (!res.ok) return null;
    const body = (await res.json()) as { state?: string };
    return body.state ?? null;
  }

  async signalMachine(machine: CloudMachine): Promise<void> {
    if (!machine.providerMachineId) return;
    const res = await this.call(
      `/apps/${encodeURIComponent(this.appFor(machine))}/machines/${encodeURIComponent(machine.providerMachineId)}/signal`,
      {
        method: "POST",
        body: JSON.stringify({ signal: "SIGTERM" }),
      },
    );
    if (!res.ok && res.status !== 409) {
      throw new Error(`fly signal failed (${res.status})`);
    }
  }

  async stopMachine(machine: CloudMachine): Promise<void> {
    const res = await this.call(
      `/apps/${encodeURIComponent(this.appFor(machine))}/machines/${encodeURIComponent(machine.providerMachineId)}/stop`,
      {
        method: "POST",
        // Give the runner time to export logical state, stop Chromium/Gecko
        // normally, encrypt the profile bundle, and upload it. Fly's default
        // short grace would SIGKILL it and lose the latest login state.
        body: JSON.stringify({ signal: "SIGTERM", timeout: "100s" }),
      },
    );
    if (!res.ok && res.status !== 404 && res.status !== 409) {
      throw new Error(`fly stop failed (${res.status})`);
    }
  }

  async resizeVolume(machine: CloudMachine, sizeGb: number): Promise<void> {
    if (!machine.volumeId) return;
    const res = await this.call(
      `/apps/${encodeURIComponent(this.appFor(machine))}/volumes/${encodeURIComponent(machine.volumeId)}/extend`,
      {
        method: "PUT",
        body: JSON.stringify({ size_gb: Math.max(1, Math.floor(sizeGb)) }),
      },
    );
    if (!res.ok) throw new Error(`fly volume extend failed (${res.status})`);
  }

  async updateImage(machine: CloudMachine, imageVersion: string): Promise<void> {
    const path = `/apps/${encodeURIComponent(this.appFor(machine))}/machines/${encodeURIComponent(machine.providerMachineId)}`;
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
      `/apps/${encodeURIComponent(this.appFor(machine))}/machines/${encodeURIComponent(machine.providerMachineId)}?force=true`,
      { method: "DELETE" },
    );
    if (!res.ok && res.status !== 404) {
      throw new Error(`fly destroy failed (${res.status})`);
    }
  }

  async destroyVolume(machine: CloudMachine): Promise<void> {
    if (!machine.volumeId) return;
    const res = await this.call(
      `/apps/${encodeURIComponent(this.appFor(machine))}/volumes/${encodeURIComponent(machine.volumeId)}?force=true`,
      { method: "DELETE" },
    );
    if (!res.ok && res.status !== 404) {
      throw new Error(`fly volume destroy failed (${res.status})`);
    }
  }

  async ensureApp(appName: string, _region: string): Promise<void> {
    const res = await this.call("/apps", {
      method: "POST",
      body: JSON.stringify({
        name: appName,
        org_slug: this.config.orgSlug || "personal",
        idempotency_key: `keres-workspace-${appName}`,
      }),
    });
    if (!res.ok && res.status !== 409 && res.status !== 422) {
      throw new Error(`fly app create failed (${res.status})`);
    }
  }

  async allocateIngress(appName: string): Promise<void> {
    const res = await this.call(`/apps/${encodeURIComponent(appName)}/ip_assignments`, {
      method: "POST",
      body: JSON.stringify({ type: "shared_v4" }),
    });
    if (!res.ok && res.status !== 409 && res.status !== 422) {
      throw new Error(`fly shared ip allocation failed (${res.status})`);
    }
  }

  async allocateEgress(appName: string, region: string): Promise<{ v4: string; v6: string }> {
    const res = await this.call(`/apps/${encodeURIComponent(appName)}/ip_assignments`, {
      method: "POST",
      body: JSON.stringify({ type: "egress_pair", region }),
    });
    if (!res.ok) throw new Error(`fixed IP allocation failed (${res.status})`);
    const body = (await res.json()) as {
      ip_pair?: { v4?: string; v6?: string } | null;
      ip?: string | null;
    };
    return { v4: body.ip_pair?.v4 ?? body.ip ?? "", v6: body.ip_pair?.v6 ?? "" };
  }

  async egressForApp(appName: string, region: string): Promise<{ v4: string; v6: string } | null> {
    const res = await this.call(`/apps/${encodeURIComponent(appName)}/ip_assignments`);
    if (res.status === 404) return null;
    if (!res.ok) throw new Error(`fixed IP read failed (${res.status})`);
    const body = (await res.json()) as
      | Array<{
          type?: string;
          ip?: string | null;
          ip_pair?: { v4?: string; v6?: string } | null;
          region?: string | null;
        }>
      | {
          ip_assignments?: Array<{
            type?: string;
            ip?: string | null;
            ip_pair?: { v4?: string; v6?: string } | null;
            region?: string | null;
          }>;
        };
    const rows = Array.isArray(body) ? body : (body.ip_assignments ?? []);
    const match = rows.find(
      (row) =>
        (row.type === "egress_pair" || row.type === "egress_v4" || row.ip_pair?.v4) &&
        (!row.region || row.region === region),
    );
    if (!match) return null;
    return { v4: match.ip_pair?.v4 ?? match.ip ?? "", v6: match.ip_pair?.v6 ?? "" };
  }

  async deleteApp(appName: string): Promise<void> {
    const res = await this.call(`/apps/${encodeURIComponent(appName)}`, {
      method: "DELETE",
    });
    if (!res.ok && res.status !== 404) {
      throw new Error(`fly app delete failed (${res.status})`);
    }
  }

  async appUsage(appName: string, sinceMs: number): Promise<{ bytes: number }> {
    const now = Date.now();
    if (sinceMs <= 0 || sinceMs >= now) return { bytes: 0 };
    // AppUsage is empty for machine-only Apps V2 in the public GraphQL API.
    // Fly's managed Prometheus endpoint is the supported source for bandwidth.
    const seconds = Math.max(60, Math.min(15 * 24 * 60 * 60, Math.round((now - sinceMs) / 1000)));
    const org = this.config.orgSlug || "personal";
    const auth = this.config.apiToken.trim().startsWith("FlyV1 ")
      ? this.config.apiToken.trim()
      : `Bearer ${this.config.apiToken}`;
    const queryMetric = async (metric: string): Promise<number> => {
      const query = `sum(increase(${metric}{app="${appName.replace(/"/g, '\\"')}"}[${seconds}s]))`;
      const res = await fetch(
        `https://api.fly.io/prometheus/${encodeURIComponent(org)}/api/v1/query?query=${encodeURIComponent(query)}`,
        { headers: { authorization: auth } },
      );
      if (!res.ok) throw new Error(`fly metrics read failed (${res.status})`);
      const body = (await res.json()) as {
        data?: { result?: Array<{ value?: [number, string] }> };
      };
      const raw = body.data?.result?.[0]?.value?.[1];
      return Math.max(0, Number(raw) || 0);
    };
    try {
      const [instance, edge] = await Promise.all([
        queryMetric("fly_instance_net_sent_bytes"),
        queryMetric("fly_edge_data_out"),
      ]);
      return { bytes: Math.round(Math.max(instance, edge)) };
    } catch (error) {
      console.warn("fly_metrics_usage_failed", String(error));
      return { bytes: 0 };
    }
  }

  async usageByInstance(
    appName: string,
    sinceMs: number,
  ): Promise<Array<{ instance: string; bytes: number }>> {
    const now = Date.now();
    if (sinceMs <= 0 || sinceMs >= now) return [];
    const seconds = Math.max(60, Math.min(15 * 24 * 60 * 60, Math.round((now - sinceMs) / 1000)));
    const org = this.config.orgSlug || "personal";
    const auth = this.config.apiToken.trim().startsWith("FlyV1 ")
      ? this.config.apiToken.trim()
      : `Bearer ${this.config.apiToken}`;
    const query = `sum by (instance) (increase(fly_instance_net_sent_bytes{app="${appName.replace(/"/g, '\\"')}"}[${seconds}s]))`;
    try {
      const res = await fetch(
        `https://api.fly.io/prometheus/${encodeURIComponent(org)}/api/v1/query?query=${encodeURIComponent(query)}`,
        { headers: { authorization: auth } },
      );
      if (!res.ok) throw new Error(`fly metrics read failed (${res.status})`);
      const body = (await res.json()) as {
        data?: {
          result?: Array<{ metric?: { instance?: string }; value?: [number, string] }>;
        };
      };
      return (body.data?.result ?? [])
        .map((row) => ({
          instance: String(row.metric?.instance ?? ""),
          bytes: Math.max(0, Math.round(Number(row.value?.[1]) || 0)),
        }))
        .filter((row) => row.instance.length > 0 && row.bytes > 0);
    } catch (error) {
      console.warn("fly_metrics_instance_usage_failed", String(error));
      return [];
    }
  }

  async regions(): Promise<CloudRegion[]> {
    const res = await fetch("https://api.machines.dev/v1/platform/regions", {
      headers: { authorization: `Bearer ${this.config.apiToken}` },
    });
    if (!res.ok) throw new Error(`fly regions read failed (${res.status})`);
    const body = (await res.json()) as {
      Regions?: Array<{
        code?: string;
        name?: string;
        geo_region?: string;
        deprecated?: boolean;
        requires_paid_plan?: boolean;
      }>;
    };
    return (body.Regions ?? [])
      .filter((region) => region.code && !region.deprecated)
      .map((region) => {
        const name = region.name ?? region.code ?? "";
        const comma = name.lastIndexOf(",");
        return {
          code: region.code ?? "",
          name: comma > 0 ? name.slice(0, comma).trim() : name,
          country: comma > 0 ? name.slice(comma + 1).trim() : "",
          geoRegion: region.geo_region ?? "",
          requiresPaidPlan: Boolean(region.requires_paid_plan),
        };
      });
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
    this.calls.push({ op: "create", machineId: input.machineId, env: input.env });
    this.counter += 1;
    return {
      providerMachineId: `mem_machine_${this.counter}`,
      volumeId: input.ephemeral ? "" : `mem_volume_${this.counter}`,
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

  async signalMachine(machine: CloudMachine): Promise<void> {
    this.calls.push({ op: "signal", machineId: machine.machineId });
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

  async ensureApp(appName: string): Promise<void> {
    this.calls.push({ op: "ensure-app", machineId: appName });
  }

  async allocateIngress(appName: string): Promise<void> {
    this.calls.push({ op: "allocate-ingress", machineId: appName });
  }

  async allocateEgress(appName: string): Promise<{ v4: string; v6: string }> {
    this.calls.push({ op: "allocate-egress", machineId: appName });
    return { v4: "203.0.113.10", v6: "2001:db8::10" };
  }

  async egressForApp(): Promise<{ v4: string; v6: string } | null> {
    return null;
  }

  async deleteApp(appName: string): Promise<void> {
    this.calls.push({ op: "delete-app", machineId: appName });
  }

  async appUsage(): Promise<{ bytes: number }> {
    return { bytes: 0 };
  }

  async usageByInstance(): Promise<Array<{ instance: string; bytes: number }>> {
    return [];
  }

  async regions(): Promise<CloudRegion[]> {
    return [
      {
        code: "fra",
        name: "Frankfurt, Germany",
        country: "Germany",
        geoRegion: "europe",
        requiresPaidPlan: false,
      },
      {
        code: "jnb",
        name: "Johannesburg, South Africa",
        country: "South Africa",
        geoRegion: "africa",
        requiresPaidPlan: false,
      },
    ];
  }
}

/**
 * Provider used when the deployment runs BYO/VPS runners only (no Fly
 * credentials configured). BYO enrollment does not call the provider, but
 * CloudService still requires a provider implementation to construct.
 */
export class EnrolledNodeProvider implements CloudProvider {
  readonly name = "enrolled";
  private unavailable(): never {
    throw new Error(
      "Managed cloud machines are unavailable: configure Fly or use a BYO/VPS runner.",
    );
  }
  async createMachine(): Promise<CreatedMachine> {
    this.unavailable();
  }
  async startMachine(): Promise<void> {
    this.unavailable();
  }
  async stopMachine(): Promise<void> {
    this.unavailable();
  }
  async getMachineState(): Promise<string | null> {
    return null;
  }
  async updateImage(): Promise<void> {
    this.unavailable();
  }
  async resizeVolume(): Promise<void> {
    this.unavailable();
  }
  async destroyMachine(): Promise<void> {
    this.unavailable();
  }
  async destroyVolume(): Promise<void> {
    this.unavailable();
  }
  async regions(): Promise<CloudRegion[]> {
    return [];
  }
}
