pub mod plataforma;

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("erro ao arrancar o Recap");
}
