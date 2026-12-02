//! Leitura e escrita dos ficheiros do Recap: o mesmo JSON que a app do Mac escreve (chaves ordenadas,
//! indentação de 2 espaços, barras sem escape), escritas atómicas e nomes de pasta seguros no Windows.

use crate::modelos::PerguntaAula;
use chrono::NaiveDate;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};
use unicode_normalization::UnicodeNormalization;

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
    /// Já existe um ficheiro com esse nome (e não se lhe tocou).
    JaExiste,
}

impl fmt::Display for ErroDisco {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDisco::NaoExiste => write!(f, "o ficheiro não existe"),
            ErroDisco::PorLer(m) => write!(f, "não se consegue ler o ficheiro: {m}"),
            ErroDisco::Json(m) => write!(f, "o ficheiro não tem o formato esperado: {m}"),
            ErroDisco::Escrita(m) => write!(f, "não se conseguiu gravar o ficheiro: {m}"),
            ErroDisco::JaExiste => write!(f, "já existe um ficheiro com esse nome"),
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

fn erro_de_leitura(e: io::Error) -> ErroDisco {
    match e.kind() {
        io::ErrorKind::NotFound => ErroDisco::NaoExiste,
        _ => ErroDisco::PorLer(e.to_string()),
    }
}

/// Repete uma leitura enquanto o ficheiro não se deixar ler (um antivírus, a nuvem), até 5 vezes em 0,4 s. Os outros
/// erros, e o ficheiro não existir, voltam logo.
pub fn insistir<T>(ler: impl FnMut() -> Result<T, ErroDisco>) -> Result<T, ErroDisco> {
    insistir_com(ler, &std::thread::sleep)
}

/// O mesmo, com a espera à vista (para os testes).
pub fn insistir_com<T>(mut ler: impl FnMut() -> Result<T, ErroDisco>, esperar: &dyn Fn(Duration)) -> Result<T, ErroDisco> {
    for _ in 1..TENTATIVAS {
        match ler() {
            Err(ErroDisco::PorLer(_)) => esperar(ESPERA),
            r => return r,
        }
    }
    ler()
}

/// Lê um ficheiro de texto (UTF-8; o que não for válido sai como `�`, como no Mac).
pub fn ler_texto(caminho: &Path) -> Result<String, ErroDisco> {
    let dados = fs::read(caminho_fs(caminho)).map_err(erro_de_leitura)?;
    Ok(String::from_utf8_lossy(&dados).into_owned())
}

/// Os bytes de um ficheiro, tal como estão.
pub fn ler_bytes(caminho: &Path) -> Result<Vec<u8>, ErroDisco> {
    fs::read(caminho_fs(caminho)).map_err(erro_de_leitura)
}

/// Lê um ficheiro JSON do Recap.
pub fn ler<T: DeserializeOwned>(caminho: &Path) -> Result<Documento<T>, ErroDisco> {
    let dados = fs::read(caminho_fs(caminho)).map_err(erro_de_leitura)?;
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
    // O temporário e a troca partem do destino já com o prefixo dos caminhos longos.
    let destino = caminho_fs(destino);
    gravar_bytes_com(&destino, dados, &escrever_temporario, &|de, para| fs::rename(de, para), &std::thread::sleep)
}

/// Grava um ficheiro que ainda não existe, sem nunca substituir um que lá esteja (`ErroDisco::JaExiste`). Escreve
/// num temporário e liga-o ao destino com uma ligação rígida, que falha se o nome existir; onde o sistema de
/// ficheiros não a tem, cria o destino diretamente com `create_new`. A data de criação é a de agora.
pub fn gravar_bytes_novo(destino: &Path, dados: &[u8]) -> Result<(), ErroDisco> {
    let destino = caminho_fs(destino);
    let temporario = nome_temporario(&destino);
    escrever_temporario(&temporario, dados).map_err(|e| {
        let _ = fs::remove_file(&temporario);
        ErroDisco::Escrita(e.to_string())
    })?;
    let ligado = fs::hard_link(&temporario, &destino);
    let _ = fs::remove_file(&temporario);
    match ligado {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(ErroDisco::JaExiste),
        Err(_) => {
            let mut f = match fs::OpenOptions::new().write(true).create_new(true).open(&destino) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(ErroDisco::JaExiste),
                Err(e) => return Err(ErroDisco::Escrita(e.to_string())),
            };
            f.write_all(dados).and_then(|_| f.sync_all()).map_err(|e| {
                drop(f);
                let _ = fs::remove_file(&destino);
                ErroDisco::Escrita(e.to_string())
            })
        }
    }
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

/// O nome (com ou sem extensão) é um dos que o Windows reserva: CON, PRN, AUX, NUL, COM1…COM9, LPT1…LPT9.
pub fn e_nome_reservado(nome: &str) -> bool {
    let fim_do_nome = nome.find('.').unwrap_or(nome.len());
    let maiusculas = nome[..fim_do_nome].trim_end().to_uppercase();
    matches!(maiusculas.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (maiusculas.len() == 4
            && (maiusculas.starts_with("COM") || maiusculas.starts_with("LPT"))
            && matches!(maiusculas.as_bytes()[3], b'1'..=b'9'))
}

/// Um nome reservado leva `_` a seguir ao nome (antes da extensão).
pub fn evitar_reservado(nome: &str) -> String {
    if e_nome_reservado(nome) {
        let fim_do_nome = nome.find('.').unwrap_or(nome.len());
        let radical = nome[..fim_do_nome].trim_end();
        format!("{radical}_{}", &nome[radical.len()..])
    } else {
        nome.to_string()
    }
}

/// `aaaa-mm-dd_<título>`.
pub fn nome_pasta_aula(titulo: &str, data: NaiveDate) -> String {
    format!("{}_{}", data.format("%Y-%m-%d"), nome_de_pasta(titulo))
}

/// Acrescenta " (2)", " (3)"… se a pasta já existir. Duas formas de escrever o mesmo acento (NFC e NFD) são
/// o mesmo nome: um disco vindo do Mac pode ter uma e o utilizador escrever a outra.
pub fn pasta_livre(nome: &str, pai: &Path) -> Result<PathBuf, ErroDisco> {
    let ocupados: HashSet<String> = listar(pai)?.iter().map(|e| e.nome.nfc().collect()).collect();
    let ocupado = |n: &str| ocupados.contains(&n.nfc().collect::<String>()) || existe(&pai.join(n));
    let mut candidato = nome.to_string();
    let mut n = 2;
    while ocupado(&candidato) {
        candidato = format!("{nome} ({n})");
        n += 1;
    }
    Ok(pai.join(candidato))
}

/// Cria a pasta de nome livre (ver `pasta_livre`) e devolve-a. Cria-a com `create_dir`, que falha se já existir:
/// se outro programa (ou a nuvem) a criou entretanto, tenta o nome seguinte em vez de entrar na pasta dele.
pub fn criar_pasta_livre(nome: &str, pai: &Path) -> Result<PathBuf, ErroDisco> {
    criar_pasta_livre_com(nome, pai, &|_| {})
}

/// O mesmo, com um gancho que corre entre escolher o nome e criar a pasta (para testar a corrida).
pub fn criar_pasta_livre_com(nome: &str, pai: &Path, entre: &dyn Fn(&Path)) -> Result<PathBuf, ErroDisco> {
    // Cada volta que falha é porque alguém criou o nome entretanto, e o nome seguinte já está livre; o limite é só
    // para nunca ficar preso se o sistema devolver "já existe" sem razão.
    for _ in 0..1000 {
        let pasta = pasta_livre(nome, pai)?;
        entre(&pasta);
        match fs::create_dir(caminho_fs(&pasta)) {
            Ok(()) => return Ok(pasta),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(ErroDisco::Escrita(e.to_string())),
        }
    }
    Err(ErroDisco::Escrita(format!("não se encontrou um nome livre para \"{nome}\"")))
}

// ---------------------------------------------------------------------------
// Pastas e ficheiros (com o prefixo dos caminhos longos)
// ---------------------------------------------------------------------------

/// Um item de uma pasta. `caminho` é o da pasta mais o nome, sem prefixo nenhum (é o que se mostra e se guarda).
#[derive(Debug, Clone)]
pub struct Entrada {
    pub nome: String,
    pub caminho: PathBuf,
    pub pasta: bool,
}

/// O que há numa pasta, por ordem do disco. Uma pasta que não existe está vazia; uma que existe mas não se lista
/// (sem permissão, em uso, a chegar da nuvem) é um erro: não se pode tomar por vazia. As ligações seguem-se:
/// uma ligação para uma pasta é uma pasta.
pub fn listar(pasta: &Path) -> Result<Vec<Entrada>, ErroDisco> {
    let itens = match fs::read_dir(caminho_fs(pasta)) {
        Ok(i) => i,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(ErroDisco::PorLer(e.to_string())),
    };
    let mut entradas = Vec::new();
    for item in itens {
        let item = item.map_err(|e| ErroDisco::PorLer(e.to_string()))?;
        let nome = item.file_name();
        let caminho = pasta.join(&nome);
        let tipo = item.file_type().map_err(|e| ErroDisco::PorLer(format!("{}: {e}", caminho.display())))?;
        let e_pasta = if tipo.is_symlink() { e_pasta(&caminho) } else { tipo.is_dir() };
        entradas.push(Entrada { nome: nome.to_string_lossy().into_owned(), caminho, pasta: e_pasta });
    }
    Ok(entradas)
}

pub fn existe(caminho: &Path) -> bool {
    fs::metadata(caminho_fs(caminho)).is_ok()
}

pub fn e_pasta(caminho: &Path) -> bool {
    fs::metadata(caminho_fs(caminho)).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn e_ficheiro(caminho: &Path) -> bool {
    fs::metadata(caminho_fs(caminho)).map(|m| m.is_file()).unwrap_or(false)
}

/// Os bytes de um ficheiro; 0 se não se conseguir ver.
pub fn tamanho(caminho: &Path) -> u64 {
    assinatura(caminho).map_or(0, |(_, n)| n)
}

/// Cria a pasta e as que faltarem à volta.
pub fn criar_pastas(caminho: &Path) -> Result<(), ErroDisco> {
    fs::create_dir_all(caminho_fs(caminho)).map_err(|e| ErroDisco::Escrita(e.to_string()))
}

/// Apaga uma pasta, só se estiver vazia (para desfazer o que acabámos de criar).
pub fn remover_pasta_vazia(caminho: &Path) {
    let _ = fs::remove_dir(caminho_fs(caminho));
}

/// Apaga um ficheiro. Não existir não é um erro.
pub fn remover_ficheiro(caminho: &Path) -> Result<(), ErroDisco> {
    match fs::remove_file(caminho_fs(caminho)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ErroDisco::Escrita(e.to_string())),
    }
}

/// O ficheiro ou a pasta não existe, com certeza: não se conseguir ver (sem permissão, a nuvem parada) não conta.
pub fn falta(caminho: &Path) -> bool {
    matches!(fs::metadata(caminho_fs(caminho)), Err(e) if e.kind() == io::ErrorKind::NotFound)
}

/// Hora de modificação e tamanho, para saber se um ficheiro mudou desde a última leitura.
pub fn assinatura(caminho: &Path) -> Option<(SystemTime, u64)> {
    let m = fs::metadata(caminho_fs(caminho)).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// A pasta de `pai` que tem este nome, escrito de qualquer das duas formas (NFC ou NFD) e, se a não houver, a
/// que o sistema encontrar com o nome tal e qual (maiúsculas, num disco que as ignora). O nome em disco não se muda.
pub fn filha_equivalente(pai: &Path, nome: &str) -> Result<Option<PathBuf>, ErroDisco> {
    let procurado: String = nome.nfc().collect();
    let mut achada = None;
    for e in listar(pai)? {
        if e.nome == nome {
            return Ok(Some(e.caminho));
        }
        if achada.is_none() && e.nome.nfc().collect::<String>() == procurado {
            achada = Some(e.caminho);
        }
    }
    Ok(achada.or_else(|| Some(pai.join(nome)).filter(|p| existe(p))))
}

// ---------------------------------------------------------------------------
// Caminhos longos
// ---------------------------------------------------------------------------

/// O caminho como se passa ao sistema de ficheiros: no Windows, um caminho absoluto leva o prefixo `\\?\`
/// (e `\\?\UNC\` numa partilha de rede), que levanta o limite de 260 caracteres; no resto, fica como está.
pub fn caminho_fs(caminho: &Path) -> PathBuf {
    #[cfg(windows)]
    if caminho.is_absolute() {
        if let Some(texto) = caminho.to_str() {
            return PathBuf::from(prefixar_longo(texto));
        }
    }
    caminho.to_path_buf()
}

/// Põe o prefixo dos caminhos longos num caminho absoluto do Windows: `C:\a` vira `\\?\C:\a` e
/// `\\servidor\partilha\a` vira `\\?\UNC\servidor\partilha\a`. Com o prefixo o Windows deixa de normalizar o
/// caminho (`/`, `.`, `..` e separadores repetidos passam a ser nomes a sério), por isso normaliza-se antes, aqui.
/// O que não é absoluto, ou já tem o prefixo (`\\?\`, `\\.\`), fica como está.
pub fn prefixar_longo(caminho: &str) -> String {
    let b = caminho.replace('/', "\\");
    if b.starts_with("\\\\?\\") || b.starts_with("\\\\.\\") {
        return caminho.to_string();
    }
    let (prefixo, resto, base): (String, &str, usize) = if let Some(r) = b.strip_prefix("\\\\") {
        // `\\servidor\partilha\...`: o servidor e a partilha não se podem normalizar para fora.
        if r.split('\\').filter(|c| !c.is_empty()).count() < 2 {
            return caminho.to_string();
        }
        ("\\\\?\\UNC\\".to_string(), r, 2)
    } else {
        let bytes = b.as_bytes();
        if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
            (format!("\\\\?\\{}:\\", &b[..1]), &b[3..], 0)
        } else {
            return caminho.to_string();
        }
    };
    let mut partes: Vec<&str> = Vec::new();
    for c in resto.split('\\').filter(|c| !c.is_empty() && *c != ".") {
        if c == ".." {
            if partes.len() > base {
                partes.pop();
            }
        } else {
            partes.push(c);
        }
    }
    format!("{prefixo}{}", partes.join("\\"))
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

/// Quem lê o `perguntas.json` ou os exercícios para os voltar a gravar tem de ter isto na mão: duas respostas acabadas ao mesmo
/// tempo, e a segunda apagava a primeira.
pub(crate) fn trinco_do_estudo() -> MutexGuard<'static, ()> {
    static TRINCO: Mutex<()> = Mutex::new(());
    TRINCO.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Junta uma resposta às anteriores (uma que já lá esteja não se repete). Se o ficheiro existe mas não se lê (a chegar da nuvem,
/// estragado), devolve o erro sem lhe tocar, em vez de o substituir só pela resposta nova.
pub fn juntar_pergunta(pasta: &Path, nova: PerguntaAula) -> Result<(), ErroDisco> {
    juntar_pergunta_a(pasta, nova, &[])
}

/// O mesmo, com as perguntas que se leram ao começar. Se o ficheiro falta e elas existiam, a nuvem está a trocá-lo: espera-se um
/// momento e, se continuar a faltar, voltam elas, em vez de ficar só a nova.
pub fn juntar_pergunta_a(pasta: &Path, nova: PerguntaAula, lidas: &[PerguntaAula]) -> Result<(), ErroDisco> {
    juntar_pergunta_com(pasta, nova, lidas, &std::thread::sleep)
}

/// O mesmo, com a espera à vista (para os testes).
pub fn juntar_pergunta_com(pasta: &Path, nova: PerguntaAula, lidas: &[PerguntaAula], esperar: &dyn Fn(Duration)) -> Result<(), ErroDisco> {
    let _trinco = trinco_do_estudo();
    let ler_todas = || insistir(|| ler::<Vec<PerguntaAula>>(&pasta.join(PERGUNTAS_JSON)));
    let mut lido = ler_todas();
    if matches!(lido, Err(ErroDisco::NaoExiste)) && !lidas.is_empty() {
        esperar(ESPERA);
        lido = ler_todas();
    }
    let mut perguntas = match lido {
        Ok(d) => d.valor,
        Err(ErroDisco::NaoExiste) => lidas.to_vec(),
        Err(e) => return Err(e),
    };
    if perguntas.iter().any(|p| p.id == nova.id) {
        return Ok(());
    }
    perguntas.push(nova);
    gravar(&pasta.join(PERGUNTAS_JSON), &Documento::novo(perguntas))
}
