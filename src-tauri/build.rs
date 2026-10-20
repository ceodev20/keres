fn main() {
    tauri_build::build();
    embed_common_controls_manifest_for_tests();
}

/// Embeds the Common Controls v6 side-by-side manifest into the TEST
/// targets on Windows/MSVC.
///
/// Windows binds Common Controls v6 (and with it `TaskDialogIndirect`,
/// which Tauri's dialogs call) only for processes that declare the
/// side-by-side dependency. `tauri-build` embeds that manifest into the
/// application binaries - but not into test targets, which link the
/// manifest resource only for binary targets. A test that links the
/// Tauri runtime therefore cannot even start: the loader resolves
/// `TaskDialogIndirect` against Common Controls v5, does not find it,
/// and exits with STATUS_ENTRYPOINT_NOT_FOUND (0xc0000139) before the
/// first assertion runs.
///
/// The linker flag is scoped to tests (`rustc-link-arg-tests`), so the
/// application binaries keep tauri-build's own manifest and nothing is
/// embedded twice.
fn embed_common_controls_manifest_for_tests() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let manifest = std::path::Path::new("windows-test-manifest.xml");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rustc-link-arg-tests=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-tests=/MANIFESTINPUT:{}",
        manifest.display()
    );
}
