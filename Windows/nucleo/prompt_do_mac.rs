// Parte do `build.rs`, num ficheiro à parte para `tests/prompts.rs` o poder experimentar com ficheiros do Windows.

use std::fs;
use std::path::Path;

pub const COPIA: &str = "gerado/prompt_sistema_default.md";
pub const ORIGINAL: &str = "../../Apontamentos/Resources/prompt_sistema_default.md";

/// O prompt dos apontamentos, da cópia ou, sem ela, do original, com as quebras de linha do Mac em qualquer dos casos.
pub fn ler(nucleo: &Path) -> Option<String> {
    let texto = [COPIA, ORIGINAL].iter().find_map(|c| fs::read_to_string(nucleo.join(c)).ok())?;
    Some(texto.replace("\r\n", "\n"))
}
