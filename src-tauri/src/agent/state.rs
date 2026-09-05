//! Explicit execution state machine (Stage 20, ADR-020 D1).
//!
//! A running execution moves through a small set of phases. Every transition
//! is validated by [`can_transition`]; invalid transitions are rejected by
//! the runtime (logged, previous phase retained) instead of silently applied.
//! Terminal outcomes (`completed`, `failed`, …) live on the execution record,
//! not here: phases describe a *live* run.
//!
//! `WaitingForPermission` (approvals) and `Paused` are produced by Stage 22
//! per the rules pinned below: approvals wrap the bounded human-decision wait
//! inside the tool funnel; pause takes effect at loop safe points. Their exit
//! rules were defined in Stage 20 so this stage could not improvise a
//! divergent machine.

use serde::Serialize;

/// Non-terminal phases of one live execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionPhase {
    /// Worker started; preflight and launch in progress.
    Initializing,
    /// Steady state between operations.
    Running,
    /// Waiting for the AI provider to answer.
    WaitingForModel,
    /// Layered planner is producing a Plan (observe->plan).
    Planning,
    /// Verifying the result of the last executed step.
    Verifying,
    /// A tool call is suspended until a human decides its approval request
    /// (Stage 22). Exits only back to `Running`.
    WaitingForPermission,
    /// An authorized tool call is executing against the browser.
    ExecutingTool,
    /// A tool result is being recorded/classified.
    ProcessingResult,
    /// A bounded recovery attempt (retry wait or session reconnect).
    Recovering,
    /// The user paused the execution; no new actions start while set
    /// (Stage 22). Exits only back to `Running`.
    Paused,
}

impl ExecutionPhase {
    /// Stable discriminant for atomic storage.
    pub fn as_u8(self) -> u8 {
        match self {
            ExecutionPhase::Initializing => 0,
            ExecutionPhase::Running => 1,
            ExecutionPhase::WaitingForModel => 2,
            ExecutionPhase::Planning => 3,
            ExecutionPhase::Verifying => 4,
            ExecutionPhase::WaitingForPermission => 5,
            ExecutionPhase::ExecutingTool => 6,
            ExecutionPhase::ProcessingResult => 7,
            ExecutionPhase::Recovering => 8,
            ExecutionPhase::Paused => 9,
        }
    }

    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(ExecutionPhase::Initializing),
            1 => Some(ExecutionPhase::Running),
            2 => Some(ExecutionPhase::WaitingForModel),
            3 => Some(ExecutionPhase::Planning),
            4 => Some(ExecutionPhase::Verifying),
            5 => Some(ExecutionPhase::WaitingForPermission),
            6 => Some(ExecutionPhase::ExecutingTool),
            7 => Some(ExecutionPhase::ProcessingResult),
            8 => Some(ExecutionPhase::Recovering),
            9 => Some(ExecutionPhase::Paused),
            _ => None,
        }
    }

    /// Wire label used by descriptors and events.
    pub fn as_str(self) -> &'static str {
        match self {
            ExecutionPhase::Initializing => "initializing",
            ExecutionPhase::Running => "running",
            ExecutionPhase::WaitingForModel => "waiting_for_model",
            ExecutionPhase::Planning => "planning",
            ExecutionPhase::Verifying => "verifying",
            ExecutionPhase::WaitingForPermission => "waiting_for_permission",
            ExecutionPhase::ExecutingTool => "executing_tool",
            ExecutionPhase::ProcessingResult => "processing_result",
            ExecutionPhase::Recovering => "recovering",
            ExecutionPhase::Paused => "paused",
        }
    }
}

/// Total transition table (ADR-020 D1). Terminals are not phases: any phase
/// may produce an outcome, which the loop handles outside this machine —
/// cancellation included, since it must never be blocked by the machine.
pub fn can_transition(from: ExecutionPhase, to: ExecutionPhase) -> bool {
    use ExecutionPhase::*;
    match from {
        Initializing => to == Running,
        Running => matches!(
            to,
            WaitingForModel
                | Planning
                | Verifying
                | ExecutingTool
                | ProcessingResult
                | Recovering
                | Paused
        ),
        // Model answers move through result processing; transport failures
        // enter recovery; nothing else leaves the wait mid-flight.
        WaitingForModel => matches!(to, ProcessingResult | Recovering | Planning),
        Planning => matches!(
            to,
            ExecutingTool | ProcessingResult | Recovering | WaitingForModel
        ),
        Verifying => matches!(to, Running | Recovering),
        // Stage 22 contract: an approval decision resumes or cancels the run.
        // (Cancellation exits via outcomes, not the phase table.)
        WaitingForPermission => to == Running,
        ExecutingTool => matches!(
            to,
            ProcessingResult | Verifying | Recovering | WaitingForPermission
        ),
        ProcessingResult => matches!(
            to,
            Running | WaitingForModel | Planning | ExecutingTool | Paused | Verifying
        ),
        Recovering => matches!(to, Running | WaitingForModel | Planning | ExecutingTool),
        Paused => to == Running,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [ExecutionPhase; 10] = [
        ExecutionPhase::Initializing,
        ExecutionPhase::Running,
        ExecutionPhase::WaitingForModel,
        ExecutionPhase::Planning,
        ExecutionPhase::Verifying,
        ExecutionPhase::WaitingForPermission,
        ExecutionPhase::ExecutingTool,
        ExecutionPhase::ProcessingResult,
        ExecutionPhase::Recovering,
        ExecutionPhase::Paused,
    ];

    fn expected_targets(from: ExecutionPhase) -> Vec<ExecutionPhase> {
        use ExecutionPhase::*;
        match from {
            Initializing => vec![Running],
            Running => vec![
                WaitingForModel,
                Planning,
                Verifying,
                ExecutingTool,
                ProcessingResult,
                Recovering,
                Paused,
            ],
            WaitingForModel => vec![ProcessingResult, Recovering, Planning],
            Planning => vec![ExecutingTool, ProcessingResult, Recovering, WaitingForModel],
            Verifying => vec![Running, Recovering],
            WaitingForPermission => vec![Running],
            ExecutingTool => vec![
                ProcessingResult,
                Verifying,
                Recovering,
                WaitingForPermission,
            ],
            ProcessingResult => vec![
                Running,
                WaitingForModel,
                Planning,
                ExecutingTool,
                Paused,
                Verifying,
            ],
            Recovering => vec![Running, WaitingForModel, Planning, ExecutingTool],
            Paused => vec![Running],
        }
    }

    #[test]
    fn every_declared_transition_is_allowed_and_nothing_else() {
        for from in ALL {
            let targets = expected_targets(from);
            for to in ALL {
                assert_eq!(
                    can_transition(from, to),
                    targets.contains(&to),
                    "{from:?} -> {to:?} disagrees with the declared table"
                );
            }
        }
    }

    #[test]
    fn canonical_lifecycle_paths_are_valid() {
        use ExecutionPhase::*;
        // Observe → reason → act → record → repeat.
        let steps = [
            (Initializing, Running),
            (Running, WaitingForModel),
            (WaitingForModel, ProcessingResult),
            (ProcessingResult, ExecutingTool),
            (ExecutingTool, ProcessingResult),
            (ProcessingResult, Running),
        ];
        for (from, to) in steps {
            assert!(can_transition(from, to), "{from:?} -> {to:?}");
        }
    }

    #[test]
    fn stage22_states_are_produced_and_exit_exactly_as_pinned() {
        use ExecutionPhase::*;
        // Production entries added by Stage 22…
        assert!(can_transition(ExecutingTool, WaitingForPermission));
        assert!(can_transition(Running, Paused));
        assert!(can_transition(ProcessingResult, Paused));
        // …and the Stage 20 exit rules still hold.
        assert!(can_transition(WaitingForPermission, Running));
        assert!(can_transition(Paused, Running));
        // Approval waits are never entered from outside the tool funnel, and
        // pausing is impossible while a model call is in flight (it takes
        // effect at the next safe point instead).
        assert!(!can_transition(Initializing, WaitingForPermission));
        assert!(!can_transition(WaitingForModel, Paused));
        assert!(!can_transition(Paused, ExecutingTool));
    }

    #[test]
    fn terminal_outcomes_are_not_phases() {
        // The machine has no Cancelled/Completed variants; outcomes are
        // recorded on the record outside the phase table.
        assert_ne!(ExecutionPhase::from_u8(0), None);
        assert_eq!(ExecutionPhase::from_u8(10), None);
    }

    #[test]
    fn discriminants_round_trip_and_unknown_values_reject() {
        for phase in ALL {
            assert_eq!(ExecutionPhase::from_u8(phase.as_u8()), Some(phase));
        }
        assert_eq!(ExecutionPhase::from_u8(200), None);
    }
}
