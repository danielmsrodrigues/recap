//! Motor falso só para os testes do `MotorProcesso`: fala o mesmo protocolo que o motor verdadeiro, mas em vez
//! de transcrever faz o que o ficheiro "modelo" mandar (palavras separadas por espaços, cada uma com o prefixo
//! opcional `vulkan:` ou `cpu:` para valer só para um dos dois executáveis; a variante vem do nome do executável):
//!
//! - arranque: `batimento` (bate num ficheiro de 20 em 20 ms enquanto vive), `stderr_enorme`, `ruido`,
//!   `sai_antes_do_pronto`, `erro_ao_abrir`, `nao_pronto`, `gpu=Nome_Com_Sublinhados`
//! - linhas: `prefixo_nas_linhas` (lixo antes de cada linha do protocolo), `resultado_invalido` (o resultado
//!   começa como protocolo mas não se descodifica)
//! - pedido: `progresso`, `lento`, `erro_no_pedido`, `morre_no_pedido`, `stderr_enorme`
//!
//! Em cada pedido escreve o caminho do áudio em `<modelo>.wav`, para o teste verificar que foi apagado.

use nucleo::motor::{escrever_linha, ler_f32le, ler_linha, Entrada, Saida};
use nucleo::Segmento;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

static PREFIXO: AtomicBool = AtomicBool::new(false);

fn saida(s: &Saida) {
    let mut o = io::stdout().lock();
    let linha = s.para_linha();
    let linha = if PREFIXO.load(Ordering::SeqCst) { format!("aviso do driver: {linha}") } else { linha };
    if escrever_linha(&mut o, &linha).is_err() {
        std::process::exit(0); // quem nos lançou foi-se embora
    }
}

fn stderr_enorme() {
    let linha = format!("{}\n", "x".repeat(99));
    let mut e = io::stderr().lock();
    for _ in 0..30_000 {
        if e.write_all(linha.as_bytes()).is_err() {
            return;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let modelo = args
        .windows(2)
        .find(|w| w[0] == "--modelo")
        .map(|w| w[1].clone())
        .expect("falta --modelo");
    let exe = std::env::current_exe().unwrap();
    let variante = if exe.file_stem().unwrap().to_string_lossy().contains("vulkan") { "vulkan" } else { "cpu" };
    let conteudo = fs::read_to_string(&modelo).unwrap_or_default();
    let prefixo = format!("{variante}:");
    let palavras: Vec<&str> = conteudo
        .split_whitespace()
        .filter(|t| !t.contains(':') || t.starts_with(&prefixo))
        .map(|t| t.strip_prefix(&prefixo).unwrap_or(t))
        .collect();
    let tem = |p: &str| palavras.iter().any(|t| *t == p);

    PREFIXO.store(tem("prefixo_nas_linhas"), Ordering::SeqCst);
    if tem("batimento") {
        let ficheiro = format!("{modelo}.{variante}.bat");
        thread::spawn(move || loop {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&ficheiro) {
                let _ = f.write_all(b".");
            }
            thread::sleep(Duration::from_millis(20));
        });
    }
    if tem("stderr_enorme") {
        stderr_enorme();
    }
    if tem("ruido") {
        println!("isto não é do protocolo");
    }
    if tem("sai_antes_do_pronto") {
        eprintln!("falha ao carregar o driver da placa");
        std::process::exit(7);
    }
    if tem("erro_ao_abrir") {
        let msg = if variante == "vulkan" { "Vulkan indisponível: driver sem suporte" } else { "este processador não tem AVX2" };
        saida(&Saida::Erro { id: None, erro: msg.to_string() });
        std::process::exit(1);
    }
    if tem("nao_pronto") {
        thread::sleep(Duration::from_secs(60));
        std::process::exit(0);
    }
    let gpu = palavras.iter().find_map(|t| t.strip_prefix("gpu=")).map(|g| g.replace('_', " "));
    saida(&Saida::Pronto { gpu });

    let stdin = io::stdin();
    let mut entrada = stdin.lock();
    while let Ok(Some(linha)) = ler_linha(&mut entrada, 1 << 20) {
        let pedido = match Entrada::de_linha(&linha) {
            Ok(Entrada::Sair) => return,
            Ok(Entrada::Pedido(p)) => p,
            Err(e) => {
                saida(&Saida::Erro { id: None, erro: e.to_string() });
                continue;
            }
        };
        let id = pedido.id;
        let _ = fs::write(format!("{modelo}.wav"), &pedido.wav);
        if tem("stderr_enorme") {
            stderr_enorme();
        }
        let amostras = match ler_f32le(Path::new(&pedido.wav)) {
            Ok(a) => a,
            Err(e) => {
                saida(&Saida::Erro { id: Some(id), erro: format!("não li o áudio: {e}") });
                continue;
            }
        };
        if tem("morre_no_pedido") {
            saida(&Saida::Progresso { id, progresso: 0.25 });
            eprintln!("CUDA error: device lost");
            std::process::exit(9);
        }
        if tem("erro_no_pedido") {
            saida(&Saida::Erro { id: Some(id), erro: format!("áudio inválido: {}", pedido.wav) });
            continue;
        }
        if tem("lento") {
            for i in 1..=1000u32 {
                thread::sleep(Duration::from_millis(20));
                saida(&Saida::Progresso { id, progresso: (i as f32 * 0.01).min(0.9) });
            }
        }
        if tem("progresso") {
            for p in [0.25, 0.5, 0.75] {
                saida(&Saida::Progresso { id, progresso: p });
            }
        }
        if tem("resultado_invalido") {
            let mut o = io::stdout().lock();
            let _ = escrever_linha(&mut o, &format!(r#"{{"id":{id},"segmentos":[{{"inicio":"x"}}]}}"#));
            continue;
        }
        let soma: f32 = amostras.iter().sum();
        let texto = format!(
            "{variante}: {} amostras, soma {soma}, idioma {}, prompt {:?}",
            amostras.len(),
            pedido.idioma,
            pedido.prompt
        );
        saida(&Saida::Segmentos {
            id,
            segmentos: vec![Segmento { inicio: 0.0, fim: 2.5, texto, orador: None, extra: Default::default() }],
        });
    }
}
