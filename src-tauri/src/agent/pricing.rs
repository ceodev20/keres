//! Provider-billed cost tables (per-workflow spend display).
//!
//! List prices in USD per **million** tokens, standard tier, no batch/API
//! discounts, no cache-specific line items. Rates change — each entry carries
//! no date on purpose: update this table when providers move prices, and the
//! stored `cost_micro_usd` on old runs keeps its at-the-time value (costs
//! are computed once at run finish, never re-priced).
//!
//! Honesty rules (friction-free means trustworthy):
//!
//! * Known model → exact cost from provider-reported tokens × list price.
//! * Marketplace-routed models (OpenRouter etc.) → same list price but
//!   flagged approximate (route markup/discounts vary).
//! * Local runtimes (Ollama local, LM Studio, …) → $0, flagged free.
//! * Anything else → `None`: the UI shows tokens only, never a guessed
//!   price. A missing price must look like missing data, not $0.00.

use crate::agent::model::{ModelUsage, ProviderKind};

/// USD per million input / output tokens.
pub struct ModelPrice {
    pub input_per_million: f64,
    pub output_per_million: f64,
    /// False for routes whose bill may differ from list (marketplaces).
    pub exact: bool,
    /// True for on-device runtimes: billed $0 by construction.
    pub free: bool,
}

fn priced(input: f64, output: f64) -> ModelPrice {
    ModelPrice {
        input_per_million: input,
        output_per_million: output,
        exact: true,
        free: false,
    }
}

fn approx(input: f64, output: f64) -> ModelPrice {
    ModelPrice {
        input_per_million: input,
        output_per_million: output,
        exact: false,
        free: false,
    }
}

fn free() -> ModelPrice {
    ModelPrice {
        input_per_million: 0.0,
        output_per_million: 0.0,
        exact: true,
        free: true,
    }
}

/// List price for one (`provider`, `model id`) pair. Matching is
/// substring-based on the lowercased model id, most-specific first —
/// model ids arrive as `claude-sonnet-4-5`, `gpt-4o-mini`,
/// `anthropic/claude-sonnet-4`, `qwen3:8b`, etc.
pub fn price_for(provider: ProviderKind, model: &str) -> Option<ModelPrice> {
    // Local runtimes bill nothing regardless of model name.
    match provider {
        ProviderKind::OllamaLocal
        | ProviderKind::LmStudio
        | ProviderKind::Vllm
        | ProviderKind::KeresLocal
        | ProviderKind::Mock => return Some(free()),
        _ => {}
    }
    let id = model.to_lowercase();
    let price = if id.contains("claude-opus-4") || id.contains("opus-4") {
        priced(15.0, 75.0)
    } else if id.contains("claude-sonnet-4") || id.contains("sonnet-4") {
        priced(3.0, 15.0)
    } else if id.contains("claude-haiku-4") || id.contains("haiku-4") {
        priced(1.0, 5.0)
    } else if id.contains("claude-3-5-sonnet") || id.contains("claude-sonnet-3-5") {
        priced(3.0, 15.0)
    } else if id.contains("claude-3-5-haiku") || id.contains("claude-haiku-3-5") {
        priced(0.8, 4.0)
    } else if id.contains("claude-3-haiku") || id.contains("haiku-3") {
        priced(0.25, 1.25)
    } else if id.contains("claude-3-opus") || id.contains("opus-3") {
        priced(15.0, 75.0)
    } else if id.contains("gpt-5-nano") || id.contains("gpt-5.1-nano") {
        priced(0.05, 0.4)
    } else if id.contains("gpt-5-mini") || id.contains("gpt-5.1-mini") {
        priced(0.25, 2.0)
    } else if id.contains("gpt-5") {
        priced(1.25, 10.0)
    } else if id.contains("gpt-4.1-nano") {
        priced(0.1, 0.4)
    } else if id.contains("gpt-4.1-mini") {
        priced(0.4, 1.6)
    } else if id.contains("gpt-4.1") {
        priced(2.0, 8.0)
    } else if id.contains("gpt-4o-mini") {
        priced(0.15, 0.6)
    } else if id.contains("gpt-4o") {
        priced(2.5, 10.0)
    } else if id.contains("o3-mini") || id.contains("o4-mini") {
        priced(1.1, 4.4)
    } else if id.contains("o3-pro") {
        priced(20.0, 80.0)
    } else if id.contains("o3") {
        priced(2.0, 8.0)
    } else if id.contains("o1-mini") {
        priced(1.1, 4.4)
    } else if id.contains("o1") {
        priced(15.0, 60.0)
    } else if id.contains("gpt-3.5-turbo") || id.contains("gpt-3.5") {
        priced(0.5, 1.5)
    } else if id.contains("gemini-2.5-pro") {
        priced(1.25, 10.0)
    } else if id.contains("gemini-2.5-flash") {
        priced(0.3, 2.5)
    } else if id.contains("gemini-2.0-flash") {
        priced(0.1, 0.4)
    } else if id.contains("gemini-1.5-pro") {
        priced(1.25, 5.0)
    } else if id.contains("gemini-1.5-flash") {
        priced(0.075, 0.3)
    } else if id.contains("grok-4") {
        priced(3.0, 15.0)
    } else if id.contains("grok-3-mini") {
        priced(0.3, 0.5)
    } else if id.contains("grok-3") {
        priced(3.0, 15.0)
    } else if id.contains("deepseek-chat") || id.contains("deepseek-v3") {
        priced(0.27, 1.1)
    } else if id.contains("deepseek-reasoner") || id.contains("deepseek-r1") {
        priced(0.55, 2.19)
    } else if id.contains("mistral-large") {
        priced(2.0, 6.0)
    } else if id.contains("mistral-small") || id.contains("mixtral") {
        priced(0.7, 0.7)
    } else if id.contains("llama") || id.contains("qwen") || id.contains("gemma") {
        // Open weights served remotely: price depends on the host.
        return None;
    } else {
        return None;
    };
    // Marketplace routes bill their own table; list price is an estimate.
    if matches!(
        provider,
        ProviderKind::Openrouter | ProviderKind::Together | ProviderKind::Fireworks
    ) {
        return Some(approx(price.input_per_million, price.output_per_million));
    }
    Some(price)
}

/// Parses a provider wire id back (`anthropic`, `ollama_local`, …).
/// Unknown ids price as unknown — never coerced to a lookalike.
pub fn parse_provider(id: &str) -> Option<ProviderKind> {
    match id.trim().to_ascii_lowercase().as_str() {
        "mock" => Some(ProviderKind::Mock),
        "openai_compatible" => Some(ProviderKind::OpenAiCompatible),
        "anthropic" => Some(ProviderKind::Anthropic),
        "google" => Some(ProviderKind::Google),
        "openai" => Some(ProviderKind::Openai),
        "openrouter" => Some(ProviderKind::Openrouter),
        "xai" => Some(ProviderKind::Xai),
        "groq" => Some(ProviderKind::Groq),
        "deepseek" => Some(ProviderKind::Deepseek),
        "mistral" => Some(ProviderKind::Mistral),
        "together" => Some(ProviderKind::Together),
        "fireworks" => Some(ProviderKind::Fireworks),
        "ollama_cloud" => Some(ProviderKind::OllamaCloud),
        "ollama_local" => Some(ProviderKind::OllamaLocal),
        "lm_studio" => Some(ProviderKind::LmStudio),
        "vllm" => Some(ProviderKind::Vllm),
        "keres_local" => Some(ProviderKind::KeresLocal),
        _ => None,
    }
}

/// Slice cost from wire ids (human-replay slices store strings).
pub fn cost_for_slice(provider: &str, model: &str, usage: &ModelUsage) -> Option<(u64, bool)> {
    cost_micro_usd(parse_provider(provider)?, model, usage)
}

/// Totals a multi-slice run: every slice must price, or the total is
/// `None` (a partial sum would understate the bill). Exact only when all
/// slices are exact.
pub fn cost_slices(slices: &[crate::agent::model::UsageSlice]) -> (Option<u64>, bool) {
    let mut total = 0u64;
    let mut exact = true;
    for slice in slices {
        match slice.cost() {
            Some((micro, slice_exact)) => {
                total = total.saturating_add(micro);
                exact = exact && slice_exact;
            }
            None => return (None, false),
        }
    }
    (Some(total), exact)
}

/// Billed cost in **micro-dollars** (integer math on the wire; $0.0042 =
/// 4200). `None` when the model has no known price. Unmeasured calls add
/// nothing (their tokens are unknown) and force `exact = false`.
pub fn cost_micro_usd(
    provider: ProviderKind,
    model: &str,
    usage: &ModelUsage,
) -> Option<(u64, bool)> {
    let price = price_for(provider, model)?;
    if price.free {
        return Some((0, usage.is_exact()));
    }
    let dollars = (usage.input_tokens as f64 * price.input_per_million
        + usage.output_tokens as f64 * price.output_per_million)
        / 1_000_000.0;
    let micro = (dollars * 1_000_000.0).round().max(0.0) as u64;
    Some((micro, price.exact && usage.is_exact()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(input: u64, output: u64) -> ModelUsage {
        let mut usage = ModelUsage::default();
        usage.note(Some(input), Some(output));
        usage
    }

    #[test]
    fn sonnet_cost_matches_list_price() {
        // 10k in + 2k out at $3/$15 per M = $0.03 + $0.03 = $0.06.
        let (micro, exact) = cost_micro_usd(
            ProviderKind::Anthropic,
            "claude-sonnet-4-5",
            &usage(10_000, 2_000),
        )
        .expect("known model");
        assert_eq!(micro, 60_000);
        assert!(exact);
    }

    #[test]
    fn mini_model_sub_cent_cost_stays_nonzero() {
        // 500 in + 100 out at $0.15/$0.60 per M = $0.000135 → 135 micro.
        let (micro, _) = cost_micro_usd(ProviderKind::Openai, "gpt-4o-mini", &usage(500, 100))
            .expect("known model");
        assert_eq!(micro, 135);
    }

    #[test]
    fn local_runtime_bills_zero() {
        let (micro, exact) =
            cost_micro_usd(ProviderKind::OllamaLocal, "qwen3:8b", &usage(50_000, 5_000))
                .expect("local is priced");
        assert_eq!(micro, 0);
        assert!(exact);
    }

    #[test]
    fn open_weights_on_cloud_have_no_price() {
        assert!(price_for(ProviderKind::Groq, "llama-3.3-70b-versatile").is_none());
    }

    #[test]
    fn unknown_model_has_no_price() {
        assert!(price_for(ProviderKind::Openai, "gpt-99-ultra").is_none());
        assert!(cost_micro_usd(ProviderKind::Openai, "gpt-99-ultra", &usage(100, 100)).is_none());
    }

    #[test]
    fn marketplace_route_is_approximate() {
        let (_, exact) = cost_micro_usd(
            ProviderKind::Openrouter,
            "anthropic/claude-sonnet-4",
            &usage(1_000, 1_000),
        )
        .expect("mapped");
        assert!(!exact);
    }

    #[test]
    fn unmeasured_calls_force_approximate() {
        let mut run = usage(1_000, 1_000);
        run.note(None, None);
        let (_, exact) = cost_micro_usd(ProviderKind::Anthropic, "claude-sonnet-4-5", &run)
            .expect("known model");
        assert!(!exact);
    }
}
