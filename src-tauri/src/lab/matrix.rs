//! The lab test matrix: which engines run with which deterministic profiles.
//!
//! A matrix cell is (engine, profile-engine, seed). Seeds are fixed strings so
//! every run measures the same declared identity, and regressions come from
//! behavior changes — never from re-rolled identities. Camoufox is a
//! first-class dimension: it is always part of the default matrix.

use crate::errors::KeresError;
use crate::profile::model::ProfileEngine;
use crate::runtime::model::Engine;

/// Default matrix seeds. One seed per engine keeps live runs bounded; the
/// determinism property itself is covered hermetically in `factory`.
pub const MATRIX_SEEDS: &[&str] = &["keres-lab-01"];

/// One point of the test matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixCell {
    pub engine: Engine,
    pub profile_engine: ProfileEngine,
    pub seed: String,
}

impl MatrixCell {
    /// The suite-stable identifier for this cell (`chromium@keres-lab-01`).
    pub fn label(&self) -> String {
        format!("{}@{}", serde_name(self.engine), self.seed)
    }
}

fn serde_name(engine: Engine) -> &'static str {
    match engine {
        Engine::Chromium => "chromium",
        Engine::Gecko => "gecko",
        Engine::Camoufox => "camoufox",
    }
}

/// Expands the matrix in registry order (Chromium → Gecko → Camoufox),
/// optionally filtered by comma-separated engine names via
/// `KERES_TEST_LAB_ENGINES`. Unknown names are a hard error so a typo can
/// never silently shrink the measured surface.
pub fn expand(engine_filter: Option<&str>) -> Result<Vec<MatrixCell>, KeresError> {
    let engines: &[Engine] = &[Engine::Chromium, Engine::Gecko, Engine::Camoufox];
    let selected: Vec<Engine> = match engine_filter {
        None => engines.to_vec(),
        Some(filter) => {
            let mut selected = Vec::new();
            for token in filter.split(',') {
                let token = token.trim().to_ascii_lowercase();
                if token.is_empty() {
                    continue;
                }
                let engine = match token.as_str() {
                    "chromium" => Engine::Chromium,
                    "gecko" => Engine::Gecko,
                    "camoufox" => Engine::Camoufox,
                    other => {
                        return Err(KeresError::invalid_argument(format!(
                            "unknown lab engine filter '{other}' (expected chromium, gecko, or camoufox)"
                        )))
                    }
                };
                if !selected.contains(&engine) {
                    selected.push(engine);
                }
            }
            if selected.is_empty() {
                engines.to_vec()
            } else {
                // Preserve canonical order regardless of filter spelling.
                engines
                    .iter()
                    .copied()
                    .filter(|engine| selected.contains(engine))
                    .collect()
            }
        }
    };

    Ok(selected
        .iter()
        .flat_map(|engine| {
            MATRIX_SEEDS.iter().map(move |seed| MatrixCell {
                engine: *engine,
                profile_engine: profile_engine_for(*engine),
                seed: (*seed).to_string(),
            })
        })
        .collect())
}

fn profile_engine_for(engine: Engine) -> ProfileEngine {
    match engine {
        Engine::Chromium => ProfileEngine::Chromium,
        Engine::Gecko => ProfileEngine::Gecko,
        Engine::Camoufox => ProfileEngine::Camoufox,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matrix_is_all_three_engines_per_seed() {
        let cells = expand(None).unwrap();
        assert_eq!(cells.len(), MATRIX_SEEDS.len() * 3);
        assert_eq!(cells[0].engine, Engine::Chromium);
        assert_eq!(cells[1].engine, Engine::Gecko);
        assert_eq!(cells[2].engine, Engine::Camoufox);
        for cell in &cells {
            assert!(cell.seed.starts_with("keres-lab-"));
            assert_ne!(cell.profile_engine, ProfileEngine::Automatic);
        }
    }

    #[test]
    fn filter_selects_engines_in_canonical_order() {
        let cells = expand(Some("camoufox, chromium")).unwrap();
        let engines: Vec<Engine> = cells.iter().map(|cell| cell.engine).collect();
        assert_eq!(engines, vec![Engine::Chromium, Engine::Camoufox]);
    }

    #[test]
    fn unknown_filter_names_are_hard_errors() {
        let error = expand(Some("webkit")).unwrap_err();
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
        assert!(error.message.contains("webkit"));
    }

    #[test]
    fn empty_filter_expands_everything() {
        assert_eq!(expand(Some("")).unwrap().len(), 3);
        assert_eq!(expand(Some(", ,")).unwrap().len(), 3);
    }

    #[test]
    fn duplicate_filters_do_not_duplicate_cells() {
        let cells = expand(Some("gecko,gecko")).unwrap();
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].label(), "gecko@keres-lab-01");
    }
}
