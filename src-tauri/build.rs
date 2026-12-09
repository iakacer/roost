fn main() {
    // On Windows the bundled ConPTY (conpty/, see its README) is listed as resources in
    // tauri.windows.conf.json; tauri-build copies them next to the exe, and installers ship them.
    tauri_build::build()
}
