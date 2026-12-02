//! Lê os literais de texto dos ficheiros Swift da app do Mac, para os testes compararem os prompts e os textos do
//! pedido com os do Mac. Entende `"..."`, `"""..."""` (tira a indentação como o Swift e junta as linhas que acabam
//! em `\`), `#"..."#`, os escapes e as interpolações `\(...)`. Não é um analisador de Swift: só lê o que os
//! ficheiros da app usam.
#![allow(dead_code)]

use std::path::PathBuf;

/// Um literal de texto: os bocados fixos à volta das interpolações (sempre um a mais do que as expressões).
#[derive(Debug, Clone)]
pub struct Literal {
    /// Linha (a contar de 1) onde o literal abre.
    pub linha: usize,
    pub pecas: Vec<String>,
    pub exprs: Vec<String>,
}

impl Literal {
    /// O texto com cada interpolação trocada pelo que `valor` disser (`None` = deixa a expressão tal e qual).
    pub fn expandido(&self, valor: &dyn Fn(&str) -> Option<String>) -> String {
        let mut s = self.pecas[0].clone();
        for (e, p) in self.exprs.iter().zip(&self.pecas[1..]) {
            match valor(e) {
                Some(v) => s.push_str(&v),
                None => s.push_str(&format!("\\({e})")),
            }
            s.push_str(p);
        }
        s
    }

    pub fn sem_interpolacoes(&self) -> Option<&str> {
        (self.exprs.is_empty()).then(|| self.pecas[0].as_str())
    }
}

/// A fonte Swift do repositório (o caminho é relativo à pasta do `nucleo`).
pub fn fonte(relativo: &str) -> String {
    let caminho: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", relativo].iter().collect();
    // Um Git que converta os fins de linha no Windows não pode mudar o que se compara.
    std::fs::read_to_string(&caminho).unwrap_or_else(|e| panic!("não consegui ler {}: {e}", caminho.display())).replace("\r\n", "\n")
}

fn c(s: &[char], i: usize) -> char {
    s.get(i).copied().unwrap_or('\0')
}

fn comeca(s: &[char], i: usize, t: &str) -> bool {
    t.chars().enumerate().all(|(k, ch)| c(s, i + k) == ch)
}

/// `i` é o primeiro carácter depois de `\(`; devolve o índice do `)` que fecha a interpolação.
fn fim_expr(s: &[char], mut j: usize) -> usize {
    let mut fundo = 1;
    loop {
        match c(s, j) {
            '\0' => panic!("interpolação sem fecho"),
            '"' => {
                j = fim_literal(s, j);
                continue;
            }
            '(' => fundo += 1,
            ')' => {
                fundo -= 1;
                if fundo == 0 {
                    return j;
                }
            }
            _ => {}
        }
        j += 1;
    }
}

/// `i` é uma aspa de abertura (sem `#`); devolve o índice a seguir ao literal.
fn fim_literal(s: &[char], i: usize) -> usize {
    if comeca(s, i, "\"\"\"") {
        let mut j = i + 3;
        while !(comeca(s, j, "\"\"\"") && c(s, j - 1) != '\\') {
            if comeca(s, j, "\\(") {
                j = fim_expr(s, j + 2);
            }
            j += 1;
        }
        return j + 3;
    }
    let mut j = i + 1;
    while c(s, j) != '"' {
        if comeca(s, j, "\\(") {
            j = fim_expr(s, j + 2);
        } else if c(s, j) == '\\' {
            j += 1;
        }
        j += 1;
    }
    j + 1
}

fn desescapar(corpo: &[char], hashes: usize) -> (Vec<String>, Vec<String>) {
    let esc: String = std::iter::once('\\').chain(std::iter::repeat('#').take(hashes)).collect();
    let (mut pecas, mut exprs, mut atual) = (Vec::new(), Vec::new(), String::new());
    let mut i = 0;
    while i < corpo.len() {
        if comeca(corpo, i, &esc) {
            let k = i + esc.chars().count();
            match corpo[k] {
                '(' => {
                    let f = fim_expr(corpo, k + 1);
                    exprs.push(corpo[k + 1..f].iter().collect());
                    pecas.push(std::mem::take(&mut atual));
                    i = f + 1;
                    continue;
                }
                '\n' => {}
                'n' => atual.push('\n'),
                't' => atual.push('\t'),
                'r' => atual.push('\r'),
                '0' => atual.push('\0'),
                outro @ ('"' | '\\' | '\'') => atual.push(outro),
                outro => panic!("escape que não conheço: \\{outro}"),
            }
            i = k + 1;
            continue;
        }
        atual.push(corpo[i]);
        i += 1;
    }
    pecas.push(atual);
    (pecas, exprs)
}

/// Todos os literais do ficheiro (também os que estão dentro de interpolações), por ordem.
pub fn literais(fonte: &str) -> Vec<Literal> {
    literais_de(&fonte.chars().collect::<Vec<_>>(), 1)
}

fn literais_de(s: &[char], linha_base: usize) -> Vec<Literal> {
    let mut saida = Vec::new();
    let n = s.len();
    let mut i = 0;
    while i < n {
        if comeca(s, i, "//") {
            while i < n && s[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if comeca(s, i, "/*") {
            while i < n && !comeca(s, i, "*/") {
                i += 1;
            }
            i += 2;
            continue;
        }
        let mut hashes = 0;
        let mut j = i;
        while j < n && s[j] == '#' {
            hashes += 1;
            j += 1;
        }
        if j < n && s[j] == '"' {
            if hashes > 0 && i > 0 && s[i - 1].is_alphanumeric() {
                i += 1;
                continue;
            }
            let multi = comeca(s, j, "\"\"\"");
            let linha = linha_base + s[..i].iter().filter(|&&ch| ch == '\n').count();
            let fecha: Vec<char> = std::iter::repeat('"').take(if multi { 3 } else { 1 }).chain(std::iter::repeat('#').take(hashes)).collect();
            let fecha_txt: String = fecha.iter().collect();
            let (corpo, fim): (Vec<char>, usize);
            if multi {
                let ini = (j..n).find(|&k| s[k] == '\n').unwrap() + 1;
                let mut k = ini;
                loop {
                    while !comeca(s, k, &fecha_txt) {
                        k += 1;
                    }
                    if s[k - 1] != '\\' {
                        break;
                    }
                    k += 1;
                }
                let ls = (0..k).rev().find(|&p| s[p] == '\n').map(|p| p + 1).unwrap_or(0);
                let indent: String = s[ls..k].iter().collect();
                assert!(indent.trim().is_empty(), "linha {linha}: o fecho do texto não está sozinho na linha");
                let bruto: String = s[ini..ls].iter().collect();
                let linhas: Vec<&str> = if bruto.is_empty() { vec![] } else { bruto[..bruto.len() - 1].split('\n').collect() };
                let tiradas: Vec<String> = linhas
                    .iter()
                    .map(|l| {
                        if l.trim().is_empty() {
                            String::new()
                        } else {
                            l.strip_prefix(indent.as_str())
                                .unwrap_or_else(|| panic!("linha {linha}: linha menos indentada do que o fecho: {l:?}"))
                                .to_string()
                        }
                    })
                    .collect();
                corpo = tiradas.join("\n").chars().collect();
                fim = k + fecha.len();
            } else {
                let esc_tam = 1 + hashes;
                let esc: String = std::iter::once('\\').chain(std::iter::repeat('#').take(hashes)).collect();
                let mut k = j + 1;
                while !comeca(s, k, &fecha_txt) {
                    if comeca(s, k, &format!("{esc}(")) {
                        k = fim_expr(s, k + esc_tam + 1);
                    } else if comeca(s, k, &esc) {
                        k += esc_tam;
                    }
                    k += 1;
                }
                corpo = s[j + 1..k].to_vec();
                fim = k + fecha.len();
            }
            let (pecas, exprs) = desescapar(&corpo, hashes);
            saida.push(Literal { linha, pecas, exprs: exprs.clone() });
            for e in &exprs {
                let ec: Vec<char> = e.chars().collect();
                for mut sub in literais_de(&ec, linha) {
                    sub.linha = linha;
                    saida.push(sub);
                }
            }
            i = fim;
            continue;
        }
        i += 1;
    }
    saida
}

/// O trecho do ficheiro desde `ancora` até à chaveta que fecha o primeiro bloco `{` a seguir (para ler só uma função).
pub fn bloco_apos(fonte: &str, ancora: &str) -> String {
    let inicio = fonte.find(ancora).unwrap_or_else(|| panic!("não encontrei «{ancora}» no Swift"));
    let resto: Vec<char> = fonte[inicio..].chars().collect();
    let mut i = 0;
    let mut fundo = 0;
    let mut abriu = false;
    while i < resto.len() {
        match resto[i] {
            '"' => {
                i = fim_literal(&resto, i);
                continue;
            }
            '/' if comeca(&resto, i, "//") => {
                while i < resto.len() && resto[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            '{' => {
                fundo += 1;
                abriu = true;
            }
            '}' => {
                fundo -= 1;
                if abriu && fundo == 0 {
                    return resto[..=i].iter().collect();
                }
            }
            _ => {}
        }
        i += 1;
    }
    panic!("o bloco depois de «{ancora}» não fecha");
}

/// Mostra onde dois textos começam a diferir, para a mensagem de um teste.
pub fn diferenca(rust: &str, swift: &str) -> String {
    let (a, b): (Vec<char>, Vec<char>) = (rust.chars().collect(), swift.chars().collect());
    let n = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let trecho = |v: &[char]| -> String { v[n.saturating_sub(25)..(n + 40).min(v.len())].iter().collect() };
    format!("primeira diferença no carácter {n}: Rust «{}», Swift «{}»", trecho(&a), trecho(&b))
}

/// O trecho entre duas âncoras (a primeira e, depois dela, a segunda).
pub fn entre(fonte: &str, de: &str, ate: &str) -> String {
    let i = fonte.find(de).unwrap_or_else(|| panic!("não encontrei «{de}» no Swift"));
    let f = fonte[i..].find(ate).unwrap_or_else(|| panic!("não encontrei «{ate}» depois de «{de}» no Swift")) + i;
    fonte[i..f].to_string()
}

/// Falha, dizendo qual é o símbolo do Swift, se nenhum literal de `literais` tiver exatamente estes bocados fixos e
/// estas expressões nas interpolações. As expressões servem de alarme: se o Swift passar a pôr outra coisa entre os
/// bocados, o texto pode continuar igual e o pedido já não ser.
pub fn exigir(simbolo: &str, literais: &[Literal], pecas: &[&str], exprs: &[&str]) {
    if let Err(e) = verificar(simbolo, literais, pecas, exprs) {
        panic!("{e}");
    }
}

/// O mesmo, devolvendo a mensagem em vez de falhar (para se poder testar o próprio verificador).
pub fn verificar(simbolo: &str, literais: &[Literal], pecas: &[&str], exprs: &[&str]) -> Result<(), String> {
    let mesmos = |l: &&Literal| l.pecas.iter().map(String::as_str).eq(pecas.iter().copied());
    if literais.iter().filter(mesmos).any(|l| l.exprs.iter().map(String::as_str).eq(exprs.iter().copied())) {
        return Ok(());
    }
    if let Some(l) = literais.iter().find(mesmos) {
        return Err(format!(
            "{simbolo} (Swift, linha {}): o texto é o mesmo mas as interpolações mudaram. Swift: {:?}; esperadas: {:?}. \
             Vê se o Rust ainda monta o pedido da mesma maneira.",
            l.linha, l.exprs, exprs
        ));
    }
    let rust = pecas.join("\u{2},");
    let melhor = literais
        .iter()
        .filter(|l| l.exprs.len() + 1 == pecas.len())
        .max_by_key(|l| l.pecas.join("\u{2},").chars().zip(rust.chars()).take_while(|(a, b)| a == b).count());
    Err(match melhor {
        Some(l) => format!(
            "{simbolo} (Swift, linha {}) mudou: {}. Muda também o texto no Rust.",
            l.linha,
            diferenca(&rust, &l.pecas.join("\u{2},"))
        ),
        None => format!("{simbolo}: não há nenhum texto no Swift com {} interpolações. Foi apagado ou mudou de forma?", pecas.len() - 1),
    })
}

/// O mesmo para uma lista de textos sem interpolações, pela ordem em que aparecem.
pub fn exigir_lista(simbolo: &str, swift: &[String], rust: &[String]) {
    assert_eq!(
        swift.len(),
        rust.len(),
        "{simbolo}: o Swift tem {} textos e o Rust {}. Revê o que foi acrescentado ou tirado.",
        swift.len(),
        rust.len()
    );
    for (i, (s, r)) in swift.iter().zip(rust).enumerate() {
        assert!(s == r, "{simbolo}, texto {}: {}. Muda também o texto no Rust.", i + 1, diferenca(r, s));
    }
}
