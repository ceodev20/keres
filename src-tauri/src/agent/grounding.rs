//! Deterministic element grounding (ADR-028, step 3).
//!
//! The Facebook post-mortem proved `evaluate` is a grounding dead-end: the
//! model guesses DOM selectors (`[role="article"]`), they match nothing (or
//! throw on `[0].click()`), and whatever they find is not clickable. `find`
//! closes the loop the other way round: the model describes the control in
//! words ("the third post's Comment button") and Rust resolves it against
//! the live snapshot using the same semantic-identity scoring philosophy as
//! Tier-2 relocation (`agent::recording::match_score`) — returning a stable
//! ref the model can click/fill. Selector-guessing dies as a class.
//!
//! Pure function over a snapshot: no browser access, no side effects,
//! trivially unit-testable. The runtime calls it from `handle_find_tool`
//! against `last_snapshot`.

use crate::automation::model::{PageSnapshot, SnapshotElement};

/// Role words the model uses, mapped to snapshot roles.
fn role_for_word(word: &str) -> Option<&'static str> {
    match word {
        "button" => Some("button"),
        "link" => Some("link"),
        "textbox" | "textfield" | "field" | "input" | "box" => Some("textbox"),
        "checkbox" => Some("checkbox"),
        "radio" => Some("radio"),
        "heading" | "header" | "title" => Some("heading"),
        "image" | "picture" | "photo" | "avatar" => Some("image"),
        "article" | "post" | "story" => Some("article"),
        "combobox" | "dropdown" | "select" | "menu" => Some("combobox"),
        "tab" => Some("tab"),
        _ => None,
    }
}

/// Words that carry no signal for matching.
fn is_stopword(word: &str) -> bool {
    matches!(
        word,
        "the"
            | "a"
            | "an"
            | "to"
            | "on"
            | "in"
            | "of"
            | "for"
            | "with"
            | "and"
            | "or"
            | "that"
            | "this"
            | "it"
            | "its"
            | "at"
            | "by"
            | "from"
            | "please"
            | "click"
            | "press"
            | "tap"
            | "type"
            | "into"
            | "onwards"
            | "me"
            | "my"
            | "first-page"
            | "page"
    )
}

/// Ordinal words → 0-based index among the matching candidates.
fn ordinal_for_word(word: &str) -> Option<usize> {
    match word {
        "first" | "1st" | "top" => Some(0),
        "second" | "2nd" => Some(1),
        "third" | "3rd" => Some(2),
        "fourth" | "4th" => Some(3),
        "fifth" | "5th" => Some(4),
        _ => {
            let digits: String = word.chars().take_while(|c| c.is_ascii_digit()).collect();
            if (word.len() - digits.len()) <= 2 && !digits.is_empty() {
                digits.parse::<usize>().ok().and_then(|n| n.checked_sub(1))
            } else {
                None
            }
        }
    }
}

/// A parsed find description: wanted role, content tokens, ordinal pick.
#[derive(Debug, Default)]
pub struct FindQuery {
    pub role: Option<String>,
    pub tokens: Vec<String>,
    pub ordinal: Option<usize>,
}

pub fn parse_find_description(description: &str) -> FindQuery {
    let mut query = FindQuery::default();
    for raw in description.split(|c: char| !c.is_alphanumeric()) {
        let word = raw.to_lowercase();
        if word.is_empty() || is_stopword(&word) {
            continue;
        }
        if query.ordinal.is_none() {
            if let Some(index) = ordinal_for_word(&word) {
                query.ordinal = Some(index);
                continue;
            }
        }
        if query.role.is_none() {
            if let Some(role) = role_for_word(&word) {
                query.role = Some(role.to_string());
                continue;
            }
        }
        query.tokens.push(word);
    }
    query
}

/// One scored candidate.
struct Candidate<'a> {
    element: &'a SnapshotElement,
    score: i32,
}

/// Score an element against the query. `None` = not a candidate at all.
/// Role mismatch is disqualifying ONLY when the query names a role;
/// invisible or disabled elements never qualify (the model cannot use them).
fn score_element(element: &SnapshotElement, query: &FindQuery) -> Option<i32> {
    if !element.states.visible || !element.states.enabled {
        return None;
    }
    let mut score = 0;
    if let Some(wanted) = &query.role {
        match &element.role {
            Some(have) if have.eq_ignore_ascii_case(wanted) => score += 25,
            _ => return None,
        }
    }
    let haystacks = [
        element.name.as_deref().unwrap_or(""),
        element.text.as_deref().unwrap_or(""),
        element.value.as_deref().unwrap_or(""),
    ];
    let combined = haystacks.join("\n").to_lowercase();
    if query.tokens.is_empty() {
        // Pure role query ("a button"): every visible match is a candidate,
        // ordered by document position (ordinal picks among them).
        return Some(score + 1);
    }
    let mut hits = 0;
    for token in &query.tokens {
        if token.len() >= 3 && combined.contains(token) {
            hits += 1;
            // Name hits count double: accessible names are the stable signal.
            if element
                .name
                .as_deref()
                .unwrap_or("")
                .to_lowercase()
                .contains(token)
            {
                hits += 1;
            }
        }
    }
    if hits == 0 {
        return None;
    }
    // All content tokens should hit for a confident pick; partial hits are
    // still candidates (reported with lower confidence).
    score += hits * 10;
    if hits as usize >= query.tokens.len() + query.tokens.len().min(2) {
        score += 15;
    }
    Some(score)
}

fn collect_candidates<'a>(
    elements: &'a [SnapshotElement],
    query: &FindQuery,
    out: &mut Vec<Candidate<'a>>,
) {
    for element in elements {
        if let Some(score) = score_element(element, query) {
            out.push(Candidate { element, score });
        }
        collect_candidates(&element.children, query, out);
    }
}

/// Resolve a description against a live snapshot. Returns the best match's
/// ref plus a confidence verdict, or an honest miss with the closest
/// candidates so the model can refine (never a hallucinated ref).
pub fn find_in_snapshot(snapshot: &PageSnapshot, description: &str) -> serde_json::Value {
    let query = parse_find_description(description);
    let mut candidates = Vec::new();
    collect_candidates(&snapshot.elements, &query, &mut candidates);
    // Document order is stable: ordinal picks ("third") index into it.
    if candidates.is_empty() {
        return serde_json::json!({
            "found": false,
            "description": description,
            "hint": "No visible enabled element matches. Call snapshot to see what IS on the page, then describe one of its elements (role + visible text).",
        });
    }
    // Best score wins; ties keep document order.
    let best_score = candidates.iter().map(|c| c.score).max().unwrap_or(0);
    let top: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.score == best_score)
        .collect();
    let pick = if let Some(ordinal) = query.ordinal {
        top.get(ordinal).or(top.first()).copied()
    } else {
        top.first().copied()
    };
    let Some(pick) = pick else {
        return serde_json::json!({
            "found": false,
            "description": description,
            "hint": "Fewer matches than the requested ordinal. Describe with a smaller ordinal or more text.",
        });
    };
    let element = pick.element;
    let confidence = if best_score >= 40 {
        "high"
    } else if best_score >= 20 {
        "medium"
    } else {
        "low"
    };
    serde_json::json!({
        "found": true,
        "ref": element.ref_id,
        "role": element.role,
        "name": element.name,
        "text": element.text.as_deref().unwrap_or("").chars().take(160).collect::<String>(),
        "selector": element.selector,
        "confidence": confidence,
        "matches": top.len(),
        "hint": "Use this ref as the target of click/fill/press_key — do NOT re-derive it with evaluate.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::model::ElementStates;
    use std::collections::BTreeMap;

    fn el(
        ref_id: &str,
        role: Option<&str>,
        name: Option<&str>,
        text: Option<&str>,
        visible: bool,
    ) -> SnapshotElement {
        SnapshotElement {
            ref_id: ref_id.to_string(),
            tag: "div".to_string(),
            role: role.map(str::to_string),
            name: name.map(str::to_string),
            text: text.map(str::to_string),
            value: None,
            states: ElementStates {
                visible,
                enabled: true,
                checked: false,
                editable: false,
            },
            attributes: BTreeMap::new(),
            selector: Some(format!("#{ref_id}")),
            children: vec![],
        }
    }

    fn snap(elements: Vec<SnapshotElement>) -> PageSnapshot {
        PageSnapshot {
            page_id: "p".to_string(),
            url: "https://x.test".to_string(),
            title: "X".to_string(),
            elements,
            truncated: false,
        }
    }

    #[test]
    fn finds_comment_button_by_words() {
        let snapshot = snap(vec![
            el("el_1", Some("link"), Some("Home"), None, true),
            el("el_2", Some("button"), Some("Like"), None, true),
            el("el_3", Some("button"), Some("Comment"), None, true),
            el("el_4", Some("button"), Some("Share"), None, true),
        ]);
        let found = find_in_snapshot(&snapshot, "the Comment button");
        assert_eq!(found["found"], true);
        assert_eq!(found["ref"], "el_3");
        assert_eq!(found["confidence"], "high");
    }

    #[test]
    fn ordinal_picks_among_repeated_matches() {
        let snapshot = snap(vec![
            el("el_1", Some("button"), Some("Comment"), None, true),
            el("el_2", Some("button"), Some("Comment"), None, true),
            el("el_3", Some("button"), Some("Comment"), None, true),
        ]);
        assert_eq!(
            find_in_snapshot(&snapshot, "the third Comment button")["ref"],
            "el_3"
        );
        assert_eq!(
            find_in_snapshot(&snapshot, "the first Comment button")["ref"],
            "el_1"
        );
    }

    #[test]
    fn hidden_elements_never_qualify() {
        let snapshot = snap(vec![
            el("el_1", Some("button"), Some("Comment"), None, false),
            el("el_2", Some("link"), Some("Home"), None, true),
        ]);
        let found = find_in_snapshot(&snapshot, "Comment button");
        assert_eq!(found["found"], false);
    }

    #[test]
    fn miss_is_honest_never_hallucinated() {
        let snapshot = snap(vec![el("el_1", Some("link"), Some("Home"), None, true)]);
        let found = find_in_snapshot(&snapshot, "the checkout dialog");
        assert_eq!(found["found"], false);
        assert!(found.get("ref").is_none());
        assert!(found["hint"].as_str().unwrap().contains("snapshot"));
    }

    #[test]
    fn text_content_matches_without_role() {
        let snapshot = snap(vec![
            el("el_1", Some("link"), Some("Home"), None, true),
            el("el_2", None, None, Some("What's on your mind"), true),
        ]);
        let found = find_in_snapshot(&snapshot, "What's on your mind");
        assert_eq!(found["found"], true);
        assert_eq!(found["ref"], "el_2");
    }

    #[test]
    fn nested_children_are_searched() {
        let mut parent = el("el_1", Some("article"), None, Some("A post"), true);
        parent
            .children
            .push(el("el_2", Some("button"), Some("Comment"), None, true));
        let snapshot = snap(vec![parent]);
        let found = find_in_snapshot(&snapshot, "Comment button on the post");
        assert_eq!(found["found"], true);
        assert_eq!(found["ref"], "el_2");
    }
}
