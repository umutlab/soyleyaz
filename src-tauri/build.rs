fn main() {
    // The DLLs the app is linked against are taken from System32 only, so one
    // planted next to a portable copy (say, in Downloads) is not loaded.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");

    // Declaring the commands makes each one need an explicit capability grant,
    // so only the settings window can call them.
    let manifest = tauri_build::AppManifest::new().commands(&[
        "copy_preview",
        "preview_record",
        "file_chunk",
        "writing_get",
        "writing_save",
        "writing_assist",
        "history_state",
        "set_history_mode",
        "edit_history",
        "delete_history",
        "favorite_history",
        "get_settings",
        "set_settings",
        "suspend_shortcut",
        "list_microphones",
        "model_status",
        "download_model",
        "cancel_download",
        "delete_model",
        "mic_test_start",
        "mic_test_stop",
        "app_info",
        "take_notice",
        "get_history",
        "copy_history",
        "clear_history",
        "get_update",
        "check_update",
        "open_update",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to run the Tauri build script");
}
