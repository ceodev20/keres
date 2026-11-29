//! Approval policy for agent actions (Stage 22, ADR-022 D1/D2).
//!
//! The MCP-derived access preset stays the capability ceiling exactly as
//! Stage 19 delegated it; THIS module layers the human-approval decision
//! underneath it: every tool authorized by the ceiling is additionally
//! classified by risk and resolved by a deterministic pure function into
//!
//! ```text
//! ALLOW → execute          ASK → approval request          DENY → refusal
//! ```
//!
//! Classification is honest about what is knowable: it applies to *tool
//! level* actions only. Semantic actions (`message.send`, `payment.submit`)
//! are not reliably detectable over generic browser operations and are NOT
//! claimed here (stage22.md honest-mapping table). Navigation carries URL
//! host rules because navigate operations state their target explicitly.
//!
//! Evaluation order (fixed): domain rules → per-class override → preset
//! base. Same request + same policy ⇒ same decision (AGENT_PERMISSIONS §98).

use serde::{Deserialize, Serialize};

/// Risk of one classified action (AGENT_PERMISSIONS §15 read/write ladder;
/// HUMAN_IN_THE_LOOP §17–21). `Critical` is reserved for system-level
/// actions no agent tool reaches today; the variant exists so policies can
/// already express it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

/// What the permission engine resolves for one action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    Ask,
    Deny,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Ask => "ask",
            Decision::Deny => "deny",
        }
    }
}

/// Coarse action classes over the agent catalog. Extensible by adding a
/// variant + classification arm; unknown classes fail closed to ASK
/// (stage vision §5), never open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionClass {
    /// Read page state: snapshot, screenshot, waits, scroll.
    Observe,
    /// Open a URL in the tracked page.
    Navigate,
    /// Act on page elements: click, fill, key presses.
    Interact,
    /// Run arbitrary JavaScript in the page.
    Script,
    /// Read or write files inside the agent's own sandboxed workspace.
    File,
    /// Read or write the system clipboard. Reads are High risk because
    /// users routinely copy passwords and other secrets.
    Clipboard,
    /// Drive the physical keyboard/mouse outside any browser sandbox.
    /// Always asks regardless of preset — only an explicit override can
    /// loosen it (ADR-022 D6 spirit; see `ApprovalPreset::base`).
    OsInput,
    /// Call an external service through a connector (Stage 25, Composio).
    /// Side effects happen outside the browser entirely, so High-risk
    /// connector actions ask under every preset except Autonomous.
    Connector,
}

impl ActionClass {
    pub fn as_str(self) -> &'static str {
        match self {
            ActionClass::Observe => "observe",
            ActionClass::Navigate => "navigate",
            ActionClass::Interact => "interact",
            ActionClass::Script => "script",
            ActionClass::File => "file",
            ActionClass::Clipboard => "clipboard",
            ActionClass::OsInput => "os_input",
            ActionClass::Connector => "connector",
        }
    }
}

/// One classified action: what it is and how much damage a mistake does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionProfile {
    pub class: ActionClass,
    pub risk: RiskLevel,
}

/// Classifies an agent tool name. Browser tools and workspace tools are
/// classified here (workspace tools execute locally but still pass through
/// this engine); pure control-plane tools (`finish`, memory) return `None` —
/// they never touch the browser or the filesystem and never reach it.
/// Unknown tools also return `None`; callers must fail closed.
pub fn classify(tool: &str) -> Option<ActionProfile> {
    let profile = match tool {
        "snapshot" | "screenshot" | "wait_for_load" | "scroll" | "list_tabs" | "wait" => {
            ActionProfile {
                class: ActionClass::Observe,
                risk: RiskLevel::Low,
            }
        }
        // Semantic grounding reads the already-fetched snapshot and returns
        // a ref: read-only like snapshot, never touches the page.
        "find" => ActionProfile {
            class: ActionClass::Observe,
            risk: RiskLevel::Low,
        },
        // Element reads are observation, not scripts: no page mutation and no
        // evaluate permission. Leaving them unclassified made every
        // Browse-and-Interact agent fail with AGENT_POLICY_DENIED.
        "get_text" | "get_attribute" | "get_html" => ActionProfile {
            class: ActionClass::Observe,
            risk: RiskLevel::Low,
        },
        "navigate" => ActionProfile {
            class: ActionClass::Navigate,
            risk: RiskLevel::Medium,
        },
        // Tab management changes browser state like navigation; the read-only
        // listing above stays observational.
        "click" | "fill" | "press_key" | "open_tab" | "switch_tab" | "close_tab"
        | "double_click" | "right_click" | "hover" | "drag_and_drop" | "select_option"
        | "focus" | "blur" | "scroll_into_view" | "handle_dialog" => ActionProfile {
            class: ActionClass::Interact,
            risk: RiskLevel::Medium,
        },
        "evaluate" | "rhai_step" | "get_cookies" | "clear_cookies" => ActionProfile {
            class: ActionClass::Script,
            risk: RiskLevel::High,
        },
        "upload_file" => ActionProfile {
            class: ActionClass::File,
            risk: RiskLevel::Medium,
        },
        "list_files" | "read_file" | "read_table" => ActionProfile {
            class: ActionClass::File,
            risk: RiskLevel::Low,
        },
        "write_file" | "write_table" => ActionProfile {
            class: ActionClass::File,
            risk: RiskLevel::Medium,
        },
        "clipboard_write" => ActionProfile {
            class: ActionClass::Clipboard,
            risk: RiskLevel::Medium,
        },
        "clipboard_read" => ActionProfile {
            class: ActionClass::Clipboard,
            risk: RiskLevel::High,
        },
        "os_click" | "os_type" | "os_key" => ActionProfile {
            class: ActionClass::OsInput,
            risk: RiskLevel::Critical,
        },
        // Connector discovery only reads the tool catalog: observational.
        "composio_list_tools" => ActionProfile {
            class: ActionClass::Connector,
            risk: RiskLevel::Low,
        },
        // Connector execution is High by construction: the static tool name
        // cannot tell a catalog read from an external send, so the engine
        // assumes an external side effect and asks (CONNECTOR_ARCHITECTURE
        // §36–37; AGENT_PERMISSIONS §91). Only an explicit per-class
        // override or the Autonomous preset loosens this.
        "composio_execute" => ActionProfile {
            class: ActionClass::Connector,
            risk: RiskLevel::High,
        },
        _ => return None,
    };
    Some(profile)
}

/// The user-facing choice set (stage vision §25). Each preset expands into
/// per-class base decisions — a policy template, not a hard-coded exception
/// (AGENT_PERMISSIONS §96).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalPreset {
    /// Read and navigate freely; touching pages or running scripts asks.
    Safe,
    /// Routine browsing and interaction run autonomously; scripts ask.
    #[default]
    Balanced,
    /// Everything within the access ceiling runs autonomously.
    Autonomous,
}

impl ApprovalPreset {
    /// Base decision for one action under this preset. The class carries the
    /// override key; the risk refines within classes that mix a safe and a
    /// sensitive tool (clipboard write vs. read). OS input never auto-runs:
    /// it leaves the browser sandbox entirely, so even `autonomous` asks —
    /// only an explicit per-class override can loosen that.
    pub fn base(self, class: ActionClass, risk: RiskLevel) -> Decision {
        match (self, class) {
            (_, ActionClass::OsInput) => Decision::Ask,
            (ApprovalPreset::Autonomous, _) => Decision::Allow,
            (ApprovalPreset::Balanced, ActionClass::Script) => Decision::Ask,
            // Clipboard reads are High risk (users paste passwords); the
            // Medium-risk writes run autonomously.
            (ApprovalPreset::Balanced, ActionClass::Clipboard) if risk >= RiskLevel::High => {
                Decision::Ask
            }
            // External side effects ask under Balanced: a send/delete in a
            // third-party service is not routine browsing. Discovery (Low)
            // still runs autonomously.
            (ApprovalPreset::Balanced, ActionClass::Connector) if risk >= RiskLevel::High => {
                Decision::Ask
            }
            (ApprovalPreset::Balanced, _) => Decision::Allow,
            (
                ApprovalPreset::Safe,
                ActionClass::Observe | ActionClass::Navigate | ActionClass::File,
            ) => Decision::Allow,
            (ApprovalPreset::Safe, _) => Decision::Ask,
        }
    }
}

/// Optional per-class overrides (advanced users). They may tighten or loosen
/// within the access ceiling — the ceiling itself always applies first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observe: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navigate: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interact: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipboard: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os_input: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector: Option<Decision>,
}

impl ClassOverrides {
    fn for_class(&self, class: ActionClass) -> Option<Decision> {
        match class {
            ActionClass::Observe => self.observe,
            ActionClass::Navigate => self.navigate,
            ActionClass::Interact => self.interact,
            ActionClass::Script => self.script,
            ActionClass::File => self.file,
            ActionClass::Clipboard => self.clipboard,
            ActionClass::OsInput => self.os_input,
            ActionClass::Connector => self.connector,
        }
    }

    fn any_set(&self) -> bool {
        self.observe.is_some()
            || self.navigate.is_some()
            || self.interact.is_some()
            || self.script.is_some()
            || self.file.is_some()
            || self.clipboard.is_some()
            || self.os_input.is_some()
            || self.connector.is_some()
    }
}

/// Navigation host rules (AGENT_PERMISSIONS §9–10). Entries are bare hosts
/// (`example.com`); a rule matches its host and any subdomain. The blocked
/// list always wins; a non-empty allowed list denies everything it does not
/// match — fail closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainRules {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked: Vec<String>,
}

/// Hard bounds keeping hostile definitions from bloating policy documents.
pub const MAX_DOMAIN_ENTRIES: usize = 64;
pub const MAX_DOMAIN_ENTRY_LEN: usize = 100;

impl DomainRules {
    /// Normalizes entries (trim, lowercase) and enforces bounds. Invalid
    /// entries are dropped rather than failing a whole definition save —
    /// a policy that lost a malformed line stays conservative either way
    /// because unmatched allow-lists deny.
    pub fn sanitized(mut self) -> Self {
        let clean = |items: &mut Vec<String>| {
            items.retain(|entry| {
                let entry = entry.trim();
                !entry.is_empty() && entry.len() <= MAX_DOMAIN_ENTRY_LEN
            });
            for entry in items.iter_mut() {
                *entry = entry.trim().to_ascii_lowercase();
            }
            items.truncate(MAX_DOMAIN_ENTRIES);
            items.sort();
            items.dedup();
        };
        clean(&mut self.allowed);
        clean(&mut self.blocked);
        self
    }

    /// True when `host` matches rule `rule` (exact or subdomain).
    pub fn host_matches(rule: &str, host: &str) -> bool {
        let host = host.trim().to_ascii_lowercase();
        let rule = rule.trim().to_ascii_lowercase();
        if host.is_empty() || rule.is_empty() {
            return false;
        }
        host == rule || host.ends_with(&format!(".{rule}"))
    }

    /// Evaluates the domain rules for one navigation target host.
    fn decide(&self, host: Option<&str>) -> Option<Decision> {
        let host = host?;
        if self
            .blocked
            .iter()
            .any(|rule| Self::host_matches(rule, host))
        {
            return Some(Decision::Deny);
        }
        if !self.allowed.is_empty()
            && !self
                .allowed
                .iter()
                .any(|rule| Self::host_matches(rule, host))
        {
            return Some(Decision::Deny);
        }
        None
    }
}

/// Extracts the host from an absolute http/https URL. Hand-rolled (no url
/// crate dependency): scheme → authority → strip userinfo/port. Returns
/// `None` for anything it cannot parse confidently — callers treat that as
/// "no domain opinion" EXCEPT blocked-list checks, which still see the raw
/// URL through [`DomainRules::decide`] being skipped... they do not: a
/// hostile unparseable URL fails the earlier automation URL policy first
/// (`INVALID_URL`), so domain rules only ever see parseable targets.
pub fn url_host(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    // Drop userinfo.
    let authority = match authority.rsplit_once('@') {
        Some((_userinfo, host)) => host,
        None => authority,
    };
    if authority.is_empty() {
        return None;
    }
    // IPv6 literals arrive bracketed; keep the brackets out of rules.
    if let Some(stripped) = authority.strip_prefix('[') {
        return stripped
            .split_once(']')
            .map(|(host, _)| host.to_ascii_lowercase());
    }
    let host = authority.split(':').next()?;
    if host.is_empty() {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

/// The agent-scoped approval policy persisted on the definition. Serde
/// defaults keep Stage 19/20/21 documents parsing unchanged (schema v1).
/// Derived `Default` resolves to `Balanced` via the enum's `#[default]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalPolicy {
    #[serde(default)]
    pub preset: ApprovalPreset,
    #[serde(default)]
    pub overrides: ClassOverrides,
    #[serde(default)]
    pub domains: DomainRules,
}

impl ApprovalPolicy {
    pub fn sanitized(mut self) -> Self {
        self.domains = self.domains.sanitized();
        self
    }

    /// The deterministic evaluation (ADR-022 D2). Order is fixed:
    /// domain rules → explicit override → preset base. Domain DENY beats
    /// everything (AGENT_PERMISSIONS §10/§46).
    pub fn evaluate(&self, profile: &ActionProfile, url_host: Option<&str>) -> Evaluation {
        if let Some(decision) = self.domains.decide(url_host) {
            return Evaluation {
                decision,
                reason: if decision == Decision::Deny {
                    "navigation target is excluded by this agent's domain rules".to_string()
                } else {
                    "domain rules resolved the navigation target".to_string()
                },
            };
        }
        if self.overrides.any_set() {
            if let Some(decision) = self.overrides.for_class(profile.class) {
                return Evaluation {
                    decision,
                    reason: format!(
                        "explicit {} rule for {} actions",
                        decision.as_str(),
                        profile.class.as_str()
                    ),
                };
            }
        }
        Evaluation {
            decision: self.preset.base(profile.class, profile.risk),
            reason: format!("{} preset default", self.preset_label()),
        }
    }

    fn preset_label(&self) -> &'static str {
        match self.preset {
            ApprovalPreset::Safe => "safe",
            ApprovalPreset::Balanced => "balanced",
            ApprovalPreset::Autonomous => "autonomous",
        }
    }
}

/// One evaluation outcome with a human-readable reason (stage vision §3.1:
/// each decision must be explicit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    pub decision: Decision,
    pub reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_browser_tool_is_classified_and_control_plane_is_not() {
        // Exhaustive over the real catalog names.
        for (tool, expected_class) in [
            ("snapshot", ActionClass::Observe),
            ("screenshot", ActionClass::Observe),
            ("wait_for_load", ActionClass::Observe),
            ("scroll", ActionClass::Observe),
            ("list_tabs", ActionClass::Observe),
            ("wait", ActionClass::Observe),
            ("find", ActionClass::Observe),
            ("get_text", ActionClass::Observe),
            ("get_attribute", ActionClass::Observe),
            ("get_html", ActionClass::Observe),
            ("navigate", ActionClass::Navigate),
            ("click", ActionClass::Interact),
            ("fill", ActionClass::Interact),
            ("press_key", ActionClass::Interact),
            ("open_tab", ActionClass::Interact),
            ("switch_tab", ActionClass::Interact),
            ("close_tab", ActionClass::Interact),
            ("double_click", ActionClass::Interact),
            ("right_click", ActionClass::Interact),
            ("hover", ActionClass::Interact),
            ("drag_and_drop", ActionClass::Interact),
            ("select_option", ActionClass::Interact),
            ("focus", ActionClass::Interact),
            ("blur", ActionClass::Interact),
            ("scroll_into_view", ActionClass::Interact),
            ("handle_dialog", ActionClass::Interact),
            ("evaluate", ActionClass::Script),
            ("rhai_step", ActionClass::Script),
            ("get_cookies", ActionClass::Script),
            ("clear_cookies", ActionClass::Script),
            ("upload_file", ActionClass::File),
            ("list_files", ActionClass::File),
            ("read_file", ActionClass::File),
            ("read_table", ActionClass::File),
            ("write_file", ActionClass::File),
            ("write_table", ActionClass::File),
            ("clipboard_write", ActionClass::Clipboard),
            ("clipboard_read", ActionClass::Clipboard),
            ("os_click", ActionClass::OsInput),
            ("os_type", ActionClass::OsInput),
            ("os_key", ActionClass::OsInput),
            ("composio_list_tools", ActionClass::Connector),
            ("composio_execute", ActionClass::Connector),
        ] {
            let profile = classify(tool).unwrap_or_else(|| panic!("{tool} unclassified"));
            assert_eq!(profile.class, expected_class, "{tool}");
        }
        assert!(classify(crate::agent::tools::FINISH_TOOL).is_none());
        assert!(classify(crate::agent::memory::MEMORY_SEARCH_TOOL).is_none());
        assert!(classify(crate::agent::memory::MEMORY_SAVE_TOOL).is_none());
        assert!(classify("delete_account").is_none(), "unknown fails closed");
    }

    #[test]
    fn risk_levels_match_the_contract_examples() {
        assert_eq!(classify("snapshot").unwrap().risk, RiskLevel::Low);
        assert_eq!(classify("navigate").unwrap().risk, RiskLevel::Medium);
        assert_eq!(classify("click").unwrap().risk, RiskLevel::Medium);
        assert_eq!(classify("evaluate").unwrap().risk, RiskLevel::High);
        assert_eq!(classify("read_file").unwrap().risk, RiskLevel::Low);
        assert_eq!(classify("write_file").unwrap().risk, RiskLevel::Medium);
        assert_eq!(classify("clipboard_read").unwrap().risk, RiskLevel::High);
        assert_eq!(classify("clipboard_write").unwrap().risk, RiskLevel::Medium);
        assert_eq!(classify("os_click").unwrap().risk, RiskLevel::Critical);
        assert_eq!(
            classify("composio_list_tools").unwrap().risk,
            RiskLevel::Low
        );
        assert_eq!(classify("composio_execute").unwrap().risk, RiskLevel::High);
    }

    #[test]
    fn presets_expand_into_the_documented_matrices() {
        use ActionClass::*;
        // Safe: observe+navigate+workspace files run; touching pages,
        // scripts, clipboard, and OS input ask.
        assert_eq!(
            ApprovalPreset::Safe.base(Observe, RiskLevel::Low),
            Decision::Allow
        );
        assert_eq!(
            ApprovalPreset::Safe.base(Navigate, RiskLevel::Medium),
            Decision::Allow
        );
        assert_eq!(
            ApprovalPreset::Safe.base(Interact, RiskLevel::Medium),
            Decision::Ask
        );
        assert_eq!(
            ApprovalPreset::Safe.base(Script, RiskLevel::High),
            Decision::Ask
        );
        assert_eq!(
            ApprovalPreset::Safe.base(File, RiskLevel::Low),
            Decision::Allow
        );
        assert_eq!(
            ApprovalPreset::Safe.base(Clipboard, RiskLevel::Medium),
            Decision::Ask
        );
        assert_eq!(
            ApprovalPreset::Safe.base(OsInput, RiskLevel::Critical),
            Decision::Ask
        );
        // Safe: external effects always ask, whatever the risk.
        assert_eq!(
            ApprovalPreset::Safe.base(Connector, RiskLevel::Low),
            Decision::Ask
        );
        assert_eq!(
            ApprovalPreset::Safe.base(Connector, RiskLevel::High),
            Decision::Ask
        );
        // Balanced: routine interaction and clipboard writes run; scripts,
        // clipboard reads (High: users paste secrets), and OS input ask.
        // Connector discovery runs; connector execution asks.
        assert_eq!(
            ApprovalPreset::Balanced.base(Interact, RiskLevel::Medium),
            Decision::Allow
        );
        assert_eq!(
            ApprovalPreset::Balanced.base(Script, RiskLevel::High),
            Decision::Ask
        );
        assert_eq!(
            ApprovalPreset::Balanced.base(Clipboard, RiskLevel::Medium),
            Decision::Allow
        );
        assert_eq!(
            ApprovalPreset::Balanced.base(Clipboard, RiskLevel::High),
            Decision::Ask
        );
        assert_eq!(
            ApprovalPreset::Balanced.base(OsInput, RiskLevel::Critical),
            Decision::Ask
        );
        assert_eq!(
            ApprovalPreset::Balanced.base(Connector, RiskLevel::Low),
            Decision::Allow
        );
        assert_eq!(
            ApprovalPreset::Balanced.base(Connector, RiskLevel::High),
            Decision::Ask
        );
        // Autonomous: everything inside the ceiling runs…
        for class in [
            Observe, Navigate, Interact, Script, File, Clipboard, Connector,
        ] {
            assert_eq!(
                ApprovalPreset::Autonomous.base(class, RiskLevel::Critical),
                Decision::Allow
            );
        }
        // …except OS input, which leaves the browser sandbox entirely.
        assert_eq!(
            ApprovalPreset::Autonomous.base(OsInput, RiskLevel::Critical),
            Decision::Ask
        );
    }

    #[test]
    fn evaluation_is_deterministic() {
        let policy = ApprovalPolicy::default();
        let profile = classify("click").unwrap();
        let first = policy.evaluate(&profile, None);
        let second = policy.evaluate(&profile, None);
        assert_eq!(first, second);
        assert_eq!(
            first.decision,
            Decision::Allow,
            "balanced allows interaction"
        );
    }

    #[test]
    fn overrides_beat_the_preset_base() {
        let mut policy = ApprovalPolicy::default();
        policy.overrides.interact = Some(Decision::Ask);
        let evaluation = policy.evaluate(&classify("fill").unwrap(), None);
        assert_eq!(evaluation.decision, Decision::Ask);
        assert!(evaluation.reason.contains("explicit"));
    }

    #[test]
    fn only_an_explicit_override_loosens_os_input() {
        // Autonomous still asks for OS input…
        let policy = ApprovalPolicy {
            preset: ApprovalPreset::Autonomous,
            ..Default::default()
        };
        assert_eq!(
            policy
                .evaluate(&classify("os_click").unwrap(), None)
                .decision,
            Decision::Ask
        );
        // …but an explicit per-class override may allow it.
        let mut loosened = policy.clone();
        loosened.overrides.os_input = Some(Decision::Allow);
        assert_eq!(
            loosened
                .evaluate(&classify("os_click").unwrap(), None)
                .decision,
            Decision::Allow
        );
    }

    #[test]
    fn stage22_policies_parse_unchanged_with_new_classes() {
        // A pre-Stage-23 document carries no file/clipboard/os_input keys;
        // serde defaults must keep it parsing identically.
        let old = serde_json::json!({
            "preset": "balanced",
            "overrides": {"interact": "ask"},
            "domains": {"blocked": ["evil.example"]}
        });
        let parsed: ApprovalPolicy = serde_json::from_value(old).unwrap();
        assert_eq!(parsed.overrides.interact, Some(Decision::Ask));
        assert_eq!(parsed.overrides.file, None);
        assert_eq!(parsed.overrides.clipboard, None);
        assert_eq!(parsed.overrides.os_input, None);
    }

    #[test]
    fn domain_rules_fail_closed() {
        let mut policy = ApprovalPolicy {
            preset: ApprovalPreset::Autonomous,
            ..Default::default()
        };
        // Blocked always wins — even against autonomous.
        policy.domains.blocked = vec!["evil.example".to_string()];
        let denied = policy.evaluate(&classify("navigate").unwrap(), Some("sub.evil.example"));
        assert_eq!(denied.decision, Decision::Deny);
        // Non-empty allow list denies unmatched hosts even when preset allows.
        policy.domains.allowed = vec!["example.com".to_string()];
        let off_list = policy.evaluate(&classify("navigate").unwrap(), Some("unknown.test"));
        assert_eq!(off_list.decision, Decision::Deny);
        let on_list = policy.evaluate(&classify("navigate").unwrap(), Some("www.example.com"));
        assert_eq!(on_list.decision, Decision::Allow);
        // Domain rules never affect non-navigation classes.
        let click = policy.evaluate(&classify("click").unwrap(), None);
        assert_eq!(click.decision, Decision::Allow);
    }

    #[test]
    fn subdomain_rules_match_but_lookalikes_do_not() {
        assert!(DomainRules::host_matches("example.com", "example.com"));
        assert!(DomainRules::host_matches("example.com", "WWW.Example.COM"));
        assert!(DomainRules::host_matches("example.com", "api.example.com"));
        assert!(!DomainRules::host_matches("example.com", "notexample.com"));
        assert!(!DomainRules::host_matches(
            "example.com",
            "example.com.evil.test"
        ));
        assert!(!DomainRules::host_matches("", "example.com"));
    }

    #[test]
    fn url_host_parses_scheme_authority_userinfo_port_and_ipv6() {
        assert_eq!(
            url_host("https://Example.com/path?q=1#frag"),
            Some("example.com".to_string())
        );
        assert_eq!(
            url_host("http://user:pass@host.test:8080/"),
            Some("host.test".to_string()),
            "userinfo and port are stripped"
        );
        assert_eq!(
            url_host("http://[2001:db8::1]:8080/x"),
            Some("2001:db8::1".to_string())
        );
        assert_eq!(
            url_host("ftp://example.com"),
            None,
            "non-web schemes ignored"
        );
        assert_eq!(url_host("not a url"), None);
        assert_eq!(url_host("https://"), None);
    }

    #[test]
    fn domain_sanitization_normalizes_and_caps() {
        let rules = DomainRules {
            allowed: vec![
                "  Example.COM ".to_string(),
                "".to_string(),
                "a".repeat(200),
            ],
            blocked: (0..100).map(|index| format!("h{index}.test")).collect(),
        };
        let rules = rules.sanitized();
        assert_eq!(rules.allowed, vec!["example.com".to_string()]);
        assert_eq!(rules.blocked.len(), MAX_DOMAIN_ENTRIES);
    }

    #[test]
    fn policy_defaults_to_balanced_with_no_rules() {
        let parsed: ApprovalPolicy = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(parsed, ApprovalPolicy::default());
        assert_eq!(parsed.preset, ApprovalPreset::Balanced);
    }

    #[test]
    fn policy_round_trips_camel_case() {
        let policy = ApprovalPolicy {
            preset: ApprovalPreset::Safe,
            overrides: ClassOverrides {
                script: Some(Decision::Deny),
                ..Default::default()
            },
            domains: DomainRules {
                allowed: vec!["example.com".to_string()],
                blocked: vec![],
            },
        };
        let json = serde_json::to_value(&policy).unwrap();
        assert_eq!(json["preset"], "safe");
        assert_eq!(json["overrides"]["script"], "deny");
        assert_eq!(json["domains"]["allowed"][0], "example.com");
        let back: ApprovalPolicy = serde_json::from_value(json).unwrap();
        assert_eq!(back, policy);
    }
}
