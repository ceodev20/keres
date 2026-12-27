import type {
  Engine,
  PinnedOs,
  ProfileDescriptor,
  ProfileDevice,
  ProfileEnvironment,
  ProfileEngine,
} from "../types";

export interface BrowserChoice {
  id: ProfileEngine;
  label: string;
  tagline: string;
  description: string;
}

/** Choices-first browser presentation. Copy is deliberately honest and
 * defensible per AGENTS §4 / ADR-007: capability descriptions, never
 * undetectability claims. */
export const BROWSER_CHOICES: BrowserChoice[] = [
  {
    id: "chromium",
    label: "Chromium",
    tagline: "Fast and widely compatible",
    description:
      "The engine behind Chrome and Edge. Best site compatibility and full proxy authentication support.",
  },
  {
    id: "gecko",
    label: "Firefox",
    tagline: "The independent browser",
    description:
      "Open-source Gecko browsing with Keres' identity environment applied through Firefox settings.",
  },
  {
    id: "camoufox",
    label: "Camoufox",
    tagline: "Hardened Firefox variant",
    description:
      "A Firefox-based runtime with built-in identity defenses — screen, fonts, canvas, media and timezone are presented coherently. Recommended for Private profiles.",
  },
];

export function browserChoice(id: ProfileEngine): BrowserChoice {
  return BROWSER_CHOICES.find((choice) => choice.id === id) ?? BROWSER_CHOICES[0];
}

export const ENGINE_LABELS: Record<ProfileEngine, string> = {
  automatic: "Automatic",
  chromium: "Chromium",
  gecko: "Firefox",
  camoufox: "Camoufox",
};

export const RUNTIME_ENGINE_LABELS: Record<Engine, string> = {
  chromium: "Chromium",
  gecko: "Firefox",
  camoufox: "Camoufox",
};

export const CHROMIUM_BROWSER_LABELS: Record<string, string> = {
  managed: "Keres Chromium",
  chrome: "Google Chrome",
  edge: "Microsoft Edge",
  chromium: "Chromium",
  brave: "Brave",
  env: "Configured Chromium",
};

export function chromiumBrowserLabel(id: string | null | undefined): string {
  const normalized = (id ?? "").trim().toLowerCase();
  if (!normalized || normalized === "automatic" || normalized === "recommended") {
    return "Chromium (Automatic)";
  }
  return CHROMIUM_BROWSER_LABELS[normalized] ?? `Chromium (${id?.trim()})`;
}

/** True when a profile's desktop Chromium variant is not available in Cloud. */
export function cloudUsesManagedChromium(
  profile: Pick<ProfileDescriptor, "engine" | "chromiumBrowser">,
): boolean {
  if (profile.engine !== "chromium") return false;
  const browser = (profile.chromiumBrowser ?? "").trim().toLowerCase();
  return browser !== "" && browser !== "automatic" && browser !== "managed";
}

/** Human label for the cloud browser picker (desktop choice -> cloud runtime). */
export function cloudBrowserLabel(
  profile: Pick<ProfileDescriptor, "engine" | "chromiumBrowser">,
): string {
  const local = profileBrowserLabel(profile);
  return cloudUsesManagedChromium(profile) ? `${local} → Keres Chromium in Cloud` : local;
}

export function profileBrowserLabel(
  profile: Pick<ProfileDescriptor, "engine" | "chromiumBrowser">,
): string {
  if (profile.engine !== "chromium") {
    return ENGINE_LABELS[profile.engine] ?? "Automatic";
  }
  return chromiumBrowserLabel(profile.chromiumBrowser);
}

export interface IdentityPresetChoice {
  id: Exclude<ProfileEnvironment, "custom"> | ProfileEnvironment;
  label: string;
  description: string;
}

export const IDENTITY_PRESETS: IdentityPresetChoice[] = [
  {
    id: "standard",
    label: "Standard",
    description:
      "Balanced everyday identity. Each profile gets its own unique, coherent fingerprint generated from a fresh seed.",
  },
  {
    id: "private",
    label: "Private",
    description:
      "Stronger coherence and automation-signal reduction. Each profile still gets its own unique fingerprint. Pairs best with Camoufox.",
  },
];

export interface DeviceChoice {
  id: ProfileDevice;
  label: string;
  description: string;
}

/** Choices-first device presentation: pick the shape, Keres derives a
 * coherent real-device screen (resolution, pixel density) from it. */
export const DEVICE_CHOICES: DeviceChoice[] = [
  {
    id: "desktop",
    label: "Desktop",
    description: "A standard desktop screen, e.g. 1920×1080.",
  },
  {
    id: "laptop",
    label: "Laptop",
    description: "A laptop screen, e.g. 1366×768 or 1440×900.",
  },
  {
    id: "tablet",
    label: "Tablet",
    description: "A tablet-sized window, e.g. 820×1180 portrait.",
  },
  {
    id: "mobile",
    label: "Mobile",
    description: "A phone-sized window, e.g. 390×844. Needs Android or iOS below.",
  },
];

export interface AppearanceChoice {
  id: PinnedOs;
  label: string;
  description: string;
}

/** Choices-first OS presentation ("Appears as"): which operating system the
 * browser's signals (user agent, platform, fonts) mimic. */
export const APPEARANCE_CHOICES: AppearanceChoice[] = [
  {
    id: "host",
    label: "Match this device",
    description: "Look like the computer Keres is running on.",
  },
  {
    id: "windows",
    label: "Windows",
    description: "Present Windows browser signals on any machine.",
  },
  {
    id: "macos",
    label: "macOS",
    description: "Present macOS browser signals on any machine.",
  },
  {
    id: "linux",
    label: "Linux",
    description: "Present Linux browser signals on any machine.",
  },
  {
    id: "android",
    label: "Android",
    description: "Present an Android handheld identity. Needs the Mobile or Tablet device.",
  },
  {
    id: "ios",
    label: "iOS",
    description: "Present an iPhone / iPad identity. Needs the Mobile or Tablet device.",
  },
];
