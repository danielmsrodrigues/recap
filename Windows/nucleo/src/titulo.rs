//! O título das aulas: o Claude escreve o tema no `# título` dos apontamentos e a app junta o número da aula, que
//! ele não sabe (vem da ordem das datas dentro da cadeira). `TituloAula` do Mac.

use crate::lingua::Rotulos;

/// `aula` é a palavra na língua dos apontamentos ("Aula", "Clase", "Lecture").
pub fn titulo(numero: u32, tema: &str, aula: &str) -> String {
    format!("{aula} {numero} · {tema}")
}

/// O título de uma aula nova na cadeira que tem estas aulas: "Aula" e o número a seguir ao da última (pelos títulos
/// "Aula 3 · …", ou, sem eles, pelo número de aulas).
pub fn proximo<S: AsRef<str>>(titulos: &[S]) -> String {
    let maior = titulos.iter().filter_map(|t| separar(t.as_ref()).map(|(n, _)| n)).max().unwrap_or(0);
    format!("Aula {}", (titulos.len() as u32).max(maior) + 1)
}

/// O contrário de `titulo`, em qualquer língua dos apontamentos. `None` num título escrito à mão sem número.
pub fn separar(titulo: &str) -> Option<(u32, String)> {
    let partes: Vec<&str> = titulo.split(" · ").collect();
    if partes.len() < 2 {
        return None;
    }
    for palavra in Rotulos::todas("Aula") {
        if let Some(resto) = partes[0].strip_prefix(palavra.as_str()).and_then(|r| r.strip_prefix(' ')) {
            let numero = resto.parse::<u32>().ok()?;
            return Some((numero, partes[1..].join(" · ")));
        }
    }
    None
}

/// O tema no primeiro `# título`, sem o nome da cadeira nem um "Aula N" que o Claude tenha posto à frente.
pub fn tema(markdown: &str) -> Option<String> {
    let linha = markdown.split('\n').find(|l| !l.is_empty())?;
    let resto = linha.strip_prefix("# ")?;
    let mut tema = resto.trim_matches(|c: char| c == ' ' || c == '\t').to_string();
    if let Some(fim) = fim_do_prefixo_de_aula(&tema) {
        tema.drain(..fim);
    }
    let tema = tema.trim_matches(|c: char| c == ' ' || c == '\t' || c == '.');
    let mut letras = tema.chars();
    let primeira = letras.next()?;
    Some(primeira.to_uppercase().collect::<String>() + letras.as_str())
}

/// A palavra que antecede o número da aula, em cada língua, letra a letra: cada posição aceita as letras listadas
/// (`Sesi[oó]n`, `Li[cç][aã]o`). Sem distinguir maiúsculas.
const PALAVRAS_DE_AULA: [&[&str]; 7] = [
    &["a", "u", "l", "a"],
    &["c", "l", "a", "s", "e"],
    &["s", "e", "s", "i", "oó", "n"],
    &["l", "e", "c", "t", "u", "r", "e"],
    &["c", "l", "a", "s", "s"],
    &["s", "e", "s", "s", "i", "o", "n"],
    &["l", "i", "cç", "aã", "o"],
];

/// Onde acaba o que casa com `^(.*[—–-]\s*)?(Aula|Clase|Sesi[oó]n|Lecture|Class|Session|Li[cç][aã]o)\s+\d+(\s*[:·—–-]\s*|$)`
/// (sem distinguir maiúsculas), ou `None` se não casa. Tenta as hipóteses pela ordem do motor de expressões
/// regulares: o prefixo `.*` mais comprido primeiro, e dentro dele os espaços do `\s*` também do maior para o menor.
fn fim_do_prefixo_de_aula(texto: &str) -> Option<usize> {
    let c: Vec<(usize, char)> = texto.char_indices().collect();
    let mut candidatos: Vec<usize> = Vec::new();
    for (i, &(_, ch)) in c.iter().enumerate().rev() {
        if matches!(ch, '—' | '–' | '-') {
            let mut fim = i + 1;
            while fim < c.len() && c[fim].1.is_whitespace() {
                fim += 1;
            }
            candidatos.extend((i + 1..=fim).rev());
        }
    }
    candidatos.push(0);
    candidatos.into_iter().find_map(|j| casa_depois_do_prefixo(texto, &c, j))
}

/// A palavra, os espaços, os dígitos e o fim (um separador ou o fim do texto), a partir do carácter `j`.
fn casa_depois_do_prefixo(texto: &str, c: &[(usize, char)], j: usize) -> Option<usize> {
    let byte = |k: usize| c.get(k).map(|&(b, _)| b).unwrap_or(texto.len());
    let minuscula = |k: usize| c.get(k).and_then(|&(_, ch)| ch.to_lowercase().next());
    let palavra = PALAVRAS_DE_AULA.iter().find(|p| {
        p.iter().enumerate().all(|(n, letras)| minuscula(j + n).is_some_and(|ch| letras.chars().any(|l| l == ch)))
    })?;
    let mut k = j + palavra.len();
    let depois_da_palavra = k;
    while k < c.len() && c[k].1.is_whitespace() {
        k += 1;
    }
    if k == depois_da_palavra {
        return None;
    }
    let inicio_digitos = k;
    while k < c.len() && c[k].1.is_ascii_digit() {
        k += 1;
    }
    if k == inicio_digitos {
        return None;
    }
    let mut m = k;
    while m < c.len() && c[m].1.is_whitespace() {
        m += 1;
    }
    if m < c.len() && matches!(c[m].1, ':' | '·' | '—' | '–' | '-') {
        m += 1;
        while m < c.len() && c[m].1.is_whitespace() {
            m += 1;
        }
        return Some(byte(m));
    }
    (k == c.len()).then(|| texto.len())
}

/// Troca o primeiro `# título` dos apontamentos (uma linha que começa por `# `).
pub fn trocar_cabecalho(markdown: &str, por: &str) -> String {
    let fim_de_linha = |c: char| matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}');
    let mut inicio = 0;
    loop {
        if markdown[inicio..].starts_with("# ") {
            let corpo = &markdown[inicio..];
            let fim = corpo.find(fim_de_linha).map(|f| inicio + f).unwrap_or(markdown.len());
            return format!("{}# {por}{}", &markdown[..inicio], &markdown[fim..]);
        }
        // A linha seguinte começa depois do próximo fim de linha (`\r\n` conta como um).
        match markdown[inicio..].find(fim_de_linha) {
            Some(f) => {
                let depois = inicio + f;
                let c = markdown[depois..].chars().next().unwrap();
                inicio = depois + c.len_utf8();
                if c == '\r' && markdown[inicio..].starts_with('\n') {
                    inicio += 1;
                }
            }
            None => return markdown.to_string(),
        }
    }
}
