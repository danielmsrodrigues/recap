//! Leitura e escrita dos ficheiros do Recap: o mesmo JSON que a app do Mac escreve (chaves ordenadas,
//! indentação de 2 espaços, barras sem escape), escritas atómicas e nomes de pasta seguros no Windows.

use crate::modelos::PerguntaAula;
use chrono::NaiveDate;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Ficheiro das perguntas de uma aula (um array no topo).
pub const PERGUNTAS_JSON: &str = "perguntas.json";

/// Tentativas ao trocar o ficheiro quando outro programa o tem aberto, e espera entre elas.
const TENTATIVAS: u32 = 5;
const ESPERA: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDisco {
    /// O ficheiro não existe.
    NaoExiste,
    /// Existe mas não se consegue ler (a chegar da nuvem, em uso, sem permissão, uma pasta…).
    PorLer(String),
    /// Leu-se, mas não é o JSON que se esperava.
    Json(String),
    /// A escrita falhou; o ficheiro que lá estava ficou como estava.
    Escrita(String),
}

impl fmt::Display for ErroDisco {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDisco::NaoExiste => write!(f, "o ficheiro não existe"),
            ErroDisco::PorLer(m) => write!(f, "não se consegue ler o ficheiro: {m}"),
            ErroDisco::Json(m) => write!(f, "o ficheiro não tem o formato esperado: {m}"),
            ErroDisco::Escrita(m) => write!(f, "não se conseguiu gravar o ficheiro: {m}"),
        }
    }
}

impl std::error::Error for ErroDisco {}

/// O conteúdo de um ficheiro JSON. Os campos desconhecidos vivem dentro de cada tipo (`extra`),
/// por isso ler e gravar sem mexer devolve o mesmo JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct Documento<T> {
    pub valor: T,
}

impl<T> Documento<T> {
    pub fn novo(valor: T) -> Self {
        Documento { valor }
    }
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

/// Lê um ficheiro JSON do Recap.
pub fn ler<T: DeserializeOwned>(caminho: &Path) -> Result<Documento<T>, ErroDisco> {
    let dados = fs::read(caminho).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => ErroDisco::NaoExiste,
        _ => ErroDisco::PorLer(e.to_string()),
    })?;
    // Um BOM no início não é JSON, mas o descodificador do Mac aceita-o.
    let dados = dados.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&dados);
    let valor = serde_json::from_slice(dados).map_err(|e| ErroDisco::Json(e.to_string()))?;
    Ok(Documento { valor })
}

/// Grava o JSON como o Mac: chaves por ordem alfabética, 2 espaços, sem escapar as barras.
/// A troca é atómica: ou fica o ficheiro novo inteiro, ou o que lá estava.
pub fn gravar<T: Serialize>(caminho: &Path, documento: &Documento<T>) -> Result<(), ErroDisco> {
    // Passar por `Value` ordena as chaves (o mapa do serde_json é uma árvore ordenada).
    let valor = serde_json::to_value(&documento.valor).map_err(|e| ErroDisco::Json(e.to_string()))?;
    let texto = serde_json::to_string_pretty(&valor).map_err(|e| ErroDisco::Json(e.to_string()))?;
    gravar_bytes(caminho, texto.as_bytes())
}

// ---------------------------------------------------------------------------
// Escrita atómica
// ---------------------------------------------------------------------------

/// Escreve `dados` num temporário da mesma pasta e troca-o pelo destino.
pub fn gravar_bytes(destino: &Path, dados: &[u8]) -> Result<(), ErroDisco> {
    gravar_bytes_com(destino, dados, &escrever_temporario, &|de, para| fs::rename(de, para), &std::thread::sleep)
}

/// O mesmo, com os passos à vista para se poderem testar falhas sem esperar nem depender do sistema:
/// `escrever_temp` cria e enche o temporário, `trocar` põe-no no lugar do destino e `esperar` é a pausa entre
/// tentativas. Só se repete a troca quando o ficheiro está em uso; qualquer falha apaga o temporário.
pub fn gravar_bytes_com(
    destino: &Path,
    dados: &[u8],
    escrever_temp: &dyn Fn(&Path, &[u8]) -> io::Result<()>,
    trocar: &dyn Fn(&Path, &Path) -> io::Result<()>,
    esperar: &dyn Fn(Duration),
) -> Result<(), ErroDisco> {
    let temporario = nome_temporario(destino);
    let falhou = |e: io::Error| {
        let _ = fs::remove_file(&temporario);
        ErroDisco::Escrita(e.to_string())
    };
    escrever_temp(&temporario, dados).map_err(falhou)?;
    let mut tentativa = 1;
    loop {
        match trocar(&temporario, destino) {
            Ok(()) => return Ok(()),
            Err(e) if tentativa < TENTATIVAS && em_uso(&e) => {
                tentativa += 1;
                esperar(ESPERA);
            }
            Err(e) => return Err(falhou(e)),
        }
    }
}

fn nome_temporario(destino: &Path) -> PathBuf {
    static CONTADOR: AtomicU64 = AtomicU64::new(0);
    let nome = destino.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
    destino.with_file_name(format!(".{nome}.{}-{n}.tmp", std::process::id()))
}

fn escrever_temporario(temporario: &Path, dados: &[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(temporario)?;
    f.write_all(dados)?;
    f.flush()?;
    f.sync_all()
}

/// O destino está aberto por outro programa (um antivírus, o OneDrive, o Explorador).
fn em_uso(e: &io::Error) -> bool {
    #[cfg(windows)]
    if matches!(e.raw_os_error(), Some(5 | 32 | 33)) {
        return true; // acesso negado, violação de partilha, violação de bloqueio
    }
    matches!(e.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy)
}

// ---------------------------------------------------------------------------
// Nomes de pasta
// ---------------------------------------------------------------------------

/// Nome seguro para pasta, no Mac e no Windows, sem o tornar ilegível (mantém acentos e espaços):
/// `/`, `\` e `:` viram `-`; `? * " < > |` e os caracteres de controlo saem; os espaços juntam-se; sem pontos
/// iniciais; no máximo 80 caracteres; sem ponto nem espaço no fim; e um nome reservado do Windows (CON, NUL,
/// COM1…, também com extensão) leva `_` a seguir ao nome.
pub fn nome_de_pasta(nome: &str) -> String {
    // Tabulações e mudanças de linha são espaço (como no Mac); os outros controlos saem.
    let limpo: String = nome
        .chars()
        .filter_map(|c| match c {
            '/' | '\\' | ':' => Some('-'),
            '?' | '*' | '"' | '<' | '>' | '|' => None,
            c if c.is_control() && !c.is_whitespace() => None,
            c => Some(c),
        })
        .collect();
    let mut s = limpo.split_whitespace().collect::<Vec<_>>().join(" ");
    s = s.trim_start_matches('.').to_string();
    if s.chars().count() > 80 {
        s = s.chars().take(80).collect();
    }
    let s = s.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if s.is_empty() {
        return "Sem título".to_string();
    }
    evitar_reservado(s)
}

fn evitar_reservado(nome: &str) -> String {
    let fim_do_nome = nome.find('.').unwrap_or(nome.len());
    let radical = nome[..fim_do_nome].trim_end();
    let maiusculas = radical.to_uppercase();
    let reservado = matches!(maiusculas.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (maiusculas.len() == 4
            && (maiusculas.starts_with("COM") || maiusculas.starts_with("LPT"))
            && matches!(maiusculas.as_bytes()[3], b'1'..=b'9'));
    if reservado {
        format!("{radical}_{}", &nome[radical.len()..])
    } else {
        nome.to_string()
    }
}

/// `aaaa-mm-dd_<título>`.
pub fn nome_pasta_aula(titulo: &str, data: NaiveDate) -> String {
    format!("{}_{}", data.format("%Y-%m-%d"), nome_de_pasta(titulo))
}

/// Acrescenta " (2)", " (3)"… se a pasta já existir.
pub fn pasta_livre(nome: &str, pai: &Path) -> PathBuf {
    let mut candidato = pai.join(nome);
    let mut n = 2;
    while candidato.exists() {
        candidato = pai.join(format!("{nome} ({n})"));
        n += 1;
    }
    candidato
}

// ---------------------------------------------------------------------------
// perguntas.json
// ---------------------------------------------------------------------------

/// As perguntas da aula. Sem ficheiro, não há perguntas. Se existe mas não se lê, é erro (nunca `[]`).
pub fn ler_perguntas(pasta: &Path) -> Result<Vec<PerguntaAula>, ErroDisco> {
    match ler::<Vec<PerguntaAula>>(&pasta.join(PERGUNTAS_JSON)) {
        Ok(d) => Ok(d.valor),
        Err(ErroDisco::NaoExiste) => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Junta uma resposta às anteriores. Se o ficheiro existe mas não se lê (a chegar da nuvem, estragado),
/// devolve o erro sem lhe tocar, em vez de o substituir só pela resposta nova.
pub fn juntar_pergunta(pasta: &Path, nova: PerguntaAula) -> Result<(), ErroDisco> {
    let mut perguntas = ler_perguntas(pasta)?;
    perguntas.push(nova);
    gravar(&pasta.join(PERGUNTAS_JSON), &Documento::novo(perguntas))
}
