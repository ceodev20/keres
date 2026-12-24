//! Gecko profile preparation.
//!
//! Firefox writes its per-profile state into the profile directory. Before a
//! managed launch Keres writes a small, allowlisted `user.js` that keeps the
//! instance deterministic and silent:
//!
//! - disables auto-update and first-run/onboarding flows,
//! - disables telemetry and data reporting,
//! - avoids restoring a crashed session on a managed (headless) instance.
//!
//! The pref list is deliberately small and safe. It is written with an atomic
//! replace so a crash mid-write cannot corrupt an existing profile.

use std::fs;
use std::path::Path;

use crate::engines::gecko::environment::environment_prefs;
use crate::engines::gecko::network::network_prefs;
use crate::errors::KeresError;
use crate::fingerprint::manifest::EnvironmentManifest;

/// (pref name, raw JavaScript literal value). Quoted strings are written with
/// their quotes included so values render as `user_pref("name", "value");`.
pub const GECKO_PROFILE_PREFS: &[(&str, &str)] = &[
    ("app.update.auto", "false"),
    ("app.update.enabled", "false"),
    ("browser.aboutwelcome.enabled", "false"),
    ("browser.shell.checkDefaultBrowser", "false"),
    ("browser.startup.homepage_override.mstone", "\"ignore\""),
    ("startup.homepage_welcome_url", "\"about:blank\""),
    ("startup.homepage_welcome_url.additional", "\"\""),
    ("toolkit.telemetry.enabled", "false"),
    ("datareporting.policy.dataSubmissionEnabled", "false"),
    // Restore the previous tab set on the next launch. Cloud profiles sync
    // their browser-data directory between runs, so this makes tabs survive
    // the ephemeral machine lifecycle.
    ("browser.startup.page", "3"),
    ("browser.sessionstore.resume_from_crash", "true"),
    ("browser.sessionstore.restore_on_demand", "false"),
    // Enables chrome/userChrome.css so the remote-control robot indicator and
    // its red URL bar styling can be suppressed by user styles.
    (
        "toolkit.legacyUserProfileCustomizations.stylesheets",
        "true",
    ),
];

/// The user stylesheet that suppresses the remote-control "robot" indicator
/// next to the search bar. Firefox reveals it via `:root[remotecontrol]`
/// (browser.js:gRemoteControl) whenever a debug socket or the remote agent is
/// listening; Keres launches every managed Gecko instance through a BiDi port,
/// so stock Gecko would otherwise display the robot and a striped red URL bar.
pub const USER_CHROME_CSS: &str = "\
/* Keres: hide the remote-control robot indicator next to the search bar. */\n\
#remote-control-box {\n\
  display: none !important;\n\
}\n\
#remote-control-icon {\n\
  display: none !important;\n\
}\n\
:root[remotecontrol] .urlbar-background {\n\
  background-image: none !important;\n\
}\n";

/// Camoufox-only profile prefs: the light theme default (Stage 30).
/// Camoufox follows the host OS theme, so on a dark machine the whole
/// browser — toolbars and every page — renders dark, which surprises fresh
/// profiles and fights the light-first Keres UI. These native Firefox prefs
/// force a light browser chrome and light web content
/// (`prefers-color-scheme: light`). The content override is belt-and-braces
/// next to the theme prefs: it is the purpose-built switch for page color
/// schemes, independent of whatever theme the fork ships. They are NOT
/// fingerprint masking: the chrome theme is never web-exposed, and the light
/// content theme matches what stock Gecko's Resist Fingerprinting
/// standardizes to. Stock Gecko launches never receive them — its private
/// preset already standardizes via RFP, and every other preset deliberately
/// follows the user's OS theme.
pub const CAMOUFOX_THEME_PREFS: &[(&str, &str)] = &[
    ("browser.theme.content-theme", "1"),
    ("browser.theme.toolbar-theme", "1"),
    ("layout.css.prefers-color-scheme.content-override", "1"),
];

/// Writes the Camoufox `user.js`: the base Gecko prefs plus the light-theme
/// default — never the stock environment prefs, which would fight the
/// variant's C++-level masking. Same proxy contract as
/// [`write_profile_prefs`]: an explicit Direct reset, credentialed URLs
/// refused by the network layer before they reach here.
pub fn write_camoufox_profile_prefs(
    profile_dir: &Path,
    network_proxy: Option<&str>,
) -> Result<(), KeresError> {
    fs::create_dir_all(profile_dir).map_err(|error| {
        KeresError::engine_startup_failed(format!(
            "unable to create profile directory {}: {error}",
            profile_dir.display()
        ))
    })?;
    reset_stale_compatibility(profile_dir);
    // Same robot-indicator suppression as stock Gecko: the variant is also
    // driven through a remote port.
    write_user_chrome(profile_dir)?;
    let mut contents = String::from("// Keres-managed preferences (Camoufox runtime).\n");
    for (name, value) in GECKO_PROFILE_PREFS {
        contents.push_str(&format!("user_pref(\"{name}\", {value});\n"));
    }
    for (name, value) in CAMOUFOX_THEME_PREFS {
        contents.push_str(&format!("user_pref(\"{name}\", {value});\n"));
    }
    if let Some(proxy_url) = network_proxy {
        for (name, value) in network_prefs(proxy_url)? {
            contents.push_str(&format!("user_pref(\"{name}\", {value});\n"));
        }
    } else {
        write_direct_proxy_reset(&mut contents);
    }
    crate::storage::atomic_write(&profile_dir.join("user.js"), contents.as_bytes())
}

/// Writes the managed `user.js` into `profile_dir`, creating it if needed.
/// An optional environment manifest adds its translateable prefs (Stage 7).
/// An optional credential-free proxy URL adds its `network.proxy.*` prefs
/// (Stage 8). A proxy with embedded credentials is refused by the network
/// layer before it reaches here.
///
/// When no proxy is configured (Direct), the proxy prefs are **explicitly
/// reset** (`network.proxy.type = 0` plus empty host/port values). Firefox
/// persists `network.proxy.*` into `prefs.js` on a proxied launch, and
/// `user.js` overrides it at startup — so without an explicit reset a profile
/// switched back to Direct would keep using the old proxy.
pub fn write_profile_prefs(
    profile_dir: &Path,
    environment: Option<&EnvironmentManifest>,
    network_proxy: Option<&str>,
) -> Result<(), KeresError> {
    fs::create_dir_all(profile_dir).map_err(|error| {
        KeresError::engine_startup_failed(format!(
            "unable to create profile directory {}: {error}",
            profile_dir.display()
        ))
    })?;
    reset_stale_compatibility(profile_dir);
    write_user_chrome(profile_dir)?;
    let mut contents = String::from("// Keres-managed preferences (Gecko runtime).\n");
    for (name, value) in GECKO_PROFILE_PREFS {
        contents.push_str(&format!("user_pref(\"{name}\", {value});\n"));
    }
    if let Some(environment) = environment {
        for (name, value) in environment_prefs(environment) {
            contents.push_str(&format!("user_pref(\"{name}\", {value});\n"));
        }
    }
    if let Some(proxy_url) = network_proxy {
        for (name, value) in network_prefs(proxy_url)? {
            contents.push_str(&format!("user_pref(\"{name}\", {value});\n"));
        }
    } else {
        write_direct_proxy_reset(&mut contents);
    }
    crate::storage::atomic_write(&profile_dir.join("user.js"), contents.as_bytes())
}

/// Applies mobile cloud-browser presentation prefs only to headed cloud
/// sessions. Desktop launches keep stock pixel density, window minimums and
/// scrollbars.
pub fn append_gecko_cloud_mobile_prefs(profile_dir: &Path) -> Result<(), KeresError> {
    if std::env::var("KERES_INTERACTIVE_MOBILE").as_deref() != Ok("1") {
        return Ok(());
    }
    let user_js = profile_dir.join("user.js");
    let mut contents = fs::read_to_string(&user_js).unwrap_or_default();
    // Selkies propagates the phone's DPR to X11/Xft; the runner also sets the
    // matching Xft DPI before launch. Let Gecko follow that system DPI. A
    // positive devPixelsPerPx here is multiplied on top of the Xft factor and
    // double-scales the page. -1.0 resets any stale value from an earlier
    // build while keeping system scaling.
    contents.push_str("user_pref(\"layout.css.devPixelsPerPx\", \"-1.0\");\n");
    // Touch-friendly, persistent scrollbars instead of hidden thin overlays.
    // The Gecko preference is in device pixels, so scale the 14 CSS-pixel
    // target by the session DPR (~38-39 device pixels on a phone).
    let scrollbar_width =
        ((crate::display::interactive_device_scale_factor() * 14.0).round() as u32).clamp(14, 56);
    contents.push_str("user_pref(\"widget.gtk.overlay-scrollbars.enabled\", false);\n");
    contents.push_str("user_pref(\"ui.useOverlayScrollbars\", false);\n");
    contents.push_str("user_pref(\"layout.css.scrollbar-width-thin.disabled\", true);\n");
    contents.push_str(&format!(
        "user_pref(\"widget.non-native-theme.scrollbar.size.override\", {scrollbar_width});\n"
    ));
    contents.push_str("user_pref(\"widget.non-native-theme.scrollbar.style\", 4);\n");
    contents
        .push_str("user_pref(\"widget.non-native-theme.win.scrollbar.use-system-size\", false);\n");
    contents.push_str("user_pref(\"full-screen-api.warning.delay\", 0);\n");
    contents.push_str("user_pref(\"full-screen-api.warning.timeout\", 0);\n");
    // New tabs are opened by a single touch/click in cloud browsers. Disable
    // the container long-press menu and double-click/middle-click shortcuts
    // that can turn one tap into a normal tab plus an extra tab.
    contents.push_str("user_pref(\"privacy.userContext.enabled\", false);\n");
    contents.push_str("user_pref(\"privacy.userContext.ui.enabled\", false);\n");
    contents.push_str("user_pref(\"browser.tabs.opentabfor.doubleclick\", false);\n");
    contents.push_str("user_pref(\"browser.tabs.searchclipboardfor.middleclick\", false);\n");
    contents.push_str("user_pref(\"browser.tabs.insertAfterCurrent\", true);\n");
    crate::storage::atomic_write(&user_js, contents.as_bytes())?;

    // Firefox desktop enforces a 500 CSS-pixel minimum window/layout width,
    // which clips phone-width viewports even when X11 is resized to the root
    // screen. Let the chrome window shrink below that limit for mobile cloud
    // sessions only.
    let user_chrome = profile_dir.join("chrome").join("userChrome.css");
    let mut css = fs::read_to_string(&user_chrome).unwrap_or_default();
    const MOBILE_MARKER: &str = "/* Keres mobile: allow phone-width viewports. */";
    if !css.contains(MOBILE_MARKER) {
        css.push_str(&format!(
            "\n{MOBILE_MARKER}\n:root {{\n  min-width: 1px !important;\n}}\n"
        ));
    }
    // Keep Firefox's native toolbar/tabs/omnibox visible. Older profiles may
    // still carry the marker block that hid chrome in fullscreen; strip it.
    const MOBILE_CHROME_MARKER: &str = "/* Keres mobile: hide remote browser chrome. */";
    if let Some(index) = css.find(MOBILE_CHROME_MARKER) {
        css.truncate(index);
    }
    crate::storage::atomic_write(&user_chrome, css.as_bytes())?;
    Ok(())
}

/// Writes the prefs that force Direct connection and clear any proxy prefs
/// Firefox may have persisted into `prefs.js` from a previous proxied launch.
fn write_direct_proxy_reset(contents: &mut String) {
    contents.push_str("user_pref(\"network.proxy.type\", 0);\n");
    contents.push_str("user_pref(\"network.proxy.no_proxies_on\", \"\");\n");
    contents.push_str("user_pref(\"network.proxy.http\", \"\");\n");
    contents.push_str("user_pref(\"network.proxy.http_port\", 0);\n");
    contents.push_str("user_pref(\"network.proxy.ssl\", \"\");\n");
    contents.push_str("user_pref(\"network.proxy.ssl_port\", 0);\n");
    contents.push_str("user_pref(\"network.proxy.socks\", \"\");\n");
    contents.push_str("user_pref(\"network.proxy.socks_port\", 0);\n");
    contents.push_str("user_pref(\"network.proxy.socks_version\", 5);\n");
    contents.push_str("user_pref(\"network.proxy.socks_remote_dns\", true);\n");
}

/// Removes a stale `compatibility.ini` left by a newer browser version.
///
/// Firefox records the last version that touched a profile in
/// `compatibility.ini` (`[Compatibility] LastVersion=...`). When a running
/// binary is older than that record, `nsAppRunner` shows the native "older
/// version" downgrade dialog and offers to create a brand-new profile instead
/// of using the requested one. Keres moves profiles between engines and
/// versions, so a stale record must not gate the launch: removing the file
/// makes Firefox treat the profile as fresh and regenerate the record against
/// the binary actually being launched. Missing files are a no-op.
fn reset_stale_compatibility(profile_dir: &Path) {
    let compatibility = profile_dir.join("compatibility.ini");
    match fs::remove_file(&compatibility) {
        Ok(()) => log::info!(
            "removed stale compatibility.ini from profile {}",
            profile_dir.display()
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => log::warn!(
            "unable to remove compatibility.ini from profile {}: {error}",
            profile_dir.display()
        ),
    }
}

/// Writes `chrome/userChrome.css` that hides the remote-control robot
/// indicator and the red URL bar stripe. Requires
/// `toolkit.legacyUserProfileCustomizations.stylesheets` (set in
/// `GECKO_PROFILE_PREFS`).
fn write_user_chrome(profile_dir: &Path) -> Result<(), KeresError> {
    let chrome_dir = profile_dir.join("chrome");
    fs::create_dir_all(&chrome_dir).map_err(|error| {
        KeresError::engine_startup_failed(format!(
            "unable to create chrome directory {}: {error}",
            chrome_dir.display()
        ))
    })?;
    crate::storage::atomic_write(
        &chrome_dir.join("userChrome.css"),
        USER_CHROME_CSS.as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camoufox_prefs_default_to_light_theme() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        write_camoufox_profile_prefs(&profile_dir, None).unwrap();

        let user_js = std::fs::read_to_string(profile_dir.join("user.js")).unwrap();
        assert!(user_js.contains("user_pref(\"browser.theme.content-theme\", 1);"));
        assert!(user_js.contains("user_pref(\"browser.theme.toolbar-theme\", 1);"));
        assert!(
            user_js.contains("user_pref(\"layout.css.prefers-color-scheme.content-override\", 1);")
        );
        // Base prefs travel with the variant; stock env prefs never do.
        assert!(user_js.contains("user_pref(\"app.update.enabled\", false);"));
        assert!(!user_js.contains("intl.locale.requested"));
        // Direct mode still resets cleanly on the variant path.
        assert!(user_js.contains("user_pref(\"network.proxy.type\", 0);"));
        // Robot-indicator suppression travels with the variant too.
        let css =
            std::fs::read_to_string(profile_dir.join("chrome").join("userChrome.css")).unwrap();
        assert!(css.contains("#remote-control-box"));
    }

    #[test]
    fn camoufox_theme_pref_list_has_no_duplicate_names() {
        let mut names: Vec<&str> = CAMOUFOX_THEME_PREFS.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), CAMOUFOX_THEME_PREFS.len());
        for (name, _) in CAMOUFOX_THEME_PREFS {
            assert!(
                !GECKO_PROFILE_PREFS.iter().any(|(base, _)| base == name),
                "theme pref {name} collides with a base pref"
            );
        }
    }

    #[test]
    fn writes_allowlisted_user_js() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        write_profile_prefs(&profile_dir, None, None).unwrap();

        let user_js = std::fs::read_to_string(profile_dir.join("user.js")).unwrap();
        assert!(user_js.contains("user_pref(\"app.update.enabled\", false);"));
        assert!(user_js.contains("user_pref(\"browser.startup.page\", 3);"));
        assert!(user_js.contains("user_pref(\"browser.sessionstore.resume_from_crash\", true);"));
        assert!(user_js.contains("user_pref(\"browser.sessionstore.restore_on_demand\", false);"));
        assert!(user_js.contains("user_pref(\"startup.homepage_welcome_url\", \"about:blank\");"));
        for (name, _) in GECKO_PROFILE_PREFS {
            assert!(user_js.contains(name), "missing pref {name}");
        }
    }

    #[test]
    fn writes_environment_prefs_when_present() {
        use crate::fingerprint::model::sample_model;
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        let manifest = EnvironmentManifest::from(&sample_model());
        write_profile_prefs(&profile_dir, Some(&manifest), None).unwrap();

        let user_js = std::fs::read_to_string(profile_dir.join("user.js")).unwrap();
        assert!(user_js.contains("user_pref(\"intl.locale.requested\""));
        assert!(user_js.contains("\\\"en-US\\\""));
    }

    #[test]
    fn writes_network_proxy_prefs_when_present() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        write_profile_prefs(&profile_dir, None, Some("socks5://127.0.0.1:1080")).unwrap();

        let user_js = std::fs::read_to_string(profile_dir.join("user.js")).unwrap();
        assert!(user_js.contains("user_pref(\"network.proxy.type\", 1);"));
        assert!(user_js.contains("user_pref(\"network.proxy.socks\", \"127.0.0.1\");"));
        assert!(user_js.contains("user_pref(\"network.proxy.socks_port\", 1080);"));
        assert!(user_js.contains("user_pref(\"network.proxy.socks_version\", 5);"));
        assert!(user_js.contains("user_pref(\"network.proxy.socks_remote_dns\", true);"));
    }

    #[test]
    fn direct_mode_explicitly_resets_proxy_prefs() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        // First a proxied launch...
        write_profile_prefs(&profile_dir, None, Some("http://proxy.example.com:8080")).unwrap();
        // ...then the user switches the profile back to Direct.
        write_profile_prefs(&profile_dir, None, None).unwrap();

        let user_js = std::fs::read_to_string(profile_dir.join("user.js")).unwrap();
        // Direct mode must override any persisted proxy from a previous launch.
        assert!(user_js.contains("user_pref(\"network.proxy.type\", 0);"));
        assert!(!user_js.contains("user_pref(\"network.proxy.type\", 1);"));
        // Host/port prefs are reset so no stale values survive.
        assert!(user_js.contains("user_pref(\"network.proxy.http\", \"\");"));
        assert!(user_js.contains("user_pref(\"network.proxy.socks\", \"\");"));
        assert!(!user_js.contains("proxy.example.com"));
    }

    #[test]
    fn refuses_proxy_credentials_at_the_profile_boundary() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        let error = write_profile_prefs(&profile_dir, None, Some("http://user:secret@host:8080"))
            .unwrap_err();
        assert_eq!(error.code, "NETWORK_PROXY_UNSUPPORTED");
    }

    #[test]
    fn pref_list_has_no_duplicate_names() {
        let mut names: Vec<&str> = GECKO_PROFILE_PREFS.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), GECKO_PROFILE_PREFS.len());
    }

    #[test]
    fn removes_stale_compatibility_ini() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        fs::create_dir_all(&profile_dir).unwrap();
        fs::write(
            profile_dir.join("compatibility.ini"),
            "[Compatibility]\nLastVersion=154.0_20260812182057\n",
        )
        .unwrap();

        write_profile_prefs(&profile_dir, None, None).unwrap();
        assert!(!profile_dir.join("compatibility.ini").exists());
    }

    #[test]
    fn missing_compatibility_ini_is_a_noop() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        write_profile_prefs(&profile_dir, None, None).unwrap();
        assert!(!profile_dir.join("compatibility.ini").exists());
    }

    #[test]
    fn writes_user_chrome_hiding_remote_control_indicator() {
        let temp = tempfile::tempdir().unwrap();
        let profile_dir = temp.path().join("profiles").join("p1");
        write_profile_prefs(&profile_dir, None, None).unwrap();

        let css =
            std::fs::read_to_string(profile_dir.join("chrome").join("userChrome.css")).unwrap();
        assert!(css.contains("#remote-control-box"));
        assert!(css.contains("display: none !important;"));
        assert!(css.contains(":root[remotecontrol] .urlbar-background"));
    }

    #[test]
    fn enables_legacy_user_chrome_pref() {
        assert!(GECKO_PROFILE_PREFS.iter().any(|(name, value)| *name
            == "toolkit.legacyUserProfileCustomizations.stylesheets"
            && *value == "true"));
    }
}
