// Display mirror of server/src/cloud/packs.ts. Billing is authoritative on the
// backend; these values drive copy and setup choices only.
export type CloudPack = "efficient" | "balanced" | "power";

export interface CloudPackView {
  key: CloudPack;
  label: string;
  machine: string;
  computeHours: number;
  volumeGb: number;
  cloudFilesGb: number;
  bestFor: string;
}

export const CLOUD_PACKS: CloudPackView[] = [
  {
    key: "efficient",
    label: "Efficient",
    machine: "1 vCPU · 1 GB RAM",
    computeHours: 300,
    volumeGb: 10,
    cloudFilesGb: 10,
    bestFor: "Always-on lightweight schedules and long runtimes",
  },
  {
    key: "balanced",
    label: "Balanced",
    machine: "1 vCPU · 2 GB RAM",
    computeHours: 150,
    volumeGb: 7,
    cloudFilesGb: 7,
    bestFor: "Chromium and Camoufox on everyday sites",
  },
  {
    key: "power",
    label: "Power",
    machine: "2 vCPU · 4 GB RAM",
    computeHours: 75,
    volumeGb: 5,
    cloudFilesGb: 5,
    bestFor: "Heavy pages and the shortest, fastest runs",
  },
];

export const COMPUTE_ADDON_HOURS = 100;
export const STORAGE_ADDON_GB = 10;
