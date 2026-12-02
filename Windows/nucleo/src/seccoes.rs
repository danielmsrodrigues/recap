//! As secções (títulos) dos apontamentos e as âncoras com que o Claude se refere a elas (`Seccoes.swift`; do lado da página é
//! `src/notas/seccoes.ts`). As âncoras são como as do GitHub, mas sem acentos: "Valor não é benefício [03:01]" →
//! `valor-nao-e-beneficio`. Títulos repetidos levam `-2`, `-3`… pela ordem do documento.

use crate::pesquisa::limpar_markdown;
use crate::texto::dobrar;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seccao {
    pub nivel: usize,
    /// O título sem marcas de Markdown nem `[mm:ss]`.
    pub titulo: String,
    pub ancora: String,
}

pub fn lista(markdown: &str) -> Vec<Seccao> {
    let mut seccoes = Vec::new();
    let mut usadas: HashMap<String, usize> = HashMap::new();
    let mut cerca: Option<&str> = None;
    for linha in markdown.lines() {
        let sem = linha.trim_start_matches(' ');
        if linha.len() - sem.len() > 3 {
            continue;
        }
        // Blocos de código (``` ou ~~~): um `#` lá dentro não é título.
        if let Some(abre) = ["```", "~~~"].into_iter().find(|c| sem.starts_with(c)) {
            cerca = match cerca {
                None => Some(abre),
                Some(c) if c == abre => None,
                outra => outra,
            };
            continue;
        }
        let Some((nivel, texto)) = titulo(sem).filter(|_| cerca.is_none()) else { continue };
        let limpo = limpar(texto);
        let base = Some(ancora(&limpo)).filter(|a| !a.is_empty()).unwrap_or_else(|| "seccao".to_string());
        let n = usadas.entry(base.clone()).or_default();
        *n += 1;
        let ancora = if *n == 1 { base } else { format!("{base}-{n}") };
        seccoes.push(Seccao { nivel, titulo: limpo, ancora });
    }
    seccoes
}

/// `## Título ##` → (2, "Título"); `None` se a linha não for um título ATX.
fn titulo(linha: &str) -> Option<(usize, &str)> {
    let resto = linha.trim_start_matches('#');
    let nivel = linha.len() - resto.len();
    if !(1..=6).contains(&nivel) || !(resto.is_empty() || resto.starts_with([' ', '\t'])) {
        return None;
    }
    let texto = resto.trim();
    // Os `#` de fecho, se estiverem separados por um espaço.
    let sem_fecho = texto.trim_end_matches('#');
    let texto = if sem_fecho.is_empty() || sem_fecho.ends_with(' ') { sem_fecho.trim() } else { texto };
    Some((nivel, texto))
}

/// O título como se lê: sem `[mm:ss]`, sem `**`/`*`/`` ` `` e com o LaTeX simplificado.
fn limpar(texto: &str) -> String {
    let limpo = limpar_markdown(&sem_tempos(texto, false)).replace(['*', '`'], "");
    limpo.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Minúsculas sem acentos, só letras e números ASCII, separados por `-`.
pub fn ancora(texto: &str) -> String {
    let mut s = String::new();
    for c in dobrar(texto).chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    s.truncate(s.trim_end_matches('-').len());
    s
}

/// A lista das secções para o Claude, já no formato em que as deve ligar, indentada pelo nível.
pub fn indice(seccoes: &[Seccao]) -> String {
    let minimo = seccoes.iter().map(|s| s.nivel).min().unwrap_or(1);
    let linhas = seccoes.iter().map(|s| format!("{}- [{}](#{})", "  ".repeat(s.nivel - minimo), s.titulo, s.ancora));
    linhas.collect::<Vec<_>>().join("\n")
}

/// O texto sem os `[mm:ss]` e `[h:mm:ss]` e, com `e_espaco`, sem o espaço antes de cada um.
pub fn sem_tempos(texto: &str, e_espaco: bool) -> String {
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(i) = resto.find('[') {
        saida.push_str(&resto[..i]);
        resto = &resto[i..];
        match fim_do_tempo(resto) {
            Some(fim) => {
                if e_espaco && saida.ends_with(' ') {
                    saida.pop();
                }
                resto = &resto[fim..];
            }
            None => {
                saida.push('[');
                resto = &resto[1..];
            }
        }
    }
    saida.push_str(resto);
    saida
}

/// Onde acaba o tempo com que o texto começa (`\[(?:\d{1,2}:)?\d{1,3}:\d{2}\]`).
fn fim_do_tempo(t: &str) -> Option<usize> {
    let dentro = t.strip_prefix('[')?;
    let fim = dentro.find(']')?;
    let partes: Vec<&str> = dentro[..fim].split(':').collect();
    let digitos = |p: &str, de: usize, ate: usize| (de..=ate).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    let certo = match partes[..] {
        [m, s] => digitos(m, 1, 3) && digitos(s, 2, 2),
        [h, m, s] => digitos(h, 1, 2) && digitos(m, 1, 3) && digitos(s, 2, 2),
        _ => false,
    };
    certo.then_some(fim + 2)
}
