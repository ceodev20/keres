//! Name-or-id resolution (Stage 28). Every CLI command accepts a profile,
//! agent, task, session, or runtime by exact id, exact name (case-insensitive),
//! id prefix, or unambiguous name fragment — so `keres run "weekly report"`
//! works without copying `task_9f3…` out of a list.

use super::output::CliError;

/// Resolves `query` against `(id, name)` candidates.
///
/// Order: exact id → exact name (case-insensitive) → unique id prefix →
/// unique name substring (case-insensitive). Ambiguity and misses return a
/// [`CliError::not_found`] that lists the candidates, so scripts stay
/// debuggable and humans can pick.
pub fn resolve_id(
    query: &str,
    candidates: &[(String, String)],
    kind: &str,
) -> Result<String, CliError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err(CliError::usage(format!("missing {kind} name or id")));
    }
    if let Some((id, _)) = candidates.iter().find(|(id, _)| id == trimmed) {
        return Ok(id.clone());
    }
    let lowered = trimmed.to_lowercase();
    let exact_name: Vec<&(String, String)> = candidates
        .iter()
        .filter(|(_, name)| name.to_lowercase() == lowered)
        .collect();
    if exact_name.len() == 1 {
        return Ok(exact_name[0].0.clone());
    }
    if exact_name.len() > 1 {
        return Err(ambiguous(kind, trimmed, &exact_name));
    }
    let prefix: Vec<&(String, String)> = candidates
        .iter()
        .filter(|(id, _)| id.to_lowercase().starts_with(&lowered))
        .collect();
    if prefix.len() == 1 {
        return Ok(prefix[0].0.clone());
    }
    if prefix.len() > 1 {
        return Err(ambiguous(kind, trimmed, &prefix));
    }
    let fuzzy: Vec<&(String, String)> = candidates
        .iter()
        .filter(|(_, name)| name.to_lowercase().contains(&lowered))
        .collect();
    if fuzzy.len() == 1 {
        return Ok(fuzzy[0].0.clone());
    }
    if fuzzy.len() > 1 {
        return Err(ambiguous(kind, trimmed, &fuzzy));
    }
    let mut known: Vec<String> = candidates
        .iter()
        .map(|(id, name)| format!("{name} ({id})"))
        .collect();
    known.sort();
    known.truncate(12);
    Err(CliError::not_found(format!(
        "no {kind} matches `{trimmed}`. Known {}: {}",
        plural(kind),
        if known.is_empty() {
            "(none yet)".to_string()
        } else {
            known.join(", ")
        }
    )))
}

fn ambiguous(kind: &str, query: &str, matches: &[&(String, String)]) -> CliError {
    let mut options: Vec<String> = matches
        .iter()
        .map(|(id, name)| format!("{name} ({id})"))
        .collect();
    options.sort();
    options.truncate(12);
    CliError::not_found(format!(
        "`{query}` matches several {}: {}. Be more specific.",
        plural(kind),
        options.join(", ")
    ))
}

fn plural(kind: &str) -> String {
    format!("{kind}s")
}
