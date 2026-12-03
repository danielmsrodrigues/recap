//! A pasta das aulas do Mac no iCloud Drive deste PC, posta cá pelo iCloud para Windows (`PastaICloud.swift`). Só se vê onde está:
//! não se lê nenhum ficheiro, que os que ainda estão só na nuvem descarregavam-se todos.

use nucleo::aula::AULA_JSON;
use nucleo::disco::{e_ficheiro, e_pasta, listar};
use std::path::{Path, PathBuf};

/// Como o iCloud para Windows chama à pasta dele, conforme a versão.
const DRIVES: [&str; 2] = ["iCloudDrive", "iCloud Drive"];
/// O contentor da app do iPhone e do iPad. O Finder mostra-o como "Recap"; o Windows pode mostrar qualquer dos dois.
const CONTENTORES: [&str; 2] = ["iCloud~pt~danielrodrigues~Recap", "Recap"];
/// curso / cadeira / aula.
const FUNDO: u32 = 3;

/// `casa`: a pasta do utilizador. Só conta uma pasta com aulas, para nunca se propor a errada nem uma que ainda vem a caminho.
pub fn procurar(casa: &Path) -> Option<PathBuf> {
    let contentores = DRIVES.iter().flat_map(|d| CONTENTORES.map(|c| casa.join(d).join(c)));
    // No Mac as aulas estão em `Documents`, que no Windows pode não aparecer.
    contentores.flat_map(|c| [c.join("Documents"), c]).find(|p| e_pasta(p) && tem_aulas(p, FUNDO))
}

fn tem_aulas(pasta: &Path, fundo: u32) -> bool {
    let pastas = || listar(pasta).unwrap_or_default().into_iter().filter(|e| e.pasta);
    pastas().any(|e| e_ficheiro(&e.caminho.join(AULA_JSON))) || (fundo > 1 && pastas().any(|e| tem_aulas(&e.caminho, fundo - 1)))
}
