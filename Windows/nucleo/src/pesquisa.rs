//! A procura nas aulas: títulos, apontamentos e transcrições, sem distinguir maiúsculas nem acentos.
//! Cada ficheiro fica em memória já dobrado e só se relê quando muda: descodificar todas as transcrições a cada
//! tecla demorava segundos com muitas aulas.

use crate::biblioteca::Aula;
use crate::disco::{assinatura, ler, ler_texto, ErroDisco};
use crate::modelos::Transcricao;
use crate::texto::{dobrar, dobrar_com_origem, nfc};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

/// O máximo de resultados de uma aula e o de uma procura.
pub const MAXIMO_POR_AULA: usize = 4;
pub const MAXIMO_TOTAL: usize = 200;
/// Ficheiros em memória. Passando disto, esquece-se tudo e volta-se a ler à medida que se procura.
const MAXIMO_EM_CACHE: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origem {
    Titulo,
    Apontamentos,
    Transcricao,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resultado {
    /// A pasta da aula.
    pub aula: PathBuf,
    pub origem: Origem,
    /// O sítio onde aparece, já cortado à volta da primeira palavra e sem Markdown.
    pub trecho: String,
    /// Segundo da transcrição, nos resultados da transcrição.
    pub inicio: Option<f64>,
}

/// Uma linha dos apontamentos, ou um segmento da transcrição, como está no ficheiro e como se compara.
struct Linha {
    texto: String,
    dobrado: String,
    inicio: Option<f64>,
}

struct Indexada {
    assinatura: (SystemTime, u64),
    linhas: Arc<Vec<Linha>>,
}

static INDICE: LazyLock<Mutex<HashMap<PathBuf, Indexada>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// As linhas de um ficheiro: as do índice, se ele não mudou desde a última leitura. Um ficheiro que não existe
/// não tem linhas. Um que existe mas não se leu agora (a chegar da nuvem, em uso) também não, mas isso não se guarda:
/// quando passar a ler-se, a data e o tamanho são os mesmos e ficava esquecido. Só se guarda o que se leu (mesmo
/// que não seja JSON de jeito: isso não muda sozinho).
fn linhas_de(caminho: &Path, ler_linhas: impl FnOnce() -> Result<Vec<Linha>, ErroDisco>) -> Arc<Vec<Linha>> {
    let Some(atual) = assinatura(caminho) else {
        INDICE.lock().unwrap_or_else(|e| e.into_inner()).remove(caminho);
        return Arc::new(Vec::new());
    };
    let guardada = INDICE.lock().unwrap_or_else(|e| e.into_inner()).get(caminho).filter(|i| i.assinatura == atual).map(|i| i.linhas.clone());
    if let Some(linhas) = guardada {
        return linhas;
    }
    // Lê-se fora do bloqueio: duas procuras ao mesmo tempo podem ler o mesmo ficheiro, mas nenhuma espera pela outra.
    let Ok(lidas) = ler_linhas() else { return Arc::new(Vec::new()) };
    let linhas = Arc::new(lidas);
    let mut indice = INDICE.lock().unwrap_or_else(|e| e.into_inner());
    if indice.len() > MAXIMO_EM_CACHE {
        indice.clear();
    }
    indice.insert(caminho.to_path_buf(), Indexada { assinatura: atual, linhas: linhas.clone() });
    linhas
}

fn e_mudanca_de_linha(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn linhas_do_texto(texto: &str) -> Vec<Linha> {
    texto
        .split(e_mudanca_de_linha)
        .filter(|l| !l.is_empty())
        .map(|l| Linha { texto: l.to_string(), dobrado: dobrar(l), inicio: None })
        .collect()
}

fn contem(dobrado: &str, palavras: &[String]) -> bool {
    palavras.iter().all(|p| dobrado.contains(p.as_str()))
}

/// Procura `termo` nos títulos, apontamentos e transcrições das aulas, da mais recente para a mais antiga. Cada
/// palavra do termo tem de estar na mesma linha (ou no mesmo segmento). No máximo 4 resultados por aula e 200 no total.
pub fn procurar(aulas: &[Aula], termo: &str) -> Vec<Resultado> {
    let palavras: Vec<&str> = termo.split_whitespace().collect();
    if palavras.is_empty() {
        return Vec::new();
    }
    let dobradas: Vec<String> = palavras.iter().map(|p| dobrar(p)).collect();
    // Uma palavra que sem acentos fica vazia (um acento solto) não está em lado nenhum.
    if dobradas.iter().any(|p| p.is_empty()) {
        return Vec::new();
    }
    let mut ordenadas: Vec<&Aula> = aulas.iter().collect();
    ordenadas.sort_by(|a, b| b.meta.data.cmp(&a.meta.data));

    let mut resultados = Vec::new();
    for aula in ordenadas {
        if resultados.len() >= MAXIMO_TOTAL {
            break;
        }
        let antes = resultados.len();
        let nesta = |r: &Vec<Resultado>| r.len() - antes;
        let juntar = |r: &mut Vec<Resultado>, origem: Origem, texto: &str, inicio: Option<f64>| {
            r.push(Resultado { aula: aula.pasta.clone(), origem, trecho: trecho(texto, &palavras), inicio });
        };
        if contem(&dobrar(&aula.meta.titulo), &dobradas) {
            juntar(&mut resultados, Origem::Titulo, &aula.meta.titulo, None);
        }
        let md = aula.pasta.join("apontamentos.md");
        let apontamentos = linhas_de(&md, || match ler_texto(&md) {
            Ok(t) => Ok(linhas_do_texto(&t)),
            Err(ErroDisco::NaoExiste) => Ok(Vec::new()),
            Err(e) => Err(e),
        });
        for l in apontamentos.iter().filter(|l| contem(&l.dobrado, &dobradas)) {
            if nesta(&resultados) >= MAXIMO_POR_AULA {
                break;
            }
            juntar(&mut resultados, Origem::Apontamentos, &limpar_markdown(&l.texto), None);
        }
        let json = aula.pasta.join("transcricao.json");
        let segmentos = linhas_de(&json, || {
            let segmentos = match ler::<Transcricao>(&json) {
                Ok(d) => d.valor.segmentos,
                Err(ErroDisco::NaoExiste | ErroDisco::Json(_)) => Vec::new(),
                Err(e) => return Err(e),
            };
            Ok(segmentos.into_iter().map(|s| Linha { dobrado: dobrar(&s.texto), texto: s.texto, inicio: Some(s.inicio) }).collect())
        });
        for s in segmentos.iter().filter(|s| contem(&s.dobrado, &dobradas)) {
            if nesta(&resultados) >= MAXIMO_POR_AULA {
                break;
            }
            juntar(&mut resultados, Origem::Transcricao, &s.texto, s.inicio);
        }
    }
    resultados.truncate(MAXIMO_TOTAL);
    resultados
}

/// Até ~140 caracteres à volta da primeira palavra (da lista) que aparece no texto, com `…` onde se cortou.
/// Um texto mais curto, ou sem nenhuma das palavras, fica inteiro. Compara sem acentos nem maiúsculas.
pub fn trecho(texto: &str, palavras: &[&str]) -> String {
    let texto = nfc(texto);
    let t = texto.trim_matches(|c: char| c.is_whitespace() && !e_mudanca_de_linha(c));
    let caracteres: Vec<char> = t.chars().collect();
    if caracteres.len() <= 140 {
        return t.to_string();
    }
    let (dobrado, origem) = dobrar_com_origem(t);
    let achada = palavras.iter().find_map(|p| {
        let agulha: Vec<char> = dobrar(p).chars().collect();
        if agulha.is_empty() || agulha.len() > dobrado.len() {
            return None;
        }
        dobrado.windows(agulha.len()).position(|j| j == agulha.as_slice()).map(|i| origem[i])
    });
    let Some(achada) = achada else { return t.to_string() };
    let inicio = achada.saturating_sub(50);
    let fim = (inicio + 140).min(caracteres.len());
    let mut r = String::new();
    if inicio > 0 {
        r.push('…');
    }
    r.extend(&caracteres[inicio..fim]);
    if fim < caracteres.len() {
        r.push('…');
    }
    r
}

const SIMBOLOS: [(&str, &str); 24] = [
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("theta", "θ"),
    ("lambda", "λ"),
    ("mu", "μ"),
    ("sigma", "σ"),
    ("Sigma", "Σ"),
    ("pi", "π"),
    ("eta", "η"),
    ("nabla", "∇"),
    ("partial", "∂"),
    ("times", "×"),
    ("cdot", "·"),
    ("leq", "≤"),
    ("geq", "≥"),
    ("neq", "≠"),
    ("approx", "≈"),
    ("in", "∈"),
    ("infty", "∞"),
    ("to", "→"),
    ("rightarrow", "→"),
];

/// Tira os marcadores de Markdown do início da linha e simplifica o LaTeX (`$\lambda_1$` vira `λ1`), para mostrar o trecho.
pub fn limpar_markdown(linha: &str) -> String {
    let l = linha.trim_start_matches(|c| "#>-*+ \t".contains(c));
    let l = l.replace("**", "").replace('$', "");
    let mut saida = String::with_capacity(l.len());
    let mut it = l.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' || !it.peek().is_some_and(|p| p.is_ascii_alphabetic()) {
            saida.push(c);
            continue;
        }
        let mut comando = String::new();
        while let Some(p) = it.next_if(|p| p.is_ascii_alphabetic()) {
            comando.push(p);
        }
        match SIMBOLOS.iter().find(|(nome, _)| *nome == comando) {
            Some((_, simbolo)) => saida.push_str(simbolo),
            None => saida.push_str(&comando),
        }
    }
    saida.retain(|c| !matches!(c, '{' | '}' | '_' | '\\'));
    saida
}
