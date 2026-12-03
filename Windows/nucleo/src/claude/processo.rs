//! O Claude Code do utilizador em modo não interativo (`claude -p`), com a sessão e a subscrição dele em vez de
//! uma chave API (`ClaudeCodeClient.swift`).
//!
//! O pedido entra em `stream-json` (uma linha, com os mesmos blocos de conteúdo da API) e a resposta sai como
//! eventos da API embrulhados em `stream_event`, que o `AcumuladorStream` junta.
//!
//! Cada pedido tem a sua pasta temporária, vazia a não ser pelo `sistema.md`: o `claude` corre lá dentro, por
//! isso não apanha o `CLAUDE.md` de nenhum projeto. A pasta apaga-se sempre (sucesso, erro ou cancelamento).

use super::stream::{AcumuladorStream, LoteDeTexto};
use super::{nova_geracao, Claude, ErroClaude, Esforco, Evento, Mensagem, Pedido, Resposta};
use crate::motor::{apagar_pasta, encerrar_com_limite, ler_linha_truncada, limpar_antigas_com_prefixo, PastaTemp, ESPERA_MORTE};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const PREFIXO_PASTA: &str = "recap-claude-";
const INTERVALO: Duration = Duration::from_millis(50);
/// Uma linha do stdout maior que isto deita-se fora (o que passa de 64 MB não é do protocolo).
const LIMITE_LINHA: usize = 64 * 1024 * 1024;
/// Do stderr guarda-se o fim: é onde está a razão.
const CAUDA_STDERR: usize = 64 * 1024;
/// Depois de o processo sair, quanto se espera pelo fecho do stdout (se um descendente o segurar).
const GRACA_DEPOIS_DE_SAIR: Duration = Duration::from_secs(2);
/// Depois da linha `result` o Claude Code sai logo; se não sair (nem fechar o stdout) em tanto tempo, mata-se.
const GRACA_DEPOIS_DO_RESULTADO: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------------------
// Onde está o Claude Code
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plataforma {
    Windows,
    /// Mac e Linux (onde se desenvolve e testa).
    Unix,
}

impl Plataforma {
    pub fn atual() -> Plataforma {
        if cfg!(windows) {
            Plataforma::Windows
        } else {
            Plataforma::Unix
        }
    }
}

/// O que a procura do `claude` precisa de saber do ambiente (injetável para se testar).
#[derive(Debug, Clone, Default)]
pub struct EntornoBusca {
    /// `%USERPROFILE%` no Windows, `$HOME` no resto.
    pub casa: Option<PathBuf>,
    /// `%APPDATA%`.
    pub appdata: Option<PathBuf>,
    pub path: Option<OsString>,
}

impl EntornoBusca {
    pub fn atual() -> EntornoBusca {
        let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
        EntornoBusca {
            casa: if cfg!(windows) { var("USERPROFILE").or_else(|| var("HOME")) } else { var("HOME") },
            appdata: var("APPDATA"),
            path: std::env::var_os("PATH"),
        }
    }
}

/// Os sítios habituais do Mac, como no Swift (as apps abertas pelo Finder não herdam o PATH da shell).
const CANDIDATOS_UNIX: [&str; 5] = [
    "/opt/homebrew/bin/claude",
    "/usr/local/bin/claude",
    "~/.local/bin/claude",
    "~/.claude/local/claude",
    "~/.npm-global/bin/claude",
];

fn expandir_til(caminho: &str, casa: Option<&Path>) -> PathBuf {
    match (caminho.strip_prefix("~/").or_else(|| caminho.strip_prefix("~\\")), casa) {
        (Some(resto), Some(casa)) => casa.join(resto),
        _ if caminho == "~" => casa.map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(caminho)),
        _ => PathBuf::from(caminho),
    }
}

/// `...\Microsoft\WindowsApps`: aí a app Claude Desktop pode registar um alias `claude.exe` que abre a app em vez
/// do Claude Code.
fn e_alias_da_loja(pasta: &Path) -> bool {
    let t = pasta.to_string_lossy().to_lowercase().replace('\\', "/");
    t.trim_end_matches('/').ends_with("microsoft/windowsapps")
}

/// Existe e, fora do Windows, pode correr.
fn existe_executavel(p: &Path) -> bool {
    let Ok(m) = fs::metadata(p) else { return false };
    if !m.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        m.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn pastas_do_path(path: Option<&OsString>) -> Vec<PathBuf> {
    path.map(|p| std::env::split_paths(p).filter(|d| !d.as_os_str().is_empty()).collect()).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Como se lança
// ---------------------------------------------------------------------------

/// O que se corre de facto para chegar ao Claude Code.
///
/// Um `.cmd` do npm (`%APPDATA%\npm\claude.cmd`) corre-se mal com `Command`: o Rust passa-o ao `cmd.exe` com
/// regras de escape próprias (desde a correção da CVE-2024-24576 recusa o que não consegue escapar), e um
/// argumento vazio (`--tools ""`) ou um caminho com espaços, acentos ou `%` passa a depender do `cmd.exe`.
/// Por isso lê-se o `.cmd` (é um texto pequeno que o npm gera) e corre-se diretamente o que ele corre: o `.exe`
/// nativo ou o `node` com o `cli.js`. Só se o `.cmd` não se perceber é que ele próprio é lançado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lancamento {
    /// Um executável (`claude.exe`, ou o do Mac).
    Direto(PathBuf),
    /// `node script argumentos...` (o que o `claude.cmd` do npm faz).
    Node { node: PathBuf, script: PathBuf },
    /// O `.cmd` em si, pelo `cmd.exe`.
    Shim(PathBuf),
}

fn nomes_do_node() -> &'static [&'static str] {
    if cfg!(windows) {
        &["node.exe"]
    } else {
        &["node", "node.exe"]
    }
}

impl Lancamento {
    pub fn para(exe: &Path) -> Lancamento {
        let ext = exe.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
        if !matches!(ext.as_deref(), Some("cmd") | Some("bat")) {
            return Lancamento::Direto(exe.to_path_buf());
        }
        let conteudo = fs::File::open(exe)
            .and_then(|f| {
                let mut b = Vec::new();
                f.take(256 * 1024).read_to_end(&mut b).map(|_| b)
            })
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let dirs = pastas_do_path(std::env::var_os("PATH").as_ref());
        Self::de_shim(exe, &conteudo, &existe_executavel, &dirs)
    }

    /// Percebe o `.cmd` que o npm gera: a última linha com `%*` corre `"%_prog%" "%dp0%\...\cli.js" %*`
    /// (ou `"%dp0%\...\claude.exe" %*`).
    pub fn de_shim(cmd: &Path, conteudo: &str, existe: &dyn Fn(&Path) -> bool, dirs_do_path: &[PathBuf]) -> Lancamento {
        let shim = || Lancamento::Shim(cmd.to_path_buf());
        let Some(linha) = conteudo.lines().rev().find(|l| l.contains("%*")) else { return shim() };
        // Entre aspas: os pedaços de índice ímpar.
        let alvo = linha.split('"').skip(1).step_by(2).find_map(|seg| {
            let baixo = seg.to_ascii_lowercase();
            ["%dp0%", "%~dp0"].iter().find_map(|marca| baixo.find(marca).map(|i| seg[i + marca.len()..].to_string()))
        });
        let Some(alvo) = alvo else { return shim() };
        let pasta = cmd.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut script = pasta.clone();
        for parte in alvo.split(['\\', '/']).filter(|p| !p.is_empty()) {
            if parte == ".." {
                script.pop();
            } else if parte != "." {
                script.push(parte);
            }
        }
        match script.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
            Some("exe") if existe(&script) => Lancamento::Direto(script),
            Some("js") | Some("mjs") | Some("cjs") => {
                let ao_lado = nomes_do_node().iter().map(|n| pasta.join(n));
                let no_path = dirs_do_path.iter().flat_map(|d| nomes_do_node().iter().map(move |n| d.join(n)));
                match ao_lado.chain(no_path).find(|n| existe(n)) {
                    Some(node) => Lancamento::Node { node, script },
                    None => shim(),
                }
            }
            _ => shim(),
        }
    }

    fn comando(&self, args: &[OsString]) -> Command {
        match self {
            Lancamento::Direto(p) | Lancamento::Shim(p) => {
                let mut c = Command::new(p);
                c.args(args);
                c
            }
            Lancamento::Node { node, script } => {
                let mut c = Command::new(node);
                c.arg(script).args(args);
                c
            }
        }
    }
}

// ---------------------------------------------------------------------------
// O cliente
// ---------------------------------------------------------------------------

/// O Claude Code do utilizador.
#[derive(Debug, Clone)]
pub struct ClaudeCode {
    executavel: PathBuf,
    /// Onde criar a pasta de cada pedido; `None` = a pasta temporária do sistema.
    pasta_temporaria: Option<PathBuf>,
    /// O ambiente de onde se parte (para os testes); `None` = o da app.
    ambiente: Option<Vec<(OsString, OsString)>>,
}

impl ClaudeCode {
    pub fn nova(executavel: PathBuf) -> ClaudeCode {
        ClaudeCode { executavel, pasta_temporaria: None, ambiente: None }
    }

    pub fn com_pasta_temporaria(mut self, base: PathBuf) -> ClaudeCode {
        self.pasta_temporaria = Some(base);
        self
    }

    /// Parte deste ambiente em vez do da app (para os testes).
    pub fn com_ambiente(mut self, vars: Vec<(OsString, OsString)>) -> ClaudeCode {
        self.ambiente = Some(vars);
        self
    }

    pub fn executavel(&self) -> &Path {
        &self.executavel
    }

    /// Procura o `claude`: o caminho das Definições (se houver, é só esse), senão `%USERPROFILE%\.local\bin\claude.exe`,
    /// o PATH (`claude.exe`, `claude.cmd`) e `%APPDATA%\npm\claude.cmd`. No Mac e no Linux, os sítios do Swift.
    pub fn localizar(personalizado: &str) -> Option<PathBuf> {
        Self::localizar_com(personalizado, &EntornoBusca::atual(), Plataforma::atual(), &existe_executavel)
    }

    pub fn localizar_com(
        personalizado: &str,
        entorno: &EntornoBusca,
        plataforma: Plataforma,
        existe: &dyn Fn(&Path) -> bool,
    ) -> Option<PathBuf> {
        let casa = entorno.casa.as_deref();
        let personalizado = personalizado.trim();
        // Como no Swift: um caminho nas Definições substitui a procura (se não existir, o erro é esse).
        if !personalizado.is_empty() {
            let p = expandir_til(personalizado, casa);
            return existe(&p).then_some(p);
        }
        let candidatos: Vec<PathBuf> = match plataforma {
            Plataforma::Unix => CANDIDATOS_UNIX.iter().map(|c| expandir_til(c, casa)).collect(),
            Plataforma::Windows => {
                let mut v = Vec::new();
                if let Some(casa) = casa {
                    v.push(casa.join(".local").join("bin").join("claude.exe"));
                }
                for d in pastas_do_path(entorno.path.as_ref()).into_iter().filter(|d| !e_alias_da_loja(d)) {
                    v.push(d.join("claude.exe"));
                    v.push(d.join("claude.cmd"));
                }
                if let Some(a) = &entorno.appdata {
                    v.push(a.join("npm").join("claude.cmd"));
                }
                v
            }
        };
        candidatos.into_iter().find(|c| existe(c))
    }

    /// As variáveis do ambiente do `claude`: sem as de uma sessão do Claude Code nem chaves da API (assim usa o
    /// login do utilizador), com o limite de saída. No Windows os nomes não distinguem maiúsculas.
    pub fn ambiente_de(base: impl IntoIterator<Item = (OsString, OsString)>, plataforma: Plataforma) -> Vec<(OsString, OsString)> {
        let proibida = |nome: &OsStr| {
            let n = nome.to_string_lossy();
            let n = if plataforma == Plataforma::Windows { n.to_ascii_uppercase() } else { n.into_owned() };
            // `CLAUDE_CODE_GIT_BASH_PATH` fica: é como o utilizador diz ao Claude Code onde está o Git Bash no Windows
            // (a mensagem de erro dele manda defini-la). Não é uma sessão nem uma chave.
            // (No Windows `n` já está em maiúsculas.)
            if n == "CLAUDE_CODE_GIT_BASH_PATH" {
                return false;
            }
            n.starts_with("CLAUDE") || n.starts_with("ANTHROPIC_")
        };
        let mut env: Vec<(OsString, OsString)> = base.into_iter().filter(|(k, _)| !proibida(k)).collect();
        if plataforma == Plataforma::Unix {
            // Como no Swift: as apps abertas pelo Finder não herdam o PATH da shell.
            let atual = env.iter().position(|(k, _)| k == "PATH");
            let antigo = atual.map(|i| env.remove(i).1.to_string_lossy().into_owned()).unwrap_or_else(|| "/usr/bin:/bin".to_string());
            env.push((OsString::from("PATH"), OsString::from(format!("/opt/homebrew/bin:/usr/local/bin:{antigo}"))));
        }
        env.push((OsString::from("CLAUDE_CODE_MAX_OUTPUT_TOKENS"), OsString::from("64000")));
        env
    }

    fn variaveis(&self) -> Vec<(OsString, OsString)> {
        let base = self.ambiente.clone().unwrap_or_else(|| std::env::vars_os().collect());
        Self::ambiente_de(base, Plataforma::atual())
    }

    /// Os argumentos de `claude -p`, os mesmos do Swift. O `--tools ""` leva o argumento vazio.
    pub fn argumentos(modelo: &str, esforco: Esforco, ficheiro_sistema: &Path) -> Vec<OsString> {
        let mut a: Vec<OsString> = ["-p", "--safe-mode", "--tools", "", "--no-session-persistence", "--model"]
            .into_iter()
            .map(OsString::from)
            .collect();
        a.push(modelo.into());
        a.push("--effort".into());
        a.push(esforco.como_texto().into());
        a.push("--system-prompt-file".into());
        a.push(ficheiro_sistema.as_os_str().to_os_string());
        a.extend(
            ["--input-format", "stream-json", "--output-format", "stream-json", "--include-partial-messages", "--verbose"]
                .into_iter()
                .map(OsString::from),
        );
        a
    }

    fn preparar(&self, args: &[OsString]) -> Command {
        let mut cmd = Lancamento::para(&self.executavel).comando(args);
        cmd.env_clear().envs(self.variaveis());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(crate::motor::CREATE_NO_WINDOW);
        }
        cmd
    }

    /// `claude --version`, ou `None` se não correr (ou não responder em 10 s).
    pub fn versao(&self) -> Option<String> {
        let mut cmd = self.preparar(&[OsString::from("--version")]);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        // A guarda é a primeira coisa depois do arranque: qualquer saída daqui para a frente mata o processo.
        let mut guarda = Guarda::nova(cmd.spawn().ok()?);
        let mut stdout = guarda.filho.as_mut()?.stdout.take()?;
        let lido: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let lido_fio = lido.clone();
        let leitor = thread::Builder::new()
            .name("recap-claude-versao".into())
            .spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n) = stdout.read(&mut buf) {
                    let mut l = lido_fio.lock().unwrap();
                    if n == 0 || l.len() >= 64 * 1024 {
                        return;
                    }
                    l.extend_from_slice(&buf[..n]);
                }
            })
            .ok()?;
        if !matches!(guarda.esperar_saida(Duration::from_secs(10), &AtomicBool::new(false)), Saida::Saiu(_)) {
            return None;
        }
        // O processo saiu (e, no Windows, o Job Object já matou o que ele lançou). Sem Job Object um descendente
        // podia segurar o pipe: dá-se um momento ao fim da leitura e abandona-se a thread, como o stderr em `gerar`.
        let limite = Instant::now() + Duration::from_millis(500);
        while !leitor.is_finished() && Instant::now() < limite {
            thread::sleep(Duration::from_millis(5));
        }
        let t = String::from_utf8_lossy(&lido.lock().unwrap()).trim().to_string();
        (!t.is_empty()).then_some(t)
    }

    /// Classifica o que o Claude Code disse quando falhou: sem sessão, limite da subscrição, modelo recusado ou
    /// outra coisa (de que se guardam os últimos 500 caracteres).
    pub fn classificar_erro(mensagem: &str, status: Option<i64>, reinicio: Option<DateTime<Utc>>) -> ErroClaude {
        let m = mensagem.trim();
        let baixa = m.to_lowercase();
        let tem = |ps: &[&str]| ps.iter().any(|p| baixa.contains(p));
        if status == Some(401) || tem(&["login", "not logged in", "invalid api key", "authenticat", "oauth"]) {
            return ErroClaude::SemSessao(m.to_string());
        }
        if status == Some(429) || tem(&["usage limit", "rate limit"]) {
            return ErroClaude::Limite { reinicia_em: reinicio };
        }
        if status == Some(404) || tem(&["selected model"]) {
            return ErroClaude::Modelo(m.to_string());
        }
        let n = m.chars().count();
        ErroClaude::Falhou(m.chars().skip(n.saturating_sub(500)).collect())
    }
}

// ---------------------------------------------------------------------------
// O processo e a pasta do pedido
// ---------------------------------------------------------------------------

/// A pasta de um pedido: apaga-se ao largar, aconteça o que acontecer.
struct PastaPedido {
    caminho: PathBuf,
}

impl PastaPedido {
    fn nova(base: &Path) -> Result<PastaPedido, ErroClaude> {
        static N: AtomicU64 = AtomicU64::new(0);
        let nome = format!("{PREFIXO_PASTA}{}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed), uuid::Uuid::new_v4().simple());
        let caminho = base.join(nome);
        PastaTemp::criar(&caminho).map_err(|e| ErroClaude::Falhou(format!("não consegui criar a pasta temporária do pedido: {e}")))?;
        Ok(PastaPedido { caminho })
    }
}

impl Drop for PastaPedido {
    fn drop(&mut self) {
        apagar_pasta(&self.caminho);
    }
}

/// Como acabou a espera pela saída do processo.
enum Saida {
    /// Saiu por si, com este código.
    Saiu(Option<i32>),
    /// Não saiu a tempo e foi morto.
    Morto,
    Cancelado,
}

/// O processo `claude`. Largá-lo mata-o (a ele e, no Windows, a tudo o que ele lançou: o Job Object).
struct Guarda {
    filho: Option<Child>,
    /// Já se sabe que saiu (e o código).
    codigo: Option<Option<i32>>,
    #[cfg(windows)]
    job: Option<crate::motor::job::Job>,
}

impl Guarda {
    fn nova(filho: Child) -> Guarda {
        #[cfg(windows)]
        let job = crate::motor::job::Job::com(&filho);
        Guarda {
            filho: Some(filho),
            codigo: None,
            #[cfg(windows)]
            job,
        }
    }

    fn fechar_job(&mut self) {
        #[cfg(windows)]
        {
            // Fechar o último handle do Job Object mata todos os processos dele, com os netos (que podiam ficar
            // com os pipes abertos e prender quem os lê ou escreve).
            self.job = None;
        }
    }

    /// Mata o processo (e a árvore, no Windows) e espera por ele até `ESPERA_MORTE`.
    fn matar(&mut self) {
        self.fechar_job();
        if let Some(f) = self.filho.take() {
            let _ = encerrar_com_limite(f, ESPERA_MORTE);
        }
    }

    /// O processo principal já saiu? Se sim, fecha-se logo o Job Object: o que ele deixou para trás morre.
    fn terminou(&mut self) -> bool {
        if self.codigo.is_some() {
            return true;
        }
        let Some(f) = self.filho.as_mut() else { return false };
        let codigo = match f.try_wait() {
            Ok(Some(estado)) => estado.code(),
            Ok(None) => return false,
            Err(_) => None,
        };
        self.filho = None;
        self.codigo = Some(codigo);
        self.fechar_job();
        true
    }

    /// Espera que o processo saia por si, olhando de 10 em 10 ms para `cancelado`; passado `limite` mata-o.
    fn esperar_saida(&mut self, limite: Duration, cancelado: &AtomicBool) -> Saida {
        let fim = Instant::now() + limite;
        loop {
            if self.terminou() {
                return Saida::Saiu(self.codigo.flatten());
            }
            if self.filho.is_none() {
                return Saida::Morto;
            }
            if cancelado.load(Ordering::SeqCst) {
                self.matar();
                return Saida::Cancelado;
            }
            if Instant::now() >= fim {
                self.matar();
                return Saida::Morto;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Guarda {
    fn drop(&mut self) {
        self.matar();
    }
}

enum Msg {
    Linha(String),
    Fim,
}

#[derive(Serialize)]
struct EntradaUtilizador<'a> {
    #[serde(rename = "type")]
    tipo: &'static str,
    message: Mensagem<'a>,
}

fn erro_ao_lancar(e: &std::io::Error) -> ErroClaude {
    if e.kind() == std::io::ErrorKind::NotFound {
        ErroClaude::NaoEncontrado
    } else {
        ErroClaude::Falhou(format!("não consegui lançar o Claude Code: {e}"))
    }
}

/// O que se leu da saída do processo.
struct Leitura {
    acumulador: AcumuladorStream,
    resultado: Option<Value>,
    uso_5h: Option<f64>,
    reinicio: Option<DateTime<Utc>>,
}

impl Claude for ClaudeCode {
    fn gerar(&self, p: &Pedido, ao_receber: &dyn Fn(Evento), cancelado: &AtomicBool) -> Result<Resposta, ErroClaude> {
        let cancelou = || cancelado.load(Ordering::SeqCst);
        if cancelou() {
            return Err(ErroClaude::Cancelado);
        }
        let base = self.pasta_temporaria.clone().unwrap_or_else(std::env::temp_dir);
        // Pastas que uma execução morta à força tenha deixado (têm o prompt dentro): mais de um dia.
        limpar_antigas_com_prefixo(&base, PREFIXO_PASTA, Duration::from_secs(24 * 3600));
        let pasta = PastaPedido::nova(&base)?;
        let ficheiro_sistema = pasta.caminho.join("sistema.md");
        fs::write(&ficheiro_sistema, &p.sistema).map_err(|e| ErroClaude::Falhou(format!("não consegui preparar o pedido: {e}")))?;

        let mut cmd = self.preparar(&Self::argumentos(&p.modelo, p.esforco, &ficheiro_sistema));
        // Pasta vazia: sem CLAUDE.md de nenhum projeto.
        cmd.current_dir(&pasta.caminho).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let filho = cmd.spawn().map_err(|e| erro_ao_lancar(&e))?;
        // Largar um `Child` não o mata: a guarda fica logo, para que qualquer erro daqui para a frente o mate.
        let mut guarda = Guarda::nova(filho);
        let (stdin, stdout, stderr) = {
            let f = guarda.filho.as_mut().expect("acabou de ser lançado");
            (
                f.stdin.take().expect("stdin pedido como pipe"),
                f.stdout.take().expect("stdout pedido como pipe"),
                f.stderr.take().expect("stderr pedido como pipe"),
            )
        };

        // O stdout e o stderr leem-se sempre, em threads à parte e até ao fim: o Claude Code sai logo a seguir à
        // última linha, e o que ainda não coubesse no pipe perdia-se (era a linha do resultado).
        let (tx, linhas) = mpsc::channel();
        thread::Builder::new()
            .name("recap-claude-saida".into())
            .spawn(move || {
                let mut leitor = BufReader::with_capacity(64 * 1024, stdout);
                while let Ok(Some(linha)) = ler_linha_truncada(&mut leitor, LIMITE_LINHA) {
                    if tx.send(Msg::Linha(linha)).is_err() {
                        return;
                    }
                }
                let _ = tx.send(Msg::Fim);
            })
            .map_err(|e| ErroClaude::Falhou(e.to_string()))?;
        let cauda: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let cauda_fio = cauda.clone();
        let fio_stderr = thread::Builder::new()
            .name("recap-claude-erros".into())
            .spawn(move || {
                let mut stderr = stderr;
                let mut buf = vec![0u8; 16 * 1024];
                loop {
                    match stderr.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => {
                            let mut c = cauda_fio.lock().unwrap();
                            c.extend_from_slice(&buf[..n]);
                            if c.len() > CAUDA_STDERR {
                                let excesso = c.len() - CAUDA_STDERR;
                                c.drain(..excesso);
                            }
                        }
                    }
                }
            })
            .map_err(|e| ErroClaude::Falhou(e.to_string()))?;

        // A mensagem pode ter dezenas de MB (PDFs em base64): escreve-se noutra thread, direto do serializador para o
        // pipe, enquanto esta lê a saída. A thread é dona dos blocos (uma cópia que se larga logo que a escrita
        // acaba) e não se espera por ela: se o processo nunca ler, ou um descendente segurar o pipe, `gerar` segue
        // depois da morte limitada do processo e a thread acaba quando o pipe se partir.
        let conteudo = p.conteudo.clone();
        thread::Builder::new()
            .name("recap-claude-entrada".into())
            .spawn(move || {
                let entrada = EntradaUtilizador { tipo: "user", message: Mensagem { role: "user", content: &conteudo } };
                let mut w = BufWriter::with_capacity(1 << 20, stdin);
                if serde_json::to_writer(&mut w, &entrada).is_ok() {
                    let _ = w.write_all(b"\n");
                }
                let _ = w.flush();
                // `stdin` fecha-se ao largar `w`: o claude sabe que a mensagem acabou.
            })
            .map_err(|e| ErroClaude::Falhou(e.to_string()))?;

        let lido = (|| -> Result<(Leitura, Option<Option<i32>>), ErroClaude> {
            let mut leitura = Leitura { acumulador: AcumuladorStream::default(), resultado: None, uso_5h: None, reinicio: None };
            let mut mensagens = 0;
            let mut lote = LoteDeTexto::novo();
            let mut resultado_em: Option<Instant> = None;
            let mut saiu_em: Option<Instant> = None;
            loop {
                if cancelou() {
                    guarda.matar();
                    // Com o resultado já cá, a resposta está completa e paga: devolve-se, e quem cancelou decide.
                    if leitura.resultado.is_some() {
                        break;
                    }
                    return Err(ErroClaude::Cancelado);
                }
                match linhas.recv_timeout(INTERVALO) {
                    Ok(Msg::Linha(linha)) => {
                        let Ok(obj) = serde_json::from_str::<Value>(&linha) else { continue };
                        match obj.get("type").and_then(Value::as_str) {
                            Some("stream_event") => {
                                let Some(evento) = obj.get("event") else { continue };
                                if evento.get("type").and_then(Value::as_str) == Some("message_start") {
                                    mensagens += 1;
                                    // Só esperamos uma mensagem; se o Claude Code repetir o pedido, recomeça o texto.
                                    if mensagens > 1 {
                                        leitura.acumulador = AcumuladorStream::default();
                                        lote = LoteDeTexto::novo();
                                        ao_receber(Evento::Recomecar);
                                    }
                                }
                                if let Some(novo) = leitura.acumulador.processar(evento) {
                                    if let Some(pronto) = lote.juntar(&novo) {
                                        ao_receber(Evento::Texto(pronto));
                                    }
                                }
                            }
                            Some("rate_limit_event") => {
                                let info = obj.get("rate_limit_info");
                                let janela = info.and_then(|i| i.get("unifiedWindows")).and_then(|w| w.get("five_hour"));
                                if let Some(u) = janela.and_then(|j| j.get("utilization")).and_then(Value::as_f64) {
                                    leitura.uso_5h = Some(u);
                                }
                                let r = janela.and_then(|j| j.get("resetsAt")).or_else(|| info.and_then(|i| i.get("resetsAt"))).and_then(Value::as_f64);
                                if let Some(r) = r {
                                    leitura.reinicio = DateTime::from_timestamp(r.floor() as i64, 0);
                                }
                            }
                            Some("result") => {
                                leitura.resultado = Some(obj);
                                resultado_em.get_or_insert_with(Instant::now);
                            }
                            _ => {}
                        }
                    }
                    Ok(Msg::Fim) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        // Numa pausa do stream o texto à espera não fica preso até ao pedaço seguinte.
                        if let Some(pronto) = lote.vencido() {
                            ao_receber(Evento::Texto(pronto));
                        }
                        if resultado_em.is_some_and(|t| t.elapsed() >= GRACA_DEPOIS_DO_RESULTADO) {
                            break;
                        }
                        // O processo saiu mas o stdout não fecha: um descendente segura o pipe. Dá-se um momento
                        // às últimas linhas e segue-se (no Windows o Job Object já os matou).
                        if saiu_em.is_none() && guarda.terminou() {
                            saiu_em = Some(Instant::now());
                        }
                        if saiu_em.is_some_and(|t| t.elapsed() >= GRACA_DEPOIS_DE_SAIR) {
                            break;
                        }
                    }
                }
            }
            if let Some(resto) = lote.esvaziar() {
                ao_receber(Evento::Texto(resto));
            }
            // A saída acabou: o processo sai já (ou mata-se, sem ficar à espera dele para sempre).
            let codigo = match guarda.esperar_saida(Duration::from_secs(5), cancelado) {
                Saida::Saiu(c) => Some(c),
                Saida::Morto => None,
                Saida::Cancelado if leitura.resultado.is_none() => return Err(ErroClaude::Cancelado),
                Saida::Cancelado => None,
            };
            Ok((leitura, codigo))
        })();
        // O processo já não existe (saiu ou foi morto): o stderr fecha-se e dá-se-lhe um momento a acabar de ler.
        drop(guarda);
        let (leitura, codigo) = lido?;
        let limite = Instant::now() + Duration::from_millis(500);
        while !fio_stderr.is_finished() && Instant::now() < limite {
            thread::sleep(Duration::from_millis(5));
        }
        if cancelou() && leitura.resultado.is_none() {
            return Err(ErroClaude::Cancelado);
        }

        let Some(resultado) = leitura.resultado else {
            // Terminou sem a linha `result`: nunca é um sucesso vazio, e o que o processo disse (o stderr) chega
            // ao utilizador (é aí que o Claude Code diz que falta o Git Bash, por exemplo).
            let stderr = String::from_utf8_lossy(&cauda.lock().unwrap()).trim().to_string();
            let m = if stderr.is_empty() {
                match codigo {
                    Some(Some(c)) => format!("terminou com o código {c}"),
                    _ => "terminou sem resultado".to_string(),
                }
            } else {
                stderr
            };
            return Err(Self::classificar_erro(&m, None, leitura.reinicio));
        };
        if resultado.get("is_error").and_then(Value::as_bool) == Some(true) {
            let m = resultado.get("result").and_then(Value::as_str).unwrap_or("erro desconhecido");
            let status = resultado.get("api_error_status").and_then(Value::as_i64);
            return Err(Self::classificar_erro(m, status, leitura.reinicio));
        }
        let final_ = leitura.acumulador.resultado()?;
        let uso = &final_.uso;
        let mut geracao = nova_geracao(&p.modelo, uso);
        geracao.input_tokens = uso.contagem.input + uso.contagem.cache_read + uso.contagem.cache_write;
        geracao.output_tokens = uso.contagem.output;
        geracao.truncada = final_.stop_reason.as_deref() == Some("max_tokens");
        geracao.motor = Some("claude-code".to_string());
        geracao.custo_equivalente_api = resultado.get("total_cost_usd").and_then(Value::as_f64);
        geracao.uso_subscricao_5h = leitura.uso_5h;
        Ok(Resposta { texto: final_.texto, geracao })
    }
}
