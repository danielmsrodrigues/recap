//! O MotorProcesso contra um motor falso que é um processo de verdade (`src/bin/motor_falso.rs`).
//! O comportamento do falso vem do ficheiro "modelo": palavras separadas por espaços, cada uma
//! opcionalmente com o prefixo `vulkan:` ou `cpu:` para valer só para um dos dois executáveis.

use nucleo::motor::{
    encerrar_com_limite, insistir_em_segundo_plano, Encerramento, ErroMotor, MotorProcesso, OpcoesMotor, ProcessoFilho,
    Reconhecedor, NOME_CPU, NOME_VULKAN,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

const FALSO: &str = env!("CARGO_BIN_EXE_motor_falso");

/// Pasta temporária que se apaga sozinha, com a pasta dos executáveis e o "modelo".
struct Cenario {
    raiz: PathBuf,
    bin: PathBuf,
    modelo: PathBuf,
}

impl Cenario {
    /// `instalados`: quais dos executáveis existem; `comportamento`: o conteúdo do modelo.
    fn novo(instalados: &[&str], comportamento: &str) -> Cenario {
        static N: AtomicU32 = AtomicU32::new(0);
        let raiz = std::env::temp_dir().join(format!("recap-teste-motor-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let bin = raiz.join("bin");
        fs::create_dir_all(&bin).unwrap();
        for nome in instalados {
            fs::copy(FALSO, bin.join(format!("{nome}{}", std::env::consts::EXE_SUFFIX))).unwrap();
        }
        let modelo = raiz.join("modelo.ggml");
        fs::write(&modelo, comportamento).unwrap();
        Cenario { raiz, bin, modelo }
    }

    fn opcoes(&self, tempo_pronto_ms: u64) -> OpcoesMotor {
        OpcoesMotor {
            tempo_pronto: Duration::from_millis(tempo_pronto_ms),
            pasta_temporaria: Some(self.raiz.join("tmp")),
            ..OpcoesMotor::default()
        }
    }

    fn abrir(&self, tempo_pronto_ms: u64) -> Result<MotorProcesso, ErroMotor> {
        MotorProcesso::abrir_com(&self.bin, &self.modelo, &self.opcoes(tempo_pronto_ms))
    }

    /// Último ficheiro de áudio que o motor falso recebeu.
    fn ultimo_wav(&self) -> PathBuf {
        let t = fs::read_to_string(format!("{}.wav", self.modelo.display())).expect("o motor falso não recebeu nenhum pedido");
        PathBuf::from(t.trim())
    }

    fn batimentos(&self, variante: &str) -> u64 {
        fs::metadata(format!("{}.{variante}.bat", self.modelo.display())).map(|m| m.len()).unwrap_or(0)
    }

    /// O motor falso bate num ficheiro de 20 em 20 ms enquanto está vivo: se o ficheiro pára de crescer, morreu.
    fn esta_vivo(&self, variante: &str) -> bool {
        let antes = self.batimentos(variante);
        std::thread::sleep(Duration::from_millis(400));
        self.batimentos(variante) > antes
    }
}

impl Drop for Cenario {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

fn sem_progresso(_: f32) {}

fn transcrever_simples(m: &mut MotorProcesso) -> Result<Vec<nucleo::Segmento>, ErroMotor> {
    m.transcrever(&[0.5, -0.5, 0.25], "es", "", &sem_progresso, &AtomicBool::new(false))
}

/// Corre `f` numa thread e falha (em vez de ficar à espera para sempre) se passar do limite.
fn com_limite<T: Send + 'static>(segundos: u64, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(segundos)).expect("ficou à espera para sempre")
}

#[test]
fn abre_o_vulkan_quando_ele_diz_pronto_e_transcreve() {
    let c = Cenario::novo(&[NOME_VULKAN, NOME_CPU], "vulkan:gpu=NVIDIA_Teste");
    let mut m = c.abrir(5_000).unwrap();
    assert_eq!(m.gpu(), Some("NVIDIA Teste"));
    assert_eq!(m.motivo_sem_gpu(), None);
    assert!(m.utilizavel());
    let segs = transcrever_simples(&mut m).unwrap();
    assert_eq!(segs.len(), 1);
    assert_eq!(segs[0].texto, "vulkan: 3 amostras, soma 0.25, idioma es, prompt \"\"");
    assert!((segs[0].fim - 2.5).abs() < 1e-9);
}

#[test]
fn o_audio_e_o_prompt_chegam_ao_motor_sem_alteracoes() {
    let c = Cenario::novo(&[NOME_CPU], "");
    let mut m = c.abrir(5_000).unwrap();
    let amostras: Vec<f32> = (0..4000).map(|i| (i as f32) / 4000.0).collect();
    let soma: f32 = amostras.iter().sum();
    let segs = m.transcrever(&amostras, "pt", "derivada \"parcial\"", &sem_progresso, &AtomicBool::new(false)).unwrap();
    assert_eq!(segs[0].texto, format!("cpu: 4000 amostras, soma {soma}, idioma pt, prompt \"derivada \\\"parcial\\\"\""));
}

#[test]
fn o_progresso_chega_ao_chamador_por_ordem() {
    let c = Cenario::novo(&[NOME_CPU], "progresso");
    let mut m = c.abrir(5_000).unwrap();
    let vistos = std::cell::RefCell::new(Vec::new());
    m.transcrever(&[0.0; 10], "es", "", &|p| vistos.borrow_mut().push(p), &AtomicBool::new(false)).unwrap();
    assert_eq!(*vistos.borrow(), vec![0.25, 0.5, 0.75]);
}

#[test]
fn o_mesmo_motor_atende_varios_pedidos() {
    let c = Cenario::novo(&[NOME_CPU], "");
    let mut m = c.abrir(5_000).unwrap();
    for _ in 0..3 {
        assert_eq!(transcrever_simples(&mut m).unwrap().len(), 1);
    }
    assert!(m.utilizavel());
}

#[test]
fn vulkan_que_sai_sem_dizer_pronto_abre_o_de_processador_e_fica_registado() {
    let c = Cenario::novo(&[NOME_VULKAN, NOME_CPU], "vulkan:sai_antes_do_pronto");
    let mut m = c.abrir(5_000).unwrap();
    assert_eq!(m.gpu(), None);
    let motivo = m.motivo_sem_gpu().expect("devia ficar registado porque não abriu o Vulkan");
    assert!(motivo.contains("falha ao carregar o driver"), "o motivo traz o stderr do motor: {motivo}");
    assert!(motivo.contains("7"), "e o código de saída: {motivo}");
    assert!(transcrever_simples(&mut m).unwrap()[0].texto.starts_with("cpu:"));
}

#[test]
fn vulkan_que_nao_diz_pronto_a_tempo_e_morto_e_abre_o_de_processador() {
    let c = Cenario::novo(&[NOME_VULKAN, NOME_CPU], "vulkan:nao_pronto vulkan:batimento");
    let inicio = Instant::now();
    let m = c.abrir(600).unwrap();
    assert!(c.batimentos("vulkan") > 0, "o Vulkan falso chegou a arrancar");
    assert!(inicio.elapsed() < Duration::from_secs(5), "{:?}", inicio.elapsed());
    let motivo = m.motivo_sem_gpu().unwrap();
    assert!(motivo.contains("não ficou pronto"), "{motivo}");
    assert!(!c.esta_vivo("vulkan"), "o Vulkan que não respondeu tem de ser morto");
}

#[test]
fn vulkan_que_diz_erro_ao_abrir_passa_ao_de_processador() {
    let c = Cenario::novo(&[NOME_VULKAN, NOME_CPU], "vulkan:erro_ao_abrir");
    let m = c.abrir(5_000).unwrap();
    let motivo = m.motivo_sem_gpu().unwrap();
    assert!(motivo.contains("Vulkan indisponível"), "{motivo}");
}

#[test]
fn sem_o_executavel_do_vulkan_vai_direto_ao_de_processador() {
    let c = Cenario::novo(&[NOME_CPU], "");
    let mut m = c.abrir(5_000).unwrap();
    assert_eq!(m.gpu(), None);
    assert!(m.motivo_sem_gpu().unwrap().contains("não está instalado"));
    assert!(transcrever_simples(&mut m).is_ok());
}

#[test]
fn se_o_de_processador_tambem_falha_o_erro_diz_porque() {
    let c = Cenario::novo(&[NOME_VULKAN, NOME_CPU], "erro_ao_abrir");
    match c.abrir(5_000) {
        Err(ErroMotor::Falhou(m)) | Err(ErroMotor::Arranque(m)) => assert!(m.contains("Vulkan indisponível") || m.contains("AVX2"), "{m}"),
        Err(outro) => panic!("{outro:?}"),
        Ok(_) => panic!("não devia abrir"),
    }
}

#[test]
fn sem_nenhum_executavel_diz_que_o_motor_nao_esta_instalado() {
    let c = Cenario::novo(&[], "");
    assert!(matches!(c.abrir(1_000), Err(ErroMotor::NaoEncontrado(_))));
}

#[test]
fn se_o_vulkan_abre_mas_morre_numa_transcricao_o_erro_volta_ao_chamador() {
    // Quem decide o que fazer é o chamador: o motor não troca de executável a meio.
    let c = Cenario::novo(&[NOME_VULKAN, NOME_CPU], "vulkan:morre_no_pedido");
    let mut m = c.abrir(5_000).unwrap();
    assert!(matches!(transcrever_simples(&mut m), Err(ErroMotor::Morreu { .. })));
    assert!(!m.utilizavel());
}

#[test]
fn cancelar_mata_o_processo_em_menos_de_2_segundos() {
    let c = Cenario::novo(&[NOME_CPU], "lento cpu:batimento");
    let mut m = c.abrir(5_000).unwrap();
    assert!(c.esta_vivo("cpu"), "o motor falso devia estar a bater antes de cancelar");
    let cancelado = Arc::new(AtomicBool::new(false));
    let c2 = cancelado.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        c2.store(true, Ordering::SeqCst);
    });
    let inicio = Instant::now();
    let r = m.transcrever(&[0.0; 100], "es", "", &sem_progresso, &cancelado);
    let gasto = inicio.elapsed();
    assert_eq!(r, Err(ErroMotor::Cancelado));
    assert!(gasto < Duration::from_secs(2), "demorou {gasto:?}");
    assert!(!c.esta_vivo("cpu"), "o processo tem de ter morrido");
    assert!(!c.ultimo_wav().exists(), "o áudio é da aula: não pode ficar");
    // Depois de cancelar o motor já não serve, e diz-o de imediato.
    assert!(!m.utilizavel());
    let t = Instant::now();
    assert_eq!(transcrever_simples(&mut m), Err(ErroMotor::Inutilizavel));
    assert!(t.elapsed() < Duration::from_millis(500));
}

#[test]
fn cancelar_antes_de_comecar_nao_toca_no_motor() {
    let c = Cenario::novo(&[NOME_CPU], "");
    let mut m = c.abrir(5_000).unwrap();
    let r = m.transcrever(&[0.0; 4], "es", "", &sem_progresso, &AtomicBool::new(true));
    assert_eq!(r, Err(ErroMotor::Cancelado));
    assert!(m.utilizavel(), "nada tinha começado: o motor continua bom");
    assert!(transcrever_simples(&mut m).is_ok());
}

#[test]
fn um_motor_que_morre_a_meio_da_erro_e_nao_fica_a_espera() {
    let c = Cenario::novo(&[NOME_CPU], "morre_no_pedido");
    let mut m = c.abrir(5_000).unwrap();
    let inicio = Instant::now();
    let r = com_limite(10, move || (transcrever_simples(&mut m), m));
    let (r, mut m) = r;
    assert!(inicio.elapsed() < Duration::from_secs(5), "{:?}", inicio.elapsed());
    match r {
        Err(ErroMotor::Morreu { codigo, stderr }) => {
            assert_eq!(codigo, Some(9));
            assert!(stderr.contains("CUDA error"), "{stderr}");
        }
        outro => panic!("{outro:?}"),
    }
    assert!(!c.ultimo_wav().exists());
    assert!(!m.utilizavel());
    assert_eq!(transcrever_simples(&mut m), Err(ErroMotor::Inutilizavel));
}

#[test]
fn um_erro_do_motor_num_pedido_nao_o_inutiliza() {
    let c = Cenario::novo(&[NOME_CPU], "erro_no_pedido");
    let mut m = c.abrir(5_000).unwrap();
    match transcrever_simples(&mut m) {
        Err(ErroMotor::Falhou(msg)) => assert!(msg.contains("áudio inválido"), "{msg}"),
        outro => panic!("{outro:?}"),
    }
    assert!(!c.ultimo_wav().exists(), "o áudio apaga-se também quando há erro");
    assert!(m.utilizavel());
}

#[test]
fn o_stderr_enorme_do_motor_nao_o_bloqueia() {
    // 3 MB de registo no arranque e em cada pedido: se ninguém lesse o stderr, o pipe enchia e o motor parava.
    let c = Cenario::novo(&[NOME_CPU], "stderr_enorme");
    let r = com_limite(20, move || {
        let mut m = c.abrir(10_000).unwrap();
        let a = transcrever_simples(&mut m).unwrap();
        let b = transcrever_simples(&mut m).unwrap();
        (a.len(), b.len(), c)
    });
    assert_eq!((r.0, r.1), (1, 1));
}

#[test]
fn o_audio_apaga_se_no_sucesso_e_a_pasta_ao_largar() {
    let c = Cenario::novo(&[NOME_CPU], "cpu:batimento");
    let mut m = c.abrir(5_000).unwrap();
    assert!(c.esta_vivo("cpu"));
    let pasta = m.pasta_temporaria().to_path_buf();
    assert!(pasta.starts_with(c.raiz.join("tmp")));
    transcrever_simples(&mut m).unwrap();
    let wav = c.ultimo_wav();
    assert!(wav.starts_with(&pasta), "o áudio vai para a pasta privada do motor");
    assert!(!wav.exists(), "apaga-se no sucesso");
    assert!(pasta.exists());
    drop(m);
    assert!(!pasta.exists(), "a pasta privada vai-se ao largar");
    assert!(!c.esta_vivo("cpu"), "largar o motor termina o processo");
}

#[test]
fn ao_largar_um_motor_que_ainda_nao_fez_nada_o_processo_tambem_acaba() {
    let c = Cenario::novo(&[NOME_CPU], "cpu:batimento");
    let m = c.abrir(5_000).unwrap();
    assert!(c.esta_vivo("cpu"));
    drop(m);
    assert!(!c.esta_vivo("cpu"));
}

#[test]
fn o_audio_grande_passa_por_ficheiro_e_nao_por_pipe() {
    // 8 milhões de amostras (~2 min de aula) = 32 MB: um pipe a engolir isto sem thread bloquearia.
    let c = Cenario::novo(&[NOME_CPU], "");
    let mut m = c.abrir(5_000).unwrap();
    let amostras = vec![0.5f32; 8_000_000];
    let r = com_limite(30, move || m.transcrever(&amostras, "es", "", &sem_progresso, &AtomicBool::new(false)));
    assert!(r.unwrap()[0].texto.contains("8000000 amostras"));
}

#[test]
fn limpar_antigas_apaga_so_as_pastas_do_motor_com_idade() {
    use nucleo::motor::limpar_antigas;
    let base = std::env::temp_dir().join(format!("recap-teste-limpeza-{}", std::process::id()));
    fs::create_dir_all(base.join("recap-motor-1-0")).unwrap();
    fs::write(base.join("recap-motor-1-0/audio.f32"), [0u8; 8]).unwrap();
    fs::create_dir_all(base.join("outra-coisa")).unwrap();
    fs::write(base.join("recap-motor-ficheiro"), b"x").unwrap();
    // Com idade mínima grande, nada tão novo se apaga (podia ser de outra instância a trabalhar).
    assert_eq!(limpar_antigas(&base, Duration::from_secs(3600)), 0);
    assert!(base.join("recap-motor-1-0").exists());
    // Com idade zero, apaga as pastas do motor e deixa o resto.
    assert_eq!(limpar_antigas(&base, Duration::ZERO), 1);
    assert!(!base.join("recap-motor-1-0").exists());
    assert!(base.join("outra-coisa").exists());
    assert!(base.join("recap-motor-ficheiro").exists());
    fs::remove_dir_all(&base).unwrap();
}

// ---------------------------------------------------------------------------
// Ronda de correções 1
// ---------------------------------------------------------------------------

/// Um processo que não morre quando o matam (um driver preso numa chamada) até alguém o libertar.
struct Teimoso {
    solto: Arc<AtomicBool>,
    recolhido: Arc<AtomicBool>,
    matado: Arc<AtomicBool>,
}

impl ProcessoFilho for Teimoso {
    fn matar(&mut self) {
        self.matado.store(true, Ordering::SeqCst);
    }
    fn terminou(&mut self) -> Option<Option<i32>> {
        self.solto.load(Ordering::SeqCst).then_some(Some(0))
    }
    fn esperar(&mut self) {
        while !self.solto.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.recolhido.store(true, Ordering::SeqCst);
    }
}

fn espera_ate(segundos: u64, condicao: impl Fn() -> bool) -> bool {
    let fim = Instant::now() + Duration::from_secs(segundos);
    while Instant::now() < fim {
        if condicao() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    condicao()
}

#[test]
fn matar_um_processo_teimoso_nao_prende_quem_chama() {
    let (solto, recolhido, matado) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let p = Teimoso { solto: solto.clone(), recolhido: recolhido.clone(), matado: matado.clone() };
    let inicio = Instant::now();
    let r = encerrar_com_limite(p, Duration::from_millis(300));
    assert_eq!(r, Encerramento::Adiado);
    assert!(inicio.elapsed() < Duration::from_secs(2), "{:?}", inicio.elapsed());
    assert!(matado.load(Ordering::SeqCst), "pediu-se a morte");
    assert!(!recolhido.load(Ordering::SeqCst));
    // Quando o sistema o larga, a thread à parte recolhe-o (não fica zombie para sempre).
    solto.store(true, Ordering::SeqCst);
    assert!(espera_ate(2, || recolhido.load(Ordering::SeqCst)));
}

#[test]
fn um_processo_que_morre_logo_e_recolhido_sem_thread() {
    let (solto, recolhido, matado) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let p = Teimoso { solto, recolhido, matado };
    assert_eq!(encerrar_com_limite(p, Duration::from_secs(1)), Encerramento::Morto(Some(0)));
}

#[test]
fn apagar_que_falha_continua_em_segundo_plano_ate_conseguir() {
    let tentativas = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let t = tentativas.clone();
    let inicio = Instant::now();
    insistir_em_segundo_plano(
        move || {
            if t.fetch_add(1, Ordering::SeqCst) < 6 {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            } else {
                Ok(())
            }
        },
        2,
        Duration::from_millis(1),
        Duration::from_millis(5),
        Duration::from_secs(10),
    );
    assert!(inicio.elapsed() < Duration::from_millis(500), "não pode bloquear a esperar");
    assert!(espera_ate(3, || tentativas.load(Ordering::SeqCst) >= 7), "devia ter continuado até conseguir");
}

#[test]
fn uma_linha_do_resultado_com_lixo_antes_ainda_se_percebe() {
    let c = Cenario::novo(&[NOME_CPU], "prefixo_nas_linhas");
    let mut m = c.abrir(5_000).expect("o pronto vem com lixo antes");
    assert_eq!(transcrever_simples(&mut m).unwrap().len(), 1);
}

#[test]
fn um_resultado_que_nao_se_descodifica_e_erro_de_protocolo_e_nao_espera_para_sempre() {
    let c = Cenario::novo(&[NOME_CPU], "resultado_invalido");
    let r = com_limite(10, move || {
        let mut m = c.abrir(5_000).unwrap();
        let r = transcrever_simples(&mut m);
        (r, m.utilizavel(), c.ultimo_wav())
    });
    assert!(matches!(r.0, Err(ErroMotor::Protocolo(_))), "{:?}", r.0);
    assert!(!r.1, "o resultado perdeu-se: o motor já não é de confiança");
    assert!(!r.2.exists());
}

#[test]
fn cancelar_a_abertura_mata_os_motores_e_nao_tenta_o_seguinte() {
    let c = Cenario::novo(&[NOME_VULKAN, NOME_CPU], "nao_pronto batimento");
    let flag = Arc::new(AtomicBool::new(false));
    let f2 = flag.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        f2.store(true, Ordering::SeqCst);
    });
    let opcoes = OpcoesMotor { cancelado: Some(flag), ..c.opcoes(120_000) };
    let inicio = Instant::now();
    let r = MotorProcesso::abrir_com(&c.bin, &c.modelo, &opcoes);
    assert!(matches!(r, Err(ErroMotor::Cancelado)));
    assert!(inicio.elapsed() < Duration::from_secs(2), "{:?}", inicio.elapsed());
    assert!(c.batimentos("vulkan") > 0);
    assert!(!c.esta_vivo("vulkan"), "o Vulkan foi morto");
    assert_eq!(c.batimentos("cpu"), 0, "depois de cancelar não se abre o de processador");
}

#[test]
fn abrir_ja_cancelado_nao_lanca_nada() {
    let c = Cenario::novo(&[NOME_VULKAN, NOME_CPU], "batimento");
    let opcoes = OpcoesMotor { cancelado: Some(Arc::new(AtomicBool::new(true))), ..c.opcoes(5_000) };
    assert!(matches!(MotorProcesso::abrir_com(&c.bin, &c.modelo, &opcoes), Err(ErroMotor::Cancelado)));
    assert_eq!(c.batimentos("vulkan") + c.batimentos("cpu"), 0);
}

#[test]
fn so_processador_nao_lanca_o_vulkan() {
    let c = Cenario::novo(&[NOME_VULKAN, NOME_CPU], "vulkan:gpu=NVIDIA_Teste vulkan:batimento");
    let opcoes = OpcoesMotor { so_processador: true, ..c.opcoes(5_000) };
    let mut m = MotorProcesso::abrir_com(&c.bin, &c.modelo, &opcoes).unwrap();
    assert_eq!(m.gpu(), None);
    assert!(m.motivo_sem_gpu().unwrap().contains("só o motor de processador"));
    assert!(transcrever_simples(&mut m).unwrap()[0].texto.starts_with("cpu:"));
    assert_eq!(c.batimentos("vulkan"), 0, "o Vulkan nem chegou a arrancar");
}

#[allow(dead_code)]
fn _usa(_: &Path) {}
