//! Testes do áudio por Media Foundation. Só correm no Windows (no Actions: `windows.yml`).
//!
//! O módulo compila-se aqui diretamente (`#[path]`), sem passar pela biblioteca do Tauri: o executável de
//! testes não leva o Tauri atrás (e por isso não precisa do manifesto do Windows que o Tauri exige).
#![cfg(windows)]
#![allow(dead_code)]

#[path = "../src/plataforma/audio.rs"]
mod audio;

use audio::{diagnostico_da_abertura, sem_prefixo_longo, FonteMediaFoundation};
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
    // Para lá do fim: o Windows pode recusar o salto (MF_E_INVALIDREQUEST); a fonte tem de dar uma leitura vazia.
    let b = fonte.ler(10.0, 1.0).unwrap();
    assert!(b.is_empty(), "{} amostras para lá do fim", b.len());
    let c = fonte.ler(1_000.0, 1.0).unwrap();
    assert!(c.is_empty(), "{} amostras muito para lá do fim", c.len());
    assert!(fonte.ler(0.0, 0.0).unwrap().is_empty());
}

#[test]
fn sem_duracao_declarada_ler_alem_do_fim_da_vazio_e_a_fonte_continua_a_servir() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("tom.wav");
    escrever_wav(&wav, 44_100, 2, 1.0, 2.0);
    let mut fonte = FonteMediaFoundation::abrir_sem_duracao(&wav).unwrap();
    assert_eq!(fonte.duracao(), 0.0);

    // Salto para lá do fim: recusado, falhado na leitura ou direto ao fim do fluxo, acaba sempre em vazio.
    for inicio in [3.5, 10.0, 1_000.0] {
        let a = fonte.ler(inicio, 1.0).unwrap();
        assert!(a.is_empty(), "{} amostras aos {inicio} s", a.len());
    }
    // Depois disso, uma leitura normal sai no sítio certo (silêncio até 1 s, depois o tom).
    let a = fonte.ler(0.5, 1.0).unwrap();
    assert!((a.len() as i64 - 16_000).abs() < 800, "{} amostras", a.len());
    assert!(rms(&a[..7_200]) < 0.02, "antes do tom: {}", rms(&a[..7_200]));
    assert!(perto(rms(&a[8_800..15_200]), NIVEL_TOM, 0.05), "depois do tom: {}", rms(&a[8_800..15_200]));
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

fn pasta_funda(pasta: &Pasta) -> PathBuf {
    // Pastas aninhadas até passar bem do MAX_PATH (o `\\?\` deixa o std criá-las).
    let mut fundo = fs::canonicalize(&pasta.0).unwrap();
    while fundo.to_string_lossy().len() < 300 {
        fundo.push("uma pasta com um nome bastante comprido para encher o caminho");
    }
    fs::create_dir_all(&fundo).unwrap();
    fundo
}

#[test]
fn caminho_com_mais_de_260_caracteres_com_prefixo() {
    let pasta = Pasta::nova();
    let wav = pasta_funda(&pasta).join("aula.wav");
    escrever_wav(&wav, 44_100, 2, 0.0, 1.0);
    let mut fonte = FonteMediaFoundation::abrir(&wav).expect("abrir um caminho comprido");
    assert!(perto(rms(&fonte.ler(0.0, 1.0).unwrap()), NIVEL_TOM, 0.05));
}

#[test]
fn caminho_com_mais_de_260_caracteres_sem_prefixo() {
    // O que um diálogo de ficheiros entrega: `C:\…` normal e comprido (o canonicalize acima esconde este caso).
    let pasta = Pasta::nova();
    let wav = pasta_funda(&pasta).join("aula.wav");
    escrever_wav(&wav, 44_100, 2, 0.0, 1.0);
    let simples = PathBuf::from(sem_prefixo_longo(&wav.to_string_lossy()));
    assert!(!simples.to_string_lossy().starts_with(r"\\?\") && simples.to_string_lossy().len() > 260, "{}", simples.display());
    let mut fonte = FonteMediaFoundation::abrir(&simples).expect("abrir um caminho comprido sem prefixo");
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
    // Uma cópia ou gravação em curso, com o áudio já no disco: o outro programa tem o ficheiro aberto para
    // escrita e deixa os outros ler (1: só ler, o mais comum; 7: ler, escrever e apagar).
    for partilha in [1, 7] {
        let pasta = Pasta::nova();
        let wav = pasta.ficheiro("em gravação.wav");
        escrever_wav(&wav, 44_100, 2, 0.0, 1.0);
        let _escritor = OpenOptions::new().write(true).share_mode(partilha).open(&wav).unwrap();
        let mut fonte = FonteMediaFoundation::abrir(&wav)
            .unwrap_or_else(|e| panic!("abrir um ficheiro em uso (partilha {partilha}): {e:?}; {}", diagnostico_da_abertura(&wav)));
        let nivel = rms(&fonte.ler(0.0, 1.0).unwrap_or_else(|e| panic!("ler um ficheiro em uso (partilha {partilha}): {e:?}")));
        assert!(perto(nivel, NIVEL_TOM, 0.05), "partilha {partilha}: nível {nivel}");
    }
}

#[test]
fn gravacao_incompleta_ainda_em_uso_diz_que_esta_em_uso_e_nao_que_falta_o_codec() {
    // Um MP4 a meio da gravação: o índice (`moov`) só se escreve no fim, e até lá nenhum leitor o abre.
    let pasta = Pasta::nova();
    let mp4 = pasta.ficheiro("aula a gravar.mp4");
    let mut escritor = OpenOptions::new().write(true).create_new(true).share_mode(1).open(&mp4).unwrap();
    escritor.write_all(b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isommp41").unwrap();
    escritor.write_all(b"\x00\x00\x00\x00mdat").unwrap();
    escritor.write_all(&[0x21; 100_000]).unwrap();

    match FonteMediaFoundation::abrir(&mp4) {
        Err(ErroAudio::NaoLido(m)) if m.contains("a ser usado por outra aplicação") => {}
        Err(outro) => panic!("esperava 'em uso', veio {outro:?}; {}", diagnostico_da_abertura(&mp4)),
        Ok(_) => panic!("um MP4 sem índice não devia abrir; {}", diagnostico_da_abertura(&mp4)),
    }
    // Fechado o escritor, o ficheiro continua estragado, mas já não está em uso.
    drop(escritor);
    let erro = FonteMediaFoundation::abrir(&mp4).err().expect("um MP4 sem índice não devia abrir");
    assert!(!erro.to_string().contains("a ser usado"), "{erro:?}; {}", diagnostico_da_abertura(&mp4));
}

#[test]
fn ficheiro_bloqueado_em_exclusivo_diz_que_esta_em_uso() {
    let pasta = Pasta::nova();
    let wav = pasta.ficheiro("bloqueado.wav");
    escrever_wav(&wav, 44_100, 2, 0.0, 1.0);
    let _exclusivo = OpenOptions::new().read(true).write(true).share_mode(0).open(&wav).unwrap();
    match FonteMediaFoundation::abrir(&wav) {
        Err(ErroAudio::NaoLido(m)) if m.contains("a ser usado por outra aplicação") => {}
        Err(outro) => panic!("esperava 'em uso', veio {outro:?}; {}", diagnostico_da_abertura(&wav)),
        Ok(_) => panic!("um ficheiro em exclusivo não devia abrir"),
    }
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
    assert_eq!(segs.segmentos.len(), 1);
    assert!((motor.amostras as i64 - 64_000).abs() < 800, "{}", motor.amostras);
    assert!(perto(motor.nivel, NIVEL_TOM, 0.05), "{}", motor.nivel);
}

// ---------------------------------------------------------------------------
// MP4 gerados com o sink writer do Windows (AAC e, se houver codificador, H.264)
// ---------------------------------------------------------------------------

/// Escreve um MP4 com `segundos` de duração. `audio`: sinal mono (tempo em segundos -> amostra) que se grava em
/// AAC estéreo a 44,1 kHz; `video`: fotogramas pretos de 1 por segundo em H.264.
fn gerar_mp4(caminho: &Path, segundos: u32, audio: Option<&dyn Fn(f64) -> f32>, video: bool) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    fn pacote(a: u32, b: u32) -> u64 {
        (u64::from(a) << 32) | u64::from(b)
    }
    const LARGURA: u32 = 320;
    const ALTURA: u32 = 240;
    const HNS_SEGUNDO: i64 = 10_000_000;
    const TAXA: u32 = 44_100;

    let url: Vec<u16> = caminho.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: tudo o que se passa são objetos COM válidos e buffers que vivem até ao fim de cada chamada;
    // os pares Startup/Shutdown e CoInitialize/CoUninitialize fecham-se no fim, na mesma thread.
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).map_err(|e| e.message())?;
        let resultado = (|| -> Result<(), windows::core::Error> {
            let escritor = MFCreateSinkWriterFromURL(PCWSTR(url.as_ptr()), None::<&IMFByteStream>, None::<&IMFAttributes>)?;

            let tipo_video = |subtipo: &windows::core::GUID, com_debito: bool| -> Result<IMFMediaType, windows::core::Error> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, subtipo)?;
                if com_debito {
                    t.SetUINT32(&MF_MT_AVG_BITRATE, 400_000)?;
                }
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pacote(LARGURA, ALTURA))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pacote(1, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pacote(1, 1))?;
                Ok(t)
            };
            let tipo_audio = |subtipo: &windows::core::GUID, alinhamento: u32, bytes_por_s: u32| -> Result<IMFMediaType, windows::core::Error> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetGUID(&MF_MT_SUBTYPE, subtipo)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, TAXA)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, alinhamento)?;
                t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes_por_s)?;
                Ok(t)
            };
            let amostra_de = |bytes: &[u8], tempo: i64| -> Result<IMFSample, windows::core::Error> {
                let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
                let mut ptr: *mut u8 = std::ptr::null_mut();
                buffer.Lock(&mut ptr, None, None)?;
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
                buffer.Unlock()?;
                buffer.SetCurrentLength(bytes.len() as u32)?;
                let a = MFCreateSample()?;
                a.AddBuffer(&buffer)?;
                a.SetSampleTime(tempo)?;
                a.SetSampleDuration(HNS_SEGUNDO)?;
                Ok(a)
            };

            let indice_video = if video {
                let i = escritor.AddStream(&tipo_video(&MFVideoFormat_H264, true)?)?;
                escritor.SetInputMediaType(i, &tipo_video(&MFVideoFormat_NV12, false)?, None::<&IMFAttributes>)?;
                Some(i)
            } else {
                None
            };
            let indice_audio = if audio.is_some() {
                let i = escritor.AddStream(&tipo_audio(&MFAudioFormat_AAC, 1, 16_000)?)?;
                escritor.SetInputMediaType(i, &tipo_audio(&MFAudioFormat_PCM, 4, TAXA * 4)?, None::<&IMFAttributes>)?;
                Some(i)
            } else {
                None
            };
            escritor.BeginWriting()?;

            let mut preto = vec![16u8; (LARGURA * ALTURA) as usize];
            preto.extend(std::iter::repeat(128u8).take((LARGURA * ALTURA / 2) as usize));
            for seg in 0..i64::from(segundos) {
                let tempo = seg * HNS_SEGUNDO;
                if let (Some(i), Some(f)) = (indice_audio, audio) {
                    let mut pcm: Vec<u8> = Vec::with_capacity(TAXA as usize * 4);
                    for n in 0..TAXA {
                        let t = seg as f64 + f64::from(n) / f64::from(TAXA);
                        let v = (f(t).clamp(-1.0, 1.0) * 32767.0) as i16;
                        pcm.extend_from_slice(&v.to_le_bytes());
                        pcm.extend_from_slice(&v.to_le_bytes());
                    }
                    escritor.WriteSample(i, &amostra_de(&pcm, tempo)?)?;
                }
                if let Some(i) = indice_video {
                    escritor.WriteSample(i, &amostra_de(&preto, tempo)?)?;
                }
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

/// MP4 com AAC (e vídeo H.264 preto, se o Windows o codificar). Se não conseguir o AAC, o teste FALHA (não salta).
fn gerar_aac(caminho: &Path, segundos: u32, sinal: &dyn Fn(f64) -> f32) {
    if let Err(e) = gerar_mp4(caminho, segundos, Some(sinal), true) {
        eprintln!("sem vídeo H.264 neste Windows ({e}): o MP4 de teste leva só o AAC");
        gerar_mp4(caminho, segundos, Some(sinal), false).expect("gerar o MP4 com AAC (o Windows tem de codificar AAC)");
    }
}

fn seno(freq: f64, amplitude: f32, t: f64) -> f32 {
    amplitude * (2.0 * std::f64::consts::PI * freq * t).sin() as f32
}

#[test]
fn aac_em_mp4_posicao_da_transicao_depois_de_saltar() {
    let pasta = Pasta::nova();
    let mp4 = pasta.ficheiro("aula aac.mp4");
    // 0–10 s silêncio, depois um tom até aos 30 s.
    gerar_aac(&mp4, 30, &|t| if t < 10.0 { 0.0 } else { seno(440.0, 0.5, t) });
    let mut fonte = FonteMediaFoundation::abrir(&mp4).expect("abrir o MP4");
    assert!(perto(fonte.duracao() as f32, 30.0, 0.5), "duração {}", fonte.duracao());

    // Lê de 8 s a 12 s: a transição fica 2 s (32 000 amostras) depois do início pedido.
    let a = fonte.ler(8.0, 4.0).unwrap();
    assert!((a.len() as i64 - 64_000).abs() < 1_600, "{} amostras", a.len());
    let primeira_com_tom = a.chunks(160).position(|j| rms(j) > 0.15).expect("tem de haver tom") * 160;
    // O AAC tem um atraso do codificador (~50 ms): margem de 100 ms para cada lado.
    assert!((primeira_com_tom as i64 - 32_000).abs() <= 1_600, "o tom começou na amostra {primeira_com_tom}, esperava ~32000");
    assert!(rms(&a[..30_000]) < 0.03, "antes do tom: {}", rms(&a[..30_000]));
    assert!(perto(rms(&a[34_000..62_000]), NIVEL_TOM, 0.07), "depois do tom: {}", rms(&a[34_000..62_000]));
}

#[test]
fn aac_em_mp4_ler_em_dois_blocos_da_o_mesmo_que_ler_de_seguida() {
    let pasta = Pasta::nova();
    let mp4 = pasta.ficheiro("aula aac.mp4");
    // A frequência muda de 5 em 5 s: um desvio na junção dos blocos veria-se.
    gerar_aac(&mp4, 60, &|t| seno(300.0 + 100.0 * (t / 5.0).floor() % 400.0, 0.5, t));
    let mut fonte = FonteMediaFoundation::abrir(&mp4).expect("abrir o MP4");

    let inteiro = fonte.ler(0.0, 40.0).unwrap();
    let mut em_dois = fonte.ler(0.0, 20.0).unwrap();
    em_dois.extend(fonte.ler(20.0, 20.0).unwrap());
    assert!((inteiro.len() as i64 - 640_000).abs() < 1_600, "{}", inteiro.len());
    // O segundo bloco recomeça o reamostrador numa fronteira de fotograma AAC: a grelha de 16 kHz pode ficar
    // deslocada de uma fração de amostra (e a leitura de uma amostra inteira). Compara-se com o melhor
    // alinhamento de ±2 amostras: um deslocamento de uma amostra dá ~0,12 de diferença máxima, e um buraco ou
    // uma repetição a sério (mesmo de 20 ms = 320 amostras) dá ~1, por isso o limite é 0,2. A verificação do
    // comprimento só apanha diferenças grandes; é a comparação amostra a amostra que apanha um buraco de 20 ms.
    assert!((inteiro.len() as i64 - em_dois.len() as i64).abs() <= 8, "{} contra {}", inteiro.len(), em_dois.len());
    let junta = 320_000i64; // aos 20 s: uma janela de 10 ms em volta fica de fora
    let pior_por_alinhamento: Vec<(i64, f32)> = (-2i64..=2)
        .map(|desvio| {
            let pior = (0..inteiro.len() as i64)
                .filter(|i| (i - junta).abs() > 160)
                .filter_map(|i| em_dois.get((i + desvio) as usize).map(|b| (inteiro[i as usize] - b).abs()))
                .fold(0.0f32, f32::max);
            (desvio, pior)
        })
        .collect();
    // Para lá do fim do MP4 (que tem 60 s): leitura vazia, sem erro.
    assert!(fonte.ler(75.0, 2.0).unwrap().is_empty(), "esperava uma leitura vazia depois do fim do MP4");
    let (desvio, pior) = pior_por_alinhamento.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    assert!(pior < 0.2, "melhor alinhamento {desvio}: diferença máxima {pior} ({pior_por_alinhamento:?})");
}

/// Motor que procura marcadores (rajadas de 0,5 s muito mais fortes que o resto) e devolve um segmento em cada um.
struct MotorDeMarcadores {
    blocos: usize,
    total: usize,
}

impl Reconhecedor for MotorDeMarcadores {
    fn transcrever(&mut self, amostras: &[f32], _: &str, _: &str, _: &dyn Fn(f32), _: &AtomicBool) -> Result<Vec<Segmento>, ErroMotor> {
        self.blocos += 1;
        self.total += amostras.len();
        let mut segs = Vec::new();
        let mut i = 0;
        let janela = 1_600;
        while i + janela <= amostras.len() {
            if rms(&amostras[i..i + janela]) > 0.4 {
                let inicio = i;
                while i + janela <= amostras.len() && rms(&amostras[i..i + janela]) > 0.4 {
                    i += janela;
                }
                let (a, b) = (inicio as f64 / 16_000.0, i as f64 / 16_000.0);
                segs.push(Segmento { inicio: a, fim: b, texto: format!("marcador {}", segs.len() + 1000 * self.blocos), orador: None, extra: Default::default() });
            } else {
                i += janela;
            }
        }
        Ok(segs)
    }
}

#[test]
fn transcrever_mais_de_320_s_de_aac_com_marcadores_dos_dois_lados_do_corte() {
    let pasta = Pasta::nova();
    let mp4 = pasta.ficheiro("aula longa.mp4");
    // Tom fraco; pausa aos 305–306 s (aí cai o corte, ~305,05 s); rajadas fortes de 0,5 s aos 100, 304, 307 e 395 s.
    let rajadas = [100.0, 304.0, 307.0, 395.0];
    gerar_aac(&mp4, 400, &|t| {
        if (305.0..306.0).contains(&t) {
            0.0
        } else if rajadas.iter().any(|r| t >= *r && t < *r + 0.5) {
            seno(1000.0, 0.8, t)
        } else {
            seno(440.0, 0.2, t)
        }
    });
    let mut fonte = FonteMediaFoundation::abrir(&mp4).expect("abrir o MP4");
    let mut motor = MotorDeMarcadores { blocos: 0, total: 0 };
    let res = transcrever(&mut fonte, &mut motor, "", IdiomaAula::Portugues, &|_| {}, &AtomicBool::new(false)).unwrap();

    assert_eq!(motor.blocos, 2, "esperava 2 blocos");
    assert!((res.duracao_lida - 400.0).abs() < 1.0, "{}", res.duracao_lida);
    assert!((motor.total as i64 - 6_400_000).abs() < 16_000, "{} amostras no total", motor.total);
    // Cada rajada aparece uma vez (nenhuma perdida nem repetida no corte), no sítio certo (±0,15 s; as
    // rajadas de 0,5 s com janelas de 0,1 s dão uma margem de 0,1 s mais o atraso do AAC).
    assert_eq!(res.segmentos.len(), 4, "{:?}", res.segmentos);
    for (seg, esperado) in res.segmentos.iter().zip(rajadas) {
        assert!((seg.inicio - esperado).abs() < 0.15, "rajada em {}, esperava {esperado}", seg.inicio);
        assert!((seg.fim - esperado - 0.5).abs() < 0.2, "fim em {}, esperava {}", seg.fim, esperado + 0.5);
    }
}

#[test]
fn mp4_sem_faixa_de_audio_da_sem_som() {
    let pasta = Pasta::nova();
    let mp4 = pasta.ficheiro("só imagem.mp4");
    if let Err(e) = gerar_mp4(&mp4, 3, None, true) {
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

#[test]
fn mp4_sem_faixa_de_audio_em_uso_por_outra_aplicacao_continua_a_dar_sem_som() {
    let pasta = Pasta::nova();
    let mp4 = pasta.ficheiro("só imagem em uso.mp4");
    if let Err(e) = gerar_mp4(&mp4, 3, None, true) {
        eprintln!("SALTADO: não foi possível gerar o MP4 sem som ({e})");
        return;
    }
    let _escritor = OpenOptions::new().write(true).share_mode(1).open(&mp4).unwrap();
    match FonteMediaFoundation::abrir(&mp4) {
        Err(ErroAudio::SemSom) => {}
        Err(outro) => panic!("esperava SemSom, veio {outro:?}; {}", diagnostico_da_abertura(&mp4)),
        Ok(_) => panic!("um vídeo sem áudio não devia abrir como fonte de áudio"),
    }
}
