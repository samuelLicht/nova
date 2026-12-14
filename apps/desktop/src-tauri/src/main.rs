// Sin consola extra en Windows al compilar en modo release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    nova_desktop_lib::run()
}
