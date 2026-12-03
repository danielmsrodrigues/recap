//! A ligação ao Claude: o Claude Code (`claude -p`) contra um processo falso de verdade (`src/bin/claude_falso.rs`)
//! e a API REST contra um servidor local. Nunca se corre o `claude` verdadeiro nem se chama a API verdadeira.
//!
//! O comportamento do falso vem do sistema (`sistema.md`): palavras separadas por espaços.

use chrono::{Local, TimeZone, Utc};
use nucleo::claude::api::ClaudeApi;
use nucleo::claude::processo::{ClaudeCode, EntornoBusca, Lancamento, Plataforma};
use nucleo::claude::stream::{AcumuladorStream, LoteDeTexto};
use nucleo::claude::{Bloco, Claude, ErroClaude, Esforco, Evento, Pedido, Resposta};
use nucleo::precos::{ContagemTokens, Preco, TabelaPrecos, UsoTokens};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const FALSO: &str = env!("CARGO_BIN_EXE_claude_falso");

// ---------------------------------------------------------------------------
// Apoio
// ---------------------------------------------------------------------------

struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("recap-teste-claude-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pedido(sistema: &str) -> Pedido {
    Pedido {
        sistema: sistema.to_string(),
        conteudo: vec![Bloco::Texto("Escreve os apontamentos.".to_string())],
        modelo: "claude-sonnet-5-5".to_string(),
        esforco: Esforco::High,
        max_tokens: 64_000,
    }
}

/// Corre o pedido e junta os eventos. O texto é o que ficou depois do último `Recomecar`.
struct Corrida {
    resultado: Result<Resposta, ErroClaude>,
    eventos: Vec<Evento>,
}

impl Corrida {
    fn texto(&self) -> String {
        let mut t = String::new();
        for e in &self.eventos {
            match e {
                Evento::Texto(s) => t.push_str(s),
                Evento::Recomecar => t.clear(),
                Evento::Repetir { .. } => {}
            }
        }
        t
    }
}

fn correr(claude: &dyn Claude, p: &Pedido) -> Corrida {
    correr_com(claude, p, &AtomicBool::new(false), |_| {})
}

fn correr_com(claude: &dyn Claude, p: &Pedido, cancelado: &AtomicBool, ao_evento: impl Fn(&Evento)) -> Corrida {
    let eventos = RefCell::new(Vec::new());
    let resultado = claude.gerar(p, &|e| {
        ao_evento(&e);
        eventos.borrow_mut().push(e);
    }, cancelado);
    Corrida { resultado, eventos: eventos.into_inner() }
}

fn falso(base: &Path) -> ClaudeCode {
    ClaudeCode::nova(PathBuf::from(FALSO)).com_pasta_temporaria(base.to_path_buf())
}

fn esperar_ate(limite: Duration, mut condicao: impl FnMut() -> bool) -> bool {
    let fim = Instant::now() + limite;
    while Instant::now() < fim {
        if condicao() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    condicao()
}

fn vazia(p: &Path) -> bool {
    esperar_ate(Duration::from_secs(5), || fs::read_dir(p).map(|d| d.count() == 0).unwrap_or(true))
}

fn eventos_stream(linhas: &[&str]) -> (AcumuladorStream, String) {
    let mut acc = AcumuladorStream::default();
    let mut recebido = String::new();
    for l in linhas {
        if let Some(t) = acc.processar_json(l).unwrap() {
            recebido.push_str(&t);
        }
    }
    (acc, recebido)
}

const INICIO: &str = r#"{"type":"message_start","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":1200,"output_tokens":1}}}"#;

// ---------------------------------------------------------------------------
// O stream (AcumuladorStream), os mesmos casos do ClaudeTests.swift
// ---------------------------------------------------------------------------

#[test]
fn junta_texto_e_uso() {
    let (acc, recebido) = eventos_stream(&[
        INICIO,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"..."}}"#,
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
        r##"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"# Aula"}}"##,
        r#"{"type":"ping"}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":" 1"}}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn","stop_details":null},"usage":{"output_tokens":800}}"#,
        r#"{"type":"message_stop"}"#,
    ]);
    assert_eq!(recebido, "# Aula 1");
    let r = acc.resultado().unwrap();
    assert_eq!(r.texto, "# Aula 1");
    assert_eq!(r.uso.modelo.as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(r.uso.contagem, ContagemTokens { input: 1200, output: 800, cache_read: 0, cache_write: 0 });
    assert!(!r.houve_fallback);
}

#[test]
fn texto_no_inicio_do_bloco_conta() {
    let (acc, recebido) = eventos_stream(&[
        INICIO,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":"Já vem"}}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":3}}"#,
    ]);
    assert_eq!(recebido, "Já vem");
    assert_eq!(acc.resultado().unwrap().texto, "Já vem");
}

#[test]
fn recusa_vira_erro() {
    let (acc, _) = eventos_stream(&[
        r#"{"type":"message_start","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":10}}}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"refusal","stop_details":{"type":"refusal","category":"bio","explanation":"Declined."}},"usage":{"output_tokens":0}}"#,
    ]);
    assert_eq!(
        acc.resultado().unwrap_err(),
        ErroClaude::Recusa { categoria: Some("bio".into()), explicacao: Some("Declined.".into()) }
    );
}

#[test]
fn fallback_usa_modelo_servido_e_iteracoes() {
    let (acc, _) = eventos_stream(&[
        r#"{"type":"message_start","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":1000}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Olá"}}"#,
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"fallback","from":{"model":"claude-sonnet-5-5"},"to":{"model":"claude-sonnet-5"}}}"#,
        r#"{"type":"content_block_start","index":2,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":2,"delta":{"type":"text_delta","text":" mundo"}}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":300,"iterations":[{"type":"message","model":"claude-sonnet-5-5","input_tokens":1000,"output_tokens":100},{"type":"fallback_message","model":"claude-sonnet-5","input_tokens":1000,"output_tokens":200}]}}"#,
    ]);
    let r = acc.resultado().unwrap();
    assert_eq!(r.texto, "Olá mundo");
    assert!(r.houve_fallback);
    assert_eq!(r.uso.modelo.as_deref(), Some("claude-sonnet-5"));
    assert_eq!(r.uso.iteracoes.len(), 2);
    // 2000 x 2 USD + 300 x 10 USD por milhão
    let custo = TabelaPrecos::default().custo(&r.uso, "claude-sonnet-5-5");
    assert!((custo - 0.007).abs() < 1e-9, "custo {custo}");
}

#[test]
fn erro_no_stream() {
    let (acc, _) = eventos_stream(&[r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#]);
    let e = acc.resultado().unwrap_err();
    assert_eq!(e, ErroClaude::StreamInterrompido { tipo: Some("overloaded_error".into()), mensagem: Some("Overloaded".into()) });
    assert!(ErroClaude::StreamInterrompido { tipo: Some("overloaded_error".into()), mensagem: None }.repetivel());
}

#[test]
fn stream_sem_fim_e_interrompido() {
    let (acc, _) = eventos_stream(&[
        r#"{"type":"message_start","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":10}}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"meio"}}"#,
    ]);
    assert!(matches!(acc.resultado().unwrap_err(), ErroClaude::StreamInterrompido { .. }));
}

#[test]
fn json_estragado_no_stream_da_erro_de_json() {
    let mut acc = AcumuladorStream::default();
    let e = acc.processar_json("{isto não é json").unwrap_err();
    assert!(matches!(&e, ErroClaude::StreamInterrompido { tipo: Some(t), .. } if t == "json"), "{e:?}");
    assert!(!e.repetivel());
}

#[test]
fn resposta_vazia_e_erro() {
    let (acc, _) = eventos_stream(&[INICIO, r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":0}}"#]);
    assert_eq!(acc.resultado().unwrap_err(), ErroClaude::RespostaVazia);
}

#[test]
fn lote_de_texto_junta_e_so_entrega_passado_o_intervalo() {
    let t0 = Instant::now();
    let mut lote = LoteDeTexto::desde(t0);
    assert_eq!(lote.juntar_em("a", t0 + Duration::from_millis(10)), None);
    assert_eq!(lote.juntar_em("b", t0 + Duration::from_millis(50)), None);
    assert_eq!(lote.juntar_em("c", t0 + Duration::from_millis(90)), Some("abc".to_string()));
    // Contou a partir da entrega.
    assert_eq!(lote.juntar_em("d", t0 + Duration::from_millis(120)), None);
    assert_eq!(lote.esvaziar(), Some("d".to_string()));
    assert_eq!(lote.esvaziar(), None);
}

// ---------------------------------------------------------------------------
// Preços
// ---------------------------------------------------------------------------

#[test]
fn precos_por_prefixo_e_custo() {
    let t = TabelaPrecos::default();
    assert_eq!(t.preco("claude-sonnet-5-5").unwrap().entrada, 2.0);
    assert_eq!(t.preco("claude-sonnet-5-5-20260901").unwrap().entrada, 2.0);
    assert_eq!(t.preco("claude-sonnet-5").unwrap().leitura_cache, 0.20);
    assert_eq!(t.preco("claude-opus-5-5").unwrap().saida, 20.0);
    assert_eq!(t.preco("claude-fable-5-1").unwrap().escrita_cache, 12.5);
    assert_eq!(t.preco("claude-haiku-4-5").unwrap().saida, 5.0);
    assert!(t.preco("modelo-desconhecido").is_none());
    let uso = UsoTokens {
        modelo: Some("claude-sonnet-5-5".into()),
        contagem: ContagemTokens { input: 100_000, output: 10_000, cache_read: 0, cache_write: 0 },
        iteracoes: vec![],
    };
    assert!((t.custo(&uso, "claude-sonnet-5-5") - 0.3).abs() < 1e-9);
    let mut p = TabelaPrecos::default();
    p.personalizados.insert("claude-sonnet-5-5".into(), Preco { entrada: 1.0, saida: 1.0, escrita_cache: 1.0, leitura_cache: 1.0 });
    assert_eq!(p.preco("claude-sonnet-5-5").unwrap().saida, 1.0);
}

#[test]
fn custo_de_modelo_desconhecido_usa_o_do_pedido_ou_zero() {
    let t = TabelaPrecos::default();
    let uso = UsoTokens {
        modelo: Some("modelo-novo".into()),
        contagem: ContagemTokens { input: 1_000_000, output: 0, cache_read: 0, cache_write: 0 },
        iteracoes: vec![],
    };
    assert!((t.custo(&uso, "claude-sonnet-5-5") - 2.0).abs() < 1e-9);
    assert_eq!(t.custo(&uso, "outro-desconhecido"), 0.0);
}

#[test]
fn custo_formata_em_dolares_a_portuguesa() {
    assert_eq!(TabelaPrecos::formatar(0.0104), "0,010 US$");
    assert_eq!(TabelaPrecos::formatar(1.5), "1,50 US$");
}

// ---------------------------------------------------------------------------
// Erros
// ---------------------------------------------------------------------------

#[test]
fn repetiveis() {
    let http = |status| ErroClaude::Http { status, tipo: None, mensagem: None, retry_after: None };
    assert!(http(429).repetivel());
    assert!(http(529).repetivel());
    assert!(http(408).repetivel());
    assert!(!http(401).repetivel());
    assert!(!ErroClaude::Recusa { categoria: None, explicacao: None }.repetivel());
    assert!(ErroClaude::Rede("offline".into()).repetivel());
    assert!(!ErroClaude::Cancelado.repetivel());
}

#[test]
fn afeta_os_proximos_pedidos_como_no_swift() {
    let http = |status, tipo: Option<&str>, m: Option<&str>| ErroClaude::Http {
        status,
        tipo: tipo.map(String::from),
        mensagem: m.map(String::from),
        retry_after: None,
    };
    assert!(ErroClaude::SemChave.afeta_os_proximos_pedidos());
    assert!(http(401, None, None).afeta_os_proximos_pedidos());
    assert!(http(429, None, None).afeta_os_proximos_pedidos());
    assert!(http(400, Some("invalid_request_error"), Some("Your credit balance is too low")).afeta_os_proximos_pedidos());
    assert!(!http(500, None, None).afeta_os_proximos_pedidos());
    assert!(!ErroClaude::Rede("x".into()).afeta_os_proximos_pedidos());
    assert!(!ErroClaude::RespostaVazia.afeta_os_proximos_pedidos());
    // Claude Code: tudo menos "falhou".
    assert!(ErroClaude::NaoEncontrado.afeta_os_proximos_pedidos());
    assert!(ErroClaude::SemSessao("x".into()).afeta_os_proximos_pedidos());
    assert!(ErroClaude::Limite { reinicia_em: None }.afeta_os_proximos_pedidos());
    assert!(ErroClaude::Modelo("x".into()).afeta_os_proximos_pedidos());
    assert!(!ErroClaude::Falhou("x".into()).afeta_os_proximos_pedidos());
    assert!(!ErroClaude::Cancelado.afeta_os_proximos_pedidos());
}

#[test]
fn erros_do_claude_code() {
    let c = ClaudeCode::classificar_erro;
    assert_eq!(
        c("Invalid API key · Please run /login", None, None),
        ErroClaude::SemSessao("Invalid API key · Please run /login".into())
    );
    let reinicio = Utc.timestamp_opt(1_791_491_400, 0).single();
    assert_eq!(c("x", Some(429), reinicio), ErroClaude::Limite { reinicia_em: reinicio });
    assert_eq!(c("5-hour usage limit reached", None, None), ErroClaude::Limite { reinicia_em: None });
    assert_eq!(
        c("There's an issue with the selected model (y).", Some(404), None),
        ErroClaude::Modelo("There's an issue with the selected model (y).".into())
    );
    assert_eq!(c("boom", Some(500), None), ErroClaude::Falhou("boom".into()));
}

/// A mensagem real de uma sessão expirada não diz "login".
#[test]
fn sessao_expirada_e_sem_sessao() {
    let m = "Failed to authenticate: OAuth session expired and could not be refreshed";
    assert_eq!(ClaudeCode::classificar_erro(m, None, None), ErroClaude::SemSessao(m.into()));
}

#[test]
fn falhou_guarda_so_o_fim_de_uma_mensagem_enorme() {
    let m = format!("{}FIM", "á".repeat(2000));
    let ErroClaude::Falhou(t) = ClaudeCode::classificar_erro(&m, None, None) else { panic!() };
    assert_eq!(t.chars().count(), 500);
    assert!(t.ends_with("FIM"));
}

#[test]
fn mensagens_em_portugues_e_para_windows() {
    let sem = ErroClaude::SemSessao("detalhe".into()).to_string();
    assert!(sem.contains("terminal") && sem.contains("claude") && sem.contains("login") && sem.contains("detalhe"), "{sem}");
    assert!(!sem.contains("Terminal, corre"), "deve falar de um terminal, não do Terminal do Mac: {sem}");
    let nao = ErroClaude::NaoEncontrado.to_string();
    assert!(nao.contains("Definições"), "{nao}");
    assert!(ErroClaude::Falhou("sem bash".into()).to_string().ends_with("sem bash"));
    assert!(ErroClaude::Modelo("y".into()).to_string().contains("modelo"));
    let reinicio = Utc.timestamp_opt(1_791_491_400, 0).single();
    let hora = Local.timestamp_opt(1_791_491_400, 0).unwrap().format("%H:%M").to_string();
    let l = ErroClaude::Limite { reinicia_em: reinicio }.to_string();
    assert!(l.contains("limite") && l.contains(&hora), "{l} / {hora}");
    assert!(ErroClaude::Limite { reinicia_em: None }.to_string().contains("mais tarde"));
}

// ---------------------------------------------------------------------------
// Onde está o Claude Code
// ---------------------------------------------------------------------------

fn existentes(caminhos: &[&Path]) -> impl Fn(&Path) -> bool {
    let c: Vec<PathBuf> = caminhos.iter().map(|p| p.to_path_buf()).collect();
    move |p| c.iter().any(|x| x == p)
}

fn entorno_windows() -> (EntornoBusca, PathBuf, PathBuf, Vec<PathBuf>) {
    let casa = PathBuf::from("casa").join("Ana Sá");
    let appdata = casa.join("AppData").join("Roaming");
    let dirs = vec![PathBuf::from("ferramentas").join("um"), PathBuf::from("ferramentas").join("dois")];
    let entorno = EntornoBusca {
        casa: Some(casa.clone()),
        appdata: Some(appdata.clone()),
        path: Some(std::env::join_paths(&dirs).unwrap()),
    };
    (entorno, casa, appdata, dirs)
}

#[test]
fn procura_no_windows_pela_ordem_do_brief() {
    let (e, casa, appdata, dirs) = entorno_windows();
    let local = casa.join(".local").join("bin").join("claude.exe");
    let no_path_cmd = dirs[0].join("claude.cmd");
    let no_path_exe_2 = dirs[1].join("claude.exe");
    let npm = appdata.join("npm").join("claude.cmd");
    let w = Plataforma::Windows;

    // Tudo existe: ganha o caminho das Definições.
    let personalizado = PathBuf::from("meu").join("claude.exe");
    let tudo = existentes(&[&personalizado, &local, &no_path_cmd, &no_path_exe_2, &npm]);
    assert_eq!(ClaudeCode::localizar_com(personalizado.to_str().unwrap(), &e, w, &tudo), Some(personalizado.clone()));
    // Sem personalizado: .local\bin, depois o PATH, depois o npm.
    assert_eq!(ClaudeCode::localizar_com("", &e, w, &tudo), Some(local.clone()));
    let sem_local = existentes(&[&no_path_cmd, &no_path_exe_2, &npm]);
    // O PATH percorre-se pela ordem das pastas; numa pasta o .exe vem antes do .cmd.
    assert_eq!(ClaudeCode::localizar_com("", &e, w, &sem_local), Some(no_path_cmd.clone()));
    let so_segunda = existentes(&[&no_path_exe_2, &npm]);
    assert_eq!(ClaudeCode::localizar_com("", &e, w, &so_segunda), Some(no_path_exe_2.clone()));
    let mesma_pasta = existentes(&[&dirs[0].join("claude.cmd"), &dirs[0].join("claude.exe")]);
    assert_eq!(ClaudeCode::localizar_com("", &e, w, &mesma_pasta), Some(dirs[0].join("claude.exe")));
    assert_eq!(ClaudeCode::localizar_com("", &e, w, &existentes(&[&npm])), Some(npm.clone()));
    assert_eq!(ClaudeCode::localizar_com("", &e, w, &existentes(&[])), None);
}

#[test]
fn caminho_personalizado_que_nao_existe_nao_cai_noutro() {
    let (e, casa, ..) = entorno_windows();
    let local = casa.join(".local").join("bin").join("claude.exe");
    let existe = existentes(&[&local]);
    assert_eq!(ClaudeCode::localizar_com("nao-existe.exe", &e, Plataforma::Windows, &existe), None);
}

#[test]
fn procura_no_mac_usa_os_candidatos_do_swift() {
    let casa = PathBuf::from("casa").join("ana");
    let e = EntornoBusca { casa: Some(casa.clone()), appdata: None, path: None };
    let homebrew = PathBuf::from("/opt/homebrew/bin/claude");
    let local = casa.join(".local/bin/claude");
    let npm = casa.join(".npm-global/bin/claude");
    let u = Plataforma::Unix;
    assert_eq!(ClaudeCode::localizar_com("", &e, u, &existentes(&[&local, &npm, &homebrew])), Some(homebrew));
    assert_eq!(ClaudeCode::localizar_com("", &e, u, &existentes(&[&npm, &local])), Some(local));
    assert_eq!(ClaudeCode::localizar_com("", &e, u, &existentes(&[&npm])), Some(npm));
    // O til de um caminho personalizado.
    let meu = casa.join("bin").join("claude");
    assert_eq!(ClaudeCode::localizar_com("~/bin/claude", &e, u, &existentes(&[&meu])), Some(meu));
    assert_eq!(ClaudeCode::localizar_com("", &e, u, &existentes(&[])), None);
}

const SHIM_NPM: &str = r#"@ECHO off
GOTO start
:find_dp0
SET dp0=%~dp0
EXIT /b
:start
SETLOCAL
CALL :find_dp0

IF EXIST "%dp0%\node.exe" (
  SET "_prog=%dp0%\node.exe"
) ELSE (
  SET "_prog=node"
  SET PATHEXT=%PATHEXT:;.JS;=;%
)

endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\node_modules\@anthropic-ai\claude-code\cli.js" %*
"#;

#[test]
fn o_shim_do_npm_resolve_se_para_o_script_de_node() {
    let pasta = PathBuf::from("npm");
    let cmd = pasta.join("claude.cmd");
    let node_ao_lado = pasta.join("node.exe");
    let script = pasta.join("node_modules").join("@anthropic-ai").join("claude-code").join("cli.js");
    // node.exe ao lado do shim.
    let l = Lancamento::de_shim(&cmd, SHIM_NPM, &existentes(&[&node_ao_lado]), &[]);
    assert_eq!(l, Lancamento::Node { node: node_ao_lado.clone(), script: script.clone() });
    // Sem node ao lado: o do PATH.
    let node_path = PathBuf::from("programas").join("nodejs").join(if cfg!(windows) { "node.exe" } else { "node" });
    let l = Lancamento::de_shim(&cmd, SHIM_NPM, &existentes(&[&node_path]), &[PathBuf::from("programas").join("nodejs")]);
    assert_eq!(l, Lancamento::Node { node: node_path, script });
    // Sem node em lado nenhum: o próprio .cmd (com o escape do Rust).
    assert_eq!(Lancamento::de_shim(&cmd, SHIM_NPM, &existentes(&[]), &[]), Lancamento::Shim(cmd));
}

#[test]
fn o_shim_para_um_exe_nativo_corre_o_exe() {
    let cmd = PathBuf::from("npm").join("claude.cmd");
    let shim = "@ECHO off\r\nSET dp0=%~dp0\r\n\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n";
    let exe = PathBuf::from("npm").join("node_modules").join("@anthropic-ai").join("claude-code").join("bin").join("claude.exe");
    assert_eq!(Lancamento::de_shim(&cmd, shim, &existentes(&[&exe]), &[]), Lancamento::Direto(exe));
}

#[test]
fn um_shim_que_nao_se_percebe_fica_como_esta() {
    let cmd = PathBuf::from("npm").join("claude.cmd");
    assert_eq!(Lancamento::de_shim(&cmd, "@echo off\r\nstart outra-coisa %*", &existentes(&[]), &[]), Lancamento::Shim(cmd.clone()));
    assert_eq!(Lancamento::de_shim(&cmd, "", &existentes(&[]), &[]), Lancamento::Shim(cmd));
}

#[test]
fn um_exe_corre_direto() {
    let exe = PathBuf::from("a").join("claude.exe");
    assert_eq!(Lancamento::para(&exe), Lancamento::Direto(exe));
}

// ---------------------------------------------------------------------------
// O ambiente e os argumentos
// ---------------------------------------------------------------------------

fn os(k: &str, v: &str) -> (OsString, OsString) {
    (OsString::from(k), OsString::from(v))
}

fn procurar(env: &[(OsString, OsString)], k: &str) -> Option<String> {
    env.iter().find(|(c, _)| c == k).map(|(_, v)| v.to_string_lossy().into_owned())
}

#[test]
fn ambiente_sem_variaveis_de_sessao_nem_chaves() {
    let base = vec![
        os("CLAUDECODE", "1"),
        os("CLAUDE_CODE_ENTRYPOINT", "cli"),
        os("ANTHROPIC_API_KEY", "sk-ant-x"),
        os("ANTHROPIC_BASE_URL", "http://x"),
        os("PATH", "um:dois"),
        os("HOME", "/casa"),
        os("SystemRoot", "C:\\Windows"),
        os("MEU_CLAUDE", "fica"),
    ];
    let env = ClaudeCode::ambiente_de(base.clone(), Plataforma::Unix);
    let proibida = |k: &OsString| {
        let k = k.to_string_lossy();
        (k.starts_with("CLAUDE") && k != "CLAUDE_CODE_MAX_OUTPUT_TOKENS") || k.starts_with("ANTHROPIC_")
    };
    assert!(!env.iter().any(|(k, _)| proibida(k)));
    assert_eq!(procurar(&env, "CLAUDE_CODE_MAX_OUTPUT_TOKENS").as_deref(), Some("64000"));
    assert_eq!(procurar(&env, "HOME").as_deref(), Some("/casa"));
    assert_eq!(procurar(&env, "MEU_CLAUDE").as_deref(), Some("fica"));
    // No Mac o PATH leva à frente os sítios do Homebrew, como no Swift.
    assert!(procurar(&env, "PATH").unwrap().starts_with("/opt/homebrew/bin:/usr/local/bin:"));

    // No Windows os nomes não distinguem maiúsculas, e o PATH fica como está.
    let w = ClaudeCode::ambiente_de(
        vec![os("claudecode", "1"), os("Anthropic_Api_Key", "k"), os("Path", "C:\\bin"), os("SystemRoot", "C:\\Windows")],
        Plataforma::Windows,
    );
    assert_eq!(w.len(), 3, "{w:?}");
    assert!(!w.iter().any(|(k, _)| k == "claudecode"));
    assert_eq!(procurar(&w, "Path").as_deref(), Some("C:\\bin"));
    assert_eq!(procurar(&w, "SystemRoot").as_deref(), Some("C:\\Windows"));
    assert_eq!(procurar(&w, "CLAUDE_CODE_MAX_OUTPUT_TOKENS").as_deref(), Some("64000"));
}

#[test]
fn argumentos_como_no_swift() {
    let a = ClaudeCode::argumentos("claude-sonnet-5-5", Esforco::Xhigh, Path::new("C:\\Users\\Ana Sá\\sistema.md"));
    let a: Vec<String> = a.iter().map(|s| s.to_string_lossy().into_owned()).collect();
    assert_eq!(
        a,
        [
            "-p",
            "--safe-mode",
            "--tools",
            "",
            "--no-session-persistence",
            "--model",
            "claude-sonnet-5-5",
            "--effort",
            "xhigh",
            "--system-prompt-file",
            "C:\\Users\\Ana Sá\\sistema.md",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--include-partial-messages",
            "--verbose",
        ]
    );
}

#[test]
fn esforco_tem_os_nomes_do_swift() {
    let nomes: Vec<(&str, &str)> = [Esforco::Low, Esforco::Medium, Esforco::High, Esforco::Xhigh, Esforco::Max]
        .iter()
        .map(|e| (e.como_texto(), e.nome()))
        .collect();
    assert_eq!(nomes, [("low", "Baixo"), ("medium", "Médio"), ("high", "Alto"), ("xhigh", "Muito alto"), ("max", "Máximo")]);
    assert_eq!(Esforco::default(), Esforco::High);
    assert_eq!(Esforco::de_texto("xhigh"), Some(Esforco::Xhigh));
    assert_eq!(Esforco::de_texto("enorme"), None);
}

// ---------------------------------------------------------------------------
// O Claude Code contra o processo falso
// ---------------------------------------------------------------------------

#[test]
fn claude_code_entrega_o_texto_e_a_geracao() {
    let base = Pasta::nova();
    let c = correr(&falso(&base.0), &pedido("texto=Olá_mundo"));
    let r = c.resultado.as_ref().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.texto, "Olá mundo");
    assert_eq!(c.texto(), "Olá mundo");
    assert!(!c.eventos.is_empty() && c.eventos.iter().all(|e| matches!(e, Evento::Texto(_))), "{:?}", c.eventos);
    let g = &r.geracao;
    assert_eq!(g.motor.as_deref(), Some("claude-code"));
    assert_eq!(g.modelo_pedido, "claude-sonnet-5-5");
    assert_eq!(g.modelo_servido, "claude-falso-1");
    // Como no Swift: a entrada inclui a cache lida e escrita.
    assert_eq!(g.input_tokens, 100 + 4000 + 50);
    assert_eq!(g.output_tokens, 77);
    assert_eq!(g.cache_read_tokens, 4000);
    assert_eq!(g.cache_write_tokens, 50);
    assert_eq!(g.custo_usd, 0.0);
    assert_eq!(g.custo_equivalente_api, Some(0.0421));
    assert_eq!(g.uso_subscricao_5h, Some(0.23));
    assert!(!g.truncada);
    assert!(vazia(&base.0));
}

#[test]
fn claude_code_trunca_com_max_tokens() {
    let base = Pasta::nova();
    let c = correr(&falso(&base.0), &pedido("trunca"));
    assert!(c.resultado.unwrap().geracao.truncada);
}

#[test]
fn o_processo_recebe_os_argumentos_o_ambiente_e_a_pasta_vazia() {
    let base = Pasta::nova();
    let ambiente = vec![
        os("CLAUDECODE", "1"),
        os("ANTHROPIC_API_KEY", "sk-ant-nao-deve-chegar"),
        os("CLAUDE_CODE_OAUTH_TOKEN", "t"),
        os("PATH", &std::env::var("PATH").unwrap_or_default()),
        os("FICA", "sim"),
    ];
    let cc = falso(&base.0).com_ambiente(ambiente);
    let mut p = pedido("eco");
    p.esforco = Esforco::Medium;
    p.conteudo = vec![
        Bloco::Texto("Olá \"mundo\"\n2.ª linha".into()),
        Bloco::Imagem { tipo: "image/jpeg".into(), base64: "AAEC".into() },
        Bloco::Pdf { base64: "JVBERg==".into() },
    ];
    let c = correr(&cc, &p);
    let eco: Value = serde_json::from_str(&c.resultado.unwrap().texto).unwrap();

    let args: Vec<&str> = eco["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
    assert_eq!(&args[..9], ["-p", "--safe-mode", "--tools", "", "--no-session-persistence", "--model", "claude-sonnet-5-5", "--effort", "medium"]);
    assert_eq!(args[9], "--system-prompt-file");
    assert!(args[10].ends_with("sistema.md"));
    assert_eq!(&args[11..], ["--input-format", "stream-json", "--output-format", "stream-json", "--include-partial-messages", "--verbose"]);

    // A pasta de trabalho é a do pedido, vazia a não ser pelo sistema.md, e o sistema.md tem o texto do sistema.
    let cwd = Path::new(eco["cwd"].as_str().unwrap());
    assert!(cwd.starts_with(&base.0) || fs::canonicalize(&base.0).map(|b| cwd.starts_with(b)).unwrap_or(false), "{cwd:?}");
    assert_eq!(eco["ficheiros"], json!(["sistema.md"]));
    assert_eq!(eco["sistema"], "eco");
    assert_eq!(Path::new(args[10]).file_name().unwrap(), "sistema.md");

    // Ambiente: sem CLAUDE* nem ANTHROPIC_*, com o limite de saída e o resto.
    let env = eco["env"].as_object().unwrap();
    assert!(!env.keys().any(|k| k.starts_with("CLAUDE") && k != "CLAUDE_CODE_MAX_OUTPUT_TOKENS" || k.starts_with("ANTHROPIC_")), "{env:?}");
    assert_eq!(env["CLAUDE_CODE_MAX_OUTPUT_TOKENS"], "64000");
    assert_eq!(env["FICA"], "sim");

    // A mensagem do utilizador: uma linha de stream-json com os blocos da API.
    assert_eq!(eco["linhas_de_entrada"], 1);
    assert_eq!(
        eco["entrada"],
        json!({"type":"user","message":{"role":"user","content":[
            {"type":"text","text":"Olá \"mundo\"\n2.ª linha"},
            {"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":"AAEC"}},
            {"type":"document","source":{"type":"base64","media_type":"application/pdf","data":"JVBERg=="}},
        ]}})
    );
    assert!(vazia(&base.0), "a pasta do pedido ficou");
}

#[test]
fn a_pasta_de_pedido_com_espacos_e_acentos_chega_ao_processo() {
    let base = Pasta::nova();
    let com_espacos = base.0.join("Pasta Sá com espaços");
    fs::create_dir_all(&com_espacos).unwrap();
    let c = correr(&falso(&com_espacos), &pedido("eco"));
    let eco: Value = serde_json::from_str(&c.resultado.unwrap().texto).unwrap();
    assert_eq!(eco["sistema"], "eco");
    assert!(eco["args"][10].as_str().unwrap().contains("Pasta Sá com espaços"));
    assert!(vazia(&com_espacos));
}

#[test]
fn claude_code_recomeca_se_a_mensagem_recomeca() {
    let base = Pasta::nova();
    let c = correr(&falso(&base.0), &pedido("recomeca texto=Certo"));
    assert_eq!(c.resultado.as_ref().unwrap().texto, "Certo");
    assert_eq!(c.eventos.iter().filter(|e| **e == Evento::Recomecar).count(), 1);
    assert_eq!(c.texto(), "Certo");
    let i = c.eventos.iter().position(|e| *e == Evento::Recomecar).unwrap();
    assert!(c.eventos[..i].iter().any(|e| matches!(e, Evento::Texto(t) if t.contains("descartado"))), "{:?}", c.eventos);
}

#[test]
fn processo_sem_result_e_erro_com_o_stderr() {
    let base = Pasta::nova();
    let c = correr(&falso(&base.0), &pedido("sem_result"));
    assert_eq!(c.resultado.unwrap_err(), ErroClaude::Falhou("o falso explodiu".into()));
    assert!(vazia(&base.0));
}

#[test]
fn processo_sem_result_nem_stderr_diz_o_codigo() {
    let base = Pasta::nova();
    let c = correr(&falso(&base.0), &pedido("sem_result_calado"));
    assert_eq!(c.resultado.unwrap_err(), ErroClaude::Falhou("terminou com o código 0".into()));
}

#[test]
fn o_stderr_do_arranque_chega_ao_utilizador() {
    // O Claude Code no Windows precisa do Git Bash: diz-o no stderr e sai sem resultado.
    let base = Pasta::nova();
    let c = correr(&falso(&base.0), &pedido("arranque_falha"));
    let ErroClaude::Falhou(m) = c.resultado.unwrap_err() else { panic!("devia ser Falhou") };
    assert!(m.contains("requires git-bash") && m.contains("bash.exe"), "{m}");
}

#[test]
fn texto_parcial_antes_de_morrer_nao_e_sucesso() {
    let base = Pasta::nova();
    let c = correr(&falso(&base.0), &pedido("morre_a_meio"));
    assert!(matches!(c.resultado, Err(ErroClaude::Falhou(_))), "{:?}", c.resultado);
}

#[test]
fn limite_da_subscricao_traz_a_hora_do_reinicio() {
    let base = Pasta::nova();
    let c = correr(&falso(&base.0), &pedido("erro_429"));
    assert_eq!(c.resultado.unwrap_err(), ErroClaude::Limite { reinicia_em: Utc.timestamp_opt(1_791_491_400, 0).single() });
}

#[test]
fn sem_sessao_e_modelo_recusado() {
    let base = Pasta::nova();
    let e = correr(&falso(&base.0), &pedido("erro_login")).resultado.unwrap_err();
    assert_eq!(e, ErroClaude::SemSessao("Invalid API key · Please run /login".into()));
    assert!(e.afeta_os_proximos_pedidos());
    let e = correr(&falso(&base.0), &pedido("erro_modelo")).resultado.unwrap_err();
    assert!(matches!(e, ErroClaude::Modelo(_)), "{e:?}");
}

#[test]
fn recusa_do_modelo_no_claude_code() {
    let base = Pasta::nova();
    let e = correr(&falso(&base.0), &pedido("recusa")).resultado.unwrap_err();
    assert_eq!(e, ErroClaude::Recusa { categoria: Some("bio".into()), explicacao: Some("Declined.".into()) });
}

#[test]
fn linhas_gigantes_chegam_inteiras_mesmo_a_ultima_sem_quebra() {
    let base = Pasta::nova();
    let c = correr(&falso(&base.0), &pedido("linhas_grandes ruido"));
    let r = c.resultado.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.texto.chars().count(), 300_000);
    assert!(r.texto.chars().all(|c| c == 'á'));
}

#[test]
fn entrada_enorme_e_saida_enorme_ao_mesmo_tempo_nao_bloqueiam() {
    // O falso enche o stdout e o stderr antes de ler a entrada: se a entrada se escrevesse em linha com a
    // leitura da saída, ficava tudo parado.
    let base = Pasta::nova();
    let mut p = pedido("saida_grande");
    p.conteudo = vec![Bloco::Pdf { base64: "A".repeat(24 * 1024 * 1024) }];
    let t0 = Instant::now();
    let c = correr(&falso(&base.0), &p);
    let eco = c.resultado.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(eco.texto, format!("{}", 24 * 1024 * 1024));
    assert!(t0.elapsed() < Duration::from_secs(60));
}

#[test]
fn executavel_que_nao_existe_e_nao_encontrado() {
    let base = Pasta::nova();
    let cc = ClaudeCode::nova(base.0.join("nao-existe").join("claude.exe")).com_pasta_temporaria(base.0.clone());
    let e = correr(&cc, &pedido("x")).resultado.unwrap_err();
    assert_eq!(e, ErroClaude::NaoEncontrado);
    assert!(vazia(&base.0));
}

#[test]
fn cancelar_mata_o_processo_e_apaga_a_pasta() {
    let base = Pasta::nova();
    let aux = Pasta::nova();
    let batimento = aux.0.join("batimento");
    let cancelado = AtomicBool::new(false);
    let t0 = Instant::now();
    let c = correr_com(
        &falso(&base.0),
        &pedido(&format!("lento batimento={}", batimento.display())),
        &cancelado,
        // Cancela assim que chega o primeiro texto: o processo está a meio da resposta.
        |e| {
            if matches!(e, Evento::Texto(_)) {
                cancelado.store(true, Ordering::SeqCst);
            }
        },
    );
    assert_eq!(c.resultado.unwrap_err(), ErroClaude::Cancelado);
    assert!(t0.elapsed() < Duration::from_secs(10), "demorou {:?}", t0.elapsed());
    assert!(vazia(&base.0), "a pasta do pedido ficou");
    // O processo morreu: o batimento (um byte de 20 em 20 ms, acrescentado) pára de crescer. Espera-se por cada
    // condição, sem depender de que a máquina esteja desocupada.
    let tamanho = || fs::metadata(&batimento).map(|m| m.len()).unwrap_or(0);
    assert!(esperar_ate(Duration::from_secs(10), || tamanho() > 0), "o falso nunca chegou a bater");
    let parou = esperar_ate(Duration::from_secs(10), || {
        let a = tamanho();
        thread::sleep(Duration::from_millis(300));
        a == tamanho()
    });
    assert!(parou, "o processo continua vivo depois de cancelar");
}

#[test]
fn cancelar_antes_de_comecar_nao_lanca_nada() {
    let base = Pasta::nova();
    let c = correr_com(&falso(&base.0), &pedido("x"), &AtomicBool::new(true), |_| {});
    assert_eq!(c.resultado.unwrap_err(), ErroClaude::Cancelado);
    assert!(vazia(&base.0));
}

#[test]
fn versao_do_claude_code() {
    let cc = ClaudeCode::nova(PathBuf::from(FALSO));
    assert_eq!(cc.versao().as_deref(), Some("9.9.9 (Claude Code falso)"));
    assert_eq!(ClaudeCode::nova(PathBuf::from("nao-existe")).versao(), None);
}

// ---------------------------------------------------------------------------
// A API contra um servidor local
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct PedidoHttp {
    linha: String,
    cabecalhos: HashMap<String, String>,
    corpo: String,
}

enum Resp {
    /// Resposta completa e a ligação fecha.
    Http { estado: u16, cabecalhos: Vec<(&'static str, String)>, corpo: String },
    /// 200 com este corpo SSE e a ligação fecha (o fim do corpo).
    Sse(String),
    /// 200 com este SSE e fica à espera, sem fechar nem mais nada.
    SseEParado(String),
    /// Recebe o pedido, espera tantos ms e responde com este SSE.
    Atrasada(u64, String),
    /// Recebe o pedido e nunca responde.
    Muda,
}

struct Servidor {
    base: String,
    pedidos: Arc<Mutex<Vec<PedidoHttp>>>,
    parar: Arc<AtomicBool>,
}

impl Drop for Servidor {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::SeqCst);
    }
}

impl Servidor {
    fn pedidos(&self) -> Vec<PedidoHttp> {
        self.pedidos.lock().unwrap().clone()
    }
}

fn ler_pedido(s: &mut TcpStream) -> Option<PedidoHttp> {
    let mut dados = Vec::new();
    let mut buf = [0u8; 8192];
    let fim_cab = loop {
        let n = s.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        dados.extend_from_slice(&buf[..n]);
        if let Some(i) = dados.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let cab = String::from_utf8_lossy(&dados[..fim_cab]).into_owned();
    let mut linhas = cab.split("\r\n");
    let linha = linhas.next()?.to_string();
    let cabecalhos: HashMap<String, String> = linhas
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
        .collect();
    let tamanho: usize = cabecalhos.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    while dados.len() < fim_cab + tamanho {
        let n = s.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        dados.extend_from_slice(&buf[..n]);
    }
    let corpo = String::from_utf8_lossy(&dados[fim_cab..]).into_owned();
    Some(PedidoHttp { linha, cabecalhos, corpo })
}

fn servidor(roteiro: Vec<Resp>) -> Servidor {
    let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1/", ouvinte.local_addr().unwrap());
    let pedidos = Arc::new(Mutex::new(Vec::new()));
    let parar = Arc::new(AtomicBool::new(false));
    let roteiro = Arc::new(Mutex::new(roteiro.into_iter().map(Some).collect::<Vec<_>>()));
    let (p2, parar2) = (pedidos.clone(), parar.clone());
    thread::spawn(move || {
        let mut n = 0usize;
        for ligacao in ouvinte.incoming() {
            let Ok(mut s) = ligacao else { continue };
            let i = n;
            n += 1;
            let (p3, parar3, roteiro) = (p2.clone(), parar2.clone(), roteiro.clone());
            thread::spawn(move || {
                let Some(p) = ler_pedido(&mut s) else { return };
                p3.lock().unwrap().push(p);
                let r = {
                    let mut r = roteiro.lock().unwrap();
                    let i = i.min(r.len() - 1);
                    // A última resposta repete-se; as outras gastam-se.
                    if i + 1 == r.len() {
                        match r[i].as_ref().unwrap() {
                            Resp::Http { estado, cabecalhos, corpo } => Resp::Http { estado: *estado, cabecalhos: cabecalhos.clone(), corpo: corpo.clone() },
                            Resp::Sse(c) => Resp::Sse(c.clone()),
                            Resp::SseEParado(c) => Resp::SseEParado(c.clone()),
                            Resp::Atrasada(ms, c) => Resp::Atrasada(*ms, c.clone()),
                            Resp::Muda => Resp::Muda,
                        }
                    } else {
                        r[i].take().unwrap()
                    }
                };
                let cabeca = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
                match r {
                    Resp::Http { estado, cabecalhos, corpo } => {
                        let mut t = format!("HTTP/1.1 {estado} X\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n", corpo.len());
                        for (k, v) in cabecalhos {
                            t.push_str(&format!("{k}: {v}\r\n"));
                        }
                        t.push_str("\r\n");
                        t.push_str(&corpo);
                        let _ = s.write_all(t.as_bytes());
                    }
                    Resp::Sse(corpo) => {
                        let _ = s.write_all(format!("{cabeca}{corpo}").as_bytes());
                    }
                    Resp::SseEParado(corpo) => {
                        let _ = s.write_all(format!("{cabeca}{corpo}").as_bytes());
                        let _ = s.flush();
                        while !parar3.load(Ordering::SeqCst) {
                            thread::sleep(Duration::from_millis(20));
                        }
                    }
                    Resp::Atrasada(ms, corpo) => {
                        thread::sleep(Duration::from_millis(ms));
                        let _ = s.write_all(format!("{cabeca}{corpo}").as_bytes());
                    }
                    Resp::Muda => {
                        while !parar3.load(Ordering::SeqCst) {
                            thread::sleep(Duration::from_millis(20));
                        }
                    }
                }
            });
        }
    });
    Servidor { base, pedidos, parar }
}

fn sse(eventos: &[&str]) -> String {
    eventos
        .iter()
        .map(|e| {
            let tipo = serde_json::from_str::<Value>(e).unwrap()["type"].as_str().unwrap().to_string();
            format!("event: {tipo}\ndata: {e}\n\n")
        })
        .collect()
}

fn sse_normal() -> String {
    sse(&[
        INICIO,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r##"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"# Aula"}}"##,
        r#"{"type":"ping"}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":" 1"}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn","stop_details":null},"usage":{"output_tokens":800}}"#,
        r#"{"type":"message_stop"}"#,
    ])
}

const CHAVE: &str = "sk-ant-segredo-123";

fn api(s: &Servidor) -> ClaudeApi {
    ClaudeApi::nova(CHAVE.to_string()).com_base(&s.base).com_escala_de_espera(0.0)
}

fn http_erro(estado: u16, cabecalhos: Vec<(&'static str, String)>, tipo: &str, mensagem: &str) -> Resp {
    Resp::Http { estado, cabecalhos, corpo: json!({"type":"error","error":{"type":tipo,"message":mensagem}}).to_string() }
}

#[test]
fn api_envia_o_pedido_como_o_swift() {
    let s = servidor(vec![Resp::Sse(sse_normal())]);
    let mut p = pedido("SISTEMA");
    p.conteudo = vec![
        Bloco::Texto("[00:00] Hola".into()),
        Bloco::Imagem { tipo: "image/jpeg".into(), base64: "AAEC".into() },
        Bloco::Pdf { base64: "JVBERg==".into() },
    ];
    let c = correr(&api(&s), &p);
    let r = c.resultado.as_ref().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.texto, "# Aula 1");
    assert_eq!(c.texto(), "# Aula 1");

    let pedidos = s.pedidos();
    assert_eq!(pedidos.len(), 1);
    let h = &pedidos[0];
    assert_eq!(h.linha, "POST /v1/messages HTTP/1.1");
    assert_eq!(h.cabecalhos["x-api-key"], CHAVE);
    assert_eq!(h.cabecalhos["anthropic-version"], "2023-06-01");
    assert_eq!(h.cabecalhos["content-type"], "application/json");
    assert_eq!(h.cabecalhos["anthropic-beta"], "server-side-fallback-2026-07-01");
    let corpo: Value = serde_json::from_str(&h.corpo).unwrap();
    assert_eq!(
        corpo,
        json!({
            "model": "claude-sonnet-5-5",
            "system": "SISTEMA",
            "messages": [{"role":"user","content":[
                {"type":"text","text":"[00:00] Hola"},
                {"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":"AAEC"}},
                {"type":"document","source":{"type":"base64","media_type":"application/pdf","data":"JVBERg=="}},
            ]}],
            "max_tokens": 64000,
            "output_config": {"effort": "high"},
            "fallbacks": "default",
            "stream": true,
        })
    );
}

#[test]
fn api_preenche_a_geracao_e_o_custo() {
    let s = servidor(vec![Resp::Sse(sse_normal())]);
    let g = correr(&api(&s), &pedido("x")).resultado.unwrap().geracao;
    assert_eq!(g.modelo_pedido, "claude-sonnet-5-5");
    assert_eq!(g.modelo_servido, "claude-sonnet-5-5");
    assert_eq!(g.input_tokens, 1200);
    assert_eq!(g.output_tokens, 800);
    assert_eq!(g.cache_read_tokens, 0);
    assert!((g.custo_usd - 0.0104).abs() < 1e-9, "{}", g.custo_usd);
    assert_eq!(g.motor, None);
    assert_eq!(g.custo_equivalente_api, None);
    assert_eq!(g.uso_subscricao_5h, None);
    assert!(!g.truncada);
}

#[test]
fn api_com_fallback_soma_as_iteracoes() {
    let corpo = sse(&[
        r#"{"type":"message_start","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":1000}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Olá"}}"#,
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"fallback","from":{"model":"claude-sonnet-5-5"},"to":{"model":"claude-sonnet-5"}}}"#,
        r#"{"type":"content_block_start","index":2,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":2,"delta":{"type":"text_delta","text":" mundo"}}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":300,"iterations":[{"type":"message","model":"claude-sonnet-5-5","input_tokens":1000,"output_tokens":100},{"type":"fallback_message","model":"claude-sonnet-5","input_tokens":1000,"output_tokens":200}]}}"#,
    ]);
    let s = servidor(vec![Resp::Sse(corpo)]);
    let r = correr(&api(&s), &pedido("x")).resultado.unwrap();
    assert_eq!(r.texto, "Olá mundo");
    assert_eq!(r.geracao.modelo_servido, "claude-sonnet-5");
    assert_eq!(r.geracao.input_tokens, 2000);
    assert_eq!(r.geracao.output_tokens, 300);
    assert!((r.geracao.custo_usd - 0.007).abs() < 1e-9);
    assert!(r.geracao.truncada);
}

#[test]
fn api_repete_o_que_e_transitorio_e_recomeca_o_texto() {
    let s = servidor(vec![
        http_erro(529, vec![("retry-after", "0".into())], "overloaded_error", "Overloaded"),
        Resp::Sse(sse_normal()),
    ]);
    let c = correr(&api(&s), &pedido("x"));
    assert_eq!(c.resultado.as_ref().unwrap().texto, "# Aula 1");
    assert_eq!(s.pedidos().len(), 2);
    assert_eq!(c.eventos.first(), Some(&Evento::Repetir { tentativa: 1, espera_s: 0 }));
    assert_eq!(c.eventos.get(1), Some(&Evento::Recomecar));
    assert_eq!(c.texto(), "# Aula 1");
}

#[test]
fn api_repete_ate_4_tentativas_e_devolve_o_ultimo_erro() {
    let s = servidor(vec![http_erro(429, vec![("retry-after", "0".into())], "rate_limit_error", "Slow down")]);
    let c = correr(&api(&s), &pedido("x"));
    let ErroClaude::Http { status, retry_after, .. } = c.resultado.unwrap_err() else { panic!() };
    assert_eq!((status, retry_after), (429, Some(0.0)));
    assert_eq!(s.pedidos().len(), 4);
    let repeticoes: Vec<_> = c.eventos.iter().filter(|e| matches!(e, Evento::Repetir { .. })).collect();
    assert_eq!(repeticoes.len(), 3);
}

#[test]
fn api_espera_2_4_8_sem_retry_after_e_respeita_o_retry_after() {
    let s = servidor(vec![http_erro(500, vec![], "api_error", "x")]);
    let c = correr(&api(&s), &pedido("x"));
    let esperas: Vec<u64> = c.eventos.iter().filter_map(|e| if let Evento::Repetir { espera_s, .. } = e { Some(*espera_s) } else { None }).collect();
    assert_eq!(esperas, [2, 4, 8]);
    let s = servidor(vec![http_erro(429, vec![("retry-after", "1000".into())], "rate_limit_error", "x"), Resp::Sse(sse_normal())]);
    let c = correr(&api(&s), &pedido("x"));
    // Máximo de 60 s.
    assert_eq!(c.eventos.first(), Some(&Evento::Repetir { tentativa: 1, espera_s: 60 }));
}

#[test]
fn api_nao_repete_o_que_nao_e_transitorio() {
    let s = servidor(vec![http_erro(401, vec![], "authentication_error", "invalid x-api-key")]);
    let c = correr(&api(&s), &pedido("x"));
    let e = c.resultado.unwrap_err();
    assert!(matches!(e, ErroClaude::Http { status: 401, .. }));
    assert!(e.afeta_os_proximos_pedidos());
    assert!(e.to_string().contains("rejeitada"), "{e}");
    assert_eq!(s.pedidos().len(), 1);
    assert!(!c.eventos.iter().any(|e| matches!(e, Evento::Repetir { .. })));
}

#[test]
fn api_sem_credito_e_pedido_enorme_tem_mensagens_proprias() {
    let s = servidor(vec![http_erro(400, vec![], "invalid_request_error", "Your credit balance is too low")]);
    let e = correr(&api(&s), &pedido("x")).resultado.unwrap_err();
    assert!(e.to_string().starts_with("Sem créditos"), "{e}");
    assert!(e.afeta_os_proximos_pedidos());
    let s = servidor(vec![http_erro(413, vec![], "request_too_large", "grande")]);
    assert!(correr(&api(&s), &pedido("x")).resultado.unwrap_err().to_string().contains("demasiado grande"));
}

#[test]
fn api_a_chave_nunca_aparece() {
    let a = ClaudeApi::nova(CHAVE.to_string());
    assert!(!format!("{a:?}").contains(CHAVE), "{a:?}");
    assert!(!format!("{a:#?}").contains(CHAVE));
    // Um servidor que devolve a chave na mensagem de erro.
    let s = servidor(vec![http_erro(403, vec![], "permission_error", &format!("a chave {CHAVE} não serve"))]);
    let e = correr(&api(&s), &pedido("x")).resultado.unwrap_err();
    assert!(!e.to_string().contains(CHAVE), "{e}");
    assert!(!format!("{e:?}").contains(CHAVE), "{e:?}");
}

#[test]
fn api_sem_chave_diz_que_falta() {
    let s = servidor(vec![Resp::Sse(sse_normal())]);
    let e = correr(&ClaudeApi::nova("  ".to_string()).com_base(&s.base), &pedido("x")).resultado.unwrap_err();
    assert_eq!(e, ErroClaude::SemChave);
    assert!(s.pedidos().is_empty());
}

#[test]
fn api_stream_sem_fim_e_erro_do_stream_e_so_repete_se_for_transitorio() {
    let corte = sse(&[INICIO, r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"meio"}}"#]);
    let s = servidor(vec![Resp::Sse(corte)]);
    let c = correr(&api(&s).com_tentativas(1), &pedido("x"));
    assert!(matches!(c.resultado.unwrap_err(), ErroClaude::StreamInterrompido { tipo: None, .. }));
    // Erro dentro do stream que não é transitório: uma só vez.
    let s = servidor(vec![Resp::Sse(sse(&[INICIO, r#"{"type":"error","error":{"type":"invalid_request_error","message":"mau"}}"#]))]);
    let e = correr(&api(&s), &pedido("x")).resultado.unwrap_err();
    assert!(matches!(e, ErroClaude::StreamInterrompido { tipo: Some(_), .. }));
    assert_eq!(s.pedidos().len(), 1);
    // Overloaded dentro do stream repete-se.
    let s = servidor(vec![
        Resp::Sse(sse(&[INICIO, r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#])),
        Resp::Sse(sse_normal()),
    ]);
    assert_eq!(correr(&api(&s), &pedido("x")).resultado.unwrap().texto, "# Aula 1");
    assert_eq!(s.pedidos().len(), 2);
}

#[test]
fn api_sem_servidor_e_falha_de_rede() {
    let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1/", ouvinte.local_addr().unwrap());
    drop(ouvinte);
    let e = correr(&ClaudeApi::nova(CHAVE.into()).com_base(&base).com_tentativas(1), &pedido("x")).resultado.unwrap_err();
    assert!(matches!(&e, ErroClaude::Rede(_)), "{e:?}");
    assert!(e.to_string().starts_with("Falha de rede"), "{e}");
    assert!(!e.to_string().contains(CHAVE));
}

#[test]
fn api_cancela_enquanto_espera_a_resposta() {
    let s = servidor(vec![Resp::Muda]);
    let cancelado = Arc::new(AtomicBool::new(false));
    let c2 = cancelado.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        c2.store(true, Ordering::SeqCst);
    });
    let t0 = Instant::now();
    let c = correr_com(&api(&s), &pedido("x"), &cancelado, |_| {});
    assert_eq!(c.resultado.unwrap_err(), ErroClaude::Cancelado);
    assert!(t0.elapsed() < Duration::from_secs(3), "demorou {:?}", t0.elapsed());
}

#[test]
fn api_cancela_a_meio_do_stream() {
    let parcial = sse(&[
        INICIO,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"a meio"}}"#,
    ]);
    let s = servidor(vec![Resp::SseEParado(parcial)]);
    let cancelado = AtomicBool::new(false);
    let t0 = Instant::now();
    let c = correr_com(&api(&s), &pedido("x"), &cancelado, |e| {
        if matches!(e, Evento::Texto(_)) {
            cancelado.store(true, Ordering::SeqCst);
        }
    });
    assert_eq!(c.resultado.as_ref().unwrap_err(), &ErroClaude::Cancelado);
    assert_eq!(c.texto(), "a meio");
    assert!(t0.elapsed() < Duration::from_secs(3), "demorou {:?}", t0.elapsed());
}

#[test]
fn api_cancela_durante_a_espera_entre_tentativas() {
    let s = servidor(vec![http_erro(500, vec![("retry-after", "30".into())], "api_error", "x")]);
    let cancelado = AtomicBool::new(false);
    let t0 = Instant::now();
    // Escala 1: a espera é a verdadeira (30 s), só o cancelamento a interrompe.
    let a = ClaudeApi::nova(CHAVE.into()).com_base(&s.base);
    let c = correr_com(&a, &pedido("x"), &cancelado, |e| {
        if matches!(e, Evento::Repetir { .. }) {
            cancelado.store(true, Ordering::SeqCst);
        }
    });
    assert_eq!(c.resultado.unwrap_err(), ErroClaude::Cancelado);
    assert!(t0.elapsed() < Duration::from_secs(5), "demorou {:?}", t0.elapsed());
}

#[test]
fn api_envia_tokens_de_cache_e_texto_em_lotes() {
    // Muitos pedaços pequenos seguidos chegam em poucos lotes, e nada se perde.
    let mut eventos: Vec<String> = vec![
        INICIO.into(),
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#.into(),
    ];
    for i in 0..200 {
        eventos.push(format!(r#"{{"type":"content_block_delta","index":0,"delta":{{"type":"text_delta","text":"{i},"}}}}"#));
    }
    eventos.push(r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":9,"cache_read_input_tokens":5,"cache_creation_input_tokens":6}}"#.into());
    let refs: Vec<&str> = eventos.iter().map(|s| s.as_str()).collect();
    let s = servidor(vec![Resp::Sse(sse(&refs))]);
    let c = correr(&api(&s), &pedido("x"));
    let r = c.resultado.as_ref().unwrap();
    let esperado: String = (0..200).map(|i| format!("{i},")).collect();
    assert_eq!(r.texto, esperado);
    assert_eq!(c.texto(), esperado);
    assert!(c.eventos.len() < 100, "{} eventos", c.eventos.len());
    assert_eq!((r.geracao.cache_read_tokens, r.geracao.cache_write_tokens), (5, 6));
}

// ---------------------------------------------------------------------------
// Ronda de correções 1
// ---------------------------------------------------------------------------

#[test]
fn o_caminho_do_git_bash_passa_o_filtro_do_ambiente() {
    // O Claude Code manda defini-la quando não acha o Git Bash: sem ela o utilizador não tem como o corrigir.
    let base = vec![os("CLAUDE_CODE_GIT_BASH_PATH", "C:\\Git\\bin\\bash.exe"), os("CLAUDE_CODE_OAUTH_TOKEN", "t"), os("CLAUDE_CODE_GIT_BASH_PATH_2", "x")];
    let u = ClaudeCode::ambiente_de(base.clone(), Plataforma::Unix);
    assert_eq!(procurar(&u, "CLAUDE_CODE_GIT_BASH_PATH").as_deref(), Some("C:\\Git\\bin\\bash.exe"));
    assert_eq!(procurar(&u, "CLAUDE_CODE_OAUTH_TOKEN"), None);
    assert_eq!(procurar(&u, "CLAUDE_CODE_GIT_BASH_PATH_2"), None, "só esse nome exato");
    // No Windows, com qualquer caixa.
    let w = ClaudeCode::ambiente_de(vec![os("Claude_Code_Git_Bash_Path", "D:\\bash.exe"), os("ANTHROPIC_API_KEY", "k")], Plataforma::Windows);
    assert_eq!(procurar(&w, "Claude_Code_Git_Bash_Path").as_deref(), Some("D:\\bash.exe"));
    assert_eq!(procurar(&w, "ANTHROPIC_API_KEY"), None);
}

#[test]
fn a_procura_salta_o_alias_do_windowsapps() {
    let base = PathBuf::from("casa").join("Ana");
    let alias = base.join("AppData").join("Local").join("Microsoft").join("WindowsApps");
    let real = PathBuf::from("ferramentas").join("claude");
    let e = EntornoBusca {
        casa: Some(PathBuf::from("casa").join("outra")),
        appdata: None,
        path: Some(std::env::join_paths([alias.clone(), real.clone()]).unwrap()),
    };
    let existe = existentes(&[&alias.join("claude.exe"), &real.join("claude.cmd")]);
    // O alias (que abriria a app Claude Desktop) é ignorado, mesmo existindo e vindo primeiro.
    assert_eq!(ClaudeCode::localizar_com("", &e, Plataforma::Windows, &existe), Some(real.join("claude.cmd")));
    // Com a caixa trocada e barras ao contrário (como o Windows as escreve).
    let estranha = PathBuf::from("X\\APPDATA\\local\\MICROSOFT\\windowsapps\\");
    let e2 = EntornoBusca { casa: None, appdata: None, path: Some(std::env::join_paths([estranha.clone()]).unwrap()) };
    assert_eq!(ClaudeCode::localizar_com("", &e2, Plataforma::Windows, &existentes(&[&estranha.join("claude.exe")])), None);
    // Uma pasta com nome parecido não é ignorada.
    let parecida = PathBuf::from("x").join("Microsoft").join("WindowsAppsExtra");
    let e3 = EntornoBusca { casa: None, appdata: None, path: Some(std::env::join_paths([parecida.clone()]).unwrap()) };
    assert_eq!(ClaudeCode::localizar_com("", &e3, Plataforma::Windows, &existentes(&[&parecida.join("claude.exe")])), Some(parecida.join("claude.exe")));
}

#[test]
fn api_o_tempo_de_leitura_por_omissao_e_o_do_swift() {
    assert_eq!(ClaudeApi::nova("k".into()).tempo_de_leitura(), Duration::from_secs(600));
}

#[test]
fn api_espera_por_um_servidor_lento_dentro_do_limite_e_desiste_fora_dele() {
    // Ainda sem cabeçalhos passado o limite de leitura: é Rede, não se fica à espera para sempre.
    let s = servidor(vec![Resp::Atrasada(1200, sse_normal())]);
    let a = api(&s).com_tentativas(1).com_tempo_de_leitura(Duration::from_millis(300));
    let e = correr(&a, &pedido("x")).resultado.unwrap_err();
    assert!(matches!(e, ErroClaude::Rede(_)), "{e:?}");
    // Mais lento do que o limite pequeno do teste mas dentro do limite configurado: espera-se, uma só vez.
    let s = servidor(vec![Resp::Atrasada(600, sse_normal())]);
    let a = api(&s).com_tentativas(1).com_tempo_de_leitura(Duration::from_secs(5));
    assert_eq!(correr(&a, &pedido("x")).resultado.unwrap().texto, "# Aula 1");
    assert_eq!(s.pedidos().len(), 1);
}

#[test]
fn cancelar_com_o_claude_a_nunca_ler_a_entrada_nao_prende() {
    let base = Pasta::nova();
    let mut p = pedido("nao_le_entrada");
    p.conteudo = vec![Bloco::Pdf { base64: "A".repeat(24 * 1024 * 1024) }];
    let cancelado = Arc::new(AtomicBool::new(false));
    let c2 = cancelado.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        c2.store(true, Ordering::SeqCst);
    });
    let t0 = Instant::now();
    let c = correr_com(&falso(&base.0), &p, &cancelado, |_| {});
    assert_eq!(c.resultado.unwrap_err(), ErroClaude::Cancelado);
    assert!(t0.elapsed() < Duration::from_secs(3), "demorou {:?}", t0.elapsed());
    assert!(vazia(&base.0), "a pasta do pedido ficou");
}

#[test]
fn o_processo_sai_mas_um_descendente_segura_os_pipes() {
    // O pai sai logo, sem resultado; o neto fica 10 s com os pipes abertos. Não se espera por ele.
    let base = Pasta::nova();
    let t0 = Instant::now();
    let c = correr(&falso(&base.0), &pedido("neto"));
    assert_eq!(c.resultado.unwrap_err(), ErroClaude::Falhou("o pai saiu".into()));
    assert!(t0.elapsed() < Duration::from_secs(6), "demorou {:?}", t0.elapsed());
    assert!(vazia(&base.0));
}

#[cfg(unix)]
#[test]
fn cancelar_depois_de_o_stdout_fechar_e_o_processo_continuar() {
    // O stdout fecha-se com o processo ainda vivo: a espera pela saída também olha para o cancelamento.
    let base = Pasta::nova();
    let cancelado = Arc::new(AtomicBool::new(false));
    let c2 = cancelado.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(600));
        c2.store(true, Ordering::SeqCst);
    });
    let t0 = Instant::now();
    let c = correr_com(&falso(&base.0), &pedido("fecha_stdout"), &cancelado, |_| {});
    assert_eq!(c.resultado.unwrap().texto, "Olá mundo", "a resposta já tinha chegado toda");
    assert!(t0.elapsed() < Duration::from_secs(4), "demorou {:?}", t0.elapsed());
    assert!(vazia(&base.0));
}

#[test]
fn versao_nao_espera_por_um_descendente_que_segura_o_pipe() {
    let t0 = Instant::now();
    let cc = ClaudeCode::nova(PathBuf::from(FALSO)).com_ambiente(vec![os("RECAP_FALSO_NETO", "1")]);
    assert_eq!(cc.versao().as_deref(), Some("9.9.9 (Claude Code falso)"));
    assert!(t0.elapsed() < Duration::from_secs(5), "demorou {:?}", t0.elapsed());
}

/// Cancela passado um bocado, com a resposta já toda cá e quem a deu ainda sem se despedir.
fn cancelar_daqui_a_pouco() -> Arc<AtomicBool> {
    let cancelado = Arc::new(AtomicBool::new(false));
    let c = cancelado.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(1500));
        c.store(true, Ordering::SeqCst);
    });
    cancelado
}

/// Já está paga: quem cancela (ou fecha a app) decide o que fazer com ela, mas tem de a receber.
#[test]
fn cancelar_com_a_resposta_ja_completa_devolve_a() {
    let base = Pasta::nova();
    let c = correr_com(&falso(&base.0), &pedido("fica_vivo texto=tudo"), &cancelar_daqui_a_pouco(), |_| {});
    assert_eq!(c.resultado.unwrap().texto, "tudo");
    assert!(vazia(&base.0));
}

#[test]
fn api_cancelar_com_a_resposta_ja_completa_devolve_a() {
    let s = servidor(vec![Resp::SseEParado(sse_normal())]);
    let c = correr_com(&api(&s), &pedido("x"), &cancelar_daqui_a_pouco(), |_| {});
    assert_eq!(c.resultado.unwrap().texto, "# Aula 1");
}
