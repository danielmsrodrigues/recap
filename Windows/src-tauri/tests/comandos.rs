//! O que a interface pode pedir, sem o Tauri a correr: `Aplicacao` com a pasta das aulas a sério (temporária) e os
//! serviços da fila fingidos.

#[path = "../../nucleo/tests/comum/mod.rs"]
mod comum;
#[path = "comandos/ajustes.rs"]
mod ajustes;
#[path = "comandos/atualizacoes.rs"]
mod atualizacoes;
#[path = "comandos/exportar.rs"]
mod exportar;
#[path = "comandos/apontamentos.rs"]
mod apontamentos;
#[path = "comandos/esquema.rs"]
mod esquema;
#[path = "comandos/estudo.rs"]
mod estudo;

use comum::claude_fingido::resposta;
use comum::servicos_fingidos::{ate, ServicosFingidos};
use comum::*;
use nucleo::claude::ErroClaude;
use nucleo::disco::{gravar, ler, ler_texto, Documento};
use nucleo::modelos::Extra;
use nucleo::modelos_whisper::{ErroDescarga, ModeloWhisper};
use nucleo::transcricao::ErroAudio;
use nucleo::{AulaMeta, CadeiraMeta, Segmento, Servicos, Transcricao, VideoRef};
use recap_lib::aplicacao::{Aplicacao, Aviso, Fecho, Pecas};
use recap_lib::definicoes::{Definicoes, DefinicoesGuardadas};
use recap_lib::descargas::{Descargas, Quem};
use recap_lib::dto::*;
use recap_lib::servicos::{Credenciais, SemCredenciais, ServicosDaApp};
use recap_lib::sistema::{Abrir, Cores, Sistema};
use recap_lib::vigia::{vigiar_a_serio, Armar};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Apoio
// ---------------------------------------------------------------------------

#[derive(Default)]
struct SistemaFingido {
    claude: Mutex<Option<PathBuf>>,
    versao: Mutex<Option<String>>,
    sessao: AtomicBool,
    memoria: AtomicU64,
    gpu: AtomicBool,
    abertas: Mutex<Vec<PathBuf>>,
    ligacoes: Mutex<Vec<String>>,
    versoes_pedidas: AtomicUsize,
    /// Os ficheiros abertos, e como.
    ficheiros: Mutex<Vec<(PathBuf, Abrir)>>,
    lixo: Mutex<Vec<PathBuf>>,
    sem_lixo: Mutex<Option<String>>,
}

impl Sistema for SistemaFingido {
    fn procurar_claude(&self, _: &str) -> Option<PathBuf> {
        self.claude.lock().unwrap().clone()
    }
    fn versao_do_claude(&self, _: &Path) -> Option<String> {
        self.versoes_pedidas.fetch_add(1, SeqCst);
        self.versao.lock().unwrap().clone()
    }
    fn sessao_do_claude(&self) -> bool {
        self.sessao.load(SeqCst)
    }
    fn memoria_gb(&self) -> u64 {
        self.memoria.load(SeqCst)
    }
    fn tem_gpu(&self) -> bool {
        self.gpu.load(SeqCst)
    }
    fn cores(&self) -> Option<Cores> {
        None
    }
    fn mostrar_pasta(&self, pasta: &Path) -> Result<(), String> {
        self.abertas.lock().unwrap().push(pasta.to_path_buf());
        Ok(())
    }
    fn abrir_ligacao(&self, url: &str) -> Result<(), String> {
        self.ligacoes.lock().unwrap().push(url.to_string());
        Ok(())
    }
    fn abrir_ficheiro(&self, ficheiro: &Path, como: Abrir) -> Result<(), String> {
        self.ficheiros.lock().unwrap().push((ficheiro.to_path_buf(), como));
        Ok(())
    }
    fn para_o_lixo(&self, caminho: &Path) -> Result<(), String> {
        if let Some(e) = self.sem_lixo.lock().unwrap().clone() {
            return Err(e);
        }
        self.lixo.lock().unwrap().push(caminho.to_path_buf());
        fs::remove_file(caminho).or_else(|_| fs::remove_dir_all(caminho)).map_err(|e| e.to_string())
    }
}

type Transferir = Box<dyn Fn(ModeloWhisper, &Path, &dyn Fn(f32), &AtomicBool) -> Result<PathBuf, ErroDescarga> + Send + Sync>;

struct Banco {
    pasta: Pasta,
    raiz: PathBuf,
    servicos: Arc<ServicosFingidos>,
    sistema: Arc<SistemaFingido>,
    cofre: Arc<ajustes::CofreFingido>,
    app: Arc<Aplicacao>,
    avisos: Arc<Mutex<Vec<Aviso>>>,
}

fn banco() -> Banco {
    banco_com(sem_modelos())
}

fn sem_modelos() -> Transferir {
    Box::new(|_, _, _, _| panic!("este teste não descarrega modelos"))
}

fn banco_com(transferir: Transferir) -> Banco {
    banco_a_vigiar(transferir, vigiar_a_serio())
}

fn banco_a_vigiar(transferir: Transferir, vigiar: Armar) -> Banco {
    let pasta = Pasta::nova();
    let raiz = pasta.caminho("Aulas");
    fs::create_dir_all(&raiz).unwrap();
    let servicos = ServicosFingidos::novos(&raiz);
    let sistema = Arc::new(SistemaFingido::default());
    let cofre: Arc<ajustes::CofreFingido> = Arc::default();
    let avisos: Arc<Mutex<Vec<Aviso>>> = Arc::default();
    let destes = avisos.clone();
    let app = Aplicacao::nova(Pecas {
        definicoes: Arc::new(DefinicoesGuardadas::nova(pasta.caminho("Recap/definicoes.json"), raiz.clone())),
        sistema: sistema.clone(),
        credenciais: cofre.clone(),
        servicos: servicos.clone(),
        descargas: Arc::new(Descargas::com(pasta.caminho("modelos"), transferir)),
        fila_json: pasta.caminho("Recap/fila.json"),
        vigiar,
        avisar: Box::new(move |a| destes.lock().unwrap().push(a)),
    });
    Banco { pasta, raiz, servicos, sistema, cofre, app, avisos }
}

impl Banco {
    fn aula(&self, cadeira: &str, nome: &str, titulo: &str, data: chrono::DateTime<chrono::Local>) -> PathBuf {
        let p = self.raiz.join(cadeira).join(nome);
        escrever_aula(&p, titulo, data);
        p
    }
    fn video(&self, nome: &str) -> PathBuf {
        let v = self.pasta.caminho(nome);
        escrever(&v, "isto é um vídeo");
        v
    }
    fn oferecer(&self, nome: &str) -> String {
        let v = self.video(nome);
        self.app.oferecer_videos(vec![v]).videos[0].id.clone()
    }
    fn pedido(&self, video: &str, cadeira: &str) -> PedidoImportar {
        PedidoImportar {
            video: video.into(),
            curso: String::new(),
            cadeira: cadeira.into(),
            nova: true,
            idioma: Some("pt".into()),
            titulo: "Aula 1".into(),
            data: "2026-11-03".into(),
            gerar: false,
        }
    }
    fn job_da(&self, aula: &str) -> JobDto {
        self.app.fila_estado(None).unwrap().jobs.into_iter().find(|j| j.pasta == aula).expect("a aula não está na fila")
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn transcricao(segmentos: Vec<Segmento>) -> Transcricao {
    Transcricao { idioma: "pt".into(), modelo: "m".into(), duracao: 1.5, criada_em: chrono::Utc::now(), segmentos, extra: Extra::new() }
}

fn com_transcricao(aula: &Path) {
    let seg = |inicio, fim, texto: &str, orador: Option<&str>| Segmento { inicio, fim, texto: texto.into(), orador: orador.map(String::from), extra: Extra::new() };
    let t = transcricao(vec![seg(0.0, 2.5, "A derivada.", None), seg(2.5, 4.0, "Porquê?", Some("aluno"))]);
    gravar(&aula.join("transcricao.json"), &Documento::novo(t)).unwrap();
}

// ---------------------------------------------------------------------------
// Definições
// ---------------------------------------------------------------------------

#[test]
fn definicoes_por_defeito_sao_as_do_mac() {
    let d = Definicoes::default();
    assert_eq!((d.motor.as_str(), d.modelo_claude.as_str(), d.esforco.as_str()), ("claudeCode", "claude-sonnet-5-5", "high"));
    assert_eq!((d.caminho_claude.as_str(), d.pasta_aulas.as_str(), d.modelo_whisper.as_str()), ("", "", ""));
}

#[test]
fn definicoes_gravam_se_e_mantem_o_que_nao_conhecem() {
    let p = Pasta::nova();
    let f = p.caminho("Recap/definicoes.json");
    escrever(&f, r#"{"esforco":"max","futuro":{"a":1.50}}"#);
    let d = DefinicoesGuardadas::nova(f.clone(), p.caminho("Aulas"));
    d.carregar().unwrap();
    assert_eq!(d.atuais().esforco, "max");
    assert_eq!(d.raiz(), p.caminho("Aulas"));
    d.alterar(|d| d.pasta_aulas = "/outra/".into()).unwrap();
    assert_eq!(d.raiz().to_string_lossy(), if cfg!(windows) { "\\outra" } else { "/outra" });
    let texto = ler_texto(&f).unwrap();
    assert!(texto.contains("1.50") && texto.contains("/outra"), "{texto}");
}

#[test]
fn definicoes_estragadas_poem_se_de_lado_e_dizem_no() {
    let p = Pasta::nova();
    let f = p.caminho("Recap/definicoes.json");
    escrever(&f, "{ isto não é JSON");
    let d = DefinicoesGuardadas::nova(f.clone(), p.caminho("Aulas"));
    d.carregar().unwrap();
    assert_eq!(d.atuais(), Definicoes::default());
    assert!(d.aviso().unwrap().contains("definicoes.por-ler.json"), "{:?}", d.aviso());
    assert_eq!(fs::read_to_string(p.caminho("Recap/definicoes.por-ler.json")).unwrap(), "{ isto não é JSON");
}

#[cfg(unix)]
#[test]
fn definicoes_que_agora_nao_se_leem_nao_se_substituem() {
    let p = Pasta::nova();
    let f = p.caminho("Recap/definicoes.json");
    escrever(&f, r#"{"pastaAulas":"/outra"}"#);
    let Some(sem) = SemAcesso::tirar(&f) else { return };
    let d = DefinicoesGuardadas::nova(f.clone(), p.caminho("Aulas"));
    assert!(d.carregar().is_err());
    assert!(d.alterar(|d| d.esforco = "low".into()).is_err());
    sem.repor();
    d.carregar().unwrap();
    assert_eq!(d.raiz(), PathBuf::from("/outra"));
}

// ---------------------------------------------------------------------------
// Serviços a sério (só o que não é do Windows)
// ---------------------------------------------------------------------------

struct ComChave;
impl Credenciais for ComChave {
    fn chave_api(&self) -> Option<String> {
        Some("chave-de-teste".into())
    }
}

fn servicos_da_app(p: &Pasta, sistema: Arc<SistemaFingido>, credenciais: Arc<dyn Credenciais>) -> (Arc<DefinicoesGuardadas>, ServicosDaApp) {
    let d = Arc::new(DefinicoesGuardadas::nova(p.caminho("definicoes.json"), p.caminho("Aulas")));
    let descargas = Arc::new(Descargas::com(p.caminho("modelos"), Box::new(|m, p, _, _| Ok(p.join(m.ficheiro())))));
    (d.clone(), ServicosDaApp::novos(d, descargas, sistema, credenciais, p.caminho("bin")))
}

#[test]
fn o_claude_e_o_das_definicoes_relidas_a_cada_pedido() {
    let p = Pasta::nova();
    let sistema = Arc::new(SistemaFingido::default());
    let (d, sv) = servicos_da_app(&p, sistema.clone(), Arc::new(SemCredenciais));
    assert!(matches!(sv.claude().err(), Some(ErroClaude::NaoEncontrado)));
    *sistema.claude.lock().unwrap() = Some("/x/claude".into());
    assert!(sv.claude().is_ok());
    assert_eq!(sv.opcoes_geracao(), nucleo::OpcoesGeracao::default());

    d.alterar(|d| (d.motor, d.modelo_claude, d.esforco) = ("api".into(), "claude-opus-5-5".into(), "low".into())).unwrap();
    assert!(matches!(sv.claude().err(), Some(ErroClaude::SemChave)));
    let o = sv.opcoes_geracao();
    assert_eq!((o.modelo.as_str(), o.esforco, o.motor.as_str()), ("claude-opus-5-5", nucleo::Esforco::Low, "API da Anthropic"));
    let (d, sv) = servicos_da_app(&Pasta::nova(), sistema, Arc::new(ComChave));
    d.alterar(|d| d.motor = "api".into()).unwrap();
    assert!(sv.claude().is_ok());
}

#[test]
fn sem_modelo_escolhido_usa_o_sugerido_para_o_pc_e_fixa_o_ao_descarregar() {
    let p = Pasta::nova();
    let sistema = Arc::new(SistemaFingido::default());
    sistema.memoria.store(4, SeqCst);
    let (d, sv) = servicos_da_app(&p, sistema.clone(), Arc::new(SemCredenciais));
    assert_eq!(sv.modelo(), ModeloWhisper::SmallQ5);
    sistema.gpu.store(true, SeqCst);
    let (_, sv) = servicos_da_app(&p, sistema.clone(), Arc::new(SemCredenciais));
    assert_eq!(sv.modelo(), ModeloWhisper::TurboQ5);
    sv.garantir_modelo(ModeloWhisper::TurboQ5, &|_| {}, &AtomicBool::new(false)).unwrap();
    // Uma placa que desaparece (um portátil fora da base) não troca o modelo que já cá está.
    sistema.gpu.store(false, SeqCst);
    let (d, sv) = { drop(d); servicos_da_app(&p, sistema.clone(), Arc::new(SemCredenciais)) };
    assert_eq!(sv.modelo(), ModeloWhisper::TurboQ5);
    assert_eq!(d.atuais().modelo_whisper, "ggml-large-v3-turbo-q5_0.bin");
}

// ---------------------------------------------------------------------------
// Um só download de cada vez
// ---------------------------------------------------------------------------

#[test]
fn o_modelo_nunca_se_descarrega_duas_vezes_ao_mesmo_tempo() {
    let p = Pasta::nova();
    let (a_correr, maximo, abrir) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
    let (ac, mx, ab) = (a_correr.clone(), maximo.clone(), abrir.clone());
    let d = Arc::new(Descargas::com(
        p.caminho("modelos"),
        Box::new(move |m, pasta, progresso, cancelado| {
            mx.fetch_max(ac.fetch_add(1, SeqCst) + 1, SeqCst);
            progresso(0.25);
            while !ab.load(SeqCst) && !cancelado.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            ac.fetch_sub(1, SeqCst);
            if cancelado.load(SeqCst) { Err(ErroDescarga::Cancelado) } else { Ok(pasta.join(m.ficheiro())) }
        }),
    ));
    d.comecar(ModeloWhisper::SmallQ5, |_| {});
    ate("a primeira começar", || d.em_curso().is_some_and(|c| c.progresso == 0.25));
    assert_eq!(d.em_curso().unwrap().quem, Quem::Utilizador);

    // A fila espera pela mesma, a ver o progresso dela.
    let visto = Arc::new(Mutex::new(Vec::new()));
    let (d2, v2) = (d.clone(), visto.clone());
    let fila = std::thread::spawn(move || d2.obter(ModeloWhisper::SmallQ5, Quem::Fila, &|p| v2.lock().unwrap().push(p), &AtomicBool::new(false)));
    ate("a fila ver o progresso da outra", || visto.lock().unwrap().contains(&0.25));

    // Cancelada enquanto espera, desiste logo.
    let cancelada = d.obter(ModeloWhisper::SmallQ5, Quem::Fila, &|_| {}, &AtomicBool::new(true));
    assert_eq!(cancelada, Err(ErroDescarga::Cancelado));

    abrir.store(true, SeqCst);
    fila.join().unwrap().unwrap();
    assert_eq!(maximo.load(SeqCst), 1);
    assert!(d.em_curso().is_none());
}

#[test]
fn descarregar_na_preparacao_diz_como_vai_e_o_erro_e_pode_cancelar_se() {
    let falhar = Arc::new(AtomicBool::new(false));
    let f = falhar.clone();
    let b = banco_com(Box::new(move |_, _, progresso, cancelado| {
        if f.load(SeqCst) {
            return Err(ErroDescarga::Servidor(503));
        }
        progresso(0.5);
        while !cancelado.load(SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
        Err(ErroDescarga::Cancelado)
    }));
    b.sistema.gpu.store(true, SeqCst);
    let p = b.app.preparacao(false).unwrap();
    assert_eq!((p.modelo.nome.as_str(), p.modelo.bytes, p.modelo.descarregado), ("Large v3 Turbo", 574_041_195.0, false));
    assert!(!p.completa);
    b.app.modelo_descarregar().unwrap();
    ate("o progresso", || b.app.preparacao(false).unwrap().modelo.progresso == Some(0.5));
    assert!(b.avisos.lock().unwrap().contains(&Aviso::Modelo));
    b.app.modelo_cancelar();
    ate("parar", || b.app.preparacao(false).unwrap().modelo.progresso.is_none());
    // Cancelar não é um erro, e o que já veio conta da próxima vez.
    escrever(&b.pasta.caminho("modelos/ggml-large-v3-turbo-q5_0.bin.parcial"), "12345");
    assert_eq!(b.app.preparacao(false).unwrap().modelo.ja_transferidos, 5.0);
    assert_eq!(b.app.preparacao(false).unwrap().modelo.erro, None);
    falhar.store(true, SeqCst);
    b.app.modelo_descarregar().unwrap();
    ate("o erro", || b.app.preparacao(false).unwrap().modelo.erro.is_some_and(|e| e.contains("503")));
}

#[test]
fn a_preparacao_ve_o_claude_e_so_o_corre_quando_se_pede() {
    let b = banco();
    let c = b.app.preparacao(true).unwrap().claude;
    assert!(!c.instalado && !c.sessao && !c.pronto);
    *b.sistema.claude.lock().unwrap() = Some("/x/claude".into());
    b.sistema.sessao.store(true, SeqCst);
    assert_eq!(b.sistema.versoes_pedidas.load(SeqCst), 0);
    let c = b.app.preparacao(false).unwrap().claude;
    assert!(c.instalado && c.sessao && c.pronto && c.versao.is_none());
    assert_eq!(b.sistema.versoes_pedidas.load(SeqCst), 0);
    // Está lá, mas não corre.
    let c = b.app.preparacao(true).unwrap().claude;
    assert!(c.instalado && !c.pronto);
    assert!(c.erro.unwrap().contains("não respondeu"));
    *b.sistema.versao.lock().unwrap() = Some("2.1.0 (Claude Code)".into());
    let c = b.app.preparacao(true).unwrap().claude;
    assert_eq!((c.pronto, c.versao.as_deref()), (true, Some("2.1.0 (Claude Code)")));
}

#[test]
fn uma_verificacao_que_falhou_vale_ate_se_verificar_outra_vez_ou_mudar_a_instalacao() {
    let b = banco();
    let exe = b.pasta.caminho("bin/claude");
    escrever(&exe, "um");
    *b.sistema.claude.lock().unwrap() = Some(exe.clone());
    b.sistema.sessao.store(true, SeqCst);
    assert!(b.app.preparacao(true).unwrap().claude.erro.is_some());
    // O progresso do modelo e a janela a voltar à frente perguntam sem verificar: continua a não estar bem.
    let c = b.app.preparacao(false).unwrap().claude;
    assert!(!c.pronto && c.erro.unwrap().contains("não respondeu"));
    // Voltou a instalar-se: o que se sabia já não vale.
    escrever(&exe, "outro, maior");
    let c = b.app.preparacao(false).unwrap().claude;
    assert!(c.pronto && c.erro.is_none());
    *b.sistema.versao.lock().unwrap() = Some("2.1".into());
    b.app.preparacao(true).unwrap();
    assert_eq!(b.app.preparacao(false).unwrap().claude.versao.as_deref(), Some("2.1"));
    *b.sistema.claude.lock().unwrap() = None;
    let c = b.app.preparacao(false).unwrap().claude;
    assert!(!c.instalado && c.versao.is_none() && c.erro.is_none());
}

// ---------------------------------------------------------------------------
// Cursos, cadeiras e aulas
// ---------------------------------------------------------------------------

#[test]
fn as_cadeiras_vem_com_o_que_as_listas_mostram() {
    let b = banco();
    let a1 = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1 · Matrizes", dia(2026, 10, 1));
    let a2 = b.aula("Álgebra", "2026-10-08_Aula 2", "Determinantes", dia(2026, 10, 8));
    escrever(&a1.join("apontamentos.md"), "# Matrizes");
    escrever(&a1.join("slides-professor.pdf"), "%PDF");
    escrever(&b.raiz.join("Álgebra/programa.pdf"), "%PDF");
    escrever(&b.raiz.join("Álgebra/2026-10-15_x/aula.json"), "{ estragado");
    escrever(&b.raiz.join("Cálculo/cadeira.json"), r#"{"idioma":"pt","cor":3}"#);

    let cursos = b.app.cursos().unwrap();
    assert_eq!((cursos.len(), cursos[0].id.as_str(), cursos[0].nome.as_str()), (1, "", "O meu curso"));
    let l = b.app.cadeiras("").unwrap();
    assert_eq!((l.organizacao.as_str(), l.periodo.as_str(), l.preferencias_por_ler), ("anoESemestre", "semestre", None));
    let [algebra, calculo] = &l.cadeiras[..] else { panic!("{:?}", l.cadeiras) };
    assert!(algebra.tem_guia && !calculo.tem_guia);
    assert_eq!((algebra.idioma.as_str(), calculo.idioma.as_str(), calculo.cor), ("es", "pt", Some(3)));
    assert_eq!(algebra.semestre.nome, "1.º ano · 1.º semestre");
    assert_eq!((algebra.proximo_titulo.as_str(), calculo.proximo_titulo.as_str()), ("Aula 3", "Aula 1"));
    // Da mais recente para a mais antiga, com o número e o tema à parte.
    let resumo: Vec<_> = algebra.aulas.iter().map(|a| (a.numero, a.tema.as_str(), a.tem_pdfs, a.tem_apontamentos)).collect();
    assert_eq!(resumo, [(2, "Determinantes", false, false), (1, "Matrizes", true, true)]);
    assert_eq!(algebra.aulas[0].pasta, s(&a2));
    // O que não se lê fica à vista.
    assert_eq!((algebra.aulas_por_ler.len(), algebra.aulas_por_ler[0].nome.as_str()), (1, "2026-10-15_x"));
    assert!(algebra.aulas_por_ler[0].erro.contains("formato"));
}

#[test]
fn preferencias_e_cadeiras_por_ler_dizem_se() {
    let b = banco();
    escrever(&b.raiz.join("_recap/definicoes.json"), "{ estragado");
    escrever(&b.raiz.join("Álgebra/cadeira.json"), "{ estragado");
    let l = b.app.cadeiras("").unwrap();
    assert!(l.preferencias_por_ler.is_some());
    assert!(l.cadeiras[0].por_ler.is_some());
}

#[test]
fn abrir_uma_aula_traz_a_transcricao_o_video_e_se_se_pode_gerar() {
    let b = banco();
    let a = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    let vazia = b.app.aula(&s(&a)).unwrap();
    assert!(vazia.transcricao.is_none() && vazia.transcricao_por_ler.is_none() && vazia.video.is_none());
    com_transcricao(&a);
    let mut doc = ler::<AulaMeta>(&a.join("aula.json")).unwrap();
    doc.valor.video = Some(VideoRef { caminho: "/Users/ana/Movies/aula 1.mov".into(), bookmark: Some("AAAA".into()), extra: Extra::new() });
    gravar(&a.join("aula.json"), &doc).unwrap();
    let d = b.app.aula(&s(&a)).unwrap();
    let v = d.video.unwrap();
    assert_eq!((v.nome.as_str(), v.existe), ("aula 1.mov", false));
    let t = d.transcricao.unwrap();
    assert_eq!((t.segmentos[0].fim, t.segmentos[0].aluno, t.segmentos[1].aluno), (2.5, false, true));
    assert!(d.gerar.pode && d.gerar.aviso.is_none());

    escrever(&b.raiz.join("Álgebra/programa.pdf"), "%PDF");
    let d = b.app.aula(&s(&a)).unwrap();
    assert!(d.gerar.pode && d.gerar.aviso.unwrap().contains("ainda não o usa"));
    escrever(&a.join("guia-aula.json"), "{}");
    escrever(&a.join("apontamentos.md"), "# x");
    let d = b.app.aula(&s(&a)).unwrap();
    assert!(!d.gerar.pode && d.gerar.aviso.unwrap().contains("no Mac"));
    assert_eq!(b.app.gerar_apontamentos(&s(&a)).unwrap_err().codigo, "guiaDoMac");

    escrever(&a.join("transcricao.json"), "{ estragado");
    let d = b.app.aula(&s(&a)).unwrap();
    assert!(d.transcricao.is_none() && d.transcricao_por_ler.unwrap().contains("transcricao.json"));
}

#[test]
fn so_se_aceitam_caminhos_de_aulas_dentro_da_pasta() {
    let b = banco();
    let boa = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    let fora = b.pasta.caminho("fora/cadeira/aula");
    escrever_aula(&fora, "Fora", dia(2026, 10, 1));
    escrever_aula(&b.raiz.join("_recap/cursos"), "Não é uma aula", dia(2026, 10, 1));
    escrever_aula(&b.raiz.join("Álgebra/.escondida"), "Não é uma aula", dia(2026, 10, 1));
    let r = s(&b.raiz);
    let maus = [
        s(&fora),
        format!("{r}/../fora/cadeira/aula"),
        format!("{r}/Álgebra/../../fora/cadeira/aula"),
        format!("{r}/Álgebra/.."),
        format!("{r}/_recap/cursos"),
        format!("{r}/Álgebra/.escondida"),
        format!("{r}/Álgebra"),
        format!("{}/aula.json", s(&boa)),
        format!("{r}/Álgebra/não existe"),
        "Álgebra/2026-10-01_Aula 1".into(),
        "".into(),
    ];
    for mau in &maus {
        assert_eq!(b.app.aula(mau).map(|_| ()).unwrap_err().codigo, "caminho", "{mau}");
        assert_eq!(b.app.marcar_revista(mau, true).unwrap_err().codigo, "caminho", "{mau}");
        assert_eq!(b.app.gerar_apontamentos(mau).unwrap_err().codigo, "caminho", "{mau}");
        assert_eq!(b.app.transcrever(mau, true).unwrap_err().codigo, "caminho", "{mau}");
    }
    // Uma cadeira abre-se no Explorador; a pasta do sistema, ou uma de fora, não.
    b.app.mostrar_pasta(&s(&boa)).unwrap();
    b.app.mostrar_pasta(&format!("{r}/Álgebra")).unwrap();
    for mau in [format!("{r}/_recap"), s(&b.pasta.caminho("fora")), s(&fora), r.clone(), format!("{r}/Álgebra/..")] {
        assert_eq!(b.app.mostrar_pasta(&mau).unwrap_err().codigo, "caminho", "{mau}");
    }
    assert_eq!(b.sistema.abertas.lock().unwrap().len(), 2);
    b.app.marcar_revista(&s(&boa), true).unwrap();
    assert!(b.app.cadeiras("").unwrap().cadeiras[0].aulas[0].revista);
    // De um curso em `_recap/cursos` também serve.
    let outra = b.raiz.join("_recap/cursos/Mestrado/Física/2026-10-02_x");
    escrever_aula(&outra, "x", dia(2026, 10, 2));
    b.app.aula(&s(&outra)).unwrap();
}

#[test]
fn procurar_traz_o_trecho_e_o_momento() {
    let b = banco();
    let a = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1 · Derivadas", dia(2026, 10, 1));
    com_transcricao(&a);
    let r = b.app.procurar("", "DERIVADA").unwrap();
    let resumo: Vec<_> = r.iter().map(|r| (r.origem.as_str(), r.trecho.as_str(), r.inicio)).collect();
    assert_eq!(resumo, [("titulo", "Aula 1 · Derivadas", None), ("transcricao", "A derivada.", Some(0.0))]);
    assert_eq!((r[0].pasta.clone(), r[0].titulo.as_str(), r[0].cadeira.as_str()), (s(&a), "Aula 1 · Derivadas", "Álgebra"));
}

// ---------------------------------------------------------------------------
// Importar
// ---------------------------------------------------------------------------

#[test]
fn oferecem_se_so_videos_e_a_pagina_nao_ve_o_caminho() {
    let b = banco();
    let (v, doc) = (b.video("2026 aula.MP4"), b.video("notas.docx"));
    let pasta = b.pasta.caminho("pasta.mp4");
    fs::create_dir_all(&pasta).unwrap();
    let o = b.app.oferecer_videos(vec![v, doc, pasta]);
    assert_eq!((o.videos.len(), o.ignorados), (1, 2));
    assert_eq!(o.videos[0].nome, "2026 aula.MP4");
    assert_eq!(o.videos[0].data, chrono::Local::now().format("%Y-%m-%d").to_string());
    assert!(!serde_json::to_string(&o).unwrap().contains(&s(&b.pasta.0)));
    assert_eq!(b.app.importar_video(b.pedido("/etc/passwd.mp4", "X")).unwrap_err().codigo, "video");
}

#[test]
fn importar_cria_a_cadeira_com_a_lingua_dita_e_a_aula_vai_para_a_fila() {
    let b = banco();
    let v = b.oferecer("aula.mp4");
    // Uma cadeira nova sem dizer a língua não se cria: uma transcrição na língua errada é para sempre.
    let mut sem_lingua = b.pedido(&v, "Cálculo");
    sem_lingua.idioma = None;
    assert_eq!(b.app.importar_video(sem_lingua.clone()).unwrap_err().codigo, "idioma");
    sem_lingua.idioma = Some("klingon".into());
    assert_eq!(b.app.importar_video(sem_lingua).unwrap_err().codigo, "idioma");
    assert!(nomes_na_pasta(&b.raiz).is_empty());

    let feita = b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap();
    assert_eq!(ler::<CadeiraMeta>(&b.raiz.join("Cálculo/cadeira.json")).unwrap().valor.idioma.as_deref(), Some("pt"));
    let meta = ler::<AulaMeta>(&Path::new(&feita.pasta).join("aula.json")).unwrap().valor;
    assert_eq!((meta.titulo.as_str(), meta.video.unwrap().caminho), ("Aula 1", s(&b.pasta.caminho("aula.mp4"))));
    assert!(feita.pasta.ends_with("2026-11-03_Aula 1"), "{}", feita.pasta);
    ate("a aula ficar transcrita", || b.job_da(&feita.pasta).estado == "concluido");
    assert_eq!(b.servicos.contas.pedidos.lock().unwrap()[0].0, "pt");
    // O mesmo vídeo não se importa duas vezes por engano.
    assert_eq!(b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap_err().codigo, "video");
}

#[test]
fn importar_para_uma_cadeira_que_ja_existe_nao_lhe_muda_a_lingua() {
    let b = banco();
    escrever(&b.raiz.join("Cálculo/cadeira.json"), r#"{"idioma":"en"}"#);
    let v = b.oferecer("aula.mp4");
    // Escrita como nova, mas é a que lá está.
    assert_eq!(b.app.importar_video(b.pedido(&v, " cálculo ")).unwrap_err().codigo, "cadeiraExiste");
    let mut p = b.pedido(&v, "Cálculo");
    p.nova = false;
    b.app.importar_video(p).unwrap();
    assert_eq!(ler::<CadeiraMeta>(&b.raiz.join("Cálculo/cadeira.json")).unwrap().valor.idioma.as_deref(), Some("en"));
    let mut p = b.pedido(&b.oferecer("outra.mp4"), "Não existe");
    p.nova = false;
    assert_eq!(b.app.importar_video(p).unwrap_err().codigo, "cadeira");
}

#[test]
fn um_video_que_o_windows_nao_le_nao_deixa_nada_na_pasta() {
    let b = banco();
    b.servicos.audios.lock().unwrap().insert("mudo.mp4".into(), Err(ErroAudio::SemSom));
    let v = b.oferecer("mudo.mp4");
    let e = b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap_err();
    assert_eq!((e.codigo.as_str(), e.mensagem.as_str()), ("video", "Este vídeo não tem som."));
    assert!(nomes_na_pasta(&b.raiz).is_empty());
    let mut p = b.pedido(&b.oferecer("bom.mp4"), "Cálculo");
    p.titulo = "  ".into();
    assert_eq!(b.app.importar_video(p.clone()).unwrap_err().codigo, "titulo");
    (p.titulo, p.data) = ("Aula 1".into(), "ontem".into());
    assert_eq!(b.app.importar_video(p).unwrap_err().codigo, "data");
}

/// Com a pasta tão funda que a cadeira cabe no tamanho máximo de um caminho e a aula já não.
#[cfg(target_os = "macos")]
#[test]
fn se_a_aula_nao_se_cria_a_cadeira_acabada_de_criar_tambem_nao_fica() {
    let b = banco();
    let mut funda = b.pasta.caminho("funda");
    while funda.as_os_str().len() < 780 {
        funda = funda.join("x".repeat(100));
    }
    funda = funda.join("y".repeat(905 - funda.as_os_str().len()));
    fs::create_dir_all(&funda).unwrap();
    escrever(&b.pasta.caminho("Recap/definicoes.json"), &format!("{{\"pastaAulas\":\"{}\"}}", funda.display()));
    let v = b.oferecer("aula.mp4");
    let mut p = b.pedido(&v, "Cálculo");
    p.titulo = "t".repeat(80);
    assert_eq!(b.app.importar_video(p.clone()).unwrap_err().codigo, "disco");
    assert!(nomes_na_pasta(&funda).is_empty(), "{:?}", nomes_na_pasta(&funda));
    // Uma que já lá estava não se toca.
    fs::create_dir_all(funda.join("Cálculo")).unwrap();
    p.nova = false;
    assert_eq!(b.app.importar_video(p).unwrap_err().codigo, "disco");
    assert_eq!(nomes_na_pasta(&funda), ["Cálculo"]);
}

#[test]
fn criar_uma_aula_sem_video() {
    let b = banco();
    escrever(&b.raiz.join("Cálculo/cadeira.json"), "{}");
    let p = b.app.criar_aula(PedidoAula { curso: "".into(), cadeira: "Cálculo".into(), nova: false, idioma: None, titulo: "Aula 1".into(), data: "2026-11-03".into() }).unwrap();
    assert!(ler::<AulaMeta>(&Path::new(&p).join("aula.json")).unwrap().valor.video.is_none());
}

#[test]
fn localizar_o_video_volta_a_por_a_aula_na_fila() {
    let b = banco();
    let v = b.oferecer("aula.mp4");
    let portao = b.servicos.prender_o_motor();
    let feita = b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap();
    portao.esperar_chegada();
    b.app.fila_cancelar(&b.job_da(&feita.pasta).id).unwrap();
    fs::rename(b.pasta.caminho("aula.mp4"), b.pasta.caminho("mudada.mp4")).unwrap();
    b.app.fila_repetir(&b.job_da(&feita.pasta).id).unwrap();
    ate("falhar por falta do vídeo", || b.job_da(&feita.pasta).estado == "falhou");
    let nao_e = b.video("notas.txt");
    assert_eq!(b.app.religar_video(&feita.pasta, nao_e).unwrap_err().codigo, "video");
    b.app.religar_video(&feita.pasta, b.pasta.caminho("mudada.mp4")).unwrap();
    ate("transcrever o vídeo novo", || b.job_da(&feita.pasta).estado == "concluido");
    assert!(b.app.aula(&feita.pasta).unwrap().video.unwrap().existe);
}

// ---------------------------------------------------------------------------
// Fila
// ---------------------------------------------------------------------------

#[test]
fn a_fila_diz_como_vai_e_so_manda_o_texto_da_aula_aberta() {
    let b = banco();
    let a = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    com_transcricao(&a);
    let seguir = Arc::new(AtomicBool::new(false));
    let sg = seguir.clone();
    b.servicos.claude.eventos.lock().unwrap().push(nucleo::Evento::Texto("# Derivadas".into()));
    b.servicos.claude.a_meio(move |_, c| {
        while !sg.load(SeqCst) && !c.load(SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    b.servicos.claude.responder(resposta("# Derivadas\n\nTexto."));
    b.app.gerar_apontamentos(&s(&a)).unwrap();
    let pasta = s(&a);
    ate("o texto chegar", || b.app.fila_estado(Some(&pasta)).unwrap().jobs[0].texto == "# Derivadas");
    assert_eq!(b.app.fila_estado(None).unwrap().jobs[0].texto, "");
    let j = b.job_da(&pasta);
    assert!(!j.por_guardar);
    assert_eq!((j.estado.as_str(), j.curso.as_deref(), j.so_apontamentos), ("aCorrer", Some(""), true));
    assert_eq!(j.etapas.iter().map(|e| e.fase.as_str()).collect::<Vec<_>>(), ["saltada", "saltada", "emCurso"]);
    assert!(b.avisos.lock().unwrap().contains(&Aviso::Fila));
    seguir.store(true, SeqCst);
    ate("acabar", || b.job_da(&pasta).estado == "concluido");
    b.app.fila_remover(&j.id).unwrap();
    assert!(b.app.fila_estado(None).unwrap().jobs.is_empty());
    assert_eq!(b.app.fila_cancelar("não é um id").unwrap_err().codigo, "fila");
}

#[test]
fn o_mesmo_caminho_escrito_de_outra_forma_tem_a_mesma_chave() {
    let b = banco();
    let a = b.aula("Álgebra", "2026-10-01_Lição 1", "Aula 1", dia(2026, 10, 1));
    com_transcricao(&a);
    let portao = Arc::new(AtomicBool::new(false));
    let p = portao.clone();
    b.servicos.claude.eventos.lock().unwrap().push(nucleo::Evento::Texto("# Derivadas".into()));
    b.servicos.claude.a_meio(move |_, c| while !p.load(SeqCst) && !c.load(SeqCst) { std::thread::sleep(Duration::from_millis(1)) });
    b.servicos.claude.responder(resposta("# x"));
    // Como viria de uma fila guardada antes, ou de um disco do Mac; no Windows, também com outra caixa e outras barras.
    let mut outra = s(&a).replace("Álgebra", "A\u{301}lgebra").replace("Lição", "Lic\u{327}a\u{303}o");
    if cfg!(windows) {
        outra = outra.to_uppercase().replace('\\', "/");
    }
    assert_ne!(outra, s(&a));
    b.app.gerar_apontamentos(&s(&a)).unwrap();
    let chave = |c: &str| nucleo::biblioteca::chave_do_caminho(Path::new(c));
    assert_eq!(chave(&outra), chave(&s(&a)));
    let l = b.app.cadeiras("").unwrap();
    let j = &b.app.fila_estado(None).unwrap().jobs[0];
    assert_eq!((&j.chave, &j.chave), (&l.cadeiras[0].aulas[0].chave, &chave(&outra)));
    ate("o texto, pedido com o outro caminho", || b.app.fila_estado(Some(&outra)).unwrap().jobs[0].texto == "# Derivadas");
    assert!(b.app.a_fila_esta_em(&Path::new(&outra).join("apontamentos.md")));
    // Um vizinho cujo nome começa igual não é de lá.
    assert!(!b.app.a_fila_esta_em(Path::new(&format!("{outra}0/aula.json"))));
    portao.store(true, SeqCst);
    ate("acabar", || b.app.fila_estado(None).unwrap().jobs[0].estado == "concluido");
}

#[test]
fn verificar_o_claude_retoma_os_apontamentos_que_esperavam_por_ele() {
    let b = banco();
    let a = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    let a2 = b.aula("Álgebra", "2026-10-02_Aula 2", "Aula 2", dia(2026, 10, 2));
    com_transcricao(&a);
    com_transcricao(&a2);
    *b.servicos.sem_claude.lock().unwrap() = Some(ErroClaude::NaoEncontrado);
    b.app.gerar_apontamentos(&s(&a)).unwrap();
    ate("falhar", || b.job_da(&s(&a)).estado == "falhou");
    let pausa = b.app.fila_estado(None).unwrap().pausa.unwrap();
    assert!(pausa.contains("Claude Code"), "{pausa}");
    *b.servicos.sem_claude.lock().unwrap() = None;
    *b.sistema.claude.lock().unwrap() = Some("/x/claude".into());
    *b.sistema.versao.lock().unwrap() = Some("2".into());
    b.sistema.sessao.store(true, SeqCst);
    b.app.preparacao(true).unwrap();
    assert_eq!(b.app.fila_estado(None).unwrap().pausa, None);
}

#[test]
fn avisos_de_paginas_repetidos_juntam_se() {
    let p = |n: u32, e: &str| format!("Não foi possível desenhar a página {n} do PDF Tema 1: {e}");
    let juntos = agrupar_avisos(vec![p(3, "x"), "Outro.".into(), p(4, "x"), "Outro.".into(), p(9, "x"), p(7, "y")]);
    assert_eq!(juntos, ["Não foi possível desenhar as páginas 3, 4 e 9 do PDF Tema 1: x", "Outro.", "Não foi possível desenhar a página 7 do PDF Tema 1: y"]);
}

// ---------------------------------------------------------------------------
// Abrir e fechar
// ---------------------------------------------------------------------------

#[test]
fn com_uma_aula_a_meio_pergunta_antes_de_fechar_e_ela_continua_ao_reabrir() {
    let b = banco();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Fechar);
    let v = b.oferecer("aula.mp4");
    let portao = b.servicos.prender_o_motor();
    let feita = b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap();
    portao.esperar_chegada();
    // Antes de a página estar pronta não há quem pergunte.
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Fechar);
    b.app.arranque();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("aProcessar"));
    // Com a pergunta à vista, carregar outra vez no X nunca fecha, passe o tempo que passar.
    b.app.fecho_visto();
    std::thread::sleep(Duration::from_millis(2200));
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("aProcessar"));
    // Sem a página dizer que a mostra, ao fim de um bocado o X fecha.
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("aProcessar"));
    std::thread::sleep(Duration::from_millis(2200));
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Fechar);
    b.app.fecho_visto();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("aProcessar"));
    assert_eq!(b.app.fechar(&["aProcessar".into()]), Fecho::Fechar);
    b.app.terminar();
    assert_eq!(b.app.fila_estado(None).unwrap_err().codigo, "fechar");
    assert_eq!(b.servicos.vivos(), 0);
    let guardada = fs::read_to_string(b.pasta.caminho("Recap/fila.json")).unwrap();
    assert!(guardada.contains("emEspera") && guardada.contains("\"quedas\": 0"), "{guardada}");
    assert!(guardada.contains("2026-11-03_Aula 1") && !feita.pasta.is_empty());
}

#[test]
fn com_trabalho_por_gravar_tambem_pergunta() {
    use nucleo::EstadoJob::*;
    let motivo = |jobs: &[(nucleo::EstadoJob, bool)]| recap_lib::aplicacao::motivo_de(jobs.iter().copied());
    assert_eq!(motivo(&[(ACorrer, false), (Falhou, true)]), Some("porGuardar"));
    assert_eq!(motivo(&[(Falhou, false), (EmEspera, false), (Concluido, false)]), None);
    assert_eq!(motivo(&[(ACorrer, false)]), Some("aProcessar"));

    let b = banco();
    let v = b.oferecer("aula.mp4");
    let aula = Arc::new(Mutex::new(PathBuf::new()));
    let (raiz, dela) = (b.raiz.clone(), aula.clone());
    b.servicos.passo(move |_, _| {
        let a = raiz.join("Cálculo/2026-11-03_Aula 1");
        fs::create_dir_all(a.join("transcricao.txt/ocupado")).unwrap();
        *dela.lock().unwrap() = a;
        Ok(vec![comum::servicos_fingidos::seg(0.0, 1.0, "Horas.")])
    });
    let feita = b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap();
    ate("falhar a gravar", || b.job_da(&feita.pasta).estado == "falhou");
    assert!(b.job_da(&feita.pasta).por_guardar);
    b.app.arranque();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("porGuardar"));
    // A pergunta que se leu era a da aula a ser processada: perder o trabalho feito ainda ninguém aceitou.
    let leu = |m: &str| vec![m.to_string()];
    assert_eq!(b.app.fechar(&leu("aProcessar")), Fecho::Perguntar("porGuardar"));
    assert_eq!(b.app.fechar(&leu("porGuardar")), Fecho::Fechar);
    assert_eq!(b.app.falta_aceitar_para_instalar(&leu("aProcessar")), ["porGuardar"]);
    assert!(b.app.falta_aceitar_para_instalar(&leu("porGuardar")).is_empty());
}

// ---------------------------------------------------------------------------
// A pasta das aulas em falta
// ---------------------------------------------------------------------------

#[test]
fn uma_pasta_que_ja_teve_aulas_e_desapareceu_nao_e_uma_biblioteca_vazia() {
    let b = banco();
    b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    b.app.cursos().unwrap();
    assert_eq!(b.app.cadeiras("").unwrap().cadeiras.len(), 1);
    let fora = b.pasta.caminho("Fora");
    fs::rename(&b.raiz, &fora).unwrap();

    let e = b.app.cursos().unwrap_err();
    assert_eq!(e.codigo, "semPasta");
    assert!(e.mensagem.contains(&s(&b.raiz)), "{e:?}");
    assert_eq!(b.app.cadeiras("").unwrap_err().codigo, "semPasta");
    let v = b.oferecer("aula.mp4");
    assert_eq!(b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap_err().codigo, "semPasta");
    let nova = PedidoAula { curso: "".into(), cadeira: "X".into(), nova: true, idioma: Some("pt".into()), titulo: "A".into(), data: "2026-11-03".into() };
    assert_eq!(b.app.criar_aula(nova).unwrap_err().codigo, "semPasta");
    // Preparar o Recap não precisa dela, e nada a volta a criar.
    b.app.preparacao(false).unwrap();
    assert!(!b.raiz.exists());

    // Ao reabrir o Recap sabe-se na mesma que havia aulas.
    let d = DefinicoesGuardadas::nova(b.pasta.caminho("Recap/definicoes.json"), b.raiz.clone());
    assert!(d.ja_teve_aulas(&b.raiz) && !d.ja_teve_aulas(&fora));

    // Volta sozinha, sem ninguém carregar em nada.
    b.avisos.lock().unwrap().clear();
    fs::rename(&fora, &b.raiz).unwrap();
    ate("a vigia avisar que voltou", || b.avisos.lock().unwrap().contains(&Aviso::PastaMudou));
    b.app.cursos().unwrap();
    assert_eq!(b.app.cadeiras("").unwrap().cadeiras.len(), 1);
}

#[test]
fn a_pasta_por_defeito_que_nunca_existiu_e_a_primeira_vez_e_uma_escolhida_nao() {
    let b = banco();
    fs::remove_dir(&b.raiz).unwrap();
    assert!(b.app.cadeiras("").unwrap().cadeiras.is_empty());
    assert!(!b.raiz.exists(), "ver não cria");
    b.app.importar_video(b.pedido(&b.oferecer("aula.mp4"), "Cálculo")).unwrap();
    assert!(b.raiz.join("Cálculo").exists());

    let b = banco();
    escrever(&b.pasta.caminho("Recap/definicoes.json"), &serde_json::json!({ "pastaAulas": s(&b.pasta.caminho("Disco/Aulas")) }).to_string());
    assert_eq!(b.app.cursos().unwrap_err().codigo, "semPasta");
    assert!(!b.pasta.caminho("Disco").exists());
}

#[test]
fn sem_a_pasta_a_fila_guardada_espera_por_ela() {
    let b = banco();
    let a = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    let v = b.video("aula.mp4");
    let guardado = serde_json::json!({ "jobs": [{
        "id": "90e0ea63-d059-4e4f-a871-630f52cb26c6", "pastaAula": s(&a), "titulo": "Aula 1", "video": s(&v), "gerarApontamentos": false,
        "soApontamentos": false, "estado": "emEspera", "erro": null, "etapaFalhada": null, "ultimaGeracao": null, "apontamentosAntes": null }] });
    escrever(&b.pasta.caminho("Recap/fila.json"), &guardado.to_string());
    escrever(&b.pasta.caminho("Recap/definicoes.json"), &serde_json::json!({ "pastaComAulas": s(&b.raiz) }).to_string());
    let fora = b.pasta.caminho("Fora");
    fs::rename(&b.raiz, &fora).unwrap();
    b.app.arrancar();
    assert!(b.app.fila_estado(None).unwrap().jobs.is_empty());
    fs::rename(&fora, &b.raiz).unwrap();
    b.app.cursos().unwrap();
    ate("transcrever o que esperava", || b.job_da(&s(&a)).estado == "concluido");
}

#[test]
fn sair_nao_espera_pela_vigia_da_pasta() {
    let presa = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let soltar = presa.clone();
    let chegou = Arc::new(AtomicBool::new(false));
    let ch = chegou.clone();
    // Uma pasta de rede que não responde.
    let b = banco_a_vigiar(sem_modelos(), Box::new(move |_, _| {
        ch.store(true, SeqCst);
        let mut solta = presa.0.lock().unwrap();
        while !*solta {
            solta = presa.1.wait(solta).unwrap();
        }
        None
    }));
    let v = b.oferecer("aula.mp4");
    let portao = b.servicos.prender_o_motor();
    b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap();
    portao.esperar_chegada();
    let a = b.app.clone();
    let a_ler = std::thread::spawn(move || a.cursos().unwrap());
    ate("a vigia ficar presa", || chegou.load(SeqCst));
    let inicio = std::time::Instant::now();
    b.app.atualizar();
    b.app.terminar();
    assert!(inicio.elapsed() < Duration::from_secs(4), "{:?}", inicio.elapsed());
    assert!(fs::read_to_string(b.pasta.caminho("Recap/fila.json")).unwrap().contains("emEspera"));
    // E quem lia a pasta também não ficou preso.
    a_ler.join().unwrap();
    *soltar.0.lock().unwrap() = true;
    soltar.1.notify_all();
}

#[test]
fn ao_abrir_recupera_a_fila_guardada_e_mostra_os_avisos() {
    let b = banco();
    escrever(&b.pasta.caminho("Recap/fila.json"), "{ estragada");
    b.app.arrancar();
    ate("o aviso da fila", || b.app.fila_estado(None).unwrap().avisos.iter().any(|a| a.contains("fila.por-ler.json")));
    b.app.fila_esquecer_avisos().unwrap();
    assert!(b.app.fila_estado(None).unwrap().avisos.is_empty());
}

#[cfg(unix)]
#[test]
fn com_as_definicoes_por_ler_nao_se_mexe_em_nada() {
    let b = banco();
    let f = b.pasta.caminho("Recap/definicoes.json");
    escrever(&f, "{}");
    let Some(sem) = SemAcesso::tirar(&f) else { return };
    assert_eq!(b.app.cadeiras("").unwrap_err().codigo, "definicoes");
    sem.repor();
    b.app.cadeiras("").unwrap();
}
