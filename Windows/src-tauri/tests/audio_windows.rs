//! Testes do áudio por Media Foundation. Só correm no Windows (no Actions: `windows.yml`).
//!
//! O módulo compila-se aqui diretamente (`#[path]`), sem passar pela biblioteca do Tauri: o executável de
//! testes não leva o Tauri atrás (e por isso não precisa do manifesto do Windows que o Tauri exige).
#![cfg(windows)]
#![allow(dead_code)]

#[path = "../src/plataforma/audio.rs"]
mod audio;

use audio::{sem_prefixo_longo, FonteMediaFoundation};
use nucleo::motor::{ErroMotor, Reconhecedor};
use nucleo::transcricao::{transcrever, ErroAudio, FonteAudio, IdiomaAula};
use nucleo::Segmento;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

// ---------------------------------------------------------------------------
// Apoio
// ---------------------------------------------------------------------------

/// Pasta temporária (com acentos e espaços, como a de quem se chama "João") que se apaga sozinha.
struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("Recap áudio çã {}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }
    fn ficheiro(&self, nome: &str) -> PathBuf {
        self.0.join(nome)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// WAV PCM de 16 bits: `silencio` segundos de silêncio e depois `tom` segundos de uma sinusoide de 440 Hz
/// com amplitude 0,5 (o mesmo em todos os canais).
fn escrever_wav(caminho: &Path, taxa: u32, canais: u16, silencio: f64, tom: f64) {
    let n_silencio = (silencio * f64::from(taxa)) as usize;
    let n_tom = (tom * f64::from(taxa)) as usize;
    let mut dados: Vec<u8> = Vec::new();
    for i in 0..n_silencio + n_tom {
        let v = if i < n_silencio {
            0
        } else {
            let t = (i - n_silencio) as f64 / f64::from(taxa);
            (0.5 * (2.0 * std::f64::consts::PI * 440.0 * t).sin() * 32767.0) as i16
        };
        for _ in 0..canais {
            dados.extend_from_slice(&v.to_le_bytes());
        }
    }
    let alinhamento = canais * 2;
    let mut f = File::create(caminho).unwrap();
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(36 + dados.len() as u32).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&canais.to_le_bytes()).unwrap();
    f.write_all(&taxa.to_le_bytes()).unwrap();
    f.write_all(&(taxa * u32::from(alinhamento)).to_le_bytes()).unwrap();
    f.write_all(&alinhamento.to_le_bytes()).unwrap();
    f.write_all(&16u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&(dados.len() as u32).to_le_bytes()).unwrap();
    f.write_all(&dados).unwrap();
}

fn rms(a: &[f32]) -> f32 {
    if a.is_empty() {
        return 0.0;
    }
    (a.iter().map(|x| x * x).sum::<f32>() / a.len() as f32).sqrt()
}

/// Nível de uma sinusoide de amplitude 0,5.
const NIVEL_TOM: f32 = 0.3535;

fn perto(a: f32, b: f32, margem: f32) -> bool {
    (a - b).abs() <= margem
}

// ---------------------------------------------------------------------------
// Caminhos
// ---------------------------------------------------------------------------

#[test]
fn prefixo_longo_tira_se_quando_o_resto_e_normal() {
    assert_eq!(sem_prefixo_longo(r"\\?\C:\Aulas\a.mp4"), r"C:\Aulas\a.mp4");
    assert_eq!(sem_prefixo_longo(r"\\?\UNC\servidor\partilha\a.mp4"), r"\\servidor\partilha\a.mp4");
    assert_eq!(sem_prefixo_longo(r"C:\Aulas\a.mp4"), r"C:\Aulas\a.mp4");
    // Caminhos de volume (sem letra) ficam como estão.
    assert_eq!(sem_prefixo_longo(r"\\?\Volume{1234}\a.mp4"), r"\\?\Volume{1234}\a.mp4");
}

// ---------------------------------------------------------------------------
// Leitura de um WAV de estéreo a 44,1 kHz
// ---------------------------------------------------------------------------

#[test]
fn wav_estereo_44k_duracao_taxa_e_nivel() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("tom estéreo.wav");
    escrever_wav(&wav, 44_100, 2, 1.0, 2.0);

    let mut fonte = FonteMediaFoundation::abrir(&wav).expect("abrir o WAV");
    assert!(perto(fonte.duracao() as f32, 3.0, 0.05), "duração {}", fonte.duracao());

    let a = fonte.ler(0.0, 3.0).expect("ler");
    // 16 kHz: 3 s são 48 000 amostras (alguma tolerância do reamostrador).
    assert!((a.len() as i64 - 48_000).abs() < 800, "{} amostras", a.len());
    assert!(rms(&a[..14_400]) < 0.02, "o primeiro segundo devia ser silêncio: {}", rms(&a[..14_400]));
    let tom = rms(&a[17_600..46_400]);
    assert!(perto(tom, NIVEL_TOM, 0.05), "nível do tom {tom}");
}

#[test]
fn inicio_a_meio_corta_na_amostra_certa() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("tom.wav");
    escrever_wav(&wav, 44_100, 2, 1.0, 2.0);
    let mut fonte = FonteMediaFoundation::abrir(&wav).unwrap();

    // De 0,5 s a 1,5 s: meio segundo de silêncio e meio de tom (a transição fica na amostra 8000).
    let a = fonte.ler(0.5, 1.0).unwrap();
    assert!((a.len() as i64 - 16_000).abs() < 800, "{} amostras", a.len());
    assert!(rms(&a[..7_200]) < 0.02, "antes do tom: {}", rms(&a[..7_200]));
    assert!(perto(rms(&a[8_800..15_200]), NIVEL_TOM, 0.05), "depois do tom: {}", rms(&a[8_800..15_200]));
}

#[test]
fn ler_para_tras_e_voltar_a_ler_da_o_mesmo() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("tom.wav");
    escrever_wav(&wav, 44_100, 2, 1.0, 2.0);
    let mut fonte = FonteMediaFoundation::abrir(&wav).unwrap();

    let tom = fonte.ler(1.5, 0.5).unwrap();
    assert!(perto(rms(&tom), NIVEL_TOM, 0.05));
    let silencio = fonte.ler(0.0, 0.5).unwrap();
    assert!(rms(&silencio) < 0.02, "{}", rms(&silencio));
    let outra_vez = fonte.ler(1.5, 0.5).unwrap();
    assert!(perto(rms(&outra_vez), NIVEL_TOM, 0.05));
}

#[test]
fn ler_alem_do_fim_devolve_so_o_que_existe() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("tom.wav");
    escrever_wav(&wav, 44_100, 2, 1.0, 2.0);
    let mut fonte = FonteMediaFoundation::abrir(&wav).unwrap();

    let a = fonte.ler(2.9, 5.0).unwrap();
    assert!(a.len() < 2_400, "{} amostras (devia ser ~1600)", a.len());
    let b = fonte.ler(10.0, 1.0).unwrap();
    assert!(b.len() < 800, "{} amostras", b.len());
    assert!(fonte.ler(0.0, 0.0).unwrap().is_empty());
}

#[test]
fn wav_mono_8k_e_reamostrado_para_16k() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("mono 8k.wav");
    escrever_wav(&wav, 8_000, 1, 0.0, 2.0);
    let mut fonte = FonteMediaFoundation::abrir(&wav).unwrap();
    assert!(perto(fonte.duracao() as f32, 2.0, 0.05));
    let a = fonte.ler(0.0, 2.0).unwrap();
    assert!((a.len() as i64 - 32_000).abs() < 800, "{} amostras", a.len());
    assert!(perto(rms(&a[1_600..30_400]), NIVEL_TOM, 0.05), "{}", rms(&a[1_600..30_400]));
}

// ---------------------------------------------------------------------------
// Caminhos difíceis e ficheiros difíceis
// ---------------------------------------------------------------------------

#[test]
fn caminho_com_acentos_espacos_e_prefixo_longo() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("Aula nº 3 — derivação.wav");
    escrever_wav(&wav, 44_100, 2, 0.0, 1.0);
    // canonicalize devolve o caminho com `\\?\` no Windows.
    let com_prefixo = fs::canonicalize(&wav).unwrap();
    assert!(com_prefixo.to_string_lossy().starts_with(r"\\?\"), "{}", com_prefixo.display());
    let mut fonte = FonteMediaFoundation::abrir(&com_prefixo).expect("abrir com \\\\?\\");
    assert!(perto(rms(&fonte.ler(0.0, 1.0).unwrap()), NIVEL_TOM, 0.05));
}

#[test]
fn caminho_com_mais_de_260_caracteres() {
    let pasta = Pasta::nova();
    // Pastas aninhadas até passar bem do MAX_PATH (o `\\?\` deixa o std criá-las).
    let mut fundo = fs::canonicalize(&pasta.0).unwrap();
    while fundo.to_string_lossy().len() < 300 {
        fundo.push("uma pasta com um nome bastante comprido para encher o caminho");
    }
    fs::create_dir_all(&fundo).unwrap();
    let wav = fundo.join("aula.wav");
    escrever_wav(&wav, 44_100, 2, 0.0, 1.0);
    let mut fonte = FonteMediaFoundation::abrir(&wav).expect("abrir um caminho comprido");
    assert!(perto(rms(&fonte.ler(0.0, 1.0).unwrap()), NIVEL_TOM, 0.05));
}

#[test]
fn ficheiro_que_nao_e_media_da_nao_lido_ou_codec_em_falta() {
    let pasta = Pasta::nova();
    let falso = pasta.ficheiro("isto não é um vídeo.mp4");
    fs::write(&falso, "só texto, nenhum vídeo aqui".repeat(1000)).unwrap();
    match FonteMediaFoundation::abrir(&falso) {
        Err(ErroAudio::NaoLido(_)) | Err(ErroAudio::CodecEmFalta(_)) => {}
        Err(outro) => panic!("erro inesperado: {outro:?}"),
        Ok(_) => panic!("um ficheiro de texto não devia abrir"),
    }
}

#[test]
fn ficheiro_inexistente_e_pasta_dao_nao_lido() {
    let pasta = Pasta::nova();
    assert!(matches!(FonteMediaFoundation::abrir(&pasta.ficheiro("não existe.mp4")), Err(ErroAudio::NaoLido(_))));
    assert!(matches!(FonteMediaFoundation::abrir(&pasta.0), Err(ErroAudio::NaoLido(_))));
}

#[test]
fn ficheiro_aberto_por_outra_aplicacao_a_escrever_ainda_se_le() {
    // Uma gravação em curso: o outro programa tem o ficheiro aberto para escrita, a partilhar leitura e escrita.
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("em gravação.wav");
    escrever_wav(&wav, 44_100, 2, 0.0, 1.0);
    let _escritor = OpenOptions::new().write(true).share_mode(7).open(&wav).unwrap();
    let mut fonte = FonteMediaFoundation::abrir(&wav).expect("abrir um ficheiro em uso");
    assert!(perto(rms(&fonte.ler(0.0, 1.0).unwrap()), NIVEL_TOM, 0.05));
}

#[test]
fn ficheiro_bloqueado_em_exclusivo_da_nao_lido() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("bloqueado.wav");
    escrever_wav(&wav, 44_100, 2, 0.0, 1.0);
    let _exclusivo = OpenOptions::new().read(true).write(true).share_mode(0).open(&wav).unwrap();
    assert!(matches!(FonteMediaFoundation::abrir(&wav), Err(ErroAudio::NaoLido(_))));
}

#[test]
fn cada_thread_inicia_e_desfaz_o_seu_com_e_media_foundation() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("tom.wav");
    escrever_wav(&wav, 44_100, 2, 0.0, 1.0);
    // Três threads, uma depois da outra (a reutilização da thread do SO) e duas ao mesmo tempo.
    for _ in 0..3 {
        let w = wav.clone();
        std::thread::spawn(move || {
            let mut f = FonteMediaFoundation::abrir(&w).unwrap();
            assert!(perto(rms(&f.ler(0.0, 1.0).unwrap()), NIVEL_TOM, 0.05));
        })
        .join()
        .unwrap();
    }
    let juntas: Vec<_> = (0..2)
        .map(|_| {
            let w = wav.clone();
            std::thread::spawn(move || {
                let mut f = FonteMediaFoundation::abrir(&w).unwrap();
                f.ler(0.0, 1.0).unwrap().len()
            })
        })
        .collect();
    for j in juntas {
        assert!((j.join().unwrap() as i64 - 16_000).abs() < 800);
    }
}

// ---------------------------------------------------------------------------
// Da fonte real à transcrição (com um motor falso)
// ---------------------------------------------------------------------------

struct MotorQueConta {
    amostras: usize,
    nivel: f32,
}

impl Reconhecedor for MotorQueConta {
    fn transcrever(&mut self, amostras: &[f32], _: &str, _: &str, _: &dyn Fn(f32), _: &AtomicBool) -> Result<Vec<Segmento>, ErroMotor> {
        self.amostras += amostras.len();
        self.nivel = rms(amostras);
        Ok(vec![Segmento { inicio: 0.5, fim: 1.0, texto: "Olá".into(), orador: None, extra: Default::default() }])
    }
}

#[test]
fn transcrever_um_wav_real_entrega_o_audio_inteiro_ao_motor() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("aula.wav");
    escrever_wav(&wav, 44_100, 2, 0.0, 4.0);
    let mut fonte = FonteMediaFoundation::abrir(&wav).unwrap();
    let mut motor = MotorQueConta { amostras: 0, nivel: 0.0 };
    let segs = transcrever(&mut fonte, &mut motor, "", IdiomaAula::Portugues, &|_| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(segs.len(), 1);
    assert!((motor.amostras as i64 - 64_000).abs() < 800, "{}", motor.amostras);
    assert!(perto(motor.nivel, NIVEL_TOM, 0.05), "{}", motor.nivel);
}

// ---------------------------------------------------------------------------
// MP4 sem faixa de áudio (gerado com o sink writer; precisa do codificador H.264 do Windows)
// ---------------------------------------------------------------------------

fn gerar_mp4_sem_som(caminho: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    fn pacote(a: u32, b: u32) -> u64 {
        (u64::from(a) << 32) | u64::from(b)
    }
    const LARGURA: u32 = 320;
    const ALTURA: u32 = 240;
    const FOTOGRAMAS: i64 = 30;
    const HNS_POR_FOTOGRAMA: i64 = 10_000_000 / 15;

    let url: Vec<u16> = caminho.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: tudo o que se passa são objetos COM válidos e buffers que vivem até ao fim de cada chamada;
    // o par Startup/Shutdown e CoInitialize/CoUninitialize fecha-se no fim, na mesma thread.
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).map_err(|e| e.message())?;
        let resultado = (|| -> Result<(), windows::core::Error> {
            let escritor = MFCreateSinkWriterFromURL(PCWSTR(url.as_ptr()), None::<&IMFByteStream>, None::<&IMFAttributes>)?;
            let preparar = |subtipo: &windows::core::GUID, com_debito: bool| -> Result<IMFMediaType, windows::core::Error> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, subtipo)?;
                if com_debito {
                    t.SetUINT32(&MF_MT_AVG_BITRATE, 400_000)?;
                }
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pacote(LARGURA, ALTURA))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pacote(15, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pacote(1, 1))?;
                Ok(t)
            };
            let indice = escritor.AddStream(&preparar(&MFVideoFormat_H264, true)?)?;
            escritor.SetInputMediaType(indice, &preparar(&MFVideoFormat_NV12, false)?, None::<&IMFAttributes>)?;
            escritor.BeginWriting()?;
            let tamanho = LARGURA * ALTURA * 3 / 2;
            for i in 0..FOTOGRAMAS {
                let buffer = MFCreateMemoryBuffer(tamanho)?;
                let mut ptr: *mut u8 = std::ptr::null_mut();
                buffer.Lock(&mut ptr, None, None)?;
                // NV12 preto: luma 16, crominância 128.
                let luma = (LARGURA * ALTURA) as usize;
                std::ptr::write_bytes(ptr, 16, luma);
                std::ptr::write_bytes(ptr.add(luma), 128, tamanho as usize - luma);
                buffer.Unlock()?;
                buffer.SetCurrentLength(tamanho)?;
                let amostra = MFCreateSample()?;
                amostra.AddBuffer(&buffer)?;
                amostra.SetSampleTime(i * HNS_POR_FOTOGRAMA)?;
                amostra.SetSampleDuration(HNS_POR_FOTOGRAMA)?;
                escritor.WriteSample(indice, &amostra)?;
            }
            escritor.Finalize()
        })();
        let _ = MFShutdown();
        if com {
            CoUninitialize();
        }
        resultado.map_err(|e| format!("{} (0x{:08X})", e.message(), e.code().0 as u32))
    }
}

#[test]
fn mp4_sem_faixa_de_audio_da_sem_som() {
    let pasta = Pasta::nova();
    let mp4 = pasta.ficheiro("só imagem.mp4");
    if let Err(e) = gerar_mp4_sem_som(&mp4) {
        // Sem o codificador H.264 do Windows (imagens de servidor sem Media Foundation) não há como fabricar
        // o vídeo: o caso fica por verificar neste computador, e diz-se alto em vez de passar calado.
        eprintln!("SALTADO: não foi possível gerar o MP4 sem som ({e})");
        return;
    }
    match FonteMediaFoundation::abrir(&mp4) {
        Err(ErroAudio::SemSom) => {}
        Err(outro) => panic!("esperava SemSom, veio {outro:?}"),
        Ok(_) => panic!("um vídeo sem áudio não devia abrir como fonte de áudio"),
    }
}
