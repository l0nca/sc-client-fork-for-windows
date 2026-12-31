fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "preview_catalog",
        "preview_transport",
        "preview_test_sound",
        "preview_preferences",
        "preview_source",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("SC Client manifest");
}
