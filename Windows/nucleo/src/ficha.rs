//! "Sobre a cadeira": o que uma aula disse sobre a avaliação, as datas e as regras sai dos apontamentos para
//! `sobre-aula.md` (`FichaCadeira.separar` e `escreverExcerto`). Juntá-lo à ficha da cadeira é do Mac, na fase 1.

use crate::disco::{gravar_bytes, remover_ficheiro, ErroDisco};
use crate::lingua::Rotulos;
use crate::texto::nfc;
use std::path::Path;

/// O que a aula disse sobre a cadeira, na pasta da aula.
pub const EXCERTO_MD: &str = "sobre-aula.md";
const TITULO_SECCAO: &str = "Sobre a cadeira";

/// Tira a secção "## Sobre a cadeira" dos apontamentos, até ao título seguinte de nível 1 ou 2. O segundo valor é o
/// corpo da secção (sem o título), ou `None` se não houver ou estiver vazia.
pub fn separar(markdown: &str) -> (String, Option<String>) {
    let linhas: Vec<&str> = markdown.split('\n').collect();
    let mut em_codigo = false;
    let mut inicio = None;
    let mut fim = linhas.len();
    for (i, linha) in linhas.iter().enumerate() {
        if linha.starts_with("```") {
            em_codigo = !em_codigo;
        }
        if em_codigo {
            continue;
        }
        if inicio.is_none() {
            if e_titulo_sobre(linha) {
                inicio = Some(i);
            }
        } else if linha.starts_with("# ") || linha.starts_with("## ") {
            fim = i;
            break;
        }
    }
    let Some(inicio) = inicio else { return (markdown.to_string(), None) };
    let corpo = linhas[inicio + 1..fim].join("\n").trim().to_string();
    let resto: Vec<&str> = linhas[..inicio].iter().chain(&linhas[fim..]).copied().collect();
    // Sem linhas em branco a dobrar onde estava a secção.
    let em_branco = |i: usize| resto[i].trim().is_empty();
    let limpo: Vec<&str> = (0..resto.len()).filter(|&i| !(i > 0 && em_branco(i) && em_branco(i - 1))).map(|i| resto[i]).collect();
    (limpo.join("\n"), (!corpo.is_empty()).then_some(corpo))
}

/// Em qualquer língua dos apontamentos ("## Sobre a cadeira", "## About the course"…).
fn e_titulo_sobre(linha: &str) -> bool {
    let Some(titulo) = linha.strip_prefix("## ") else { return false };
    let titulo = nfc(titulo.trim()).to_lowercase();
    Rotulos::todas(TITULO_SECCAO).iter().any(|r| titulo.starts_with(&r.to_lowercase()))
}

/// Guarda o que a aula disse sobre a cadeira; sem nada, apaga o excerto antigo.
pub fn escrever_excerto(texto: Option<&str>, aula: &Path) -> Result<(), ErroDisco> {
    let ficheiro = aula.join(EXCERTO_MD);
    match texto {
        Some(t) => gravar_bytes(&ficheiro, t.as_bytes()),
        None => remover_ficheiro(&ficheiro),
    }
}
