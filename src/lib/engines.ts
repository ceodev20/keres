import type { Engine, ProfileEnvironment, ProfileEngine } from "../types";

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
    id: "automatic",
    label: "Recommended",
    tagline: "Let Keres choose",
    description: "Keres picks the best installed browser for this profile.",
  },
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

export interface IdentityPresetChoice {
  id: Exclude<ProfileEnvironment, "custom"> | ProfileEnvironment;
  label: string;
  description: string;
}

export const IDENTITY_PRESETS: IdentityPresetChoice[] = [
  {
    id: "standard",
    label: "Standard",
    description: "Balanced identity generated from your machine's characteristics.",
  },
  {
    id: "private",
    label: "Private",
    description: "Stronger identity protection. Pairs best with Camoufox.",
  },
  {
    id: "automation",
    label: "Automation",
    description: "Tuned for scripted control and stable selectors.",
  },
  {
    id: "developer",
    label: "Developer",
    description: "Relaxed protections for local development work.",
  },
  {
    id: "custom",
    label: "Custom",
    description: "Fine-tune individual identity settings after creating the profile.",
  },
];
