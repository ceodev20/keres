//! Loop guardrail policies (ADR-028, step 1).
//!
//! Every run-loop breaker is a **policy object** here: it owns its budget,
//! its one-time directive text, and its finish-summary builder. `run()` in
//! `agent::runtime` keeps the counters (loop mechanics) and executes the
//! returned verdict — policy is never again an inline `if` block. Texts are
//! byte-identical to the inline breakers they replace (zero behavior
//! change); the hermetic loop tests pin that.
//!
//! Screening guardrails (prompt-injection flags, secret redaction) stay in
//! `agent::guardrails` — those screen content, these bound loop behavior.

/// What a policy wants the loop to do after seeing the current streaks.
pub enum GuardVerdict {
    /// Push this directive into history (the loop sets its directed flag).
    Direct(&'static str),
    /// End the run now. Breaker finishes are always `success: false`.
    Finish(String),
}

/// Byte-identical unchanged observations (`UNCHANGED_MARKER`) N turns in a
/// row: the page is static and the model keeps re-reading it.
pub struct StallPolicy;
impl StallPolicy {
    pub const DIRECT_AT: u32 = 3;
    pub const GIVE_UP: u32 = 6;
    pub const DIRECTIVE: &'static str =
        "[system] The page has not changed for several steps. STOP \
        calling snapshot. Use the element refs you already have to act (click/fill/press_key), or \
        call finish with an honest summary of what blocked you.]";

    pub fn check(streak: u32, directed: bool) -> Option<GuardVerdict> {
        if streak >= Self::GIVE_UP {
            Some(GuardVerdict::Finish(Self::finish_summary()))
        } else if streak == Self::DIRECT_AT && !directed {
            Some(GuardVerdict::Direct(Self::DIRECTIVE))
        } else {
            None
        }
    }

    pub fn finish_summary() -> String {
        "Agent could not progress past observing the page; finished early to save time.".to_string()
    }
}

/// Same URL for N turns with no state-changing action: catches churn on
/// mutating pages (temp-mail generation, live counters) that defeats the
/// byte-identical stall detector. Generous on purpose — legitimate
/// multi-step work on one URL (long waits, long forms) runs many turns.
pub struct SamePagePolicy;
impl SamePagePolicy {
    pub const DIRECT_AT: u32 = 18;
    pub const GIVE_UP: u32 = 26;
    pub const DIRECTIVE: &'static str = "[system] You have been on the same page for many steps \
        without navigating or completing any action. If you are stuck investigating the page, \
        decide the next ACTION (click/fill/press_key/navigate) or call finish with an honest \
        summary of what blocked you. Do not call snapshot or evaluate again without acting.]";

    pub fn check(streak: u32, directed: bool) -> Option<GuardVerdict> {
        if streak >= Self::GIVE_UP {
            Some(GuardVerdict::Finish(Self::finish_summary()))
        } else if streak >= Self::DIRECT_AT && !directed {
            Some(GuardVerdict::Direct(Self::DIRECTIVE))
        } else {
            None
        }
    }

    pub fn finish_summary() -> String {
        "Agent remained on the same page without making progress (no navigation or completed \
         action for many turns); finished early to save time."
            .to_string()
    }
}

/// Look-but-never-act: consecutive model turns with ONLY look-only tools
/// (snapshot/screenshot/evaluate/scroll). Typically a login wall or a page
/// with nothing the goal can use. Acting turns (`wait` included — arrival
/// polling expects change) and URL changes reset the streak. Measured over
/// real runs: healthy flows never exceed 4; stuck runs hit 10+.
pub struct ProbePolicy;
impl ProbePolicy {
    pub const DIRECT_AT: u32 = 6;
    pub const GIVE_UP: u32 = 10;
    pub const DIRECTIVE: &'static str = "[system] You have only LOOKED at the page for several \
        steps (snapshot/evaluate/screenshot/scroll) without acting. If a login or signup form \
        blocks the goal, STOP probing and call finish now with a summary starting 'Login \
        required at <site>'. Otherwise take the next ACTION now (click/fill/press_key/navigate) \
        — do not observe again without acting.]";

    /// `host` is the pre-resolved page host (or `"the page"`); `observation`
    /// is the freshest observation text for the login-wall check.
    pub fn check(
        streak: u32,
        directed: bool,
        host: &str,
        observation: &str,
    ) -> Option<GuardVerdict> {
        if streak >= Self::GIVE_UP {
            Some(GuardVerdict::Finish(Self::finish_summary(
                streak,
                host,
                observation,
            )))
        } else if streak >= Self::DIRECT_AT && !directed {
            Some(GuardVerdict::Direct(Self::DIRECTIVE))
        } else {
            None
        }
    }

    pub fn finish_summary(streak: u32, host: &str, observation: &str) -> String {
        if observation_shows_login_wall(observation) {
            format!(
                "Stopped after {streak} looks at {host} without acting: the page shows a login \
                 form and the goal needs account content. Log in to {host} in this profile first, \
                 then re-run — nothing behind the login wall is reachable logged out."
            )
        } else {
            format!(
                "Stopped after {streak} looks at {host} without acting (only \
                 snapshot/evaluate/screenshot/scroll — nothing clicked, filled, or navigated). \
                 Re-run with a goal that names the control to use, or check the page yourself."
            )
        }
    }
}

/// Same tool failing every step (e.g. an invalid click shape): direct once,
/// then finish instead of burning the budget on identical failures.
/// Permission denials are NOT counted (the model must see and react to the
/// denial text) — that stays in `update_failure_streak` in runtime.
pub struct FailurePolicy;
impl FailurePolicy {
    pub const STREAK_DIRECT: u32 = 3;
    pub const GIVE_UP: u32 = 6;
    pub const DIRECTIVE: &'static str = "[system] The same action has failed repeatedly. STOP \
        retrying it unchanged. Either copy a snapshot ref exactly as shown and send \
        {\"target\":{\"ref\":\"el_1\"}}, use a CSS selector, or call finish with an honest summary \
        of what blocked you.]";

    pub fn check(streak: u32, directed: bool, tool: Option<&str>) -> Option<GuardVerdict> {
        if streak >= Self::GIVE_UP {
            Some(GuardVerdict::Finish(Self::finish_summary(tool, streak)))
        } else if streak == Self::STREAK_DIRECT && !directed {
            Some(GuardVerdict::Direct(Self::DIRECTIVE))
        } else {
            None
        }
    }

    pub fn finish_summary(tool: Option<&str>, streak: u32) -> String {
        format!(
            "Agent's action '{}' failed {} times in a row; finished early to avoid repeating the \
             same failure.",
            tool.unwrap_or("unknown tool"),
            streak
        )
    }
}

/// Look-only tools: observing without changing anything. A model turn with
/// ONLY these is pure looking — the probe policy counts it. Every other
/// tool resets. `find` is look-only too: resolving a ref changes nothing,
/// and counting it stops find-spam loops the same way.
pub fn is_probe_tool(name: &str) -> bool {
    matches!(
        name,
        "snapshot" | "screenshot" | "evaluate" | "scroll" | crate::agent::tools::FIND_TOOL
    )
}

/// Strong login-gate markers: an actual credential field in the latest
/// observation, not just a "log in" link in a header. Snapshots render
/// input types/names verbatim; checked case-insensitively.
pub fn observation_shows_login_wall(observation: &str) -> bool {
    const MARKERS: &[&str] = &[
        "type=\"password\"",
        "type='password'",
        "current-password",
        "new-password",
        "name=\"pass\"",
        "name='pass'",
        "name=\"password\"",
    ];
    let lower = observation.to_lowercase();
    MARKERS.iter().any(|marker| lower.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stall_directs_once_then_finishes() {
        assert!(StallPolicy::check(2, false).is_none());
        assert!(matches!(
            StallPolicy::check(3, false),
            Some(GuardVerdict::Direct(_))
        ));
        assert!(StallPolicy::check(3, true).is_none());
        assert!(matches!(
            StallPolicy::check(6, false),
            Some(GuardVerdict::Finish(_))
        ));
    }

    #[test]
    fn same_page_uses_generous_bounds() {
        assert!(SamePagePolicy::check(17, false).is_none());
        assert!(matches!(
            SamePagePolicy::check(18, false),
            Some(GuardVerdict::Direct(_))
        ));
        match SamePagePolicy::check(26, true) {
            Some(GuardVerdict::Finish(summary)) => assert!(summary.contains("same page")),
            other => panic!("expected finish, got {}", other.is_some()),
        }
    }

    #[test]
    fn probe_names_login_wall_only_on_credential_fields() {
        match ProbePolicy::check(10, false, "www.facebook.com", "<input type=\"password\">") {
            Some(GuardVerdict::Finish(summary)) => {
                assert!(summary.contains("login form"), "{summary}");
                assert!(summary.contains("Log in to www.facebook.com"), "{summary}");
            }
            _ => panic!("expected login-wall finish"),
        }
        match ProbePolicy::check(10, false, "example.test", "<p>No posts.</p>") {
            Some(GuardVerdict::Finish(summary)) => {
                assert!(!summary.contains("login form"), "{summary}");
                assert!(summary.contains("without acting"), "{summary}");
            }
            _ => panic!("expected generic finish"),
        }
        // A bare "log in" link is NOT a wall.
        assert!(!observation_shows_login_wall("<a>Log in</a> to comment"));
        assert!(observation_shows_login_wall("<input name=\"pass\">"));
    }

    #[test]
    fn failure_names_the_broken_tool() {
        match FailurePolicy::check(6, true, Some("click")) {
            Some(GuardVerdict::Finish(summary)) => {
                assert!(summary.contains("'click' failed 6 times"), "{summary}")
            }
            _ => panic!("expected failure finish"),
        }
        assert!(FailurePolicy::check(2, false, Some("click")).is_none());
    }

    #[test]
    fn probe_tool_set_is_look_only() {
        for tool in [
            "snapshot",
            "screenshot",
            "evaluate",
            "scroll",
            crate::agent::tools::FIND_TOOL,
        ] {
            assert!(is_probe_tool(tool));
        }
        for tool in ["click", "fill", "wait", "navigate", "press_key", "finish"] {
            assert!(!is_probe_tool(tool));
        }
    }
}
