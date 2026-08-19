//! Gecko environment translation (Stage 7).
//!
//! Translates a profile's `EnvironmentManifest` into Gecko `user.js`
//! preferences. Only what a stock Firefox can honor through `user.js` is
//! produced: locale selection, an explicit user agent when declared, and the
//! privacy-preserving Resist Fingerprinting toggle used by the private preset.
//!
//! Values render as raw JavaScript literals (quoted strings arrive with their
//! quotes), matching the `GECKO_PROFILE_PREFS` convention.

use crate::fingerprint::manifest::EnvironmentManifest;
use crate::fingerprint::model::CanvasPolicy;

/// `(pref name, raw JavaScript literal value)` pairs derived from the manifest.
pub fn environment_prefs(environment: &EnvironmentManifest) -> Vec<(String, String)> {
    let mut prefs = Vec::new();

    if !environment.locale.preferences.is_empty() {
        // Serialize the accepted-languages array, then serialize that string
        // again so it becomes a properly-escaped JavaScript string literal:
        // `user_pref("intl.locale.requested", "[\"en-US\",\"en\"]");`.
        let array_json = serde_json::to_string(&environment.locale.preferences).unwrap_or_default();
        let literal = serde_json::to_string(&array_json).unwrap_or_default();
        prefs.push(("intl.locale.requested".to_string(), literal));
    }

    if let Some(user_agent) = &environment.browser.user_agent {
        // `serde_json` renders the string as a quoted, escaped JS literal.
        prefs.push((
            "general.useragent.override".to_string(),
            serde_json::to_string(user_agent).unwrap_or_default(),
        ));
    }

    // Resist Fingerprinting is the one stock-Firefox control that rounds and
    // normalizes fingerprint surfaces coherently. It is applied only for the
    // private preset, never mixed with per-API hacks.
    //
    // Firefox 120+ adds `privacy.fingerprintingProtection`; RFP always
    // supersedes FPP, so enabling both is a coherent, non-conflicting set that
    // future-proofs the private preset. The `overrides` pref is set explicitly
    // to the default protection set (empty string = no custom targets) —
    // mirroring Mozilla's own guidance against adding custom fingerprinting
    // targets, and avoiding version-specific token drift.
    if environment.canvas == CanvasPolicy::SeededNoise {
        prefs.push((
            "privacy.resistFingerprinting".to_string(),
            "true".to_string(),
        ));
        prefs.push((
            "privacy.fingerprintingProtection".to_string(),
            "true".to_string(),
        ));
        prefs.push((
            "privacy.fingerprintingProtection.overrides".to_string(),
            serde_json::to_string("").unwrap_or_default(),
        ));
    }

    // WebDriver behavior is honestly NOT translated: stock Firefox's remote
    // agent (BiDi) forces `navigator.webdriver = true` while automation is
    // active, and no `user.js` pref can mask it. Emitting one would be a silent
    // no-op, so nothing is written here — the capability matrix and audit
    // report the limitation instead.

    prefs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::model::sample_model;
    use crate::fingerprint::model::CanvasPolicy;

    fn manifest() -> EnvironmentManifest {
        EnvironmentManifest::from(&sample_model())
    }

    #[test]
    fn produces_locale_request_pref_as_valid_literal() {
        let prefs = environment_prefs(&manifest());
        let (name, value) = prefs
            .iter()
            .find(|(name, _)| name == "intl.locale.requested")
            .unwrap();
        assert_eq!(name, "intl.locale.requested");
        assert!(value.starts_with('"'), "value must be a quoted literal");
        assert!(value.ends_with('"'), "value must be a quoted literal");
        // The literal embeds the JSON array with escaped quotes.
        assert!(value.contains("\\\"en-US\\\""));
        // And the embedded array still parses as JSON.
        let embedded: Vec<String> =
            serde_json::from_str(&value.trim_matches('"').replace("\\\"", "\"")).unwrap();
        assert_eq!(embedded, vec!["en-US", "en"]);
    }

    #[test]
    fn no_user_agent_override_by_default() {
        let prefs = environment_prefs(&manifest());
        assert!(!prefs
            .iter()
            .any(|(name, _)| name == "general.useragent.override"));
    }

    #[test]
    fn honors_explicit_user_agent() {
        let mut manifest = manifest();
        manifest.browser.user_agent = Some("KeresTest/1.0".to_string());
        let prefs = environment_prefs(&manifest);
        assert!(prefs.contains(&(
            "general.useragent.override".to_string(),
            "\"KeresTest/1.0\"".to_string()
        )));
    }

    #[test]
    fn resist_fingerprinting_only_for_seeded_canvas() {
        let mut seeded = manifest();
        seeded.canvas = CanvasPolicy::SeededNoise;
        let prefs = environment_prefs(&seeded);
        assert!(prefs.contains(&(
            "privacy.resistFingerprinting".to_string(),
            "true".to_string()
        )));
        assert!(prefs.contains(&(
            "privacy.fingerprintingProtection".to_string(),
            "true".to_string()
        )));
        assert!(prefs.contains(&(
            "privacy.fingerprintingProtection.overrides".to_string(),
            "\"\"".to_string()
        )));

        let native = manifest();
        let prefs = environment_prefs(&native);
        assert!(!prefs
            .iter()
            .any(|(name, _)| name == "privacy.resistFingerprinting"));
        assert!(!prefs
            .iter()
            .any(|(name, _)| name == "privacy.fingerprintingProtection"));
    }
}
