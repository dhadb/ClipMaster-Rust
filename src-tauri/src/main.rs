#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if clipmaster_rust_lib::core::updater::maybe_run_portable_updater_from_args() {
        return;
    }
    clipmaster_rust_lib::run();
}
