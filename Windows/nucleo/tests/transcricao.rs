//! Da fonte de áudio à transcrição: blocos, cortes, limpeza, progresso e cancelamento, com uma fonte e um
//! motor falsos (em memória). A fonte de verdade (Media Foundation) tem os seus testes em `src-tauri`.

use nucleo::motor::{ErroMotor, Reconhecedor};
use nucleo::transcricao::{
    duracao_conhecida, limpar, para_mono, plano_de_salto, ponto_de_corte, prompt_do_glossario, reagir_depois_do_salto, transcrever,
    Contratempo, ErroAudio, ErroTranscricao, FonteAudio, IdiomaAula, Reacao, ResultadoTranscricao,
};
use nucleo::Segmento;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const TAXA: usize = 16_000;

fn seg(inicio: f64, fim: f64, texto: &str) -> Segmento {
    Segmento { inicio, fim, texto: texto.into(), orador: None, extra: Default::default() }
}

// ---------------------------------------------------------------------------
// prompt_do_glossario, limpar, IdiomaAula (os casos de TranscriberTests.swift)
// ---------------------------------------------------------------------------

#[test]
fn prompt_so_com_termos_em_espanhol() {
    let g = "autovalor = valor próprio\n- matriz → matriz\ndescenso del gradiente -> descida do gradiente\n\nsobreajuste | overfitting";
    assert_eq!(
        prompt_do_glossario(g, IdiomaAula::Espanhol),
        "Glosario: autovalor, matriz, descenso del gradiente, sobreajuste."
    );
    assert_eq!(prompt_do_glossario("  \n ", IdiomaAula::Espanhol), "");
    assert_eq!(prompt_do_glossario("autovalor = valor próprio", IdiomaAula::Espanhol), "Glosario: autovalor.");
}

#[test]
fn prompt_usa_a_palavra_glossario_da_lingua_da_aula() {
    assert_eq!(prompt_do_glossario("tensor\r\nmatriz", IdiomaAula::Portugues), "Glossário: tensor, matriz.");
    assert_eq!(prompt_do_glossario("tensor", IdiomaAula::Ingles), "Glossary: tensor.");
    assert_eq!(prompt_do_glossario("* tensor", IdiomaAula::Alemao), "Glossar: tensor.");
}

#[test]
fn prompt_longo_corta_em_termos_inteiros_e_guarda_os_primeiros() {
    let g: String = (0..400).map(|i| format!("termo{i:03} = x\n")).collect();
    let p = prompt_do_glossario(&g, IdiomaAula::Espanhol);
    assert!(p.chars().count() <= 600, "{} caracteres", p.chars().count());
    assert!(p.starts_with("Glosario: termo000, termo001, "));
    assert!(p.ends_with('.'));
    // Nenhum termo cortado a meio: todos têm 8 caracteres.
    let termos = p.trim_start_matches("Glosario: ").trim_end_matches('.');
    assert!(termos.split(", ").all(|t| t.len() == 8), "{termos}");
    // O último termo guardado é o que ainda cabia, seguido do que já não cabia.
    assert!(!p.contains("termo399"));
}

#[test]
fn limpeza_tira_alucinacoes_e_repeticoes() {
    let s = limpar(
        vec![
            seg(10.0, 12.0, " La derivada. "),
            seg(0.0, 5.0, "Buenos días."),
            seg(12.0, 14.0, "La derivada."),
            seg(20.0, 25.0, "Subtítulos realizados por la comunidad de Amara.org"),
            seg(30.0, 31.0, "   "),
            seg(16.0, 17.0, "Gracias."),
        ],
        IdiomaAula::Espanhol,
    );
    assert_eq!(s, vec![seg(0.0, 5.0, "Buenos días."), seg(10.0, 14.0, "La derivada.")]);
}

#[test]
fn limpeza_depende_da_lingua() {
    // "Gracias." é lixo em espanhol, mas uma frase a sério em português.
    let entrada = vec![seg(0.0, 1.0, "Gracias."), seg(2.0, 3.0, "Obrigado."), seg(4.0, 5.0, "Legendado por alguém")];
    assert_eq!(limpar(entrada.clone(), IdiomaAula::Portugues), vec![seg(0.0, 1.0, "Gracias.")]);
    assert_eq!(limpar(entrada, IdiomaAula::Espanhol), vec![seg(2.0, 3.0, "Obrigado."), seg(4.0, 5.0, "Legendado por alguém")]);
}

#[test]
fn limpeza_mantem_o_orador_do_primeiro_segmento() {
    let mut a = seg(0.0, 1.0, "Hola");
    a.orador = Some("professor".into());
    let b = seg(1.0, 2.0, "Hola");
    let s = limpar(vec![b, a], IdiomaAula::Espanhol);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].orador.as_deref(), Some("professor"));
    assert_eq!(s[0].fim, 2.0);
}

#[test]
fn idioma_de_codigo_desconhecido_conta_como_espanhol() {
    assert_eq!(IdiomaAula::de_codigo("pt"), IdiomaAula::Portugues);
    assert_eq!(IdiomaAula::de_codigo("de"), IdiomaAula::Alemao);
    assert_eq!(IdiomaAula::de_codigo("klingon"), IdiomaAula::Espanhol);
    assert_eq!(IdiomaAula::de_codigo(""), IdiomaAula::Espanhol);
    assert_eq!(IdiomaAula::Frances.codigo(), "fr");
    assert_eq!(IdiomaAula::Frances.nome(), "Francês");
    assert_eq!(IdiomaAula::Italiano.nome_no_prompt(), "italiano");
    assert_eq!(IdiomaAula::Ingles.glossario(), "Glossary");
}

// ---------------------------------------------------------------------------
// ponto_de_corte
// ---------------------------------------------------------------------------

fn tom(n: usize) -> Vec<f32> {
    (0..n).map(|i| 0.5 * (i as f32 * 0.05).sin()).collect()
}

#[test]
fn corte_curto_devolve_o_tamanho_todo() {
    let a = tom(1000);
    assert_eq!(ponto_de_corte(&a, 900), 1000);
    assert_eq!(ponto_de_corte(&[], 0), 0);
}

#[test]
fn corte_na_pausa_mais_funda_depois_do_minimo() {
    let mut a = tom(TAXA * 10);
    // Pausa total entre 7,0 s e 7,3 s e uma mais fraca (não total) antes do mínimo, que tem de ser ignorada.
    for x in &mut a[TAXA * 2..TAXA * 3] {
        *x = 0.0;
    }
    for x in &mut a[TAXA * 7..TAXA * 7 + 4800] {
        *x = 0.0;
    }
    let corte = ponto_de_corte(&a, TAXA * 5);
    assert_eq!(corte, TAXA * 7 + 800);
}

#[test]
fn corte_nunca_fica_antes_do_minimo() {
    let a = tom(TAXA * 4);
    let corte = ponto_de_corte(&a, TAXA * 3);
    assert!(corte >= TAXA * 3 && corte <= a.len());
}

// ---------------------------------------------------------------------------
// transcrever, com fonte e motor falsos
// ---------------------------------------------------------------------------

/// Fonte sintética: tom em todo o lado, menos nas pausas (em segundos absolutos).
struct FonteFalsa {
    duracao: f64,
    pausas: Vec<(f64, f64)>,
    /// Quantos segundos, no máximo, o "ficheiro" realmente tem (menos que a duração do contentor).
    audio_real: f64,
    pedidos: Vec<(f64, f64)>,
    erro: Option<ErroAudio>,
    /// Depois de tantos blocos lidos, a fonte devolve zero amostras.
    vazia_apos: Option<usize>,
}

impl FonteFalsa {
    fn nova(duracao: f64, pausas: &[(f64, f64)]) -> Self {
        FonteFalsa { duracao, pausas: pausas.to_vec(), audio_real: duracao, pedidos: vec![], erro: None, vazia_apos: None }
    }
}

impl FonteAudio for FonteFalsa {
    fn duracao(&self) -> f64 {
        self.duracao
    }
    fn ler(&mut self, inicio: f64, duracao: f64) -> Result<Vec<f32>, ErroAudio> {
        if let Some(e) = &self.erro {
            return Err(e.clone());
        }
        let n_antes = self.pedidos.len();
        self.pedidos.push((inicio, duracao));
        if self.vazia_apos.is_some_and(|k| n_antes >= k) {
            return Ok(vec![]);
        }
        let primeiro = (inicio * TAXA as f64).round() as usize;
        let ultimo = (((inicio + duracao).min(self.audio_real)) * TAXA as f64).round() as usize;
        Ok((primeiro..ultimo.max(primeiro))
            .map(|i| {
                let t = i as f64 / TAXA as f64;
                if self.pausas.iter().any(|(a, b)| t >= *a && t < *b) {
                    0.0
                } else {
                    0.5 * (i as f32 * 0.05).sin()
                }
            })
            .collect())
    }
}

/// Motor que devolve um segmento (1 s a 2 s) por bloco e regista o que recebeu.
#[derive(Default)]
struct MotorFalso {
    chamadas: Mutex<Vec<(usize, String, String)>>,
    texto: Option<String>,
    progresso_intermedio: Vec<f32>,
    segmentos_fixos: Option<Vec<Segmento>>,
    cancela_ao_chamar: bool,
    falha: Option<ErroMotor>,
}

impl Reconhecedor for MotorFalso {
    fn transcrever(
        &mut self,
        amostras: &[f32],
        idioma: &str,
        prompt: &str,
        progresso: &dyn Fn(f32),
        cancelado: &AtomicBool,
    ) -> Result<Vec<Segmento>, ErroMotor> {
        self.chamadas.lock().unwrap().push((amostras.len(), idioma.to_string(), prompt.to_string()));
        if let Some(e) = self.falha.clone() {
            return Err(e);
        }
        if self.cancela_ao_chamar {
            cancelado.store(true, Ordering::SeqCst);
            return Err(ErroMotor::Cancelado);
        }
        for p in &self.progresso_intermedio {
            progresso(*p);
        }
        if let Some(s) = &self.segmentos_fixos {
            return Ok(s.clone());
        }
        let n = self.chamadas.lock().unwrap().len();
        Ok(vec![seg(1.0, 2.0, &self.texto.clone().unwrap_or_else(|| format!("bloco {n}")))])
    }
}

fn correr(
    fonte: &mut FonteFalsa,
    motor: &mut MotorFalso,
    idioma: IdiomaAula,
    cancelado: &AtomicBool,
) -> (Result<ResultadoTranscricao, ErroTranscricao>, Vec<f64>) {
    let visto = Mutex::new(vec![]);
    let r = transcrever(fonte, motor, "tensor = tensor", idioma, &|p| visto.lock().unwrap().push(p), cancelado);
    (r, visto.into_inner().unwrap())
}

#[test]
fn blocos_de_300_s_com_margem_de_20_cortados_na_pausa_e_tempos_somados() {
    // 700 s com pausas aos 305 s e aos 610 s: os cortes caem nelas e há três blocos.
    let mut fonte = FonteFalsa::nova(700.0, &[(305.0, 306.0), (610.0, 611.0)]);
    let mut motor = MotorFalso::default();
    let cancelado = AtomicBool::new(false);
    let (r, progresso) = correr(&mut fonte, &mut motor, IdiomaAula::Portugues, &cancelado);
    let resultado = r.unwrap();
    let segs = resultado.segmentos;
    assert!((resultado.duracao_lida - 700.0).abs() < 1e-6, "{}", resultado.duracao_lida);

    assert_eq!(fonte.pedidos.len(), 3);
    assert_eq!(fonte.pedidos[0], (0.0, 320.0));
    assert_eq!(fonte.pedidos[1].1, 320.0);
    assert!((fonte.pedidos[1].0 - 305.05).abs() < 1e-6, "{:?}", fonte.pedidos);
    assert!((fonte.pedidos[2].0 - 610.1).abs() < 1e-6, "{:?}", fonte.pedidos);
    assert_eq!(fonte.pedidos[2].1, 320.0); // pede sempre o bloco todo: quem acaba o áudio é a leitura curta

    let chamadas = motor.chamadas.lock().unwrap();
    assert_eq!(chamadas.len(), 3);
    // Nenhum bloco passa de 320 s, e o primeiro foi cortado na pausa (305,05 s), não aos 300 s nem aos 320 s.
    assert!(chamadas.iter().all(|(n, _, _)| *n <= 320 * TAXA));
    assert_eq!(chamadas[0].0, (305.05 * TAXA as f64).round() as usize);
    assert!(chamadas.iter().all(|(_, i, p)| i == "pt" && p == "Glossário: tensor."));

    let inicios: Vec<f64> = segs.iter().map(|s| s.inicio).collect();
    assert_eq!(segs.len(), 3);
    assert!((inicios[0] - 1.0).abs() < 1e-6);
    assert!((inicios[1] - 306.05).abs() < 1e-6, "{inicios:?}");
    assert!((inicios[2] - 611.1).abs() < 1e-6, "{inicios:?}");
    assert!(segs.iter().all(|s| s.orador.is_none()));

    // Progresso: monótono, dentro de 0..1 e termina em 1.
    assert!(progresso.windows(2).all(|w| w[0] <= w[1]), "{progresso:?}");
    assert!(progresso.iter().all(|p| (0.0..=1.0).contains(p)));
    assert_eq!(*progresso.last().unwrap(), 1.0);
}

#[test]
fn audio_curto_e_um_so_bloco_sem_corte() {
    let mut fonte = FonteFalsa::nova(60.0, &[]);
    let mut motor = MotorFalso::default();
    let (r, _) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    assert_eq!(r.unwrap().segmentos.len(), 1);
    assert_eq!(fonte.pedidos, vec![(0.0, 320.0)]);
    assert_eq!(motor.chamadas.lock().unwrap()[0].0, 60 * TAXA);
}

#[test]
fn so_silencio_da_sem_fala() {
    let mut fonte = FonteFalsa::nova(30.0, &[]);
    let mut motor = MotorFalso { texto: Some("Gracias.".into()), ..Default::default() };
    let (r, _) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    assert!(matches!(r, Err(ErroTranscricao::SemFala)), "{r:?}");

    let mut motor = MotorFalso { segmentos_fixos: Some(vec![]), ..Default::default() };
    let (r, _) = correr(&mut FonteFalsa::nova(30.0, &[]), &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    assert!(matches!(r, Err(ErroTranscricao::SemFala)));
}

#[test]
fn segmentos_ficam_dentro_do_bloco() {
    let mut fonte = FonteFalsa::nova(10.0, &[]);
    let mut motor = MotorFalso {
        segmentos_fixos: Some(vec![seg(8.0, 9999.0, "passou do fim"), seg(-3.0, 1.0, "começou antes")]),
        ..Default::default()
    };
    let (r, _) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    let segs = r.unwrap().segmentos;
    assert_eq!(segs.len(), 2);
    assert_eq!((segs[0].inicio, segs[0].fim), (0.0, 1.0));
    assert_eq!((segs[1].inicio, segs[1].fim), (8.0, 10.0));
}

#[test]
fn progresso_nunca_recua_mesmo_que_o_motor_recue() {
    let mut fonte = FonteFalsa::nova(30.0, &[]);
    let mut motor = MotorFalso { progresso_intermedio: vec![0.5, 0.2, 7.0, f32::NAN, 0.9], ..Default::default() };
    let (r, progresso) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    r.unwrap();
    assert!(progresso.windows(2).all(|w| w[0] <= w[1]), "{progresso:?}");
    assert!(progresso.iter().all(|p| p.is_finite() && (0.0..=1.0).contains(p)), "{progresso:?}");
    assert_eq!(*progresso.last().unwrap(), 1.0);
}

#[test]
fn cancelar_antes_de_comecar_nao_le_nem_transcreve() {
    let mut fonte = FonteFalsa::nova(700.0, &[]);
    let mut motor = MotorFalso::default();
    let (r, _) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(true));
    assert!(matches!(r, Err(ErroTranscricao::Cancelado)));
    assert!(fonte.pedidos.is_empty());
    assert!(motor.chamadas.lock().unwrap().is_empty());
}

#[test]
fn cancelar_a_meio_para_antes_do_bloco_seguinte() {
    let mut fonte = FonteFalsa::nova(700.0, &[]);
    let mut motor = MotorFalso { cancela_ao_chamar: true, ..Default::default() };
    let (r, _) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    assert!(matches!(r, Err(ErroTranscricao::Cancelado)), "{r:?}");
    assert_eq!(fonte.pedidos.len(), 1);
}

#[test]
fn cancelar_entre_blocos_nao_le_o_seguinte() {
    // O motor devolve bem o primeiro bloco mas o cancelamento chega logo a seguir.
    struct Cancelador<'a>(&'a AtomicBool);
    impl Reconhecedor for Cancelador<'_> {
        fn transcrever(&mut self, _: &[f32], _: &str, _: &str, _: &dyn Fn(f32), _: &AtomicBool) -> Result<Vec<Segmento>, ErroMotor> {
            self.0.store(true, Ordering::SeqCst);
            Ok(vec![seg(0.0, 1.0, "Olá")])
        }
    }
    let flag = AtomicBool::new(false);
    let mut fonte = FonteFalsa::nova(700.0, &[]);
    let r = transcrever(&mut fonte, &mut Cancelador(&flag), "", IdiomaAula::Portugues, &|_| {}, &flag);
    assert!(matches!(r, Err(ErroTranscricao::Cancelado)));
    assert_eq!(fonte.pedidos.len(), 1);
}

#[test]
fn contentor_mais_longo_que_o_audio_acaba_sem_andar_em_ciclo() {
    // O ficheiro diz 700 s mas só tem 100 s de áudio: um bloco, e acaba normalmente.
    let mut fonte = FonteFalsa::nova(700.0, &[]);
    fonte.audio_real = 100.0;
    let mut motor = MotorFalso::default();
    let (r, progresso) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    let res = r.unwrap();
    assert_eq!(res.segmentos.len(), 1);
    assert!((res.duracao_lida - 100.0).abs() < 1e-6);
    assert_eq!(fonte.pedidos.len(), 1);
    assert_eq!(*progresso.last().unwrap(), 1.0);
}

#[test]
fn zero_amostras_a_meio_para_e_guarda_o_que_ja_havia() {
    let mut fonte = FonteFalsa::nova(700.0, &[]);
    fonte.vazia_apos = Some(1);
    let mut motor = MotorFalso::default();
    let (r, _) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    assert_eq!(r.unwrap().segmentos.len(), 1);
    assert_eq!(fonte.pedidos.len(), 2);
}

#[test]
fn zero_amostras_logo_no_inicio_e_sem_fala() {
    let mut fonte = FonteFalsa::nova(700.0, &[]);
    fonte.vazia_apos = Some(0);
    let mut motor = MotorFalso::default();
    let (r, _) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    assert!(matches!(r, Err(ErroTranscricao::SemFala)));
    assert_eq!(fonte.pedidos.len(), 1);
}

#[test]
fn erros_da_fonte_chegam_a_quem_chama_com_a_mensagem_certa() {
    let mut fonte = FonteFalsa::nova(60.0, &[]);
    fonte.erro = Some(ErroAudio::SemSom);
    let (r, _) = correr(&mut fonte, &mut MotorFalso::default(), IdiomaAula::Espanhol, &AtomicBool::new(false));
    let e = r.unwrap_err();
    assert!(matches!(e, ErroTranscricao::Audio(ErroAudio::SemSom)));
    assert_eq!(e.to_string(), "Este vídeo não tem som.");

    fonte.erro = Some(ErroAudio::CodecEmFalta("HEVC".into()));
    let (r, _) = correr(&mut fonte, &mut MotorFalso::default(), IdiomaAula::Espanhol, &AtomicBool::new(false));
    let e = r.unwrap_err();
    assert!(matches!(&e, ErroTranscricao::Audio(ErroAudio::CodecEmFalta(c)) if c == "HEVC"));
    assert_eq!(
        e.to_string(),
        "O Windows não tem o codec deste vídeo (HEVC). Instala a extensão HEVC da Microsoft Store ou converte o vídeo para H.264."
    );

    fonte.erro = Some(ErroAudio::NaoLido("acesso negado".into()));
    let (r, _) = correr(&mut fonte, &mut MotorFalso::default(), IdiomaAula::Espanhol, &AtomicBool::new(false));
    assert!(r.unwrap_err().to_string().contains("acesso negado"));
}

#[test]
fn erros_do_motor_chegam_embrulhados() {
    let mut motor = MotorFalso { falha: Some(ErroMotor::Falhou("sem memória".into())), ..Default::default() };
    let (r, _) = correr(&mut FonteFalsa::nova(60.0, &[]), &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    let e = r.unwrap_err();
    assert!(matches!(&e, ErroTranscricao::Motor(ErroMotor::Falhou(_))));
    assert!(e.to_string().contains("sem memória"));
}

#[test]
fn motor_cancelado_sem_bandeira_conta_como_cancelado() {
    let mut motor = MotorFalso { falha: Some(ErroMotor::Cancelado), ..Default::default() };
    let (r, _) = correr(&mut FonteFalsa::nova(60.0, &[]), &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    assert!(matches!(r, Err(ErroTranscricao::Cancelado)));
}

// ---------------------------------------------------------------------------
// para_mono (o Media Foundation pode recusar mono e entregar os canais da fonte)
// ---------------------------------------------------------------------------

#[test]
fn mono_faz_a_media_dos_canais() {
    assert_eq!(para_mono(&[0.5, -0.5, 1.0, 0.0], 2), vec![0.0, 0.5]);
    let tres = para_mono(&[0.2, 0.4, 0.6, 0.8, 1.0, 0.0], 3);
    assert!(tres.len() == 2 && (tres[0] - 0.4).abs() < 1e-6 && (tres[1] - 0.6).abs() < 1e-6, "{tres:?}");
    // Um canal: igual. Amostra incompleta no fim (stream cortado a meio): deita-se fora.
    assert_eq!(para_mono(&[0.1, 0.2], 1), vec![0.1, 0.2]);
    assert_eq!(para_mono(&[0.5, 0.5, 0.9], 2), vec![0.5]);
    assert_eq!(para_mono(&[0.5, 0.5], 0), Vec::<f32>::new());
}

// ---------------------------------------------------------------------------
// A duração declarada não manda: lê-se até ao fim real do áudio
// ---------------------------------------------------------------------------

fn amostras_vistas(motor: &MotorFalso) -> usize {
    motor.chamadas.lock().unwrap().iter().map(|(n, _, _)| *n).sum()
}

#[test]
fn duracao_declarada_zero_le_o_audio_todo() {
    let mut fonte = FonteFalsa::nova(0.0, &[]);
    fonte.audio_real = 700.0;
    let mut motor = MotorFalso::default();
    let (r, progresso) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    let res = r.unwrap();
    assert!((res.duracao_lida - 700.0).abs() < 1e-6, "{}", res.duracao_lida);
    assert_eq!(amostras_vistas(&motor), 700 * TAXA);
    assert!(progresso.windows(2).all(|w| w[0] <= w[1]));
    assert!(progresso.iter().all(|p| p.is_finite() && (0.0..=1.0).contains(p)));
    assert_eq!(*progresso.last().unwrap(), 1.0);
}

#[test]
fn duracao_declarada_curta_demais_nao_perde_o_resto_da_aula() {
    let mut fonte = FonteFalsa::nova(100.0, &[]);
    fonte.audio_real = 700.0;
    let mut motor = MotorFalso::default();
    let (r, progresso) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    let res = r.unwrap();
    assert!((res.duracao_lida - 700.0).abs() < 1e-6);
    assert_eq!(amostras_vistas(&motor), 700 * TAXA);
    // Nunca chega a 1 antes do fim, mesmo passando da duração declarada.
    assert!(progresso[..progresso.len() - 1].iter().all(|p| *p < 1.0), "{progresso:?}");
    assert_eq!(*progresso.last().unwrap(), 1.0);
}

#[test]
fn duracao_declarada_longa_demais_acaba_no_fim_real() {
    let mut fonte = FonteFalsa::nova(5000.0, &[]);
    fonte.audio_real = 400.0;
    let mut motor = MotorFalso::default();
    let (r, _) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
    assert!((r.unwrap().duracao_lida - 400.0).abs() < 1e-6);
    assert_eq!(amostras_vistas(&motor), 400 * TAXA);
}

#[test]
fn multiplos_exatos_do_bloco_nao_perdem_nem_repetem_audio() {
    for segundos in [300.0, 320.0, 640.0, 960.0] {
        let mut fonte = FonteFalsa::nova(segundos, &[]);
        let mut motor = MotorFalso::default();
        let (r, _) = correr(&mut fonte, &mut motor, IdiomaAula::Espanhol, &AtomicBool::new(false));
        let res = r.unwrap();
        assert!((res.duracao_lida - segundos).abs() < 1e-6, "{segundos}: {}", res.duracao_lida);
        assert_eq!(amostras_vistas(&motor), segundos as usize * TAXA, "{segundos}");
    }
}

// ---------------------------------------------------------------------------
// plano_de_salto: nunca se pede ao Windows um salto para lá do fim da apresentação
// ---------------------------------------------------------------------------

#[test]
fn salto_dentro_da_duracao_declarada_e_direto() {
    assert_eq!(plano_de_salto(50.0, 100.0), vec![50.0]);
    assert_eq!(plano_de_salto(98.9, 100.0), vec![98.9]);
}

#[test]
fn salto_igual_ou_para_la_da_duracao_declarada_vai_para_um_segundo_antes_do_fim() {
    for alvo in [100.0, 304.0, 1e6] {
        assert_eq!(plano_de_salto(alvo, 100.0), vec![99.0, 0.0], "alvo {alvo}");
    }
}

#[test]
fn duracao_declarada_abaixo_de_1_s_salta_para_o_zero() {
    assert_eq!(plano_de_salto(5.0, 0.5), vec![0.0]);
    assert_eq!(plano_de_salto(0.4, 0.4), vec![0.0]);
}

#[test]
fn duracao_desconhecida_so_tenta_o_alvo() {
    // Sem reserva no mesmo leitor: depois de uma recusa ele pode já não servir (reabre-se o ficheiro).
    for desconhecida in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(!duracao_conhecida(desconhecida), "{desconhecida}");
        assert_eq!(plano_de_salto(304.0, desconhecida), vec![304.0]);
        assert_eq!(plano_de_salto(0.0, desconhecida), vec![0.0]);
    }
    assert!(duracao_conhecida(0.5));
}

#[test]
fn plano_de_salto_nunca_passa_do_alvo_nem_fica_negativo() {
    for (alvo, declarada) in [(10.0, 5.0), (1.0, 100.0), (3.0, 3.0), (0.5, 0.0), (0.0, 7.0)] {
        for a in plano_de_salto(alvo, declarada) {
            assert!(a <= alvo.max(0.0) && a >= 0.0, "{alvo} {declarada} -> {a}");
        }
    }
}

// ---------------------------------------------------------------------------
// reagir_depois_do_salto: reabrir, acabar ou dar erro
// ---------------------------------------------------------------------------

const CONTRATEMPOS: [Contratempo; 2] = [Contratempo::Falha, Contratempo::FimDoFluxo];

/// O que se faz quando não há razão para reabrir.
fn a_letra(c: Contratempo) -> Reacao {
    match c {
        Contratempo::Falha => Reacao::Erro,
        Contratempo::FimDoFluxo => Reacao::Fim,
    }
}

#[test]
fn sem_duracao_e_sem_amostras_desde_o_salto_reabre_se_o_ficheiro() {
    // Salto recusado, primeira leitura falhada ou fim do fluxo sem nada antes: o salto não é de fiar.
    for c in CONTRATEMPOS {
        assert_eq!(reagir_depois_do_salto(false, false, false, c), Reacao::Reabrir, "{c:?}");
    }
}

#[test]
fn so_se_reabre_uma_vez() {
    // A segunda falha é um erro a sério; um segundo fim, já a ler do zero, é o fim verdadeiro.
    for vista in [false, true] {
        for c in CONTRATEMPOS {
            assert_eq!(reagir_depois_do_salto(false, vista, true, c), a_letra(c), "{vista} {c:?}");
        }
    }
}

#[test]
fn com_uma_amostra_desde_o_salto_vale_o_que_o_windows_diz() {
    for c in CONTRATEMPOS {
        assert_eq!(reagir_depois_do_salto(false, true, false, c), a_letra(c), "{c:?}");
    }
}

#[test]
fn com_duracao_conhecida_nunca_se_reabre() {
    for vista in [false, true] {
        for reaberto in [false, true] {
            for c in CONTRATEMPOS {
                assert_eq!(reagir_depois_do_salto(true, vista, reaberto, c), a_letra(c), "{vista} {reaberto} {c:?}");
            }
        }
    }
}
