//! Test-only operation builders shared across agent-module tests (Stages
//! 22+). Kept out of production code so the shipped binary carries no
//! fixture logic.

use crate::automation::model::{AutomationOperation, ElementTarget, Locator, SnapshotLimits};

pub fn navigate_op(url: &str) -> AutomationOperation {
    AutomationOperation::Navigate {
        page_id: "page_t".to_string(),
        url: url.to_string(),
        wait_until: Some(crate::automation::model::NavigationWaitUntil::Load),
    }
}

pub fn fill_op(selector: &str, value: &str) -> AutomationOperation {
    AutomationOperation::Fill {
        page_id: "page_t".to_string(),
        target: ElementTarget::Locator {
            locator: Locator::Css {
                selector: selector.to_string(),
            },
        },
        value: value.to_string(),
    }
}

pub fn click_op(ref_id: &str) -> AutomationOperation {
    AutomationOperation::Click {
        page_id: "page_t".to_string(),
        target: ElementTarget::Ref {
            ref_id: ref_id.to_string(),
        },
        click_count: Some(1),
    }
}

pub fn evaluate_op(script: impl Into<String>) -> AutomationOperation {
    AutomationOperation::Evaluate {
        page_id: "page_t".to_string(),
        script: script.into(),
    }
}

pub fn snapshot_op() -> AutomationOperation {
    AutomationOperation::Snapshot {
        page_id: "page_t".to_string(),
        limits: Some(SnapshotLimits {
            max_elements: 200,
            max_text_length: 200,
            interactive_only: false,
            visible_only: true,
        }),
    }
}
