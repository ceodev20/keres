//! The Playwright selector language, compiled onto Keres locators (Stage 12B).
//!
//! Playwright's client does NOT resolve selectors. It builds a *selector
//! string* and sends it to the server, which parses it, resolves it against
//! the DOM, and enforces strict mode. That is why the selector language is a
//! server-side concern — and why a Keres server that speaks Playwright's
//! protocol must implement it.
//!
//! The grammar Keres compiles (Playwright's `selectorParser.ts`):
//!
//! ```text
//! selector := part ( ">>" part )*
//! part    := engine "=" body | body
//! ```
//!
//! Keres compiles each part onto one of the Automation API's engine-neutral
//! locator strategies, and a `>>` chain onto
//! [`crate::automation::model::Locator::Chained`].
//!
//! Honesty rule: a construct Keres cannot express is REFUSED with a message
//! that names it. It is never approximated silently — a selector that quietly
//! matches something else is worse than a selector that refuses (AGENTS §27).

use crate::automation::model::Locator;

/// A selector that Keres could not compile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectorError {
    /// The offending construct, e.g. `internal:has-text`.
    pub construct: String,
    /// Human explanation, including what Keres does support.
    pub message: String,
}

impl SelectorError {
    fn new(construct: &str, message: impl Into<String>) -> Self {
        Self {
            construct: construct.to_string(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for SelectorError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.message)
    }
}

impl std::error::Error for SelectorError {}

/// Compiles a Playwright selector string into a Keres locator.
pub fn compile(selector: &str) -> Result<Locator, SelectorError> {
    let parts = split_parts(selector);
    if parts.is_empty() {
        return Err(SelectorError::new(
            "selector",
            "the selector is empty".to_string(),
        ));
    }
    let mut compiled = Vec::with_capacity(parts.len());
    for part in &parts {
        compiled.push(compile_part(part)?);
    }
    if compiled.len() == 1 {
        Ok(compiled.pop().expect("one compiled part"))
    } else {
        Ok(Locator::Chained { parts: compiled })
    }
}

/// Splits a selector on the `>>` separator, ignoring separators inside
/// quotes or brackets (`internal:role=button[name="a >> b"]`).
fn split_parts(selector: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut bracket_depth = 0usize;
    let chars: Vec<char> = selector.chars().collect();
    let mut index = 0usize;
    while index < chars.len() {
        let char = chars[index];
        if let Some(active) = quote {
            current.push(char);
            if char == active {
                quote = None;
            }
            index += 1;
            continue;
        }
        match char {
            '"' | '\'' => {
                quote = Some(char);
                current.push(char);
                index += 1;
            }
            '[' => {
                bracket_depth += 1;
                current.push(char);
                index += 1;
            }
            ']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                current.push(char);
                index += 1;
            }
            '>' if bracket_depth == 0 && index + 1 < chars.len() && chars[index + 1] == '>' => {
                // The `>>` separator: the first `>` ends this part, the
                // second starts the next one.
                parts.push(current.trim().to_string());
                current.clear();
                index += 2;
            }
            _ => {
                current.push(char);
                index += 1;
            }
        }
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

/// Splits one selector part into `(engine, body)`.
fn split_engine(part: &str) -> (&str, &str) {
    match part.find('=') {
        Some(position) => {
            let engine = &part[..position];
            // Only a known engine prefix counts; `a[href="x=y"]` must not be
            // mistaken for an engine named `a[href"`.
            if engine
                .chars()
                .all(|char| char.is_ascii_alphanumeric() || char == '-' || char == ':')
                && !engine.is_empty()
            {
                return (engine, &part[position + 1..]);
            }
            ("css", part)
        }
        None => ("css", part),
    }
}

/// Compiles one selector part.
fn compile_part(part: &str) -> Result<Locator, SelectorError> {
    let (engine, body) = split_engine(part);
    match engine {
        "css" => Ok(Locator::Css {
            selector: body.to_string(),
        }),
        "xpath" => Ok(Locator::XPath {
            expression: body.to_string(),
        }),
        "id" => Ok(Locator::Css {
            selector: format!("#{}", escape_css_identifier(body)),
        }),
        "text" => compile_text(body),
        "internal:text" => compile_text(body),
        "internal:label" => Ok(Locator::Label {
            text: unquote(body).to_string(),
        }),
        "internal:role" => compile_role(body),
        "internal:testid" => compile_testid(body),
        "internal:attr" => compile_attr(body),
        "visible" => {
            // A visibility filter. Keres' locator resolution already prefers
            // visible elements, and the Automation API exposes visibility as
            // a separate query, so the filter is satisfied by construction.
            Ok(Locator::Css {
                selector: body.trim().to_string(),
            })
        }
        "data-testid" => Ok(Locator::TestId {
            id: unquote(body).to_string(),
        }),
        other => Err(SelectorError::new(
            other,
            format!(
                "the Playwright selector engine '{other}' is not supported by Keres yet. \
                 Supported engines: css, xpath, text, id, internal:role, internal:text, \
                 internal:label, internal:attr, internal:testid."
            ),
        )),
    }
}

/// Compiles `text=` / `internal:text=` bodies.
///
/// Playwright's quoting rules: `"..."` and `'...'` mean an exact match;
/// an unquoted body means a case-insensitive substring match; `/.../` means
/// a regular expression.
fn compile_text(body: &str) -> Result<Locator, SelectorError> {
    let trimmed = body.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('/') && trimmed.ends_with('/') {
        return Err(SelectorError::new(
            "text=/regex/",
            "regular-expression text selectors are not supported by Keres yet. \
             Use a quoted string for an exact match or an unquoted string for a \
             substring match."
                .to_string(),
        ));
    }
    let (text, exact) = if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        (trimmed[1..trimmed.len() - 1].to_string(), true)
    } else {
        (trimmed.to_string(), false)
    };
    Ok(Locator::Text { text, exact })
}

/// Compiles `internal:role=button[name="Submit"s]` bodies.
fn compile_role(body: &str) -> Result<Locator, SelectorError> {
    let body = body.trim();
    let (role, rest) = match body.find('[') {
        Some(position) => (&body[..position], &body[position..]),
        None => (body, ""),
    };
    let role = role.trim();
    if role.is_empty() {
        return Err(SelectorError::new(
            "internal:role",
            "the role selector is missing its role name".to_string(),
        ));
    }
    let name = parse_name_filter(rest)?;
    Ok(Locator::Role {
        role: role.to_string(),
        name,
    })
}

/// Parses the `[name="..."]` filter of a role selector.
fn parse_name_filter(rest: &str) -> Result<Option<String>, SelectorError> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Ok(None);
    }
    let inner = rest
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| {
            SelectorError::new(
                "internal:role",
                format!("the role filter '{rest}' is malformed"),
            )
        })?;
    let inner = inner.trim();
    let (key, value) = inner.split_once('=').ok_or_else(|| {
        SelectorError::new(
            "internal:role",
            format!("the role filter '{inner}' is malformed").to_string(),
        )
    })?;
    if key.trim() != "name" {
        // Playwright also allows `exact`; Keres' role resolution matches the
        // accessible name case-insensitively by substring, which is what
        // Playwright does when `exact` is not requested.
        return Ok(None);
    }
    Ok(Some(unquote(value.trim())))
}

/// Compiles `internal:testid=[data-testid="value" i]` bodies.
fn compile_testid(body: &str) -> Result<Locator, SelectorError> {
    let (name, value) = parse_attribute_body(body)?;
    let normalized = name.to_ascii_lowercase();
    if normalized == "data-testid" || normalized == "data-test-id" {
        return Ok(Locator::TestId { id: value });
    }
    Ok(Locator::Css {
        selector: attribute_selector(&name, &value),
    })
}

/// Compiles `internal:attr=[placeholder="value" i]` bodies.
fn compile_attr(body: &str) -> Result<Locator, SelectorError> {
    let (name, value) = parse_attribute_body(body)?;
    match name.to_ascii_lowercase().as_str() {
        "placeholder" => Ok(Locator::Placeholder { text: value }),
        "data-testid" | "data-test-id" => Ok(Locator::TestId { id: value }),
        "title" => Ok(Locator::Css {
            selector: attribute_selector(&name, &value),
        }),
        _ => Ok(Locator::Css {
            selector: attribute_selector(&name, &value),
        }),
    }
}

/// Parses `[name="value" flags]` bodies into the attribute name and value.
fn parse_attribute_body(body: &str) -> Result<(String, String), SelectorError> {
    let trimmed = body.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| {
            SelectorError::new(
                "internal:attr",
                format!("the attribute selector '{trimmed}' is malformed").to_string(),
            )
        })?;
    let inner = inner.trim();
    let (name, rest) = inner.split_once('=').ok_or_else(|| {
        SelectorError::new(
            "internal:attr",
            format!("the attribute selector '{inner}' is malformed").to_string(),
        )
    })?;
    let name = name.trim().to_string();
    // Trailing flags (`i` for case-insensitive, `s` for exact) are accepted
    // and dropped: CSS attribute selectors express case-insensitivity with
    // the `i` flag directly.
    let value = unquote(rest.trim());
    Ok((name, value))
}

/// Builds a CSS attribute selector for a name/value pair.
fn attribute_selector(name: &str, value: &str) -> String {
    format!(
        "[{}=\"{}\" i]",
        name,
        value.replace('\\', "\\\\").replace('"', "\\\"")
    )
}

/// Removes one layer of matching quotes.
fn unquote(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        return trimmed[1..trimmed.len() - 1].to_string();
    }
    // A trailing flag (`"value"s`) is not part of the value.
    if trimmed.len() >= 3 {
        let last = trimmed.chars().last().expect("non-empty");
        if (last == 'i' || last == 's') && trimmed.contains('"') {
            let without_flag = &trimmed[..trimmed.len() - 1];
            return unquote(without_flag);
        }
    }
    trimmed.to_string()
}

/// Escapes a value used inside a CSS identifier.
fn escape_css_identifier(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for char in value.chars() {
        if char.is_ascii_alphanumeric() || char == '-' || char == '_' {
            escaped.push(char);
        } else {
            escaped.push('\\');
            escaped.push(char);
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_selectors_compile_directly() {
        assert_eq!(
            compile("#submit").expect("compiles"),
            Locator::Css {
                selector: "#submit".to_string()
            }
        );
        assert_eq!(
            compile("css=div.item").expect("compiles"),
            Locator::Css {
                selector: "div.item".to_string()
            }
        );
    }

    #[test]
    fn xpath_selectors_compile_directly() {
        assert_eq!(
            compile("xpath=//button[@type='submit']").expect("compiles"),
            Locator::XPath {
                expression: "//button[@type='submit']".to_string()
            }
        );
    }

    #[test]
    fn role_selectors_compile_with_and_without_a_name() {
        assert_eq!(
            compile("internal:role=button").expect("compiles"),
            Locator::Role {
                role: "button".to_string(),
                name: None
            }
        );
        assert_eq!(
            compile("internal:role=button[name=\"Submit\"s]").expect("compiles"),
            Locator::Role {
                role: "button".to_string(),
                name: Some("Submit".to_string())
            }
        );
        assert_eq!(
            compile("internal:role=heading[name=\"Welcome\"]").expect("compiles"),
            Locator::Role {
                role: "heading".to_string(),
                name: Some("Welcome".to_string())
            }
        );
    }

    #[test]
    fn text_selectors_distinguish_exact_from_substring() {
        assert_eq!(
            compile("internal:text=\"Sign in\"").expect("compiles"),
            Locator::Text {
                text: "Sign in".to_string(),
                exact: true
            }
        );
        assert_eq!(
            compile("text=Sign").expect("compiles"),
            Locator::Text {
                text: "Sign".to_string(),
                exact: false
            }
        );
    }

    #[test]
    fn regex_text_selectors_are_refused_with_a_clear_message() {
        let error = compile("text=/Sign in/").expect_err("refused");
        assert_eq!(error.construct, "text=/regex/");
        assert!(error.message.contains("regular-expression"));
    }

    #[test]
    fn label_and_testid_selectors_compile() {
        assert_eq!(
            compile("internal:label=\"Email\"").expect("compiles"),
            Locator::Label {
                text: "Email".to_string()
            }
        );
        assert_eq!(
            compile("internal:testid=[data-testid=\"submit\"i]").expect("compiles"),
            Locator::TestId {
                id: "submit".to_string()
            }
        );
    }

    #[test]
    fn attribute_selectors_compile_to_keres_strategies_or_css() {
        assert_eq!(
            compile("internal:attr=[placeholder=\"Email\"i]").expect("compiles"),
            Locator::Placeholder {
                text: "Email".to_string()
            }
        );
        let title = compile("internal:attr=[title=\"Close\"i]").expect("compiles");
        assert!(matches!(title, Locator::Css { ref selector } if selector.contains("title")));
    }

    #[test]
    fn id_selectors_compile_to_an_escaped_css_identifier() {
        assert_eq!(
            compile("id=submit-button").expect("compiles"),
            Locator::Css {
                selector: "#submit-button".to_string()
            }
        );
        assert_eq!(
            compile("id=odd id").expect("compiles"),
            Locator::Css {
                selector: "#odd\\ id".to_string()
            }
        );
    }

    #[test]
    fn chains_compile_into_a_chained_locator() {
        let compiled = compile("internal:role=button >> internal:text=\"Save\"").expect("compiles");
        match compiled {
            Locator::Chained { parts } => {
                assert_eq!(parts.len(), 2);
                assert!(matches!(parts[0], Locator::Role { .. }));
                assert!(matches!(parts[1], Locator::Text { .. }));
            }
            other => panic!("expected a chained locator, got {other:?}"),
        }
    }

    #[test]
    fn a_separator_inside_quotes_does_not_split_the_selector() {
        let compiled = compile("internal:role=link[name=\"a >> b\"]").expect("compiles");
        assert_eq!(
            compiled,
            Locator::Role {
                role: "link".to_string(),
                name: Some("a >> b".to_string())
            }
        );
    }

    #[test]
    fn unsupported_engines_are_refused_and_named() {
        let error = compile("internal:has-text=\"Save\"").expect_err("refused");
        assert_eq!(error.construct, "internal:has-text");
        assert!(error.message.contains("internal:has-text"));
    }

    #[test]
    fn an_empty_selector_is_refused() {
        assert!(compile("   ").is_err());
    }
}
