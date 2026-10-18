//! Deterministic, coherent environment generation (Stage 7).
//!
//! The generator builds a *coherent* browser environment from a seed and a
//! preset. Coherence over entropy: every value is chosen so that the whole
//! environment looks like one real device (locale and timezone region agree,
//! screen size and device class agree, hardware posture and memory agree).
//!
//! The generator is engine-neutral and has no side effects. It is the only
//! place that invents identity values; everything downstream validates,
//! persists, and translates.

use crate::errors::KeresError;
use crate::fingerprint::model::{
    is_mobile_platform, now_millis, os_user_agent, parse_device, parse_target_os,
    BehaviorCharacteristics, BrowserIdentity, CanvasPolicy, DisplayCharacteristics,
    EnvironmentModel, FontEnvironment, GraphicsCharacteristics, HardwareCharacteristics,
    LocaleEnvironment, MediaEnvironment, OperatingSystem, DEVICE_MOBILE, DEVICE_TABLET,
    ENVIRONMENT_GENERATOR_VERSION, ENVIRONMENT_SCHEMA_VERSION, TARGET_OS_HOST,
};
use crate::fingerprint::seed::SplitMix64;
use crate::profile::model::{ProfileEngine, ProfileEnvironment};

/// The declared browser-version targets. These are identity values, not runtime
/// guarantees: a stock engine always presents its real version, and the audit
/// warns when the declared target drifts from the resolved engine.
const CHROMIUM_IDENTITY_VERSION: &str = "149.0.0.0";
const GECKO_IDENTITY_VERSION: &str = "153.0.0";

/// A locale pack: a primary language tag, its accepted-languages list, and the
/// timezone region the environment stays coherent with.
pub struct LocalePack {
    pub language: &'static str,
    pub preferences: &'static [&'static str],
    pub timezone: &'static str,
}

pub const LOCALE_PACKS: &[LocalePack] = &[
    LocalePack {
        language: "en-US",
        preferences: &["en-US", "en"],
        timezone: "America/New_York",
    },
    LocalePack {
        language: "en-GB",
        preferences: &["en-GB", "en"],
        timezone: "Europe/London",
    },
    LocalePack {
        language: "en-CA",
        preferences: &["en-CA", "en"],
        timezone: "America/Toronto",
    },
    LocalePack {
        language: "en-AU",
        preferences: &["en-AU", "en"],
        timezone: "Australia/Sydney",
    },
    LocalePack {
        language: "de-DE",
        preferences: &["de-DE", "de"],
        timezone: "Europe/Berlin",
    },
    LocalePack {
        language: "fr-FR",
        preferences: &["fr-FR", "fr"],
        timezone: "Europe/Paris",
    },
    LocalePack {
        language: "es-ES",
        preferences: &["es-ES", "es"],
        timezone: "Europe/Madrid",
    },
    LocalePack {
        language: "es-MX",
        preferences: &["es-MX", "es"],
        timezone: "America/Mexico_City",
    },
    LocalePack {
        language: "pt-BR",
        preferences: &["pt-BR", "pt"],
        timezone: "America/Sao_Paulo",
    },
    LocalePack {
        language: "nl-NL",
        preferences: &["nl-NL", "nl"],
        timezone: "Europe/Amsterdam",
    },
    LocalePack {
        language: "it-IT",
        preferences: &["it-IT", "it"],
        timezone: "Europe/Rome",
    },
    LocalePack {
        language: "pl-PL",
        preferences: &["pl-PL", "pl"],
        timezone: "Europe/Warsaw",
    },
    LocalePack {
        language: "sv-SE",
        preferences: &["sv-SE", "sv"],
        timezone: "Europe/Stockholm",
    },
    LocalePack {
        language: "ru-RU",
        preferences: &["ru-RU", "ru"],
        timezone: "Europe/Moscow",
    },
    LocalePack {
        language: "tr-TR",
        preferences: &["tr-TR", "tr"],
        timezone: "Europe/Istanbul",
    },
    LocalePack {
        language: "ja-JP",
        preferences: &["ja-JP", "ja"],
        timezone: "Asia/Tokyo",
    },
    LocalePack {
        language: "zh-CN",
        preferences: &["zh-CN", "zh"],
        timezone: "Asia/Shanghai",
    },
    LocalePack {
        language: "ko-KR",
        preferences: &["ko-KR", "ko"],
        timezone: "Asia/Seoul",
    },
    LocalePack {
        language: "hi-IN",
        preferences: &["hi-IN", "hi"],
        timezone: "Asia/Kolkata",
    },
    LocalePack {
        language: "ar-SA",
        preferences: &["ar-SA", "ar"],
        timezone: "Asia/Riyadh",
    },
];

/// Returns the IANA region prefix (`America`, `Europe`, `Asia`, ...) a locale
/// is expected to live in, used by the validator's coherence check.
pub fn locale_region_hint(language: &str) -> Option<&'static str> {
    LOCALE_PACKS
        .iter()
        .find(|pack| pack.language == language)
        .and_then(|pack| pack.timezone.split('/').next())
}

/// `(width, height, device_pixel_ratio)` rows. Coherent with real, common
/// setups; `available_height` is derived from the row below.
#[derive(Debug, Clone, Copy)]
struct DisplayRow {
    device_class: &'static str,
    width: u32,
    height: u32,
    dpr: f64,
}

const DESKTOP_DISPLAYS: &[DisplayRow] = &[
    DisplayRow {
        device_class: "desktop",
        width: 1920,
        height: 1080,
        dpr: 1.0,
    },
    DisplayRow {
        device_class: "desktop",
        width: 1536,
        height: 864,
        dpr: 1.25,
    },
    DisplayRow {
        device_class: "desktop",
        width: 1440,
        height: 900,
        dpr: 1.0,
    },
    DisplayRow {
        device_class: "desktop",
        width: 1920,
        height: 1200,
        dpr: 1.0,
    },
    DisplayRow {
        device_class: "desktop",
        width: 2560,
        height: 1080,
        dpr: 1.0,
    },
    DisplayRow {
        device_class: "desktop",
        width: 2560,
        height: 1440,
        dpr: 1.25,
    },
    DisplayRow {
        device_class: "desktop",
        width: 3840,
        height: 2160,
        dpr: 2.0,
    },
];

const LAPTOP_DISPLAYS: &[DisplayRow] = &[
    DisplayRow {
        device_class: "laptop",
        width: 1366,
        height: 768,
        dpr: 1.0,
    },
    DisplayRow {
        device_class: "laptop",
        width: 1440,
        height: 900,
        dpr: 2.0,
    },
    DisplayRow {
        device_class: "laptop",
        width: 1536,
        height: 864,
        dpr: 1.25,
    },
    DisplayRow {
        device_class: "laptop",
        width: 1920,
        height: 1080,
        dpr: 1.25,
    },
    DisplayRow {
        device_class: "laptop",
        width: 2560,
        height: 1600,
        dpr: 2.0,
    },
    DisplayRow {
        device_class: "laptop",
        width: 3024,
        height: 1964,
        dpr: 2.0,
    },
];

/// Real tablet portrait viewports (Stage 30). Tablets omit touch-translation
/// like every other class — the row only sizes the window — but the UA branch
/// (see `os_user_agent`) follows the real tablet string.
const TABLET_DISPLAYS: &[DisplayRow] = &[
    DisplayRow {
        device_class: "tablet",
        width: 768,
        height: 1024,
        dpr: 2.0,
    },
    DisplayRow {
        device_class: "tablet",
        width: 810,
        height: 1080,
        dpr: 2.0,
    },
    DisplayRow {
        device_class: "tablet",
        width: 820,
        height: 1180,
        dpr: 2.0,
    },
    DisplayRow {
        device_class: "tablet",
        width: 1024,
        height: 1366,
        dpr: 2.0,
    },
];

/// Real handheld portrait viewports (Stage 30). A mobile device is only
/// coherent with a mobile OS pin (`android`/`ios`), enforced below — a
/// Windows phone or an Android desktop can never be generated.
const MOBILE_DISPLAYS: &[DisplayRow] = &[
    DisplayRow {
        device_class: "mobile",
        width: 375,
        height: 667,
        dpr: 2.0,
    },
    DisplayRow {
        device_class: "mobile",
        width: 390,
        height: 844,
        dpr: 3.0,
    },
    DisplayRow {
        device_class: "mobile",
        width: 412,
        height: 915,
        dpr: 2.625,
    },
    DisplayRow {
        device_class: "mobile",
        width: 428,
        height: 926,
        dpr: 3.0,
    },
];

/// Cross-platform fonts used by the private preset (all mainstream OSes carry
/// these), so the environment does not claim OS-specific families.
const COMMON_FONTS: &[&str] = &[
    "Arial",
    "Courier New",
    "Georgia",
    "Tahoma",
    "Times New Roman",
    "Verdana",
];

const WINDOWS_FONTS: &[&str] = &[
    "Arial",
    "Calibri",
    "Segoe UI",
    "Verdana",
    "Tahoma",
    "Times New Roman",
    "Courier New",
    "Georgia",
    "Trebuchet MS",
    "Impact",
];

const MACOS_FONTS: &[&str] = &[
    "Helvetica",
    "Arial",
    "Times New Roman",
    "Courier",
    "Verdana",
    "Geneva",
    "Georgia",
    "Menlo",
];

const LINUX_FONTS: &[&str] = &[
    "DejaVu Sans",
    "DejaVu Serif",
    "Liberation Sans",
    "Liberation Serif",
    "Noto Sans",
    "Ubuntu",
    "Cantarell",
];

fn platform_fonts(platform: &str) -> &'static [&'static str] {
    match platform {
        "windows" => WINDOWS_FONTS,
        "macos" => MACOS_FONTS,
        "linux" => LINUX_FONTS,
        _ => COMMON_FONTS,
    }
}

fn to_architecture(host_arch: &str) -> String {
    match host_arch {
        "aarch64" | "arm64" => "arm64".to_string(),
        _ => "x86_64".to_string(),
    }
}

fn available_height(row: &DisplayRow) -> u32 {
    match row.height {
        2160 => 2090,
        1964 => 1894,
        1600 => 1540,
        1440 => 1390,
        1200 => 1160,
        1080 => 1040,
        900 => 860,
        864 => 824,
        768 => 728,
        _ => row.height - 40,
    }
}

/// Builds an environment model deterministically from `seed`.
///
/// `environment_id` and the timestamps are supplied by the caller/manager; the
/// generator only invents identity values. Generation fails only when the
/// preset combination is not representable — which today never happens, so the
/// `Result` is a forward contract for patched-runtime restrictions.
pub struct EnvironmentGenerator {
    version: u32,
}

impl EnvironmentGenerator {
    pub fn new() -> Self {
        Self {
            version: ENVIRONMENT_GENERATOR_VERSION,
        }
    }

    /// The generator version stamped on every generated environment.
    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn generate(
        &self,
        environment_id: &str,
        seed: &str,
        preset: ProfileEnvironment,
        engine: ProfileEngine,
    ) -> Result<EnvironmentModel, KeresError> {
        self.generate_with_os(environment_id, seed, preset, engine, None)
    }

    /// Builds an environment with an explicit OS choice (`--as windows`,
    /// `Appears as` in creation UI). `None` preserves the legacy host-mirrored
    /// behavior with no synthesized user agent. `Some("host")` is equivalent
    /// to `None`. A pinned foreign OS resolves every OS-derived value (fonts,
    /// user agent) from the pinned platform so the profile presents the same
    /// signals on any host, headed or headless (ADR-035).
    pub fn generate_with_os(
        &self,
        environment_id: &str,
        seed: &str,
        preset: ProfileEnvironment,
        engine: ProfileEngine,
        target_os: Option<&str>,
    ) -> Result<EnvironmentModel, KeresError> {
        self.generate_with_os_and_device(environment_id, seed, preset, engine, target_os, None)
    }

    /// Builds an environment with an explicit OS choice AND an explicit
    /// device choice (`--device mobile`, `Device` in creation UI). `None`
    /// device preserves the legacy seed-drawn desktop/laptop class. The
    /// coherence contract (Stage 30, ADR-007 amendment):
    ///
    /// - `mobile` requires an `android`/`ios` pin (there is no real
    ///   Windows-phone or desktop-Android handheld to replicate);
    /// - an `android`/`ios` pin requires `mobile`/`tablet` (a mobile UA in a
    ///   desktop window is a contradiction);
    /// - Camoufox (a desktop Firefox fork) refuses mobile OS pins — its
    ///   C++-level desktop masking cannot coherently present a handheld.
    ///
    /// Violations are `ENVIRONMENT_GENERATION_FAILED`, never silent coercion:
    /// the creation UI keeps the two pickers coherent visibly, and the CLI
    /// surfaces the message verbatim.
    pub fn generate_with_os_and_device(
        &self,
        environment_id: &str,
        seed: &str,
        preset: ProfileEnvironment,
        engine: ProfileEngine,
        target_os: Option<&str>,
        device: Option<&str>,
    ) -> Result<EnvironmentModel, KeresError> {
        if seed.is_empty() {
            return Err(KeresError::environment_generation_failed(
                "a non-empty seed is required",
            ));
        }

        let target_os = match target_os {
            None => TARGET_OS_HOST.to_string(),
            Some(raw) => parse_target_os(raw).map_err(KeresError::environment_generation_failed)?,
        };
        let device = match device {
            None => None,
            Some(raw) => {
                Some(parse_device(raw).map_err(KeresError::environment_generation_failed)?)
            }
        };
        let host_platform = crate::platform::os();
        // The effective platform drives every OS-derived signal. `host`
        // keeps the legacy mirror; a pinned choice wins over the machine.
        let platform = if target_os == TARGET_OS_HOST {
            host_platform
        } else {
            target_os.as_str()
        };
        let explicit_pin = target_os != TARGET_OS_HOST;
        let mobile_platform = is_mobile_platform(platform);

        // Coherence first: refuse combinations no real device exhibits.
        if let Some(device) = device.as_deref() {
            if device == DEVICE_MOBILE && !mobile_platform {
                return Err(KeresError::environment_generation_failed(format!(
                    "device `mobile` needs a mobile OS pin (`--as android|ios`); `{target_os}` has no real handheld form"
                )));
            }
            if mobile_platform
                && device != DEVICE_MOBILE
                && device != DEVICE_TABLET
            {
                return Err(KeresError::environment_generation_failed(format!(
                    "OS pin `{target_os}` needs device `mobile` or `tablet`; a mobile identity in a desktop window is incoherent"
                )));
            }
        }
        if mobile_platform && engine == ProfileEngine::Camoufox {
            return Err(KeresError::environment_generation_failed(
                "Camoufox is a desktop browser variant and cannot present a mobile identity; use Chromium or Firefox with a mobile device",
            ));
        }

        let mut rng = SplitMix64::from_seed(seed.as_bytes());
        let now = now_millis();

        let architecture = to_architecture(crate::platform::arch());

        // An explicit device picks from that class's real display rows.
        // Legacy (`None`) keeps the seed-drawn desktop/laptop split. The
        // choice is pre-validated by `parse_device`, so only `None` falls
        // through to the legacy draw.
        let display_row = match device.as_deref() {
            Some("mobile") => *rng.pick(MOBILE_DISPLAYS),
            Some("tablet") => *rng.pick(TABLET_DISPLAYS),
            Some("laptop") => *rng.pick(LAPTOP_DISPLAYS),
            Some("desktop") => *rng.pick(DESKTOP_DISPLAYS),
            _ => {
                // Roughly one in five environments is a laptop.
                let laptop = rng.below(100) < 20;
                if laptop {
                    *rng.pick(LAPTOP_DISPLAYS)
                } else {
                    *rng.pick(DESKTOP_DISPLAYS)
                }
            }
        };

        let logical_cores = match rng.below(100) {
            0..=19 => 4,
            20..=49 => 8,
            50..=69 => 12,
            70..=84 => 16,
            _ => 24,
        };
        let memory_class = if logical_cores >= 8 { "high" } else { "medium" };

        // Locale: Standard stays on a stable, predictable default (en-US) so
        // the browser UI language never surprises a user. Private draws a
        // coherent locale/timezone pair from the seed so each Private profile
        // looks like a different real device — critical for multi-account
        // separation. Either way locale and timezone always agree by region.
        let locale: &LocalePack = if preset == ProfileEnvironment::Private {
            rng.pick(LOCALE_PACKS)
        } else {
            &LOCALE_PACKS[0]
        };
        let font_list: Vec<String> = if preset == ProfileEnvironment::Private {
            COMMON_FONTS.iter().map(|font| font.to_string()).collect()
        } else if mobile_platform {
            // Mobile OSes carry no desktop font stack; claiming Segoe UI on
            // Android would be a contradiction, so mobile pins stay neutral.
            COMMON_FONTS.iter().map(|font| font.to_string()).collect()
        } else {
            platform_fonts(platform)
                .iter()
                .map(|font| font.to_string())
                .collect()
        };

        let (family, version) = match engine {
            ProfileEngine::Gecko | ProfileEngine::Camoufox => ("gecko", GECKO_IDENTITY_VERSION),
            ProfileEngine::Automatic | ProfileEngine::Chromium => {
                ("chromium", CHROMIUM_IDENTITY_VERSION)
            }
        };

        // Stage 30 retired automation disclosure (ADR-007 amendment): stock
        // engines cannot present `navigator.webdriver = true` without the
        // `--enable-automation` testing infobar, and Keres ships a clean
        // browser. The Automation preset still means CDP/BiDi-driven with a
        // native canvas — it just no longer announces itself to websites, the
        // same posture Camoufox always had. The slot stays for patched
        // runtimes and explicit Custom overrides (reported honestly).
        let canvas = match preset {
            ProfileEnvironment::Automation => CanvasPolicy::Native,
            ProfileEnvironment::Private => CanvasPolicy::SeededNoise,
            _ => CanvasPolicy::Native,
        };
        let webdriver = false;

        let model = EnvironmentModel {
            schema_version: ENVIRONMENT_SCHEMA_VERSION,
            environment_id: environment_id.to_string(),
            seed: seed.to_string(),
            generator_version: self.version(),
            preset,
            browser: BrowserIdentity {
                family: family.to_string(),
                version: version.to_string(),
                // An explicit OS pin stores a coherent UA so every host
                // (headed or headless) presents the same string. Mobile and
                // tablet pins select the handheld/tablet UA branch. Legacy
                // host-mirrored environments keep `None` and present the
                // engine's real UA.
                user_agent: explicit_pin.then(|| {
                    os_user_agent(
                        platform,
                        family,
                        version,
                        &display_row.device_class,
                    )
                }),
            },
            os: OperatingSystem {
                target_os: target_os.clone(),
                platform: platform.to_string(),
                architecture,
                device_class: display_row.device_class.to_string(),
            },
            display: DisplayCharacteristics {
                width: display_row.width,
                height: display_row.height,
                available_width: display_row.width,
                available_height: available_height(&display_row),
                device_pixel_ratio: display_row.dpr,
                color_depth: 24,
            },
            graphics: GraphicsCharacteristics {
                webgl_vendor: None,
                webgl_renderer: None,
            },
            canvas,
            fonts: FontEnvironment {
                families: font_list,
            },
            locale: LocaleEnvironment {
                language: locale.language.to_string(),
                preferences: locale
                    .preferences
                    .iter()
                    .map(|lang| lang.to_string())
                    .collect(),
            },
            timezone: locale.timezone.to_string(),
            hardware: HardwareCharacteristics {
                logical_cores,
                memory_class: memory_class.to_string(),
            },
            media: MediaEnvironment {
                audio: true,
                video: true,
            },
            behavior: BehaviorCharacteristics {
                navigator_webdriver: webdriver,
            },
            created_at_ms: now,
            updated_at_ms: now,
        };

        Ok(model)
    }
}

impl Default for EnvironmentGenerator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generate_for(preset: ProfileEnvironment) -> EnvironmentModel {
        EnvironmentGenerator::new()
            .generate(
                "environment_1",
                "test-seed-123",
                preset,
                ProfileEngine::Automatic,
            )
            .unwrap()
    }

    #[test]
    fn generation_is_deterministic_for_same_seed() {
        // Timestamps are wall-clock by design; normalize them so the assertion
        // checks only the seeded environment content.
        let mut a = generate_for(ProfileEnvironment::Standard);
        let mut b = generate_for(ProfileEnvironment::Standard);
        a.created_at_ms = 0;
        a.updated_at_ms = 0;
        b.created_at_ms = 0;
        b.updated_at_ms = 0;
        assert_eq!(a, b);
    }

    #[test]
    fn different_seeds_produce_different_environments() {
        let a = EnvironmentGenerator::new()
            .generate(
                "environment_1",
                "seed-a",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let b = EnvironmentGenerator::new()
            .generate(
                "environment_1",
                "seed-b",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn empty_seed_fails() {
        let result = EnvironmentGenerator::new().generate(
            "environment_1",
            "",
            ProfileEnvironment::Standard,
            ProfileEngine::Automatic,
        );
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().code, "ENVIRONMENT_GENERATION_FAILED");
    }

    #[test]
    fn platform_mirrors_host_and_never_claims_another_os() {
        let model = generate_for(ProfileEnvironment::Standard);
        assert_eq!(model.os.platform, crate::platform::os());
    }

    #[test]
    fn display_is_coherent() {
        let model = generate_for(ProfileEnvironment::Standard);
        assert!(model.display.width > 0);
        assert!(model.display.available_width <= model.display.width);
        assert!(model.display.available_height <= model.display.height);
        assert!(model.display.device_pixel_ratio > 0.0);
        assert!(["desktop", "laptop", "tablet", "mobile"]
            .contains(&model.os.device_class.as_str()));
    }

    #[test]
    fn locale_and_timezone_agree_by_region() {
        let model = generate_for(ProfileEnvironment::Standard);
        let expected = locale_region_hint(&model.locale.language).unwrap();
        let actual = model.timezone.split('/').next().unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn private_preset_uses_seeded_canvas_and_common_fonts() {
        let model = generate_for(ProfileEnvironment::Private);
        assert_eq!(model.canvas, CanvasPolicy::SeededNoise);
        assert!(!model.behavior.navigator_webdriver);
        assert_eq!(model.fonts.families.len(), COMMON_FONTS.len());
    }

    #[test]
    fn automation_preset_no_longer_discloses_webdriver() {
        // Stage 30 (ADR-007 amendment): disclosure required the
        // `--enable-automation` testing infobar, so Keres ships a clean
        // browser and the Automation preset stays silent like Camoufox.
        let model = generate_for(ProfileEnvironment::Automation);
        assert_eq!(model.canvas, CanvasPolicy::Native);
        assert!(!model.behavior.navigator_webdriver);
    }

    #[test]
    fn standard_preset_is_native_canvas() {
        let model = generate_for(ProfileEnvironment::Standard);
        assert_eq!(model.canvas, CanvasPolicy::Native);
        assert!(!model.behavior.navigator_webdriver);
        assert!(model.graphics.webgl_vendor.is_none());
        assert!(model.graphics.webgl_renderer.is_none());
    }

    #[test]
    fn gecko_engine_family_is_gecko() {
        let model = EnvironmentGenerator::new()
            .generate(
                "environment_1",
                "seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Gecko,
            )
            .unwrap();
        assert_eq!(model.browser.family, "gecko");
    }

    #[test]
    fn camoufox_engine_family_is_gecko() {
        let model = EnvironmentGenerator::new()
            .generate(
                "environment_1",
                "seed",
                ProfileEnvironment::Private,
                ProfileEngine::Camoufox,
            )
            .unwrap();
        assert_eq!(model.browser.family, "gecko");
        assert_eq!(model.canvas, CanvasPolicy::SeededNoise);
    }

    #[test]
    fn generator_version_is_stamped() {
        let model = generate_for(ProfileEnvironment::Standard);
        assert_eq!(model.generator_version, ENVIRONMENT_GENERATOR_VERSION);
        assert_eq!(model.schema_version, ENVIRONMENT_SCHEMA_VERSION);
    }

    #[test]
    fn pinned_windows_is_deterministic_across_hosts() {
        // Same seed + same pin = same identity on any machine (the VPS case).
        let mut a = EnvironmentGenerator::new()
            .generate_with_os(
                "environment_1",
                "pin-seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
                Some("windows"),
            )
            .unwrap();
        let mut b = EnvironmentGenerator::new()
            .generate_with_os(
                "environment_1",
                "pin-seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
                Some("windows"),
            )
            .unwrap();
        a.created_at_ms = 0;
        a.updated_at_ms = 0;
        b.created_at_ms = 0;
        b.updated_at_ms = 0;
        assert_eq!(a, b);
        assert_eq!(a.os.target_os, "windows");
        assert_eq!(a.os.effective_platform(), "windows");
        let ua = a.browser.user_agent.expect("pinned OS must set a UA");
        assert!(ua.contains("Windows NT"), "unexpected UA: {ua}");
        // Fonts follow the pin, not the machine.
        assert!(a.fonts.families.contains(&"Segoe UI".to_string()));
    }

    #[test]
    fn pinned_linux_resolves_linux_signals() {
        let model = EnvironmentGenerator::new()
            .generate_with_os(
                "environment_1",
                "pin-seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
                Some("LINUX"),
            )
            .unwrap();
        assert_eq!(model.os.target_os, "linux");
        assert_eq!(model.os.effective_platform(), "linux");
        let ua = model.browser.user_agent.unwrap();
        assert!(ua.contains("Linux x86_64"), "unexpected UA: {ua}");
    }

    #[test]
    fn host_choice_keeps_legacy_behavior() {
        let model = EnvironmentGenerator::new()
            .generate_with_os(
                "environment_1",
                "pin-seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
                Some("host"),
            )
            .unwrap();
        assert_eq!(model.os.target_os, "host");
        assert_eq!(model.os.platform, crate::platform::os());
        assert!(model.browser.user_agent.is_none());
    }

    #[test]
    fn unknown_os_choice_fails() {
        let result = EnvironmentGenerator::new().generate_with_os(
            "environment_1",
            "seed",
            ProfileEnvironment::Standard,
            ProfileEngine::Automatic,
            Some("amiga"),
        );
        let error = result.unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_GENERATION_FAILED");
    }

    #[test]
    fn explicit_mobile_device_picks_handheld_rows() {
        let model = EnvironmentGenerator::new()
            .generate_with_os_and_device(
                "environment_1",
                "mobile-seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("android"),
                Some("mobile"),
            )
            .unwrap();
        assert_eq!(model.os.device_class, "mobile");
        assert_eq!(model.os.target_os, "android");
        assert!(model.display.width <= 428, "width {}", model.display.width);
        assert!(model.display.height <= 926, "height {}", model.display.height);
        let ua = model.browser.user_agent.expect("mobile pin must set a UA");
        assert!(ua.contains("Android 14") && ua.contains("Mobile"), "unexpected UA: {ua}");
    }

    #[test]
    fn mobile_device_is_deterministic_for_same_seed() {
        let build = || {
            let mut model = EnvironmentGenerator::new()
                .generate_with_os_and_device(
                    "environment_1",
                    "pin-seed",
                    ProfileEnvironment::Standard,
                    ProfileEngine::Automatic,
                    Some("ios"),
                    Some("mobile"),
                )
                .unwrap();
            model.created_at_ms = 0;
            model.updated_at_ms = 0;
            model
        };
        assert_eq!(build(), build());
    }

    #[test]
    fn tablet_accepts_desktop_and_mobile_pins() {
        // A Windows tablet (Surface-style) is a real device: desktop UA in a
        // tablet window is coherent.
        let surface = EnvironmentGenerator::new()
            .generate_with_os_and_device(
                "environment_1",
                "seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("windows"),
                Some("tablet"),
            )
            .unwrap();
        assert_eq!(surface.os.device_class, "tablet");
        let ua = surface.browser.user_agent.unwrap();
        assert!(ua.contains("Windows NT"), "unexpected UA: {ua}");
        // An Android tablet omits the Mobile token like real tablets.
        let tab = EnvironmentGenerator::new()
            .generate_with_os_and_device(
                "environment_1",
                "seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("android"),
                Some("tablet"),
            )
            .unwrap();
        let ua = tab.browser.user_agent.unwrap();
        assert!(!ua.contains("Mobile"), "unexpected UA: {ua}");
    }

    #[test]
    fn mobile_without_mobile_os_fails() {
        let error = EnvironmentGenerator::new()
            .generate_with_os_and_device(
                "environment_1",
                "seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("windows"),
                Some("mobile"),
            )
            .unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_GENERATION_FAILED");
    }

    #[test]
    fn mobile_os_without_mobile_device_fails() {
        let error = EnvironmentGenerator::new()
            .generate_with_os_and_device(
                "environment_1",
                "seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("android"),
                Some("desktop"),
            )
            .unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_GENERATION_FAILED");
    }

    #[test]
    fn camoufox_refuses_mobile_identity() {
        let error = EnvironmentGenerator::new()
            .generate_with_os_and_device(
                "environment_1",
                "seed",
                ProfileEnvironment::Private,
                ProfileEngine::Camoufox,
                Some("android"),
                Some("mobile"),
            )
            .unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_GENERATION_FAILED");
    }

    #[test]
    fn unknown_device_choice_fails() {
        let error = EnvironmentGenerator::new()
            .generate_with_os_and_device(
                "environment_1",
                "seed",
                ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                None,
                Some("watch"),
            )
            .unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_GENERATION_FAILED");
    }
}
