//! The `lantern` binary.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    lantern_app::run();
}
