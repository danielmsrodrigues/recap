//! Claude Code falso só para os testes da ligação ao Claude: aceita os mesmos argumentos que `claude -p` e fala
//! o mesmo `stream-json`, mas o que faz vem do sistema (`--system-prompt-file`): palavras separadas por espaços.
//!
//! - `texto=Duas_palavras` (o `_` é um espaço), `eco` (responde com um JSON do que recebeu: argumentos, pasta,
//!   ficheiros, ambiente e a mensagem de entrada), `trunca`, `recomeca`, `recusa`, `ruido`, `linhas_grandes`
//! - `saida_grande`: enche o stdout e o stderr ANTES de ler a entrada e responde com o tamanho do primeiro bloco
//! - `erro_429`, `erro_login`, `erro_modelo`: terminam com um `result` de erro
//! - `sem_result` (stderr e código 1), `sem_result_calado` (código 0), `morre_a_meio`, `arranque_falha`
//! - `nao_le_entrada` (nunca lê o stdin), `neto` (lança um processo que herda os pipes e sai logo, sem resultado),
//!   `fecha_stdout` (responde, fecha o stdout e fica vivo; só em Unix), `fica_vivo` (responde e não sai)
//! - `lento` (fica à espera 60 s a meio da resposta), `batimento=<ficheiro>` (acrescenta um byte de 20 em 20 ms)

use serde_json::{json, Value};
use std::fs;
use std::io::{self, Read, Write};
use std::thread;
use std::time::Duration;

fn linha(texto: &str, fim_de_linha: bool) {
    let mut o = io::stdout().lock();
    let r = o.write_all(texto.as_bytes()).and_then(|_| if fim_de_linha { o.write_all(b"\n") } else { Ok(()) }).and_then(|_| o.flush());
    if r.is_err() {
        std::process::exit(0); // quem nos lançou foi-se embora
    }
}

fn evento(e: Value) {
    linha(&json!({"type": "stream_event", "event": e, "session_id": "falso"}).to_string(), true);
}

fn inicio_de_mensagem(modelo: &str) {
    evento(json!({"type": "message_start", "message": {"model": modelo, "usage": {
        "input_tokens": 100, "output_tokens": 1, "cache_read_input_tokens": 4000, "cache_creation_input_tokens": 50}}}));
    evento(json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--neto") {
        // O neto: herda os pipes do pai e fica por aí a segurá-los.
        thread::sleep(Duration::from_secs(10));
        return;
    }
    if args.iter().any(|a| a == "--version") {
        if std::env::var_os("RECAP_FALSO_NETO").is_some() {
            // Um descendente que herda o stdout e fica a segurá-lo depois de o pai sair.
            let _ = std::process::Command::new(std::env::current_exe().unwrap()).arg("--neto").spawn();
        }
        println!("9.9.9 (Claude Code falso)");
        return;
    }
    let ficheiro_sistema = args.windows(2).find(|w| w[0] == "--system-prompt-file").map(|w| w[1].clone()).expect("falta --system-prompt-file");
    let sistema = fs::read_to_string(&ficheiro_sistema).unwrap_or_default();
    let palavras: Vec<&str> = sistema.split_whitespace().collect();
    let tem = |p: &str| palavras.contains(&p);
    let valor = |p: &str| palavras.iter().find_map(|t| t.strip_prefix(p).and_then(|r| r.strip_prefix('='))).map(str::to_string);

    if let Some(f) = valor("batimento") {
        // Um byte acrescentado de cada vez (nunca se trunca o ficheiro: um processo morto a meio de uma escrita
        // não o pode deixar vazio nem a meio), e o primeiro já aqui, antes de qualquer resposta.
        let bater = move || {
            if let Ok(mut h) = fs::OpenOptions::new().create(true).append(true).open(&f) {
                let _ = h.write_all(b".");
            }
        };
        bater();
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(20));
            bater();
        });
    }
    if tem("arranque_falha") {
        eprintln!(
            "Claude Code on Windows requires git-bash (https://git-scm.com/downloads/win). If installed but not in PATH, \
             set environment variable pointing to your bash.exe, similar to: CLAUDE_CODE_GIT_BASH_PATH=C:\\Program Files\\Git\\bin\\bash.exe"
        );
        std::process::exit(1);
    }
    if tem("nao_le_entrada") {
        thread::sleep(Duration::from_secs(60));
        return;
    }
    if tem("neto") {
        let _ = std::process::Command::new(std::env::current_exe().unwrap()).arg("--neto").spawn();
        eprintln!("o pai saiu");
        std::process::exit(1);
    }
    if tem("saida_grande") {
        // Encher os dois pipes antes de ler a entrada.
        let bloco = format!("{}\n", "ruído do falso ".repeat(100));
        for _ in 0..3000 {
            linha(&bloco, false);
            let _ = io::stderr().write_all(bloco.as_bytes());
        }
    }
    if tem("ruido") {
        linha("aviso do falso: isto não é JSON", true);
    }

    let mut entrada = Vec::new();
    let _ = io::stdin().lock().read_to_end(&mut entrada);
    let primeira = entrada.split(|b| *b == b'\n').next().unwrap_or_default();
    let mensagem: Value = serde_json::from_slice(primeira).unwrap_or(Value::Null);

    if tem("sem_result") {
        eprintln!("o falso explodiu");
        std::process::exit(1);
    }
    if tem("sem_result_calado") {
        return;
    }

    let modelo = "claude-falso-1";
    let mut texto = valor("texto").map(|t| t.replace('_', " ")).unwrap_or_else(|| "Olá mundo".to_string());
    if tem("linhas_grandes") {
        texto = "á".repeat(300_000);
    }
    if tem("saida_grande") {
        let n = mensagem["message"]["content"][0]["source"]["data"].as_str().map(str::len).unwrap_or(0);
        texto = n.to_string();
    }
    if tem("eco") {
        let ficheiros: Vec<String> = {
            let mut v: Vec<String> = fs::read_dir(".").unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        };
        let env: serde_json::Map<String, Value> = std::env::vars().map(|(k, v)| (k, Value::String(v))).collect();
        texto = json!({
            "args": args,
            "cwd": std::env::current_dir().unwrap().to_string_lossy(),
            "ficheiros": ficheiros,
            "sistema": sistema,
            "env": env,
            "entrada": mensagem,
            "linhas_de_entrada": entrada.split(|b| *b == b'\n').filter(|l| !l.is_empty()).count(),
        })
        .to_string();
    }

    if tem("recomeca") {
        inicio_de_mensagem(modelo);
        evento(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "descartado"}}));
        // Dá tempo a quem lê para entregar o que já tem antes de a mensagem recomeçar.
        thread::sleep(Duration::from_millis(250));
    }
    inicio_de_mensagem(modelo);
    if tem("lento") {
        evento(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "início"}}));
        thread::sleep(Duration::from_secs(60));
        return;
    }
    if tem("morre_a_meio") {
        evento(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "a meio"}}));
        eprintln!("morreu a meio");
        std::process::exit(3);
    }
    if tem("recusa") {
        evento(json!({"type": "message_delta", "delta": {"stop_reason": "refusal",
            "stop_details": {"type": "refusal", "category": "bio", "explanation": "Declined."}}, "usage": {"output_tokens": 0}}));
    } else {
        evento(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": texto}}));
        let motivo = if tem("trunca") { "max_tokens" } else { "end_turn" };
        evento(json!({"type": "message_delta", "delta": {"stop_reason": motivo, "stop_details": null}, "usage": {"output_tokens": 77}}));
    }
    evento(json!({"type": "message_stop"}));
    linha(
        &json!({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows": {"five_hour": {"utilization": 0.23, "resetsAt": 1791491400}}}}).to_string(),
        true,
    );

    let (e_erro, mensagem_de_erro, estado) = if tem("erro_429") {
        (true, "You've hit your usage limit".to_string(), Value::from(429))
    } else if tem("erro_login") {
        (true, "Invalid API key · Please run /login".to_string(), Value::Null)
    } else if tem("erro_modelo") {
        (true, "There's an issue with the selected model (claude-falso-1).".to_string(), Value::from(404))
    } else {
        (false, texto.clone(), Value::Null)
    };
    if tem("linhas_grandes") {
        // A mensagem inteira e o resultado, grandes, com a última linha sem quebra e o processo a sair logo.
        linha(&json!({"type": "assistant", "message": {"content": [{"type": "text", "text": texto}]}}).to_string(), true);
    }
    let resultado = json!({"type": "result", "subtype": if e_erro { "error" } else { "success" }, "is_error": e_erro,
        "result": mensagem_de_erro, "total_cost_usd": 0.0421, "api_error_status": estado});
    linha(&resultado.to_string(), !tem("linhas_grandes"));
    if tem("fica_vivo") {
        thread::sleep(Duration::from_secs(60));
    }
    if tem("fecha_stdout") {
        #[cfg(unix)]
        {
            use std::os::fd::{FromRawFd, OwnedFd};
            // SAFETY: o descritor 1 é o stdout deste processo e não se usa mais.
            drop(unsafe { OwnedFd::from_raw_fd(1) });
        }
        thread::sleep(Duration::from_secs(60));
    }
}
