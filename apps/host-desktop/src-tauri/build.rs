fn main() {
    let attributes = tauri_build::Attributes::new()
        .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    tauri_build::try_build(attributes).expect("tauri_build::try_build");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // tauri-build 2.7 links its app manifest into binaries only. Unit tests that link the
        // window stack import Common Controls v6 entry points such as TaskDialogIndirect and
        // exit with STATUS_ENTRYPOINT_NOT_FOUND unless the test executable carries a manifest.
        // windows-app-manifest.xml is the default manifest from tauri-build 2.7.4.
        embed_resource::compile_for_everything("windows-app-manifest.rc", embed_resource::NONE)
            .manifest_required()
            .expect("embed the app manifest");
    }
}
