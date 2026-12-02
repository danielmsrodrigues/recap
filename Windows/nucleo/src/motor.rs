//! O motor do Whisper corre num processo à parte (`recap-motor-vulkan.exe` ou `recap-motor-cpu.exe`):
//! um crash do driver da placa gráfica não deita a app abaixo e, quando o processo acaba, a memória do
//! modelo volta toda ao sistema. Este módulo tem as duas pontas da conversa, que são testáveis em qualquer
//! sistema: as mensagens (uma linha de JSON cada), a leitura e escrita de linhas, o ciclo do motor (`servir`)
//! e o `MotorProcesso`, que lança, vigia e mata o processo.
//!
//! Conversa (uma linha de JSON por mensagem, no stdin e no stdout do motor; tudo o que o Whisper e o ggml
//! escrevem vai para o stderr):
//! - entrada: `{"id":1,"wav":"<f32le 16 kHz mono>","idioma":"es","prompt":"…"}` e `{"sair":true}`
//! - saída: `{"pronto":true,"gpu":"NVIDIA …"|null}`, `{"id":1,"progresso":0.4}`,
//!   `{"id":1,"segmentos":[{"inicio":0.0,"fim":2.5,"texto":"…"}]}` e `{"id":1,"erro":"…"}`
//!
//! O áudio não passa pelo pipe: o `wav` é o caminho de um ficheiro de `f32` pequeno-endiano que o
//! `MotorProcesso` escreve numa pasta privada e apaga sempre (é áudio de aulas: nunca fica para trás).

use crate::modelos::Segmento;
use serde_json::{json, Map, Number, Value};
use std::collections::VecDeque;
use std::fmt;
use std::fs;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Nomes dos executáveis (sem `.exe`) que a app procura ao lado dela.
pub const NOME_VULKAN: &str = "recap-motor-vulkan";
pub const NOME_CPU: &str = "recap-motor-cpu";

/// Maior linha que se aceita de um motor (uma transcrição inteira cabe muito aquém disto).
const LIMITE_LINHA: usize = 64 * 1024 * 1024;
/// De quanto em quanto tempo o `MotorProcesso` olha para o cancelamento (nunca mais de 100 ms).
const INTERVALO: Duration = Duration::from_millis(50);
/// Linhas do stderr que se guardam para explicar uma morte, e o tamanho máximo de cada uma.
const LINHAS_STDERR: usize = 20;
const LARGURA_LINHA_STDERR: usize = 600;

// ---------------------------------------------------------------------------
// Erros
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum ErroMotor {
    /// O executável do motor não está onde devia.
    NaoEncontrado(String),
    /// O motor não chegou a dizer `pronto` (morreu, deu erro ou demorou demais).
    Arranque(String),
    /// O processo acabou sem ser pedido; `stderr` são as últimas linhas que escreveu.
    Morreu { codigo: Option<i32>, stderr: String },
    Cancelado,
    /// O motor já foi cancelado ou morreu: é preciso abrir outro.
    Inutilizavel,
    /// O motor respondeu a um pedido com um erro (o motor continua bom).
    Falhou(String),
    Protocolo(String),
    /// Não se conseguiu preparar o áudio (disco cheio, pasta sem permissão…).
    Disco(String),
    Es(String),
}

impl fmt::Display for ErroMotor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroMotor::NaoEncontrado(onde) => write!(f, "O motor de transcrição não está instalado ({onde})."),
            ErroMotor::Arranque(m) => write!(f, "O motor de transcrição não arrancou: {m}"),
            ErroMotor::Morreu { codigo, stderr } => {
                match codigo {
                    Some(c) => write!(f, "O motor de transcrição parou inesperadamente (código {c})")?,
                    None => write!(f, "O motor de transcrição parou inesperadamente")?,
                }
                if stderr.trim().is_empty() {
                    write!(f, ".")
                } else {
                    write!(f, ": {}", stderr.trim())
                }
            }
            ErroMotor::Cancelado => write!(f, "Transcrição cancelada."),
            ErroMotor::Inutilizavel => {
                write!(f, "O motor de transcrição já não está a funcionar; é preciso abri-lo outra vez.")
            }
            ErroMotor::Falhou(m) => write!(f, "A transcrição falhou: {m}"),
            ErroMotor::Protocolo(m) => write!(f, "Resposta inesperada do motor de transcrição: {m}"),
            ErroMotor::Disco(m) => write!(f, "Não foi possível preparar o áudio para o motor: {m}"),
            ErroMotor::Es(m) => write!(f, "Falha ao falar com o motor de transcrição: {m}"),
        }
    }
}

impl std::error::Error for ErroMotor {}

fn erro_de_disco(e: &io::Error) -> ErroMotor {
    if crate::modelos_whisper::disco_cheio(e) {
        ErroMotor::Disco("não há espaço livre no disco. Liberte espaço e tente outra vez.".to_string())
    } else {
        ErroMotor::Disco(e.to_string())
    }
}

// ---------------------------------------------------------------------------
// Mensagens
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Pedido {
    pub id: u64,
    /// Caminho do ficheiro de `f32` pequeno-endiano, 16 kHz, mono.
    pub wav: String,
    pub idioma: String,
    /// Vazio = sem prompt.
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entrada {
    Pedido(Pedido),
    Sair,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Saida {
    /// O modelo está carregado. `gpu` é o nome da placa gráfica em uso, se for o caso.
    Pronto { gpu: Option<String> },
    Progresso { id: u64, progresso: f32 },
    Segmentos { id: u64, segmentos: Vec<Segmento> },
    /// `id` ausente: erro que não é de um pedido (arranque, linha que não se percebeu).
    Erro { id: Option<u64>, erro: String },
}

fn numero(n: f64) -> Value {
    Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null)
}

fn objeto(linha: &str) -> Result<Map<String, Value>, ErroMotor> {
    match serde_json::from_str::<Value>(linha) {
        Ok(Value::Object(o)) => Ok(o),
        Ok(_) => Err(ErroMotor::Protocolo(format!("não é um objeto JSON: {}", encurtar(linha)))),
        Err(e) => Err(ErroMotor::Protocolo(format!("{e}: {}", encurtar(linha)))),
    }
}

fn encurtar(t: &str) -> String {
    let t = t.trim();
    if t.chars().count() > 120 {
        format!("{}…", t.chars().take(120).collect::<String>())
    } else {
        t.to_string()
    }
}

impl Entrada {
    pub fn para_linha(&self) -> String {
        match self {
            Entrada::Sair => json!({ "sair": true }).to_string(),
            Entrada::Pedido(p) => {
                json!({ "id": p.id, "wav": p.wav, "idioma": p.idioma, "prompt": p.prompt }).to_string()
            }
        }
    }

    pub fn de_linha(linha: &str) -> Result<Entrada, ErroMotor> {
        let o = objeto(linha)?;
        if o.get("sair").and_then(Value::as_bool) == Some(true) {
            return Ok(Entrada::Sair);
        }
        let id = o.get("id").and_then(Value::as_u64);
        let wav = o.get("wav").and_then(Value::as_str);
        let idioma = o.get("idioma").and_then(Value::as_str);
        match (id, wav, idioma) {
            (Some(id), Some(wav), Some(idioma)) => Ok(Entrada::Pedido(Pedido {
                id,
                wav: wav.to_string(),
                idioma: idioma.to_string(),
                prompt: o.get("prompt").and_then(Value::as_str).unwrap_or("").to_string(),
            })),
            _ => Err(ErroMotor::Protocolo(format!("pedido sem id, wav ou idioma: {}", encurtar(linha)))),
        }
    }
}

fn segmento_para_json(s: &Segmento) -> Value {
    let mut o = Map::new();
    o.insert("inicio".into(), numero(s.inicio));
    o.insert("fim".into(), numero(s.fim));
    o.insert("texto".into(), Value::String(s.texto.clone()));
    if let Some(orador) = &s.orador {
        o.insert("orador".into(), Value::String(orador.clone()));
    }
    Value::Object(o)
}

fn segmento_de_json(v: &Value) -> Option<Segmento> {
    Some(Segmento {
        inicio: v.get("inicio")?.as_f64()?,
        fim: v.get("fim")?.as_f64()?,
        texto: v.get("texto")?.as_str()?.to_string(),
        orador: v.get("orador").and_then(Value::as_str).map(String::from),
        extra: Default::default(),
    })
}

impl Saida {
    pub fn para_linha(&self) -> String {
        match self {
            Saida::Pronto { gpu } => json!({ "pronto": true, "gpu": gpu }).to_string(),
            Saida::Progresso { id, progresso } => {
                json!({ "id": id, "progresso": numero(f64::from(*progresso)) }).to_string()
            }
            Saida::Segmentos { id, segmentos } => {
                let lista: Vec<Value> = segmentos.iter().map(segmento_para_json).collect();
                json!({ "id": id, "segmentos": lista }).to_string()
            }
            Saida::Erro { id, erro } => json!({ "id": id, "erro": erro }).to_string(),
        }
    }

    pub fn de_linha(linha: &str) -> Result<Saida, ErroMotor> {
        let o = objeto(linha)?;
        let id = o.get("id").and_then(Value::as_u64);
        if o.get("pronto").and_then(Value::as_bool) == Some(true) {
            let gpu = o.get("gpu").and_then(Value::as_str).map(String::from);
            return Ok(Saida::Pronto { gpu });
        }
        if let Some(erro) = o.get("erro").and_then(Value::as_str) {
            return Ok(Saida::Erro { id, erro: erro.to_string() });
        }
        if let (Some(id), Some(lista)) = (id, o.get("segmentos").and_then(Value::as_array)) {
            let segmentos: Option<Vec<Segmento>> = lista.iter().map(segmento_de_json).collect();
            return segmentos
                .map(|segmentos| Saida::Segmentos { id, segmentos })
                .ok_or_else(|| ErroMotor::Protocolo(format!("segmento mal formado: {}", encurtar(linha))));
        }
        if let (Some(id), Some(p)) = (id, o.get("progresso").and_then(Value::as_f64)) {
            return Ok(Saida::Progresso { id, progresso: p as f32 });
        }
        Err(ErroMotor::Protocolo(format!("mensagem desconhecida: {}", encurtar(linha))))
    }
}

// ---------------------------------------------------------------------------
// Linhas e áudio
// ---------------------------------------------------------------------------

/// Escreve uma linha (com o fim de linha) de uma só vez e despeja-a: quem está do outro lado vê-a logo.
pub fn escrever_linha<W: Write>(w: &mut W, linha: &str) -> io::Result<()> {
    let mut bytes = Vec::with_capacity(linha.len() + 1);
    bytes.extend_from_slice(linha.as_bytes());
    bytes.push(b'\n');
    w.write_all(&bytes)?;
    w.flush()
}

/// Lê uma linha sem o fim de linha (`\n` ou `\r\n`). `None` no fim da entrada; texto que não seja UTF-8
/// lê-se com caracteres de substituição. Uma linha maior que `limite` bytes é um erro (e não memória gasta).
pub fn ler_linha<R: BufRead>(r: &mut R, limite: usize) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let n = r.by_ref().take(limite as u64 + 1).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.last() == Some(&b'\n') {
        buf.pop();
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
    } else if buf.len() > limite {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "linha demasiado longa"));
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

/// Como `ler_linha`, mas o que passa de `limite` bytes deita-se fora em vez de dar erro: serve para
/// drenar o stderr do motor, que não pode nunca parar de ser lido.
pub(crate) fn ler_linha_truncada<R: BufRead>(r: &mut R, limite: usize) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let mut leu_algo = false;
    loop {
        let disponivel = match r.fill_buf() {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if disponivel.is_empty() {
            break;
        }
        leu_algo = true;
        let (fim_de_linha, usar) = match disponivel.iter().position(|&b| b == b'\n') {
            Some(i) => (true, i + 1),
            None => (false, disponivel.len()),
        };
        let conteudo = if fim_de_linha { &disponivel[..usar - 1] } else { &disponivel[..usar] };
        let cabe = limite.saturating_sub(buf.len()).min(conteudo.len());
        buf.extend_from_slice(&conteudo[..cabe]);
        r.consume(usar);
        if fim_de_linha {
            break;
        }
    }
    if !leu_algo {
        return Ok(None);
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

/// Escreve amostras como `f32` pequeno-endiano (o formato do `wav` do protocolo).
pub fn escrever_f32le(caminho: &Path, amostras: &[f32]) -> io::Result<()> {
    let mut w = BufWriter::with_capacity(1 << 20, fs::File::create(caminho)?);
    for bloco in amostras.chunks(64 * 1024) {
        let mut bytes = Vec::with_capacity(bloco.len() * 4);
        for a in bloco {
            bytes.extend_from_slice(&a.to_le_bytes());
        }
        w.write_all(&bytes)?;
    }
    w.flush()
}

/// Lê um ficheiro de `f32` pequeno-endiano. Um tamanho que não é múltiplo de 4 não é áudio válido.
pub fn ler_f32le(caminho: &Path) -> io::Result<Vec<f32>> {
    let mut f = fs::File::open(caminho)?;
    let tamanho = f.metadata()?.len();
    if tamanho % 4 != 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "o ficheiro de áudio está cortado"));
    }
    let mut amostras = Vec::with_capacity((tamanho / 4) as usize);
    let mut bloco = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut bloco)?;
        if n == 0 {
            break;
        }
        if n % 4 != 0 {
            // Uma leitura curta no meio de uma amostra: completa-se.
            f.read_exact(&mut bloco[n..n + (4 - n % 4)])?;
            let total = n + (4 - n % 4);
            amostras.extend(bloco[..total].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])));
        } else {
            amostras.extend(bloco[..n].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])));
        }
    }
    Ok(amostras)
}

/// Fios para o Whisper: núcleos físicos menos um (a app e o Windows ficam com o outro), pelo menos 1, no máximo 8.
pub fn fios_para(nucleos_fisicos: usize) -> usize {
    nucleos_fisicos.saturating_sub(1).clamp(1, 8)
}

// ---------------------------------------------------------------------------
// O motor, visto de dentro
// ---------------------------------------------------------------------------

pub trait Reconhecedor {
    fn transcrever(
        &mut self,
        amostras: &[f32],
        idioma: &str,
        prompt: &str,
        progresso: &dyn Fn(f32),
        cancelado: &AtomicBool,
    ) -> Result<Vec<Segmento>, ErroMotor>;
}

/// Ciclo do motor: lê pedidos de `entrada` e responde em `saida` até `{"sair":true}` ou ao fim da entrada
/// (a app morreu). Os erros de um pedido vão como `{"id":…,"erro":…}` e o ciclo continua.
pub fn servir<R: Reconhecedor, E: BufRead, S: Write>(
    reconhecedor: &mut R,
    entrada: &mut E,
    saida: &mut S,
) -> io::Result<()> {
    // Quem cancela é o processo da app, a matar este; cá dentro o cancelamento nunca dispara.
    static NUNCA: AtomicBool = AtomicBool::new(false);
    let saida = std::cell::RefCell::new(saida);
    let enviar = |s: &Saida| escrever_linha(&mut **saida.borrow_mut(), &s.para_linha());
    while let Some(linha) = ler_linha(entrada, LIMITE_LINHA)? {
        if linha.trim().is_empty() {
            continue;
        }
        let pedido = match Entrada::de_linha(&linha) {
            Ok(Entrada::Sair) => break,
            Ok(Entrada::Pedido(p)) => p,
            Err(e) => {
                enviar(&Saida::Erro { id: None, erro: e.to_string() })?;
                continue;
            }
        };
        let id = pedido.id;
        let resultado = match ler_f32le(Path::new(&pedido.wav)) {
            Err(e) => Err(ErroMotor::Disco(format!("não consegui ler o áudio: {e}"))),
            Ok(amostras) => {
                let ultimo = std::cell::Cell::new(0.0f32);
                let progresso = |p: f32| {
                    let p = p.clamp(0.0, 1.0);
                    if p - ultimo.get() >= 0.01 {
                        ultimo.set(p);
                        let _ = enviar(&Saida::Progresso { id, progresso: p });
                    }
                };
                reconhecedor.transcrever(&amostras, &pedido.idioma, &pedido.prompt, &progresso, &NUNCA)
            }
        };
        enviar(&match resultado {
            Ok(segmentos) => Saida::Segmentos { id, segmentos },
            Err(ErroMotor::Falhou(m)) => Saida::Erro { id: Some(id), erro: m },
            Err(e) => Saida::Erro { id: Some(id), erro: e.to_string() },
        })?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Pasta privada do áudio
// ---------------------------------------------------------------------------

const PREFIXO_PASTA: &str = "recap-motor-";

/// Pasta só da app onde o áudio espera pelo motor. Apaga-se (com tudo o que tiver) ao largar.
pub(crate) struct PastaTemp {
    caminho: PathBuf,
}

impl PastaTemp {
    fn nova(base: &Path) -> Result<PastaTemp, ErroMotor> {
        static N: AtomicU64 = AtomicU64::new(0);
        let nome = format!("{PREFIXO_PASTA}{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let caminho = base.join(nome);
        Self::criar(&caminho).map_err(|e| erro_de_disco(&e))?;
        Ok(PastaTemp { caminho })
    }

    pub(crate) fn criar(caminho: &Path) -> io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().recursive(true).mode(0o700).create(caminho)
        }
        #[cfg(not(unix))]
        {
            // No Windows o temporário já é por utilizador (%LOCALAPPDATA%\Temp).
            fs::create_dir_all(caminho)
        }
    }
}

impl Drop for PastaTemp {
    fn drop(&mut self) {
        apagar_pasta(&self.caminho);
    }
}

pub(crate) fn apagar_pasta(caminho: &Path) {
    // No Windows um ficheiro ainda aberto pelo processo que acabou de morrer (ou que não morre) não se apaga:
    // depois de umas tentativas rápidas a limpeza continua em segundo plano, durante uma hora.
    let c = caminho.to_path_buf();
    insistir_em_segundo_plano(
        move || fs::remove_dir_all(&c),
        3,
        Duration::from_millis(30),
        Duration::from_secs(1),
        Duration::from_secs(3600),
    );
}

/// Ficheiro de áudio de um pedido: apaga-se ao largar, aconteça o que acontecer (sucesso, erro, cancelamento, pânico).
struct FicheiroTemp(PathBuf);

impl Drop for FicheiroTemp {
    fn drop(&mut self) {
        let c = self.0.clone();
        insistir_em_segundo_plano(
            move || fs::remove_file(&c),
            3,
            Duration::from_millis(30),
            Duration::from_secs(1),
            Duration::from_secs(3600),
        );
    }
}

/// Um processo que se pode matar sem ficar à espera dele para sempre.
pub trait ProcessoFilho: Send + 'static {
    fn matar(&mut self);
    /// Já acabou? (Não espera.)
    fn terminou(&mut self) -> Option<Option<i32>>;
    /// Espera sem limite (só se chama numa thread à parte).
    fn esperar(&mut self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encerramento {
    Morto(Option<i32>),
    /// Não morreu a tempo: está entregue a uma thread que o espera.
    Adiado,
}

impl ProcessoFilho for Child {
    fn matar(&mut self) {
        let _ = self.kill();
    }
    fn terminou(&mut self) -> Option<Option<i32>> {
        match self.try_wait() {
            Ok(Some(estado)) => Some(estado.code()),
            Ok(None) => None,
            Err(_) => Some(None),
        }
    }
    fn esperar(&mut self) {
        let _ = self.wait();
    }
}

/// Mata o processo e espera por ele até `limite`. No Windows um processo preso numa chamada ao driver da
/// placa gráfica pode demorar muito a morrer: passado o limite entrega-se a uma thread que o espera e quem
/// chama segue (a abrir o motor de processador, a cancelar, a largar).
pub fn encerrar_com_limite<P: ProcessoFilho>(mut p: P, limite: Duration) -> Encerramento {
    p.matar();
    let fim = Instant::now() + limite;
    loop {
        if let Some(codigo) = p.terminou() {
            return Encerramento::Morto(codigo);
        }
        if Instant::now() >= fim {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let _ = thread::Builder::new().name("recap-motor-recolha".into()).spawn(move || {
        p.matar();
        p.esperar();
    });
    Encerramento::Adiado
}

/// Quanto se espera por um processo a morrer antes de o largar a uma thread de recolha.
pub(crate) const ESPERA_MORTE: Duration = Duration::from_millis(1500);

fn operacao_feita(r: io::Result<()>) -> bool {
    match r {
        Ok(()) => true,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

/// Tenta `op` `rapidas` vezes aqui; se ainda falhar (no Windows, um ficheiro que o processo preso ainda tem
/// aberto), continua noutra thread, de `pausa_lenta` em `pausa_lenta`, até `tempo_total`. Nunca bloqueia
/// quem chama mais do que as tentativas rápidas.
pub fn insistir_em_segundo_plano<F>(mut op: F, rapidas: u32, pausa_rapida: Duration, pausa_lenta: Duration, tempo_total: Duration)
where
    F: FnMut() -> io::Result<()> + Send + 'static,
{
    for _ in 0..rapidas {
        if operacao_feita(op()) {
            return;
        }
        thread::sleep(pausa_rapida);
    }
    let _ = thread::Builder::new().name("recap-motor-limpeza".into()).spawn(move || {
        let fim = Instant::now() + tempo_total;
        while Instant::now() < fim {
            thread::sleep(pausa_lenta);
            if operacao_feita(op()) {
                return;
            }
        }
    });
}

/// Apaga as pastas de áudio que uma execução anterior (morta à força) deixou para trás: só as de nome
/// `recap-motor-*` com pelo menos `idade_minima` (uma instância que esteja a trabalhar tem a sua mais nova).
pub fn limpar_antigas(base: &Path, idade_minima: Duration) -> usize {
    limpar_antigas_com_prefixo(base, PREFIXO_PASTA, idade_minima)
}

/// A mesma limpeza para pastas com outro prefixo (a ligação ao Claude tem as suas).
pub(crate) fn limpar_antigas_com_prefixo(base: &Path, prefixo: &str, idade_minima: Duration) -> usize {
    let Ok(entradas) = fs::read_dir(base) else { return 0 };
    let mut apagadas = 0;
    for e in entradas.flatten() {
        let nome = e.file_name();
        if !nome.to_string_lossy().starts_with(prefixo) || !e.path().is_dir() {
            continue;
        }
        let idade = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.elapsed().ok())
            .unwrap_or_default();
        if idade >= idade_minima {
            apagar_pasta(&e.path());
            if !e.path().exists() {
                apagadas += 1;
            }
        }
    }
    apagadas
}

// ---------------------------------------------------------------------------
// Job Object (só Windows): se a app morrer à força, o motor morre com ela
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub(crate) mod job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// Um Job Object que mata os seus processos quando o último handle se fecha (também se a app for morta).
    pub struct Job(HANDLE);

    // O handle é só um número do sistema; qualquer thread o pode fechar.
    unsafe impl Send for Job {}

    impl Job {
        pub fn com(filho: &std::process::Child) -> Option<Job> {
            // SAFETY: chamadas simples à API do Windows com ponteiros válidos durante a chamada.
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return None;
                }
                let job = Job(h);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if ok == 0 || AssignProcessToJobObject(h, filho.as_raw_handle() as HANDLE) == 0 {
                    return None;
                }
                Some(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: o handle foi criado em `com` e só aqui se fecha.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// O processo
// ---------------------------------------------------------------------------

#[cfg(windows)]
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct OpcoesMotor {
    /// Para cancelar a abertura (que pode levar minutos se os motores não respondem): vê-se de 50 em 50 ms.
    pub cancelado: Option<Arc<AtomicBool>>,
    /// Abre só o motor de processador (para reabrir depois de o Vulkan ter morrido numa transcrição).
    pub so_processador: bool,
    /// Quanto se espera pelo `pronto` de um motor antes de o dar por perdido.
    pub tempo_pronto: Duration,
    /// Onde criar a pasta privada do áudio; `None` = a pasta temporária do sistema.
    pub pasta_temporaria: Option<PathBuf>,
}

impl Default for OpcoesMotor {
    fn default() -> Self {
        OpcoesMotor { tempo_pronto: Duration::from_secs(120), pasta_temporaria: None, cancelado: None, so_processador: false }
    }
}

enum Evento {
    Saida(Saida),
    /// Linha do stdout que não é do protocolo (um driver que escreve onde não devia).
    Ruido,
    /// Parece uma mensagem do protocolo mas não se descodifica (o resultado perdeu-se).
    Invalida(String),
    /// O stdout fechou: o processo acabou (ou está a acabar).
    Fim,
}

/// Uma linha do stdout do motor: protocolo (mesmo com lixo escrito antes na mesma linha, que se procura a
/// partir do primeiro `{"`), ruído, ou uma mensagem do protocolo estragada.
fn interpretar_linha(linha: &str) -> Evento {
    let Some(i) = linha.find("{\"") else { return Evento::Ruido };
    let json = &linha[i..];
    match Saida::de_linha(json) {
        Ok(s) => Evento::Saida(s),
        Err(e) => {
            let parece = ["\"pronto\"", "\"progresso\"", "\"segmentos\"", "\"erro\""].iter().any(|k| json.contains(k));
            if parece {
                Evento::Invalida(e.to_string())
            } else {
                Evento::Ruido
            }
        }
    }
}

type Cauda = Arc<Mutex<VecDeque<String>>>;

fn guardar_na_cauda(cauda: &Cauda, linha: &str) {
    if linha.trim().is_empty() {
        return;
    }
    let linha: String = linha.chars().take(LARGURA_LINHA_STDERR).collect();
    if let Ok(mut c) = cauda.lock() {
        if c.len() == LINHAS_STDERR {
            c.pop_front();
        }
        c.push_back(linha);
    }
}

/// Um processo de motor com as suas threads de leitura. Matar-se ou largar-se acaba com o processo.
struct Ligacao {
    filho: Option<Child>,
    stdin: Option<ChildStdin>,
    eventos: Receiver<Evento>,
    cauda: Cauda,
    fio_stderr: Option<JoinHandle<()>>,
    #[cfg(windows)]
    _job: Option<job::Job>,
}

impl Ligacao {
    fn lancar(exe: &Path, modelo: &Path) -> Result<Ligacao, ErroMotor> {
        let mut cmd = Command::new(exe);
        cmd.arg("--modelo").arg(modelo).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Prioridade baixa (a transcrição não pode pôr o computador de joelhos) e sem janela de consola.
            cmd.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
        }
        let mut filho = cmd
            .spawn()
            .map_err(|e| ErroMotor::Es(format!("não consegui lançar {}: {e}", exe.display())))?;
        #[cfg(windows)]
        let job = job::Job::com(&filho);
        let stdin = filho.stdin.take();
        let stdout = filho.stdout.take().expect("stdout pedido como pipe");
        let stderr = filho.stderr.take().expect("stderr pedido como pipe");
        let cauda: Cauda = Arc::new(Mutex::new(VecDeque::new()));

        // O stdout e o stderr têm de ser lidos sempre, mesmo quando ninguém quer o que dizem: um pipe cheio
        // pára o motor para sempre.
        let (tx, eventos) = mpsc::channel();
        let cauda_out = cauda.clone();
        thread::spawn(move || {
            let mut leitor = BufReader::new(stdout);
            while let Ok(Some(linha)) = ler_linha_truncada(&mut leitor, LIMITE_LINHA) {
                let evento = interpretar_linha(&linha);
                if !matches!(evento, Evento::Saida(_)) {
                    guardar_na_cauda(&cauda_out, &linha);
                }
                if tx.send(evento).is_err() {
                    return;
                }
            }
            let _ = tx.send(Evento::Fim);
        });
        let cauda_err = cauda.clone();
        let fio_stderr = thread::spawn(move || {
            let mut leitor = BufReader::new(stderr);
            while let Ok(Some(linha)) = ler_linha_truncada(&mut leitor, LARGURA_LINHA_STDERR * 4) {
                guardar_na_cauda(&cauda_err, &linha);
            }
        });
        Ok(Ligacao {
            filho: Some(filho),
            stdin,
            eventos,
            cauda,
            fio_stderr: Some(fio_stderr),
            #[cfg(windows)]
            _job: job,
        })
    }

    /// Lança o motor e espera pelo `pronto`. Se não vier, o processo é morto e diz-se porquê.
    fn abrir(
        exe: &Path,
        modelo: &Path,
        tempo: Duration,
        cancelado: Option<&AtomicBool>,
    ) -> Result<(Ligacao, Option<String>), ErroMotor> {
        let mut lig = Self::lancar(exe, modelo)?;
        match lig.esperar_pronto(tempo, cancelado) {
            Ok(gpu) => Ok((lig, gpu)),
            Err(e) => {
                lig.matar();
                Err(e)
            }
        }
    }

    fn esperar_pronto(&mut self, tempo: Duration, cancelado: Option<&AtomicBool>) -> Result<Option<String>, ErroMotor> {
        let fim = Instant::now() + tempo;
        loop {
            if cancelado.is_some_and(|c| c.load(Ordering::SeqCst)) {
                return Err(ErroMotor::Cancelado);
            }
            let agora = Instant::now();
            if agora >= fim {
                return Err(ErroMotor::Arranque(format!("não ficou pronto em {} s", tempo.as_secs_f32())));
            }
            match self.eventos.recv_timeout((fim - agora).min(INTERVALO)) {
                Ok(Evento::Saida(Saida::Pronto { gpu })) => return Ok(gpu),
                Ok(Evento::Saida(Saida::Erro { erro, .. })) => return Err(ErroMotor::Arranque(erro)),
                Ok(Evento::Invalida(m)) => return Err(ErroMotor::Protocolo(m)),
                Ok(Evento::Saida(_)) | Ok(Evento::Ruido) => {}
                Ok(Evento::Fim) | Err(RecvTimeoutError::Disconnected) => return Err(self.recolher_morte()),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn enviar(&mut self, e: &Entrada) -> io::Result<()> {
        match self.stdin.as_mut() {
            Some(s) => escrever_linha(s, &e.para_linha()),
            None => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    fn cauda_texto(&self) -> String {
        self.cauda.lock().map(|c| c.iter().cloned().collect::<Vec<_>>().join("\n")).unwrap_or_default()
    }

    /// O processo acabou sem ser pedido: espera-o (com limite), junta o que ele disse no stderr e dá o erro.
    fn recolher_morte(&mut self) -> ErroMotor {
        self.stdin = None;
        let mut codigo = None;
        if let Some(mut filho) = self.filho.take() {
            let limite = Instant::now() + Duration::from_secs(2);
            let mut ja_acabou = None;
            loop {
                match filho.try_wait() {
                    Ok(Some(estado)) => {
                        ja_acabou = Some(estado.code());
                        break;
                    }
                    Ok(None) if Instant::now() < limite => thread::sleep(Duration::from_millis(10)),
                    _ => break,
                }
            }
            codigo = match ja_acabou {
                Some(c) => c,
                // Fechou o stdout mas não sai: acaba-se-lhe com isso, sem ficar à espera dele para sempre.
                None => match encerrar_com_limite(filho, ESPERA_MORTE) {
                    Encerramento::Morto(c) => c,
                    Encerramento::Adiado => None,
                },
            };
        }
        self.esperar_stderr();
        ErroMotor::Morreu { codigo, stderr: self.cauda_texto() }
    }

    /// Dá um momento à thread do stderr para ler o que falta (o pipe fecha quando o processo acaba).
    fn esperar_stderr(&mut self) {
        if let Some(fio) = self.fio_stderr.take() {
            let limite = Instant::now() + Duration::from_millis(500);
            while !fio.is_finished() && Instant::now() < limite {
                thread::sleep(Duration::from_millis(5));
            }
            if fio.is_finished() {
                let _ = fio.join();
            }
        }
    }

    /// Mata o processo e espera por ele: ao regressar já não existe.
    fn matar(&mut self) {
        self.stdin = None;
        if let Some(filho) = self.filho.take() {
            let _ = encerrar_com_limite(filho, ESPERA_MORTE);
        }
    }

    /// Fim normal: pede ao motor que saia e, se não sair depressa, mata-o.
    fn encerrar(&mut self) {
        if self.filho.is_none() {
            return;
        }
        let _ = self.enviar(&Entrada::Sair);
        self.stdin = None;
        if let Some(filho) = self.filho.as_mut() {
            let limite = Instant::now() + Duration::from_millis(300);
            while Instant::now() < limite {
                if matches!(filho.try_wait(), Ok(Some(_))) {
                    self.filho = None;
                    return;
                }
                thread::sleep(Duration::from_millis(5));
            }
        }
        self.matar();
    }
}

impl Drop for Ligacao {
    fn drop(&mut self) {
        self.encerrar();
    }
}

/// O motor do Whisper num processo à parte. Lança primeiro o da placa gráfica (Vulkan) e, se esse não abrir,
/// o de processador. Depois de cancelar ou de o processo morrer fica inutilizável (`utilizavel()` é falso e
/// `transcrever` responde logo `Inutilizavel`): abre-se outro.
pub struct MotorProcesso {
    lig: Option<Ligacao>,
    pasta: PastaTemp,
    proximo_id: u64,
    gpu: Option<String>,
    motivo_sem_gpu: Option<String>,
}

fn nome_exe(nome: &str) -> String {
    format!("{nome}{}", std::env::consts::EXE_SUFFIX)
}

impl MotorProcesso {
    /// `pasta_bin` é onde estão `recap-motor-vulkan` e `recap-motor-cpu` (ao lado da app); `modelo` é o ficheiro ggml.
    pub fn abrir(pasta_bin: &Path, modelo: &Path) -> Result<Self, ErroMotor> {
        Self::abrir_com(pasta_bin, modelo, &OpcoesMotor::default())
    }

    pub fn abrir_com(pasta_bin: &Path, modelo: &Path, opcoes: &OpcoesMotor) -> Result<Self, ErroMotor> {
        let cancelado = opcoes.cancelado.as_deref();
        let cancelou = || cancelado.is_some_and(|c| c.load(Ordering::SeqCst));
        if cancelou() {
            return Err(ErroMotor::Cancelado);
        }
        let base = opcoes.pasta_temporaria.clone().unwrap_or_else(std::env::temp_dir);
        // Áudio que uma execução morta à força tenha deixado: pasta com mais de um dia.
        limpar_antigas(&base, Duration::from_secs(24 * 3600));
        let pasta = PastaTemp::nova(&base)?;
        let exe_vulkan = pasta_bin.join(nome_exe(NOME_VULKAN));
        let exe_cpu = pasta_bin.join(nome_exe(NOME_CPU));

        let mut erro_vulkan = None;
        let motivo;
        if opcoes.so_processador {
            motivo = "Foi pedido só o motor de processador.".to_string();
        } else if exe_vulkan.is_file() {
            match Ligacao::abrir(&exe_vulkan, modelo, opcoes.tempo_pronto, cancelado) {
                Ok((lig, gpu)) => {
                    return Ok(MotorProcesso { lig: Some(lig), pasta, proximo_id: 1, gpu, motivo_sem_gpu: None });
                }
                // Cancelar a abertura é cancelar tudo: não se passa ao motor seguinte.
                Err(ErroMotor::Cancelado) => return Err(ErroMotor::Cancelado),
                Err(e) => {
                    motivo = format!("O motor da placa gráfica não abriu. {e}");
                    erro_vulkan = Some(e);
                }
            }
        } else {
            motivo = "O motor da placa gráfica não está instalado.".to_string();
        }

        if cancelou() {
            return Err(ErroMotor::Cancelado);
        }
        if !exe_cpu.is_file() {
            return Err(erro_vulkan.unwrap_or_else(|| ErroMotor::NaoEncontrado(pasta_bin.display().to_string())));
        }
        let (lig, gpu) = Ligacao::abrir(&exe_cpu, modelo, opcoes.tempo_pronto, cancelado)?;
        Ok(MotorProcesso { lig: Some(lig), pasta, proximo_id: 1, gpu, motivo_sem_gpu: Some(motivo) })
    }

    /// Nome da placa gráfica em uso (só no motor Vulkan, e só se ele encontrou uma).
    pub fn gpu(&self) -> Option<&str> {
        self.gpu.as_deref()
    }

    /// Porque é que se está a usar o processador: o motor Vulkan não está instalado, morreu, deu erro ou não
    /// respondeu a tempo. `None` quando o motor Vulkan abriu.
    pub fn motivo_sem_gpu(&self) -> Option<&str> {
        self.motivo_sem_gpu.as_deref()
    }

    pub fn utilizavel(&self) -> bool {
        self.lig.is_some()
    }

    /// A pasta privada onde o áudio espera pelo motor.
    pub fn pasta_temporaria(&self) -> &Path {
        &self.pasta.caminho
    }
}

impl Reconhecedor for MotorProcesso {
    /// Escreve o áudio na pasta privada, pede a transcrição e espera, olhando de 50 em 50 ms para `cancelado`.
    /// Cancelar mata o processo (e espera por ele); o ficheiro de áudio apaga-se sempre.
    fn transcrever(
        &mut self,
        amostras: &[f32],
        idioma: &str,
        prompt: &str,
        progresso: &dyn Fn(f32),
        cancelado: &AtomicBool,
    ) -> Result<Vec<Segmento>, ErroMotor> {
        if self.lig.is_none() {
            return Err(ErroMotor::Inutilizavel);
        }
        if cancelado.load(Ordering::SeqCst) {
            return Err(ErroMotor::Cancelado);
        }
        let id = self.proximo_id;
        self.proximo_id += 1;

        // A pasta pode ter sido varrida por uma limpeza com a app aberta há dias.
        fs::create_dir_all(&self.pasta.caminho).map_err(|e| erro_de_disco(&e))?;
        let wav = FicheiroTemp(self.pasta.caminho.join(format!("audio-{id}.f32")));
        escrever_f32le(&wav.0, amostras).map_err(|e| erro_de_disco(&e))?;

        let pedido = Entrada::Pedido(Pedido {
            id,
            wav: wav.0.to_string_lossy().into_owned(),
            idioma: idioma.to_string(),
            prompt: prompt.to_string(),
        });
        let lig = self.lig.as_mut().expect("verificado acima");
        if lig.enviar(&pedido).is_err() {
            let e = lig.recolher_morte();
            self.lig = None;
            return Err(e);
        }

        let resultado = loop {
            if cancelado.load(Ordering::SeqCst) {
                lig.matar();
                break Err(ErroMotor::Cancelado);
            }
            match lig.eventos.recv_timeout(INTERVALO) {
                Ok(Evento::Saida(Saida::Progresso { id: i, progresso: p })) if i == id => progresso(p.clamp(0.0, 1.0)),
                Ok(Evento::Saida(Saida::Segmentos { id: i, segmentos })) if i == id => break Ok(segmentos),
                Ok(Evento::Saida(Saida::Erro { id: i, erro })) if i.is_none() || i == Some(id) => {
                    break Err(ErroMotor::Falhou(erro));
                }
                Ok(Evento::Invalida(m)) => {
                    // O resultado perdeu-se e esperar por ele seria para sempre: o motor já não é de confiança.
                    lig.matar();
                    break Err(ErroMotor::Protocolo(m));
                }
                Ok(Evento::Saida(_)) | Ok(Evento::Ruido) => {}
                Ok(Evento::Fim) | Err(RecvTimeoutError::Disconnected) => break Err(lig.recolher_morte()),
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        if matches!(resultado, Err(ErroMotor::Cancelado) | Err(ErroMotor::Morreu { .. }) | Err(ErroMotor::Protocolo(_))) {
            self.lig = None;
        }
        resultado
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::modelos::Segmento;
    use std::io::Cursor;

    fn seg(inicio: f64, fim: f64, texto: &str) -> Segmento {
        Segmento { inicio, fim, texto: texto.into(), orador: None, extra: Default::default() }
    }

    #[test]
    fn o_pedido_vai_e_volta_em_uma_linha() {
        let p = Entrada::Pedido(Pedido {
            id: 7,
            wav: r"C:\Temp\a b\audio.f32".into(),
            idioma: "es".into(),
            prompt: "derivada \"parcial\"\ny integral".into(),
        });
        let linha = p.para_linha();
        assert!(!linha.contains('\n'), "uma mensagem é uma linha só: {linha}");
        assert_eq!(Entrada::de_linha(&linha).unwrap(), p);
    }

    #[test]
    fn sair_tem_a_forma_do_protocolo() {
        assert_eq!(Entrada::Sair.para_linha(), r#"{"sair":true}"#);
        assert_eq!(Entrada::de_linha(r#"{"sair":true}"#).unwrap(), Entrada::Sair);
    }

    #[test]
    fn o_pedido_aceita_o_exemplo_do_protocolo_e_prompt_em_falta() {
        let e = Entrada::de_linha(r#"{"id":1,"wav":"x.f32","idioma":"es","prompt":"…"}"#).unwrap();
        assert_eq!(
            e,
            Entrada::Pedido(Pedido { id: 1, wav: "x.f32".into(), idioma: "es".into(), prompt: "…".into() })
        );
        let sem_prompt = Entrada::de_linha(r#"{"id":2,"wav":"x.f32","idioma":"pt"}"#).unwrap();
        assert_eq!(
            sem_prompt,
            Entrada::Pedido(Pedido { id: 2, wav: "x.f32".into(), idioma: "pt".into(), prompt: String::new() })
        );
    }

    #[test]
    fn linhas_que_nao_sao_pedidos_dao_erro_de_protocolo() {
        for mau in ["", "isto não é json", "[1,2]", r#"{"id":1}"#, r#"{"sair":false}"#] {
            assert!(matches!(Entrada::de_linha(mau), Err(ErroMotor::Protocolo(_))), "{mau:?}");
        }
    }

    #[test]
    fn as_respostas_vao_e_voltam() {
        let todas = vec![
            Saida::Pronto { gpu: Some("NVIDIA GeForce RTX 4060".into()) },
            Saida::Pronto { gpu: None },
            Saida::Progresso { id: 3, progresso: 0.5 },
            Saida::Segmentos { id: 3, segmentos: vec![seg(0.0, 2.5, "Buenos días."), seg(2.5, 6.25, "¿Qué es?")] },
            Saida::Erro { id: Some(3), erro: "áudio inválido".into() },
            Saida::Erro { id: None, erro: "sem AVX2".into() },
        ];
        for s in todas {
            let linha = s.para_linha();
            assert!(!linha.contains('\n'), "{linha}");
            assert_eq!(Saida::de_linha(&linha).unwrap(), s, "{linha}");
        }
    }

    #[test]
    fn as_respostas_tem_os_campos_do_protocolo() {
        assert_eq!(Saida::Pronto { gpu: None }.para_linha(), r#"{"gpu":null,"pronto":true}"#);
        assert_eq!(
            Saida::de_linha(r#"{"id":1,"segmentos":[{"inicio":0.0,"fim":2.5,"texto":"hola"}]}"#).unwrap(),
            Saida::Segmentos { id: 1, segmentos: vec![seg(0.0, 2.5, "hola")] }
        );
        assert_eq!(
            Saida::de_linha(r#"{"id":1,"progresso":0.4}"#).unwrap(),
            Saida::Progresso { id: 1, progresso: 0.4 }
        );
        assert_eq!(Saida::de_linha(r#"{"pronto":true}"#).unwrap(), Saida::Pronto { gpu: None });
        assert_eq!(
            Saida::de_linha(r#"{"id":1,"erro":"x"}"#).unwrap(),
            Saida::Erro { id: Some(1), erro: "x".into() }
        );
    }

    #[test]
    fn as_linhas_leem_se_com_qualquer_fim_de_linha_e_texto_estragado() {
        let mut c = Cursor::new(b"primeira\r\nsegunda\n\xff\xfe estragada\nultima sem fim".to_vec());
        assert_eq!(ler_linha(&mut c, 1000).unwrap().as_deref(), Some("primeira"));
        assert_eq!(ler_linha(&mut c, 1000).unwrap().as_deref(), Some("segunda"));
        assert!(ler_linha(&mut c, 1000).unwrap().unwrap().ends_with("estragada"));
        assert_eq!(ler_linha(&mut c, 1000).unwrap().as_deref(), Some("ultima sem fim"));
        assert_eq!(ler_linha(&mut c, 1000).unwrap(), None);
    }

    #[test]
    fn uma_linha_enorme_nao_enche_a_memoria() {
        let mut c = Cursor::new(vec![b'a'; 5000]);
        let e = ler_linha(&mut c, 1000).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn escrever_uma_linha_acrescenta_o_fim_de_linha() {
        let mut v = Vec::new();
        escrever_linha(&mut v, r#"{"a":1}"#).unwrap();
        assert_eq!(v, b"{\"a\":1}\n");
    }

    #[test]
    fn o_audio_em_f32_volta_igual() {
        let pasta = std::env::temp_dir().join(format!("recap-teste-f32-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let f = pasta.join("a.f32");
        let amostras = vec![0.0f32, -1.0, 0.5, 1.0e-7, f32::MAX, -0.25];
        escrever_f32le(&f, &amostras).unwrap();
        assert_eq!(std::fs::metadata(&f).unwrap().len(), 24);
        assert_eq!(ler_f32le(&f).unwrap(), amostras);
        // Um ficheiro cortado a meio de uma amostra não é áudio válido.
        std::fs::write(&f, [0u8; 7]).unwrap();
        assert_eq!(ler_f32le(&f).unwrap_err().kind(), io::ErrorKind::InvalidData);
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn interpretar_linha_procura_o_protocolo_a_partir_do_primeiro_json() {
        assert!(matches!(interpretar_linha(r#"{"pronto":true,"gpu":null}"#), Evento::Saida(Saida::Pronto { gpu: None })));
        assert!(matches!(
            interpretar_linha(r#"aviso do driver: {"id":3,"progresso":0.5}"#),
            Evento::Saida(Saida::Progresso { id: 3, .. })
        ));
        assert!(matches!(interpretar_linha("texto solto"), Evento::Ruido));
        assert!(matches!(interpretar_linha(r#"{"outra":"coisa"}"#), Evento::Ruido));
        assert!(matches!(interpretar_linha(r#"{"id":1,"segmentos":[{"inicio":"x"}]}"#), Evento::Invalida(_)));
        assert!(matches!(interpretar_linha(r#"x {"id":1,"segmentos":[{"inicio":0,"#), Evento::Invalida(_)));
    }

    #[test]
    fn fios_sao_os_nucleos_fisicos_menos_um_entre_1_e_8() {
        assert_eq!(fios_para(0), 1);
        assert_eq!(fios_para(1), 1);
        assert_eq!(fios_para(2), 1);
        assert_eq!(fios_para(4), 3);
        assert_eq!(fios_para(9), 8);
        assert_eq!(fios_para(32), 8);
    }

    struct Fixo(Vec<Segmento>);
    impl Reconhecedor for Fixo {
        fn transcrever(
            &mut self,
            amostras: &[f32],
            idioma: &str,
            prompt: &str,
            progresso: &dyn Fn(f32),
            _cancelado: &AtomicBool,
        ) -> Result<Vec<Segmento>, ErroMotor> {
            if idioma == "xx" {
                return Err(ErroMotor::Falhou("língua desconhecida".into()));
            }
            progresso(0.25);
            progresso(0.2501); // quase igual: não deve gerar outra linha
            progresso(0.75);
            let mut s = self.0.clone();
            s.push(seg(9.0, 9.5, &format!("{} amostras, prompt {prompt:?}", amostras.len())));
            Ok(s)
        }
    }

    #[test]
    fn servir_responde_a_cada_pedido_e_sai() {
        let pasta = std::env::temp_dir().join(format!("recap-teste-servir-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let f = pasta.join("a.f32");
        escrever_f32le(&f, &[0.1, 0.2, 0.3]).unwrap();
        let wav = f.to_string_lossy().to_string();
        let pedido = |id, idioma: &str| {
            Entrada::Pedido(Pedido { id, wav: wav.clone(), idioma: idioma.into(), prompt: "p".into() }).para_linha()
        };
        let entrada = format!(
            "{}\nlixo\n{}\n{}\n{}\n{}\n",
            pedido(1, "es"),
            pedido(2, "xx"),
            Entrada::Pedido(Pedido { id: 3, wav: "/nao/existe.f32".into(), idioma: "es".into(), prompt: String::new() })
                .para_linha(),
            Entrada::Sair.para_linha(),
            pedido(4, "es"), // depois de sair já não se atende
        );
        let mut saida = Vec::new();
        servir(&mut Fixo(vec![seg(0.0, 1.0, "um")]), &mut Cursor::new(entrada.into_bytes()), &mut saida).unwrap();
        let respostas: Vec<Saida> =
            String::from_utf8(saida).unwrap().lines().map(|l| Saida::de_linha(l).unwrap()).collect();
        assert_eq!(respostas.len(), 6, "{respostas:?}");
        assert_eq!(respostas[0], Saida::Progresso { id: 1, progresso: 0.25 });
        assert_eq!(respostas[1], Saida::Progresso { id: 1, progresso: 0.75 });
        match &respostas[2] {
            Saida::Segmentos { id: 1, segmentos } => {
                assert_eq!(segmentos.len(), 2);
                assert_eq!(segmentos[1].texto, "3 amostras, prompt \"p\"");
            }
            outra => panic!("{outra:?}"),
        }
        assert!(matches!(&respostas[3], Saida::Erro { id: None, .. }), "linha que não é pedido");
        assert_eq!(respostas[4], Saida::Erro { id: Some(2), erro: "língua desconhecida".into() });
        assert!(matches!(&respostas[5], Saida::Erro { id: Some(3), .. }), "áudio em falta");
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
