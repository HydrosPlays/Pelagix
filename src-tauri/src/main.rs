// No console window behind a release build.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    pelagix_lib::run()
}
