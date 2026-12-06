// Cloud machine packs and add-on math. This is the single source of truth for
// the server; the desktop mirrors the same values for display only.
//
// Machine size changes speed and credit burn, not the plan's credit balance.
// Weights preserve the original 1x / 2x / 4x memory balance: a larger machine
// finishes faster but consumes credits faster. Persistent user storage lives
// in R2 Cloud Files and is independent of the machine.

export type CloudPack = "efficient" | "balanced" | "power";

export const CLOUD_PACK_KEYS: CloudPack[] = ["efficient", "balanced", "power"];

export interface CloudPackSpec {
  key: CloudPack;
  label: string;
  machineSize: "light" | "standard" | "heavy";
  cpus: number;
  memoryMb: number;
  computeMinutes: number;
  volumeGb: number;
  /** Multiplier applied to the base compute credit rate (1x = balanced). */
  creditWeight: number;
}

const GB = 1024 * 1024 * 1024;

export const CLOUD_PACKS: Record<CloudPack, CloudPackSpec> = {
  efficient: {
    key: "efficient",
    label: "Efficient",
    machineSize: "light",
    cpus: 1,
    memoryMb: 1024,
    computeMinutes: 300 * 60,
    volumeGb: 10,
    creditWeight: 0.5,
  },
  balanced: {
    key: "balanced",
    label: "Balanced",
    machineSize: "standard",
    cpus: 1,
    memoryMb: 2048,
    computeMinutes: 150 * 60,
    volumeGb: 7,
    creditWeight: 1,
  },
  power: {
    key: "power",
    label: "Power",
    machineSize: "heavy",
    cpus: 2,
    memoryMb: 4096,
    computeMinutes: 75 * 60,
    volumeGb: 5,
    creditWeight: 2,
  },
};

export const COMPUTE_ADDON_MINUTES = 100 * 60;
export const STORAGE_ADDON_GB = 10;
export const STORAGE_ADDON_BYTES = STORAGE_ADDON_GB * GB;

/** Persistent R2 Cloud Files included with every paid account. */
export const PLAN_CLOUD_FILES_BYTES = 10 * GB;

export function isCloudPack(value: unknown): value is CloudPack {
  return value === "efficient" || value === "balanced" || value === "power";
}

export function packForSize(size: string): CloudPackSpec {
  if (size === "light") return CLOUD_PACKS.efficient;
  if (size === "heavy") return CLOUD_PACKS.power;
  return CLOUD_PACKS.balanced;
}

export function limitsFor(
  packKey: CloudPack,
  computeQuantity: number,
  storageQuantity: number,
  oneTimeComputeMinutes = 0,
  oneTimeStorageActive = false,
): { computeMinutes: number; volumeGb: number; cloudFilesBytes: number } {
  const pack = CLOUD_PACKS[packKey];
  const quantity = Math.max(0, Math.floor(computeQuantity));
  const storageUnits = Math.max(0, Math.floor(storageQuantity)) + (oneTimeStorageActive ? 1 : 0);
  return {
    computeMinutes:
      pack.computeMinutes +
      quantity * COMPUTE_ADDON_MINUTES +
      Math.max(0, Math.floor(oneTimeComputeMinutes)),
    volumeGb: pack.volumeGb + storageUnits * STORAGE_ADDON_GB,
    cloudFilesBytes: PLAN_CLOUD_FILES_BYTES + storageUnits * STORAGE_ADDON_BYTES,
  };
}
