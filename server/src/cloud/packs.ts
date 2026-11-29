// Cloud machine packs and add-on math. This is the single source of truth for
// the server; the desktop mirrors the same values for display only.
//
// Every pack spends the same nominal compute budget (memory GB x hours), so a
// smaller machine buys more wall-clock time and more storage, while a larger
// machine buys fewer hours and less workspace. Add-ons are independent.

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
  cloudFilesBytes: number;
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
    cloudFilesBytes: 10 * GB,
  },
  balanced: {
    key: "balanced",
    label: "Balanced",
    machineSize: "standard",
    cpus: 1,
    memoryMb: 2048,
    computeMinutes: 150 * 60,
    volumeGb: 7,
    cloudFilesBytes: 7 * GB,
  },
  power: {
    key: "power",
    label: "Power",
    machineSize: "heavy",
    cpus: 2,
    memoryMb: 4096,
    computeMinutes: 75 * 60,
    volumeGb: 5,
    cloudFilesBytes: 5 * GB,
  },
};

export const COMPUTE_ADDON_MINUTES = 100 * 60;
export const STORAGE_ADDON_GB = 10;
export const STORAGE_ADDON_BYTES = STORAGE_ADDON_GB * GB;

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
    cloudFilesBytes: pack.cloudFilesBytes + storageUnits * STORAGE_ADDON_BYTES,
  };
}
