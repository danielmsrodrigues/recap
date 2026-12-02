// Esconde a janela da consola nas builds de release no Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    recap_lib::run()
}
