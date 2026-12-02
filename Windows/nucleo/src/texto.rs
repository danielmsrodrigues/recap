//! Texto: acentos, maiúsculas e ordem natural, como o Mac os trata nas listas e na procura.

use std::cmp::Ordering;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// O texto com os acentos compostos (NFC), que é como se mostra. Um disco vindo do Mac pode ter nomes em NFD.
pub fn nfc(texto: &str) -> String {
    texto.nfc().collect()
}

/// Sem acentos nem maiúsculas, para comparar (`diacriticInsensitive` e `caseInsensitive` do Mac).
pub fn dobrar(texto: &str) -> String {
    dobrar_com_origem(texto).0.into_iter().collect()
}

/// O mesmo, em caracteres, e com o índice (em caracteres do texto original) de onde veio cada um.
/// Serve para achar no texto original o que se achou no dobrado.
pub fn dobrar_com_origem(texto: &str) -> (Vec<char>, Vec<usize>) {
    let mut dobrado = Vec::with_capacity(texto.len());
    let mut origem = Vec::with_capacity(texto.len());
    for (i, c) in texto.chars().enumerate() {
        for d in std::iter::once(c).nfd().filter(|d| !is_combining_mark(*d)) {
            for m in d.to_lowercase() {
                dobrado.push(m);
                origem.push(i);
            }
        }
    }
    (dobrado, origem)
}

/// Ordem das listas de nomes (`localizedStandardCompare`): sem contar acentos nem maiúsculas, e com os números por
/// valor ("Aula 2" antes de "Aula 10"). No empate, sem acento antes de com acento e minúscula antes de maiúscula.
pub fn comparar_natural(a: &str, b: &str) -> Ordering {
    let (da, db) = (dobrar(a), dobrar(b));
    let (mut ia, mut ib) = (da.chars().peekable(), db.chars().peekable());
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => break,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (na, nb) = (numero(&mut ia), numero(&mut ib));
                // Sem os zeros à esquerda, o mais comprido é o maior; com o mesmo comprimento, compara-se por dígitos.
                match na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb)) {
                    Ordering::Equal => {}
                    o => return o,
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                ia.next();
                ib.next();
            }
        }
    }
    trocar_caixa(&nfc(a)).cmp(&trocar_caixa(&nfc(b))).then_with(|| a.cmp(b))
}

/// Os dígitos seguintes, sem zeros à esquerda.
fn numero(it: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut n = String::new();
    while let Some(c) = it.next_if(|c| c.is_ascii_digit()) {
        n.push(c);
    }
    n.trim_start_matches('0').to_string()
}

/// Minúsculas viram maiúsculas e ao contrário: assim, na ordem dos caracteres, a minúscula vem antes da maiúscula.
fn trocar_caixa(texto: &str) -> String {
    texto
        .chars()
        .flat_map(|c| -> Vec<char> {
            if c.is_lowercase() {
                c.to_uppercase().collect()
            } else {
                c.to_lowercase().collect()
            }
        })
        .collect()
}

/// Junta os bocados fixos de um texto com os valores que vão entre eles (`"a \(x) b"` do Swift são os bocados
/// `["a ", " b"]` e o valor `x`). Tem de haver um bocado a mais do que valores.
pub fn montar(pecas: &[&str], valores: &[&str]) -> String {
    debug_assert_eq!(pecas.len(), valores.len() + 1, "bocados a mais ou a menos para os valores");
    let mut saida = String::from(pecas[0]);
    for (v, p) in valores.iter().zip(&pecas[1..]) {
        saida.push_str(v);
        saida.push_str(p);
    }
    saida
}
