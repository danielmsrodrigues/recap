//! Teste de ponta a ponta do motor verdadeiro (corre no Actions, não nos testes normais):
//! abre o motor com o `MotorProcesso`, transcreve um WAV (PCM de 16 bits, 16 kHz, mono) e confere que o
//! texto tem a palavra esperada.
//!
//!   cargo run -p nucleo --example testar_motor -- <pasta dos motores> <modelo ggml> <wav> <idioma> <palavra esperada> [limite em segundos]
//!
//! O limite (opcional) é para a transcrição: um motor compilado sem otimização passa dele de longe.

use nucleo::motor::{MotorProcesso, Reconhecedor};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// Lê um WAV PCM de 16 bits, 16 kHz, mono (percorre os blocos: o `jfk.wav` tem um bloco `LIST` antes dos dados).
fn ler_wav(caminho: &str) -> Result<Vec<f32>, String> {
    let b = std::fs::read(caminho).map_err(|e| format!("{caminho}: {e}"))?;
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("não é um WAV".into());
    }
    let mut i = 12;
    let mut formato = None;
    while i + 8 <= b.len() {
        let nome = &b[i..i + 4];
        let tam = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let corpo = &b[i + 8..(i + 8 + tam).min(b.len())];
        if nome == b"fmt " && corpo.len() >= 16 {
            let f = u16::from_le_bytes([corpo[0], corpo[1]]);
            let canais = u16::from_le_bytes([corpo[2], corpo[3]]);
            let taxa = u32::from_le_bytes([corpo[4], corpo[5], corpo[6], corpo[7]]);
            let bits = u16::from_le_bytes([corpo[14], corpo[15]]);
            formato = Some((f, canais, taxa, bits));
        } else if nome == b"data" {
            if formato != Some((1, 1, 16_000, 16)) {
                return Err(format!("formato não suportado (formato, canais, taxa, bits): {formato:?}"));
            }
            return Ok(corpo.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect());
        }
        i += 8 + tam + (tam & 1);
    }
    Err("o WAV não tem dados".into())
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 6 && a.len() != 7 {
        eprintln!("uso: testar_motor <pasta dos motores> <modelo> <wav> <idioma> <palavra esperada> [limite em segundos]");
        std::process::exit(2);
    }
    let amostras = ler_wav(&a[3]).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });
    let inicio = Instant::now();
    let mut motor = MotorProcesso::abrir(Path::new(&a[1]), Path::new(&a[2])).unwrap_or_else(|e| {
        eprintln!("ERRO ao abrir o motor: {e}");
        std::process::exit(1);
    });
    println!("motor aberto em {:.1} s; gpu: {:?}; sem gpu porque: {:?}", inicio.elapsed().as_secs_f32(), motor.gpu(), motor.motivo_sem_gpu());
    let inicio = Instant::now();
    let segmentos = motor
        .transcrever(&amostras, &a[4], "", &|p| eprintln!("progresso {:.0}%", p * 100.0), &AtomicBool::new(false))
        .unwrap_or_else(|e| {
            eprintln!("ERRO ao transcrever: {e}");
            std::process::exit(1);
        });
    let texto: Vec<&str> = segmentos.iter().map(|s| s.texto.as_str()).collect();
    let texto = texto.join(" ");
    println!("transcrito em {:.1} s ({} segmentos): {texto}", inicio.elapsed().as_secs_f32(), segmentos.len());
    if let Some(limite) = a.get(6).and_then(|l| l.parse::<f32>().ok()) {
        if inicio.elapsed().as_secs_f32() > limite {
            eprintln!("ERRO: a transcrição demorou mais de {limite} s (o motor foi compilado sem otimização?)");
            std::process::exit(1);
        }
    }
    if !texto.to_lowercase().contains(&a[5].to_lowercase()) {
        eprintln!("ERRO: o texto não contém {:?}", a[5]);
        std::process::exit(1);
    }
    println!("OK");
}
