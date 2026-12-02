//! Prepara o prompt dos apontamentos para o `include_str!` de `src/prompts.rs`.
//!
//! O prompt é o que a app do Mac usa (`Apontamentos/Resources/prompt_sistema_default.md`). O `npm run partilhados`
//! copia-o para `gerado/` (fora do git). Aqui lê-se essa cópia e, se ainda não existir (um `cargo build` sem passar
//! pelo npm, como o do motor no Actions), o original do repositório. Fica em `OUT_DIR` com as quebras de linha do
//! Mac: um Git que converta os fins de linha no Windows não pode mudar o que se envia ao Claude.

#[path = "prompt_do_mac.rs"]
mod prompt_do_mac;

use prompt_do_mac::{ler, COPIA, ORIGINAL};
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed={COPIA}");
    println!("cargo:rerun-if-changed={ORIGINAL}");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=prompt_do_mac.rs");
    let pasta = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let destino = Path::new(&env::var_os("OUT_DIR").expect("OUT_DIR")).join("prompt_sistema_default.md");
    match ler(&pasta) {
        Some(t) => fs::write(&destino, t).expect("não consegui escrever o prompt em OUT_DIR"),
        None => {
            // Um ficheiro vazio para o resto compilar: o erro que interessa é só este.
            fs::write(&destino, "").expect("não consegui escrever o prompt em OUT_DIR");
            println!(
                "cargo::error=Falta o prompt dos apontamentos (nucleo/gerado/prompt_sistema_default.md). \
                 Corre `npm run partilhados` na pasta Windows (ou `npm test`, que o corre) e compila outra vez."
            );
        }
    }
}
