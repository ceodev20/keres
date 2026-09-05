//! Task-phase specialists (ADR-028, step 4 — milestone tracking).
//!
//! The system prompt has always described specialist phases (NAVIGATE →
//! INTERACT → VERIFY → FINISH), but nothing tracked them: phase was prose,
//! invisible to the loop. `TaskPhase` makes the milestone explicit and
//! announces transitions into history so the model orients. Transitions
//! fire on OBSERVABLE milestones only — first interacting tool attempt,
//! a completed form submit — never on heuristics about what the model
//! "probably" means. Hard tool-gating per phase is deliberately absent:
//! legitimate flows (evaluate-first recovery, wait-heavy arrival polling)
//! cross phase lines, and the hermetic suite proves gating breaks them.

/// Where the task stands: reached the page, working it, or confirming it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskPhase {
    /// Getting to the right page(s). Ends on the first interacting tool
    /// attempt or after enough turns (a site that needs no interaction to
    /// read still leaves Navigate behind).
    Navigate,
    /// The working phase: grounding with `find`, acting on refs, polling
    /// for arrivals. Ends when a form submit completes.
    Interact,
    /// A submit completed: observe the result and confirm success (or read
    /// the error). Terminal — the run finishes from here.
    Verify,
}

/// Turns in Navigate before falling through to Interact without any
/// interacting attempt (read-only goals still progress).
pub const NAVIGATE_FALLTHROUGH_TURNS: u32 = 8;

impl TaskPhase {
    /// Orientation line pushed into history on entry (None for Navigate —
    /// the run starts there, and the goal message already orients).
    pub fn announcement(&self) -> Option<&'static str> {
        match self {
            TaskPhase::Navigate => None,
            TaskPhase::Interact => Some(
                "[system] Task phase: INTERACT — arrival complete. Ground each control with \
                 find, act on its ref (click/fill/press_key), then verify the outcome. Do not \
                 guess DOM selectors in evaluate.]",
            ),
            TaskPhase::Verify => Some(
                "[system] Task phase: VERIFY — a submit completed. Observe the result page and \
                 confirm success (welcome text, new state, posted content) or read the shown \
                 error. Call finish with what the evidence shows.]",
            ),
        }
    }
}

/// Tools that attempt interaction (attempt counts, not success — intent is
/// the milestone). Observation tools (snapshot/evaluate/wait/…) never flip
/// the phase; `find` DOES (grounding is the start of work, and it needs a
/// snapshot already taken).
pub fn is_interacting_tool(name: &str) -> bool {
    matches!(
        name,
        "click"
            | "fill"
            | "press_key"
            | "select_option"
            | "double_click"
            | "hover"
            | "drag_and_drop"
            | "upload_file"
            | "focus"
            | crate::agent::tools::FIND_TOOL
            | "evaluate"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigate_has_no_announcement_others_do() {
        assert!(TaskPhase::Navigate.announcement().is_none());
        assert!(TaskPhase::Interact
            .announcement()
            .unwrap()
            .contains("INTERACT"));
        assert!(TaskPhase::Verify.announcement().unwrap().contains("VERIFY"));
    }

    #[test]
    fn observation_and_travel_tools_never_flip_the_phase() {
        // evaluate scripts act, so it counts as interacting; snapshot, waits,
        // travel, and finish never do.
        for tool in [
            "snapshot",
            "screenshot",
            "scroll",
            "wait",
            "navigate",
            "open_tab",
            "switch_tab",
            "list_tabs",
            "finish",
        ] {
            assert!(!is_interacting_tool(tool), "{tool}");
        }
        for tool in [
            "click",
            "fill",
            "press_key",
            "find",
            "evaluate",
            "select_option",
        ] {
            assert!(is_interacting_tool(tool), "{tool}");
        }
    }
}
