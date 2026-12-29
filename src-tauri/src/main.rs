// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // started by the game for its music display: no window, only the current track (see media.rs)
    if mlb_launcher_lib::media::helper() {
        return;
    }
    mlb_launcher_lib::run();
}
