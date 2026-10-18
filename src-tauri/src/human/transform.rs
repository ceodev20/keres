//! Cached anonymous tools for promoted AI runs ("Save actions as steps").
//!
//! When an AI step's browser work is promoted to deterministic replay steps,
//! model-composed values (a cleaned title, the first headline, a price with
//! the currency stripped) must NOT freeze as yesterday's literals — the next
//! replay has to recompute them from FRESH inputs with zero model calls.
//! A [`ValueTransform`] is that recomputation: a tiny pure function
//! (`trim`, `between`, `json_pick`, …) housed in a Transform step, executed
//! locally at replay. The promote pass only accepts a transform it has
//! already executed against the recorded inputs with byte-equal output, so
//! a cached plan is proven before it ever replaces a live AI call.

use serde::{Deserialize, Serialize};

/// One anonymous tool: `op` names a pure string operation, `args` are
/// templates resolved against run variables before evaluation (`args[0]` is
/// always the input). Stored on a Transform step; executed by replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueTransform {
    pub op: String,
    pub args: Vec<String>,
}

/// Hard cap on transform input/output: cleaning page text must never balloon
/// memory, and a runaway page extract fails loudly instead of hanging replay.
pub const MAX_TRANSFORM_CHARS: usize = 200_000;

/// Evaluates one anonymous tool on already-resolved arguments. Pure and
/// total over well-formed calls; every failure names the op and the reason
/// so replay pauses honestly instead of caching a wrong value.
pub fn eval_transform(op: &str, args: &[String]) -> Result<String, String> {
    let need = |n: usize| {
        if args.len() == n {
            Ok(())
        } else {
            Err(format!("{op} needs {n} argument(s), got {}", args.len()))
        }
    };
    let input = |index: usize| {
        args.get(index)
            .map(|s| truncate(s))
            .ok_or_else(|| format!("{op} is missing argument {}", index + 1))
    };
    let result = match op {
        "trim" => {
            need(1)?;
            input(0)?.trim().to_string()
        }
        "lower" => {
            need(1)?;
            input(0)?.to_lowercase()
        }
        "upper" => {
            need(1)?;
            input(0)?.to_uppercase()
        }
        // First n lines (1-based count in args[1]); headlines, titles,
        // first-row extraction without the model.
        "lines" => {
            need(2)?;
            let text = input(0)?;
            let count: usize = args[1]
                .trim()
                .parse()
                .map_err(|_| "lines needs a positive line count".to_string())?;
            if count == 0 {
                return Err("lines needs a positive line count".to_string());
            }
            text.lines().take(count).collect::<Vec<_>>().join("\n")
        }
        // split(input, separator, index): zero-based field pick.
        "split" => {
            need(3)?;
            let text = input(0)?;
            let separator = &args[1];
            if separator.is_empty() {
                return Err("split needs a non-empty separator".to_string());
            }
            let index: usize = args[2]
                .trim()
                .parse()
                .map_err(|_| "split needs a numeric field index".to_string())?;
            text.split(separator.as_str())
                .nth(index)
                .ok_or_else(|| {
                    format!(
                        "split: only {} field(s), no index {index}",
                        text.split(separator.as_str()).count()
                    )
                })?
                .to_string()
        }
        // Text between two markers (first occurrence each); empty markers
        // refused — an unbounded slice is a bug, not a cleanup.
        "between" => {
            need(3)?;
            let text = input(0)?;
            let (before, after) = (&args[1], &args[2]);
            if before.is_empty() || after.is_empty() {
                return Err("between needs two non-empty markers".to_string());
            }
            let start = text
                .find(before.as_str())
                .map(|i| i + before.len())
                .ok_or_else(|| "between: opening marker not found".to_string())?;
            let rest = &text[start..];
            let end = rest
                .find(after.as_str())
                .ok_or_else(|| "between: closing marker not found".to_string())?;
            rest[..end].to_string()
        }
        "replace" => {
            need(3)?;
            input(0)?.replace(args[1].as_str(), args[2].as_str())
        }
        "strip_prefix" => {
            need(2)?;
            let text = input(0)?;
            text.strip_prefix(args[1].as_str())
                .ok_or_else(|| "strip_prefix: input does not start with the prefix".to_string())?
                .to_string()
        }
        "strip_suffix" => {
            need(2)?;
            let text = input(0)?.to_string();
            text.strip_suffix(args[1].as_str())
                .ok_or_else(|| "strip_suffix: input does not end with the suffix".to_string())?
                .to_string()
        }
        // Dotted path into parsed JSON (`items.0.price`); only scalars
        // come out — structures stay AI-side, never half-cached.
        "json_pick" => {
            need(2)?;
            let text = input(0)?;
            let value: serde_json::Value = serde_json::from_str(&text)
                .map_err(|_| "json_pick: input is not valid JSON".to_string())?;
            let mut current = &value;
            for segment in args[1].split('.').map(str::trim).filter(|s| !s.is_empty()) {
                current = if let Ok(index) = segment.parse::<usize>() {
                    current
                        .get(index)
                        .ok_or_else(|| format!("json_pick: no index {index}"))?
                } else {
                    current
                        .get(segment)
                        .ok_or_else(|| format!("json_pick: no key '{segment}'"))?
                };
            }
            match current {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Number(n) => n.to_string(),
                serde_json::Value::Bool(b) => b.to_string(),
                serde_json::Value::Null => {
                    return Err("json_pick: path resolved to null".to_string())
                }
                _ => return Err("json_pick: path resolves to a structure, not a value".to_string()),
            }
        }
        other => return Err(format!("unknown transform '{other}'")),
    };
    Ok(truncate(&result))
}

fn truncate(text: &str) -> String {
    if text.len() <= MAX_TRANSFORM_CHARS {
        return text.to_string();
    }
    text.chars().take(MAX_TRANSFORM_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn case_and_trim_cleanups() {
        assert_eq!(eval_transform("trim", &args(&["  hi  "])).unwrap(), "hi");
        assert_eq!(eval_transform("lower", &args(&["HeLLo"])).unwrap(), "hello");
        assert_eq!(eval_transform("upper", &args(&["HeLLo"])).unwrap(), "HELLO");
    }

    #[test]
    fn lines_and_split_structure_text() {
        assert_eq!(
            eval_transform("lines", &args(&["a\nb\nc", "2"])).unwrap(),
            "a\nb"
        );
        assert_eq!(
            eval_transform("split", &args(&["a, b, c", ", ", "1"])).unwrap(),
            "b"
        );
        assert!(eval_transform("split", &args(&["a", ", ", "4"])).is_err());
        assert!(eval_transform("lines", &args(&["a", "0"])).is_err());
    }

    #[test]
    fn between_extracts_marker_delimited_values() {
        assert_eq!(
            eval_transform("between", &args(&["Price: $42 (sale)", "$", " "])).unwrap(),
            "42"
        );
        assert!(eval_transform("between", &args(&["no markers", "$", " "])).is_err());
        assert!(eval_transform("between", &args(&["x", "", " "])).is_err());
    }

    #[test]
    fn affix_and_replace_edits() {
        assert_eq!(
            eval_transform("replace", &args(&["$42.00", "$", ""])).unwrap(),
            "42.00"
        );
        assert_eq!(
            eval_transform("strip_prefix", &args(&["Title: hi", "Title: "])).unwrap(),
            "hi"
        );
        assert!(eval_transform("strip_prefix", &args(&["hi", "Title: "])).is_err());
        assert_eq!(
            eval_transform("strip_suffix", &args(&["hi!", "!"])).unwrap(),
            "hi"
        );
    }

    #[test]
    fn json_pick_reads_scalars_only() {
        assert_eq!(
            eval_transform(
                "json_pick",
                &args(&[r#"{"items": [{"price": 42}]}"#, "items.0.price"])
            )
            .unwrap(),
            "42"
        );
        assert!(eval_transform("json_pick", &args(&[r#"{"items": [1]}"#, "items.0.x"])).is_err());
        assert!(eval_transform("json_pick", &args(&["not json", "a"])).is_err());
    }

    #[test]
    fn unknown_ops_and_bad_arity_fail_loudly() {
        assert!(eval_transform("summarize", &args(&["x"])).is_err());
        assert!(eval_transform("trim", &args(&[])).is_err());
        assert!(eval_transform("trim", &args(&["a", "b"])).is_err());
    }
}
