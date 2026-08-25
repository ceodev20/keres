import type { AgentProviderKind } from "../types";

/**
 * Opencode-style provider catalog (Stage 22 UX round). The BACKEND owns
 * default endpoints — the user pastes only an API key. This metadata drives
 * presentation only: grouping, copy, and which extra field (if any) a kind
 * needs beyond the key.
 */
export interface ProviderCatalogEntry {
  id: AgentProviderKind;
  label: string;
  tagline: string;
  /** Shown in the "Popular" group at the top of the picker. */
  popular?: boolean;
  /** Runs on this machine; needs no API key, URL pre-filled. */
  local?: boolean;
  /** Requires an endpoint URL from the user (custom/self-hosted). */
  needsBaseUrl?: boolean;
  /** Where to create an API key, shown as a hint link. */
  keyUrl?: string;
}

export const PROVIDER_CATALOG: ProviderCatalogEntry[] = [
  {
    id: "openai",
    label: "OpenAI",
    tagline: "GPT models",
    popular: true,
    keyUrl: "https://platform.openai.com/api-keys",
  },
  {
    id: "anthropic",
    label: "Anthropic",
    tagline: "Claude models",
    popular: true,
    keyUrl: "https://console.anthropic.com/settings/keys",
  },
  {
    id: "google",
    label: "Google Gemini",
    tagline: "Gemini models",
    popular: true,
    keyUrl: "https://aistudio.google.com/app/apikey",
  },
  {
    id: "openrouter",
    label: "OpenRouter",
    tagline: "Hundreds of models, one key",
    popular: true,
    keyUrl: "https://openrouter.ai/keys",
  },
  {
    id: "ollama_cloud",
    label: "Ollama Cloud",
    tagline: "Frontier open models, hosted",
    popular: true,
    keyUrl: "https://ollama.com/settings/keys",
  },
  {
    id: "xai",
    label: "xAI Grok",
    tagline: "Grok models",
    popular: true,
    keyUrl: "https://console.x.ai",
  },
  {
    id: "groq",
    label: "Groq",
    tagline: "Very fast open models",
    popular: true,
    keyUrl: "https://console.groq.com/keys",
  },
  {
    id: "deepseek",
    label: "DeepSeek",
    tagline: "DeepSeek models",
    popular: true,
    keyUrl: "https://platform.deepseek.com/api_keys",
  },
  {
    id: "mistral",
    label: "Mistral AI",
    tagline: "Mistral models",
    keyUrl: "https://console.mistral.ai/api-keys",
  },
  {
    id: "together",
    label: "Together AI",
    tagline: "Open-model cloud",
    keyUrl: "https://api.together.xyz/settings/api-keys",
  },
  {
    id: "fireworks",
    label: "Fireworks AI",
    tagline: "Open-model cloud",
    keyUrl: "https://fireworks.ai/account/api-keys",
  },
  {
    id: "keres_local",
    label: "Keres Local",
    tagline: "Built-in · small model, works offline",
    local: true,
  },
  {
    id: "ollama_local",
    label: "Ollama",
    tagline: "This machine · no key needed",
    local: true,
  },
  {
    id: "lm_studio",
    label: "LM Studio",
    tagline: "This machine · no key needed",
    local: true,
  },
  {
    id: "vllm",
    label: "vLLM",
    tagline: "Self-hosted server",
    local: true,
  },
  {
    id: "openai_compatible",
    label: "Custom endpoint",
    tagline: "Any OpenAI-compatible URL",
    needsBaseUrl: true,
  },
];

const BY_ID = new Map(PROVIDER_CATALOG.map((entry) => [entry.id, entry]));

export function catalogEntry(id: AgentProviderKind): ProviderCatalogEntry {
  return (
    BY_ID.get(id) ?? {
      id,
      label: id.replace(/_/g, " "),
      tagline: "",
    }
  );
}
