//! Motor do Whisper do Recap. Corre à parte da app: se o driver da placa gráfica rebentar, só este processo
//! morre, e quando acaba devolve ao sistema toda a memória do modelo.
//!
//! Esta camada é fina de propósito: a conversa com a app (mensagens, linhas, ciclo de pedidos) está em
//! `nucleo::motor` e é testada lá; aqui só se carrega o modelo e se chama o whisper.cpp.
//!
//! - Argumento: `--modelo <ficheiro ggml>`.
//! - stdout leva só linhas do protocolo; os registos do whisper.cpp e do ggml vão para o stderr (é o
//!   comportamento por omissão deles) e a app guarda as últimas linhas para explicar uma morte.
//! - Cancelar é a app a matar este processo: nada aqui precisa de um sinal de cancelamento.

use nucleo::motor::{escrever_linha, fios_para, servir, ErroMotor, Reconhecedor, Saida};
use nucleo::Segmento;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

/// Diz à app (numa linha do protocolo) porque é que não abrimos, e sai.
fn falhar(mensagem: String) -> ! {
    let mut o = io::stdout().lock();
    let _ = escrever_linha(&mut o, &Saida::Erro { id: None, erro: mensagem }.para_linha());
    let _ = o.flush();
    std::process::exit(1);
}

/// O motor foi compilado com AVX2, FMA e F16C (para correr em qualquer PC recente, não só no de quem compilou):
/// num processador sem elas daria "instrução ilegal" sem uma palavra. Diz-se o que falta.
#[cfg(target_arch = "x86_64")]
fn instrucoes_em_falta() -> Vec<&'static str> {
    let mut falta = Vec::new();
    if !is_x86_feature_detected!("avx2") {
        falta.push("AVX2");
    }
    if !is_x86_feature_detected!("fma") {
        falta.push("FMA");
    }
    if !is_x86_feature_detected!("f16c") {
        falta.push("F16C");
    }
    falta
}

#[cfg(not(target_arch = "x86_64"))]
fn instrucoes_em_falta() -> Vec<&'static str> {
    Vec::new()
}

/// Nome da primeira placa gráfica que o Vulkan vê (as dedicadas vêm primeiro).
#[cfg(feature = "vulkan")]
fn placa_grafica() -> Option<String> {
    whisper_rs::vulkan::list_devices().into_iter().next().map(|d| d.name)
}

#[cfg(not(feature = "vulkan"))]
fn placa_grafica() -> Option<String> {
    None
}

struct Whisper {
    state: WhisperState,
    fios: i32,
}

impl Reconhecedor for Whisper {
    fn transcrever(
        &mut self,
        amostras: &[f32],
        idioma: &str,
        prompt: &str,
        progresso: &dyn Fn(f32),
        cancelado: &AtomicBool,
    ) -> Result<Vec<Segmento>, ErroMotor> {
        if cancelado.load(Ordering::SeqCst) {
            return Err(ErroMotor::Cancelado);
        }
        // Como no Mac: transcrever (não traduzir), língua fixa, temperatura 0, marcas de tempo, sem brancos.
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_n_threads(self.fios);
        p.set_translate(false);
        p.set_language(Some(idioma));
        p.set_temperature(0.0);
        p.set_no_timestamps(false);
        p.set_suppress_blank(true);
        p.set_print_special(false);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        // O prompt vazio não é prompt; e um byte nulo faria o whisper-rs entrar em pânico.
        let prompt = prompt.replace('\0', "");
        if !prompt.is_empty() {
            p.set_initial_prompt(&prompt);
        }
        // SAFETY: o whisper-rs pede uma função `'static`, mas esta só é chamada dentro de `full`, que consome
        // `p` e acaba antes de esta função devolver; `progresso` vive pelo menos até lá.
        let progresso: &'static dyn Fn(f32) = unsafe { std::mem::transmute(progresso) };
        p.set_progress_callback_safe(move |percentagem: i32| progresso(percentagem as f32 / 100.0));

        self.state
            .full(p, amostras)
            .map_err(|e| ErroMotor::Falhou(format!("o Whisper falhou: {e}")))?;

        let mut segmentos = Vec::new();
        for i in 0..self.state.full_n_segments() {
            let Some(s) = self.state.get_segment(i) else { continue };
            let texto = s.to_str_lossy().map_err(|e| ErroMotor::Falhou(e.to_string()))?;
            let texto = texto.trim();
            if texto.is_empty() {
                continue;
            }
            segmentos.push(Segmento {
                // Centésimos de segundo.
                inicio: s.start_timestamp() as f64 / 100.0,
                fim: s.end_timestamp() as f64 / 100.0,
                texto: texto.to_string(),
                orador: None,
                extra: Default::default(),
            });
        }
        Ok(segmentos)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(modelo) = args.windows(2).find(|w| w[0] == "--modelo").map(|w| w[1].clone()) else {
        eprintln!("uso: recap-motor --modelo <ficheiro ggml>");
        std::process::exit(2);
    };

    let em_falta = instrucoes_em_falta();
    if !em_falta.is_empty() {
        falhar(format!(
            "Este processador não tem as instruções {} que o motor de transcrição precisa.",
            em_falta.join(", ")
        ));
    }

    let gpu = placa_grafica();
    let mut parametros = WhisperContextParameters::default();
    parametros.use_gpu(gpu.is_some());
    let contexto = WhisperContext::new_with_params(&modelo, parametros)
        .unwrap_or_else(|e| falhar(format!("não consegui carregar o modelo {modelo}: {e}")));
    let state = contexto
        .create_state()
        .unwrap_or_else(|e| falhar(format!("não consegui preparar o modelo: {e}")));

    {
        let mut o = io::stdout().lock();
        if escrever_linha(&mut o, &Saida::Pronto { gpu }.para_linha()).is_err() {
            return;
        }
    }

    let mut whisper = Whisper { state, fios: fios_para(num_cpus::get_physical()) as i32 };
    let stdin = io::stdin();
    // Sai quando a app manda `sair`, quando a entrada fecha (a app morreu) ou quando já não há quem leia a saída.
    let _ = servir(&mut whisper, &mut stdin.lock(), &mut io::stdout().lock());
}
