//! A fila: um vídeo entra e saem a transcrição e os apontamentos, mesmo que a app se feche a meio. Com serviços e
//! relógio fingidos (`comum::servicos_fingidos`): aqui não se espera por tempo nenhum, só por condições.

mod comum;

use comum::claude_fingido::{e_revisao, resposta};
use comum::servicos_fingidos::{ate, seg, Portao, ServicosFingidos};
use comum::*;
use nucleo::claude::{ErroClaude, Evento};
use nucleo::fila::{aviso_de_leitura_curta, EstadoJob, Etapa, Fase, Fila, Job, JobVista};
use nucleo::modelos_whisper::{ErroDescarga, ModeloWhisper};
use nucleo::motor::ErroMotor;
use nucleo::transcricao::ErroAudio;
use nucleo::{ler, AulaMeta, Biblioteca, Transcricao};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, Weak};
use uuid::Uuid;

const NOTAS: &str = "# derivadas\n\nMatéria.";

struct Caso {
    pasta: Pasta,
    s: Arc<ServicosFingidos>,
}

impl Caso {
    fn novo() -> Caso {
        let pasta = Pasta::nova();
        fs::create_dir_all(pasta.caminho("Aulas")).unwrap();
        let s = ServicosFingidos::novos(&pasta.caminho("Aulas"));
        Caso { pasta, s }
    }
    fn b(&self) -> Biblioteca {
        Biblioteca::abrir(self.pasta.caminho("Aulas"))
    }
    /// Uma aula de "Cálculo" no dia `d`, com um vídeo `v<d>.mp4` que existe.
    fn aula(&self, d: u32) -> PathBuf {
        let video = self.pasta.caminho(&format!("v{d}.mp4"));
        fs::write(&video, "vídeo").unwrap();
        self.b().criar_aula("", "Cálculo", &format!("Aula {d}"), dia(2026, 10, d), Some(&video)).unwrap()
    }
    fn ficheiro(&self) -> PathBuf {
        self.pasta.caminho("Recap/fila.json")
    }
    fn fila(&self) -> Fila {
        self.fila_em(&self.ficheiro())
    }
    fn fila_em(&self, ficheiro: &Path) -> Fila {
        Fila::nova(ficheiro.to_path_buf(), self.s.clone(), Box::new(|| {}))
    }
    fn guardada(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.ficheiro()).unwrap()).unwrap()
    }
    /// Os estados no `fila.json`, por ordem: "v1 emEspera"…
    fn guardados(&self) -> Vec<String> {
        let g = self.guardada();
        g["jobs"].as_array().unwrap().iter().map(|j| format!("{} {}", j["titulo"].as_str().unwrap(), j["estado"].as_str().unwrap())).collect()
    }
    /// Como se a app tivesse morrido agora: o `fila.json` deste momento, para outra fila o abrir.
    fn copia_da_fila(&self, nome: &str) -> PathBuf {
        let destino = self.pasta.caminho(nome);
        fs::copy(self.ficheiro(), &destino).unwrap();
        destino
    }
}

fn job(aula: &Path, gerar: bool) -> Job {
    let titulo = aula.file_name().unwrap().to_string_lossy().split('_').nth(1).unwrap().to_string();
    Job::novo(aula.to_path_buf(), &titulo, None, gerar)
}

fn vista(f: &Fila, id: Uuid) -> JobVista {
    f.estado().into_iter().find(|j| j.id == id).expect("o trabalho já não está na fila")
}

fn esperar(f: &Fila, id: Uuid, estado: EstadoJob) -> JobVista {
    ate(&format!("o trabalho ficar {estado:?} (está {:?})", vista(f, id)), || vista(f, id).estado == estado);
    vista(f, id)
}

fn fase(v: &JobVista, e: Etapa) -> Fase {
    v.etapas.iter().find(|x| x.etapa == e).unwrap().fase
}

fn detalhe(v: &JobVista, e: Etapa) -> String {
    v.etapas.iter().find(|x| x.etapa == e).unwrap().detalhe.clone().unwrap_or_default()
}

fn meta(aula: &Path) -> AulaMeta {
    ler::<AulaMeta>(&aula.join("aula.json")).unwrap().valor
}

fn transcricao(aula: &Path) -> Transcricao {
    ler::<Transcricao>(&aula.join("transcricao.json")).unwrap().valor
}

fn escrever_transcricao(aula: &Path) {
    let t = json!({"idioma": "es", "modelo": "do-mac", "duracao": 60, "criadaEm": "2026-10-24T10:00:00Z",
        "segmentos": [{"inicio": 0, "fim": 5, "texto": "La derivada."}]});
    escrever(&aula.join("transcricao.json"), &t.to_string());
}

// ---------------------------------------------------------------------------
// De um vídeo aos apontamentos
// ---------------------------------------------------------------------------

#[test]
fn um_video_entra_e_saem_a_transcricao_e_os_apontamentos() {
    let c = Caso::novo();
    let aula = c.aula(1);
    c.s.claude.responder(resposta(NOTAS));
    let mudancas = Arc::new(AtomicUsize::new(0));
    let m = mudancas.clone();
    let f = Fila::nova(c.ficheiro(), c.s.clone(), Box::new(move || {
        m.fetch_add(1, SeqCst);
    }));
    let id = f.juntar(job(&aula, true));
    let v = esperar(&f, id, EstadoJob::Concluido);

    let t = transcricao(&aula);
    assert_eq!((t.idioma.as_str(), t.modelo.as_str(), t.duracao), ("es", "ggml-large-v3-turbo-q5_0.bin", 1.0));
    assert_eq!(t.segmentos.len(), 1);
    assert_eq!(t.segmentos[0].orador, None, "no Windows não se identificam vozes");
    assert!(!fs::read_to_string(aula.join("transcricao.json")).unwrap().contains("orador"));
    assert_eq!(fs::read_to_string(aula.join("transcricao.txt")).unwrap(), "[00:00] La derivada.");
    let m = meta(&aula);
    assert_eq!((m.duracao, m.modelo_whisper.as_deref(), m.titulo.as_str()), (Some(1.0), Some("ggml-large-v3-turbo-q5_0.bin"), "Aula 1 · Derivadas"));
    assert!(m.video.is_some());
    assert!(fs::read_to_string(aula.join("apontamentos.md")).unwrap().starts_with("# Aula 1 · Derivadas"));

    assert_eq!(v.etapas.iter().map(|e| (e.nome, e.fase)).collect::<Vec<_>>(), [
        ("Extrair áudio", Fase::Concluida),
        ("Transcrever", Fase::Concluida),
        ("Gerar apontamentos", Fase::Concluida),
    ]);
    assert_eq!(detalhe(&v, Etapa::Audio), "1 s de áudio");
    assert_eq!(detalhe(&v, Etapa::Transcricao), "1 segmentos em 0 s");
    assert_eq!(detalhe(&v, Etapa::Apontamentos), "subscrição · 24\u{a0}800 + 12\u{a0}200 tokens");
    assert_eq!((v.texto.as_str(), v.avisos.len(), v.erro), ("", 0, None));
    ate("o acabado sair do ficheiro", || c.guardados().is_empty());
    assert!(mudancas.load(SeqCst) > 5);
}

#[test]
fn um_trabalho_de_cada_vez_e_pela_ordem() {
    let c = Caso::novo();
    let aulas: Vec<PathBuf> = (1..=3).map(|d| c.aula(d)).collect();
    let portao = c.s.prender_o_motor();
    let f = c.fila();
    let ids: Vec<Uuid> = aulas.iter().map(|a| f.juntar(job(a, false))).collect();
    portao.esperar_chegada();
    assert_eq!(f.estado().iter().map(|j| j.estado).collect::<Vec<_>>(), [EstadoJob::ACorrer, EstadoJob::EmEspera, EstadoJob::EmEspera]);
    assert_eq!(c.guardados(), ["Aula 1 aCorrer", "Aula 2 emEspera", "Aula 3 emEspera"]);
    portao.abrir();
    ids.iter().for_each(|&i| drop(esperar(&f, i, EstadoJob::Concluido)));
    assert_eq!(*c.s.audios_abertos.lock().unwrap(), ["v1.mp4", "v2.mp4", "v3.mp4"]);
    assert!(!c.s.contas.mais_de_um.load(SeqCst));
    assert_eq!(c.s.motores_abertos().len(), 1, "o motor fica aberto de uma aula para a outra");
}

/// `estado()` responde com um trabalho a meio, e mostra o texto que está a chegar.
#[test]
fn o_estado_ve_se_com_o_texto_a_chegar_e_os_avisos_nao_sao_um_por_letra() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    c.s.claude.responder(resposta(NOTAS));
    *c.s.claude.eventos.lock().unwrap() =
        [vec![Evento::Texto("lixo".into()), Evento::Recomecar], (0..500).map(|_| Evento::Texto("a".into())).collect()].concat();
    let portao = Arc::new(Portao::default());
    let p = portao.clone();
    c.s.claude.a_meio(move |pedido, cancelado| {
        if !e_revisao(pedido) {
            p.passar(cancelado);
        }
    });
    let mudancas = Arc::new(AtomicUsize::new(0));
    let m = mudancas.clone();
    let f = Fila::nova(c.ficheiro(), c.s.clone(), Box::new(move || {
        m.fetch_add(1, SeqCst);
    }));
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    portao.esperar_chegada();
    let v = vista(&f, id);
    assert_eq!((v.estado, v.texto.len()), (EstadoJob::ACorrer, 500));
    assert_eq!(fase(&v, Etapa::Audio), Fase::Saltada);
    assert!(detalhe(&v, Etapa::Apontamentos).starts_with("A gerar com claude-sonnet-5-5 via Claude Code"));
    // Com o relógio parado, os 500 bocados de texto dão no máximo um aviso.
    assert!(mudancas.load(SeqCst) < 20, "{} avisos", mudancas.load(SeqCst));
    portao.abrir();
    esperar(&f, id, EstadoJob::Concluido);
}

#[test]
fn a_lingua_e_o_glossario_sao_os_da_cadeira() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever(&c.pasta.caminho("Aulas/_recap/definicoes.json"), r#"{"idiomaAulas":"en"}"#);
    let f = c.fila();
    esperar(&f, f.juntar(job(&aula, false)), EstadoJob::Concluido);
    assert_eq!(transcricao(&aula).idioma, "en", "sem língua na cadeira, vale a das preferências");

    let aula = c.aula(2);
    escrever(&c.pasta.caminho("Aulas/Cálculo/cadeira.json"), r#"{"idioma":"fr","glossario":"dérivée = derivada"}"#);
    esperar(&f, f.juntar(job(&aula, false)), EstadoJob::Concluido);
    assert_eq!(transcricao(&aula).idioma, "fr");

    let aula = c.aula(3);
    escrever(&c.pasta.caminho("Aulas/Cálculo/cadeira.json"), r#"{"idioma":"xx"}"#);
    esperar(&f, f.juntar(job(&aula, false)), EstadoJob::Concluido);
    let pedidos = c.s.contas.pedidos.lock().unwrap().clone();
    assert_eq!(pedidos, [("en".into(), String::new()), ("fr".into(), "Glossaire: dérivée.".into()), ("en".into(), String::new())]);
}

#[test]
fn sem_as_preferencias_ou_a_cadeira_lidas_nao_se_transcreve_nem_se_gera() {
    for (ficheiro, inicio) in [("_recap/definicoes.json", "As definições deste curso ainda não se leram"), ("Cálculo/cadeira.json", "As definições desta cadeira")] {
        let c = Caso::novo();
        let (a, b) = (c.aula(1), c.aula(2));
        escrever_transcricao(&b);
        let ficheiro = c.pasta.caminho("Aulas").join(ficheiro);
        escrever(&ficheiro, "{");
        let f = c.fila();
        for j in [job(&a, true), Job::so_apontamentos(b, "Aula 2")] {
            let id = f.juntar(j);
            assert!(esperar(&f, id, EstadoJob::Falhou).erro.unwrap().starts_with(inicio));
            assert!(c.s.motores_abertos().is_empty() && c.s.claude.pedidos.lock().unwrap().is_empty());
        }
        assert!(!a.join("transcricao.json").exists());
        // Com o ficheiro já lido, repetir segue.
        fs::write(&ficheiro, "{}").unwrap();
        c.s.claude.responder(resposta(NOTAS));
        let id = f.estado()[0].id;
        f.repetir(id);
        esperar(&f, id, EstadoJob::Concluido);
    }
}

#[test]
fn a_transcricao_que_ja_existe_reutiliza_se() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    let antes = fs::read(aula.join("transcricao.json")).unwrap();
    c.s.claude.responder(resposta(NOTAS));
    let f = c.fila();
    let v = esperar(&f, f.juntar(job(&aula, true)), EstadoJob::Concluido);
    assert_eq!((fase(&v, Etapa::Audio), detalhe(&v, Etapa::Audio).as_str()), (Fase::Saltada, "Transcrição já existente"));
    assert_eq!(detalhe(&v, Etapa::Transcricao), "Reutilizada de transcricao.json");
    assert!(c.s.audios_abertos.lock().unwrap().is_empty() && c.s.motores_abertos().is_empty());
    assert_eq!(fs::read(aula.join("transcricao.json")).unwrap(), antes);
    // O que tinha ficado por gravar dela (a app fechou-se entre ficheiros) completa-se.
    assert_eq!((meta(&aula).duracao, meta(&aula).modelo_whisper.as_deref()), (Some(60.0), Some("do-mac")));
    assert_eq!(fs::read_to_string(aula.join("transcricao.txt")).unwrap(), "[00:00] La derivada.");
}

#[test]
fn uma_transcricao_que_nao_se_le_nao_se_refaz_por_cima() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever(&aula.join("transcricao.json"), "{\"a meio de chegar");
    let f = c.fila();
    let v = esperar(&f, f.juntar(job(&aula, true)), EstadoJob::Falhou);
    assert!(v.erro.unwrap().starts_with("Esta aula já tem uma transcrição, mas não se consegue ler"));
    assert_eq!(fs::read_to_string(aula.join("transcricao.json")).unwrap(), "{\"a meio de chegar");
    assert!(c.s.motores_abertos().is_empty());
}

#[test]
fn o_video_vem_do_trabalho_ou_da_aula() {
    let c = Caso::novo();
    let aula = c.aula(1);
    let f = c.fila();
    let outro = c.pasta.caminho("outro.mp4");
    fs::write(&outro, "v").unwrap();
    let mut j = job(&aula, false);
    j.video = Some(outro.clone());
    esperar(&f, f.juntar(j), EstadoJob::Concluido);
    assert_eq!(*c.s.audios_abertos.lock().unwrap(), ["outro.mp4"]);

    let aula = c.aula(2);
    fs::remove_file(c.pasta.caminho("v2.mp4")).unwrap();
    let id = f.juntar(job(&aula, false));
    let v = esperar(&f, id, EstadoJob::Falhou);
    assert_eq!(v.erro.as_deref(), Some("O vídeo desta aula não foi encontrado. Localiza-o na aula e tenta de novo."));
    assert_eq!(fase(&v, Etapa::Audio), Fase::Falhou);
    // Localizado na aula, repetir encontra-o.
    let mut m: Value = serde_json::from_str(&fs::read_to_string(aula.join("aula.json")).unwrap()).unwrap();
    m["video"]["caminho"] = json!(outro.to_string_lossy());
    fs::write(aula.join("aula.json"), m.to_string()).unwrap();
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
}

// ---------------------------------------------------------------------------
// Transcrição que corre mal
// ---------------------------------------------------------------------------

#[test]
fn avisa_quando_se_leu_muito_menos_som_do_que_o_declarado() {
    assert_eq!(
        aviso_de_leitura_curta(5520.0, 2700.0).as_deref(),
        Some("O vídeo diz ter 1 h 32 min, mas só se conseguiu ler 45 min de som. A transcrição pode estar incompleta.")
    );
    assert_eq!(aviso_de_leitura_curta(5520.0, 5460.0), None, "não passa dos 60 s");
    assert_eq!(aviso_de_leitura_curta(5520.0, 5260.0), None, "não chega aos 5%");
    assert_eq!(aviso_de_leitura_curta(100.0, 45.0), None);
    assert_eq!(aviso_de_leitura_curta(0.0, 45.0), None);
    assert_eq!(aviso_de_leitura_curta(100.0, 4000.0), None);

    let c = Caso::novo();
    let aula = c.aula(1);
    c.s.audios.lock().unwrap().insert("v1.mp4".into(), Ok((600.0, 2.0)));
    let f = c.fila();
    let v = esperar(&f, f.juntar(job(&aula, false)), EstadoJob::Concluido);
    assert_eq!(v.avisos, ["O vídeo diz ter 10 min, mas só se conseguiu ler 2 s de som. A transcrição pode estar incompleta."]);
    assert_eq!((transcricao(&aula).duracao, meta(&aula).duracao), (2.0, Some(2.0)), "guarda-se o que se leu");
}

fn morreu() -> ErroMotor {
    ErroMotor::Morreu { codigo: Some(5), stderr: "device lost".into() }
}

#[test]
fn se_o_motor_da_placa_grafica_falha_recomeca_no_processador_uma_vez() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    c.s.passo(|_, _| Err(morreu()));
    let f = c.fila();
    let (ia, ib) = (f.juntar(job(&a, false)), f.juntar(job(&b, false)));
    let v = esperar(&f, ia, EstadoJob::Concluido);
    assert_eq!(v.avisos.len(), 1);
    assert!(v.avisos[0].starts_with("O motor da placa gráfica falhou e a transcrição desta aula recomeçou no processador") && v.avisos[0].contains("device lost"));
    assert_eq!(transcricao(&a).segmentos.len(), 1);
    // A aula seguinte volta a tentar a placa gráfica.
    assert!(esperar(&f, ib, EstadoJob::Concluido).avisos.is_empty());
    let turbo = || ModeloWhisper::TurboQ5.ficheiro().to_string();
    assert_eq!(c.s.motores_abertos(), [(turbo(), false), (turbo(), true), (turbo(), false)]);
    assert_eq!(c.s.vivos(), 1, "nunca ficam dois modelos em memória");
}

#[test]
fn a_segunda_falha_do_motor_e_o_erro_do_trabalho() {
    let c = Caso::novo();
    let aula = c.aula(1);
    c.s.passo(|_, _| Err(morreu()));
    c.s.passo(|_, _| Err(ErroMotor::Falhou("sem memória".into())));
    let f = c.fila();
    let v = esperar(&f, f.juntar(job(&aula, true)), EstadoJob::Falhou);
    assert_eq!(v.erro.as_deref(), Some("A transcrição falhou: sem memória"));
    assert_eq!((fase(&v, Etapa::Transcricao), fase(&v, Etapa::Apontamentos)), (Fase::Falhou, Fase::Pendente));
    assert_eq!(c.s.motores_abertos().len(), 2);
    assert!(!aula.join("transcricao.json").exists() && !aula.join("transcricao.txt").exists());

    // Um motor que já estava no processador não se volta a abrir.
    *c.s.sem_gpu.lock().unwrap() = Some("O motor da placa gráfica não abriu.".into());
    let aula = c.aula(2);
    c.s.passo(|_, _| Err(morreu()));
    let v = esperar(&f, f.juntar(job(&aula, true)), EstadoJob::Falhou);
    assert_eq!(v.avisos, ["A transcrição está a usar o processador, que é mais lento. O motor da placa gráfica não abriu."]);
    assert_eq!(c.s.motores_abertos().len(), 3);
}

#[test]
fn um_erro_do_audio_nunca_troca_de_motor() {
    let c = Caso::novo();
    let aula = c.aula(1);
    let f = c.fila();
    for (erro, mensagem) in [
        (Err(ErroAudio::SemSom), "Este vídeo não tem som."),
        (Ok((0.0, 0.0)), "Não foi encontrada fala no áudio."),
        (Ok((60.0, -1.0)), "Não foi possível ler o áudio do vídeo: estragado a meio"),
    ] {
        c.s.audios.lock().unwrap().insert("v1.mp4".into(), erro);
        let v = esperar(&f, f.juntar(job(&aula, true)), EstadoJob::Falhou);
        assert_eq!(v.erro.as_deref(), Some(mensagem));
    }
    assert!(c.s.motores_abertos().iter().all(|m| !m.1));
    assert!(!aula.join("transcricao.json").exists());
}

#[test]
fn o_modelo_que_nao_se_descarrega_diz_porque() {
    let c = Caso::novo();
    let aula = c.aula(1);
    *c.s.descarga.lock().unwrap() = Some(ErroDescarga::Servidor(503));
    let f = c.fila();
    let v = esperar(&f, f.juntar(job(&aula, true)), EstadoJob::Falhou);
    assert!(v.erro.as_ref().unwrap().contains("503"));
    assert_eq!(detalhe(&v, Etapa::Transcricao), "A descarregar o modelo Large v3 Turbo… 50%");
}

/// Horas de transcrição não se perdem por o disco não deixar gravar: repetir só volta a gravar.
#[test]
fn se_nao_se_conseguiu_gravar_repetir_nao_transcreve_de_novo() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever(&aula.join("transcricao.txt/ocupado"), "uma pasta com este nome");
    let f = c.fila();
    let id = f.juntar(job(&aula, false));
    let v = esperar(&f, id, EstadoJob::Falhou);
    assert!(v.por_guardar && v.erro.unwrap().starts_with("Não foi possível guardar a transcrição"));
    assert!(!aula.join("transcricao.json").exists(), "nunca fica meia transcrição");
    fs::remove_dir_all(aula.join("transcricao.txt")).unwrap();
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert!(!vista(&f, id).por_guardar);
    assert_eq!(c.s.contas.pedidos.lock().unwrap().len(), 1);
    assert_eq!(transcricao(&aula).segmentos.len(), 1);
}

/// Só há trabalho por guardar quando ele existe mesmo: uma falha qualquer, ou um trabalho a meio, não têm nada a perder.
#[test]
fn por_guardar_so_quando_ha_trabalho_feito_fora_do_disco() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    c.s.audios.lock().unwrap().insert("v1.mp4".into(), Err(ErroAudio::SemSom));
    let portao = c.s.prender_o_motor();
    let f = c.fila();
    let (ia, ib) = (f.juntar(job(&a, false)), f.juntar(job(&b, false)));
    assert!(!esperar(&f, ia, EstadoJob::Falhou).por_guardar);
    portao.esperar_chegada();
    assert!(!vista(&f, ib).por_guardar);
    portao.abrir();
    assert!(!esperar(&f, ib, EstadoJob::Concluido).por_guardar);

    let c = Caso::novo();
    let (f, id, aula) = com_apontamentos_por_guardar(&c);
    assert!(vista(&f, id).por_guardar);
    // Quem pede outra vez fica com eles; guardados, já não há nada a perder.
    let novo = f.juntar(Job::so_apontamentos(aula, "Aula 1"));
    assert!(!esperar(&f, novo, EstadoJob::Concluido).por_guardar);
}

#[test]
fn um_panico_num_servico_falha_o_trabalho_e_a_fila_continua() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    c.s.passo(|_, _| panic!("de propósito, no teste"));
    let f = c.fila();
    let (ia, ib) = (f.juntar(job(&a, false)), f.juntar(job(&b, false)));
    assert!(esperar(&f, ia, EstadoJob::Falhou).erro.unwrap().starts_with("Erro inesperado"));
    esperar(&f, ib, EstadoJob::Concluido);
    ate("o PC poder adormecer", || c.s.acordado() == 0);
}

// ---------------------------------------------------------------------------
// Apontamentos que o Mac fez com o guia
// ---------------------------------------------------------------------------

#[test]
fn com_guia_do_mac_transcreve_se_mas_nao_se_geram_os_apontamentos() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever(&aula.join("guia-aula.json"), "{}");
    escrever(&aula.join("apontamentos.md"), "do Mac");
    let f = c.fila();
    let v = esperar(&f, f.juntar(job(&aula, true)), EstadoJob::Falhou);
    assert_eq!(v.erro.as_deref(), Some("Estes apontamentos usam o guia de estudo. Volta a gerá-los no Mac, para não perderes as citações do guia."));
    assert_eq!((fase(&v, Etapa::Transcricao), fase(&v, Etapa::Apontamentos)), (Fase::Concluida, Fase::Falhou));
    assert_eq!(fs::read_to_string(aula.join("apontamentos.md")).unwrap(), "do Mac");
    assert!(aula.join("transcricao.json").exists());
    assert_eq!(f.pausa(), None);
    esperar(&f, f.juntar(job(&aula, false)), EstadoJob::Concluido);
}

// ---------------------------------------------------------------------------
// Juntar, cancelar, repetir
// ---------------------------------------------------------------------------

#[test]
fn uma_aula_so_tem_um_trabalho_ativo() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    let portao = c.s.prender_o_motor();
    let f = c.fila();
    let (ia, ib) = (f.juntar(job(&a, false)), f.juntar(job(&b, false)));
    portao.esperar_chegada();
    assert_eq!((f.juntar(job(&a, true)), f.juntar(job(&b, true))), (ia, ib));
    assert_eq!(f.estado().len(), 2);
    portao.abrir();
    esperar(&f, ia, EstadoJob::Concluido);
    // Acabado, um novo toma o lugar dele.
    let novo = f.juntar(job(&a, false));
    assert_ne!(novo, ia);
    assert!(f.estado().iter().all(|j| j.id != ia));
    esperar(&f, novo, EstadoJob::Concluido);
}

#[test]
fn cancelar_um_a_espera_e_um_a_correr() {
    let c = Caso::novo();
    let (a, b, d) = (c.aula(1), c.aula(2), c.aula(3));
    let portao = c.s.prender_o_motor();
    let f = c.fila();
    let (ia, ib, id) = (f.juntar(job(&a, true)), f.juntar(job(&b, true)), f.juntar(job(&d, false)));
    portao.esperar_chegada();
    f.cancelar(ib);
    assert_eq!(vista(&f, ib).estado, EstadoJob::Cancelado);
    f.cancelar(ia);
    let v = vista(&f, ia);
    assert_eq!(v.estado, EstadoJob::Cancelado, "responde logo, mesmo com o motor ainda a parar");
    assert_eq!(fase(&v, Etapa::Transcricao), Fase::Pendente);
    assert!(c.guardados().iter().all(|g| g.starts_with("Aula 3")), "um cancelado não volta ao abrir a app");
    esperar(&f, id, EstadoJob::Concluido);
    assert!(!a.join("transcricao.json").exists() && !b.join("transcricao.json").exists());
    assert_eq!(vista(&f, ia).estado, EstadoJob::Cancelado);
}

#[test]
fn repetir_logo_depois_de_cancelar_corre_tudo_de_novo() {
    let c = Caso::novo();
    let aula = c.aula(1);
    let portao = c.s.prender_o_motor();
    let f = c.fila();
    let id = f.juntar(job(&aula, false));
    portao.esperar_chegada();
    f.cancelar(id);
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.contas.pedidos.lock().unwrap().len(), 2);
    f.remover(id);
    assert!(f.estado().is_empty());
}

#[test]
fn cancelar_os_apontamentos_deixa_os_antigos() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    escrever(&aula.join("apontamentos.md"), "antigos");
    let portao = Arc::new(Portao::default());
    let p = portao.clone();
    c.s.claude.a_meio(move |_, cancelado| {
        p.passar(cancelado);
    });
    let f = c.fila();
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    portao.esperar_chegada();
    f.cancelar(id);
    ate("o trabalho parar", || c.s.acordado() == 0);
    assert_eq!(vista(&f, id).estado, EstadoJob::Cancelado);
    assert_eq!(fs::read_to_string(aula.join("apontamentos.md")).unwrap(), "antigos");
    assert!(!aula.join("apontamentos.anterior.md").exists());
}

/// Cancelar quando os apontamentos já estão a ser trocados chega tarde: ficaram feitos, e é isso que se mostra.
#[test]
fn cancelar_tarde_demais_mostra_que_ficou_feito() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    c.s.claude.responder(resposta(NOTAS));
    // A fila avisa a interface a meio da troca (o excerto da cadeira não se consegue apagar): é aí que se cancela.
    escrever(&aula.join("sobre-aula.md/ocupado"), "uma pasta com este nome");
    let fila: Arc<Mutex<Weak<Fila>>> = Arc::default();
    let (da_fila, cancelados) = (fila.clone(), Arc::new(AtomicUsize::new(0)));
    let n = cancelados.clone();
    let f = Arc::new(Fila::nova(
        c.ficheiro(),
        c.s.clone(),
        Box::new(move || {
            let Some(f) = (n.load(SeqCst) == 0).then(|| da_fila.lock().unwrap().upgrade()).flatten() else { return };
            let Some(j) = f.estado().into_iter().find(|j| j.avisos.iter().any(|a| a.contains("ficaram guardados"))) else { return };
            n.fetch_add(1, SeqCst);
            f.cancelar(j.id);
            assert_eq!(f.estado()[0].estado, EstadoJob::Cancelado);
        }),
    ));
    *fila.lock().unwrap() = Arc::downgrade(&f);
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    let v = esperar(&f, id, EstadoJob::Concluido);
    assert_eq!((cancelados.load(SeqCst), fase(&v, Etapa::Apontamentos)), (1, Fase::Concluida));
    assert!(detalhe(&v, Etapa::Apontamentos).starts_with("subscrição"));
    assert!(fs::read_to_string(aula.join("apontamentos.md")).unwrap().starts_with("# Aula 1 · Derivadas"));
}

/// Quem recebe o aviso pode usar a fila logo ali, seja qual for a thread.
#[test]
fn a_fila_usa_se_de_dentro_do_aviso_sem_prender() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    let fila: Arc<Mutex<Weak<Fila>>> = Arc::default();
    let (da_fila, voltas) = (fila.clone(), Arc::new(AtomicUsize::new(0)));
    let (n, outra) = (voltas.clone(), b.clone());
    let f = Arc::new(Fila::nova(
        c.ficheiro(),
        c.s.clone(),
        Box::new(move || {
            // Cancelar também avisa: só nas primeiras voltas, para não ser um círculo.
            if n.fetch_add(1, SeqCst) >= 6 {
                return;
            }
            let Some(f) = da_fila.lock().unwrap().upgrade() else { return };
            f.estado();
            let id = f.juntar(job(&outra, false));
            f.cancelar(id);
        }),
    ));
    *fila.lock().unwrap() = Arc::downgrade(&f);
    let (pronto, espera) = std::sync::mpsc::channel();
    let dela = f.clone();
    let fio = std::thread::spawn(move || {
        dela.recuperar();
        pronto.send(dela.juntar(job(&a, false))).unwrap();
    });
    let id = espera.recv_timeout(std::time::Duration::from_secs(60)).expect("a fila prendeu-se");
    fio.join().unwrap();
    esperar(&f, id, EstadoJob::Concluido);
    ate("as voltas", || voltas.load(SeqCst) > 6);
}

// ---------------------------------------------------------------------------
// O Claude que não está disponível
// ---------------------------------------------------------------------------

#[test]
fn sem_sessao_no_claude_os_apontamentos_esperam_e_as_transcricoes_continuam() {
    let c = Caso::novo();
    let aulas: Vec<PathBuf> = (1..=3).map(|d| c.aula(d)).collect();
    c.s.claude.responder(Err(ErroClaude::SemSessao("not logged in".into())));
    let portao = c.s.prender_o_motor(); // só anda com as três já na fila
    let f = c.fila();
    let ids: Vec<Uuid> = aulas.iter().map(|a| f.juntar(job(a, true))).collect();
    portao.abrir();
    let v = esperar(&f, ids[0], EstadoJob::Falhou);
    assert!(v.erro.unwrap().contains("não tem sessão iniciada"));
    for &i in &ids[1..] {
        let v = esperar(&f, i, EstadoJob::Pausado);
        assert_eq!((fase(&v, Etapa::Transcricao), fase(&v, Etapa::Apontamentos), v.erro), (Fase::Concluida, Fase::Pendente, None));
    }
    assert!(aulas.iter().all(|a| a.join("transcricao.json").exists()));
    assert_eq!(c.s.claude.pedidos_de_notas(), 1, "não se gasta um pedido por aula");
    assert!(f.pausa().unwrap().contains("não tem sessão iniciada"));
    ate("guardar", || c.guardados() == ["Aula 1 falhou", "Aula 2 emEspera", "Aula 3 emEspera"]);

    (0..3).for_each(|_| c.s.claude.responder(resposta(NOTAS)));
    f.repetir(ids[0]);
    ids.iter().for_each(|&i| drop(esperar(&f, i, EstadoJob::Concluido)));
    assert_eq!(f.pausa(), None);
    assert_eq!(c.s.contas.pedidos.lock().unwrap().len(), 3, "nada se transcreveu duas vezes");
}

#[test]
fn repetir_um_dos_que_esperam_tambem_retoma() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    *c.s.sem_claude.lock().unwrap() = Some(ErroClaude::NaoEncontrado);
    let portao = c.s.prender_o_motor();
    let f = c.fila();
    let (ia, ib) = (f.juntar(job(&a, true)), f.juntar(job(&b, true)));
    portao.abrir();
    assert_eq!(fase(&esperar(&f, ia, EstadoJob::Falhou), Etapa::Apontamentos), Fase::Falhou);
    esperar(&f, ib, EstadoJob::Pausado);
    *c.s.sem_claude.lock().unwrap() = None;
    c.s.claude.responder(resposta(NOTAS));
    f.repetir(ib);
    esperar(&f, ib, EstadoJob::Concluido);
    assert_eq!(vista(&f, ia).estado, EstadoJob::Falhou);
}

/// Com a fila parada, pedir outra aula volta a tentar o Claude: a falha pode ser de há horas.
#[test]
fn com_a_fila_parada_um_pedido_novo_volta_a_tentar() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    c.s.claude.responder(Err(ErroClaude::Limite { reinicia_em: None }));
    c.s.claude.responder(resposta(NOTAS));
    let f = c.fila();
    esperar(&f, f.juntar(job(&a, true)), EstadoJob::Falhou);
    assert!(f.pausa().is_some());
    esperar(&f, f.juntar(job(&b, true)), EstadoJob::Concluido);
    assert_eq!(f.pausa(), None);
}

#[test]
fn um_erro_so_daquele_pedido_nao_para_os_outros() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    c.s.claude.responder(Err(ErroClaude::RespostaVazia));
    c.s.claude.responder(resposta(NOTAS));
    let f = c.fila();
    let (ia, ib) = (f.juntar(job(&a, true)), f.juntar(job(&b, true)));
    esperar(&f, ia, EstadoJob::Falhou);
    esperar(&f, ib, EstadoJob::Concluido);
    assert_eq!(f.pausa(), None);
}

// ---------------------------------------------------------------------------
// Fechar a app a meio
// ---------------------------------------------------------------------------

#[test]
fn recuperar_repoe_os_interrompidos_e_os_que_esperavam_pela_ordem() {
    let c = Caso::novo();
    let (a, b, d) = (c.aula(1), c.aula(2), c.aula(3));
    c.s.audios.lock().unwrap().insert("v1.mp4".into(), Err(ErroAudio::SemSom));
    let portao = c.s.prender_o_motor();
    let f = c.fila();
    let falhado = f.juntar(job(&a, false));
    esperar(&f, falhado, EstadoJob::Falhou);
    let (ib, id) = (f.juntar(job(&b, false)), f.juntar(job(&d, false)));
    portao.esperar_chegada();
    let copia = c.copia_da_fila("morreu.json");
    portao.abrir();
    esperar(&f, id, EstadoJob::Concluido);
    drop(f);
    fs::remove_file(b.join("transcricao.json")).unwrap(); // a app morreu antes de a gravar
    c.s.contas.pedidos.lock().unwrap().clear();
    c.s.audios_abertos.lock().unwrap().clear();

    let f = c.fila_em(&copia);
    assert!(f.recuperar().is_empty());
    assert_eq!(f.estado().iter().map(|j| j.id).collect::<Vec<_>>(), [falhado, ib, id]);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(vista(&f, ib).estado, EstadoJob::Concluido);
    // O falhado mostra-se, mas não corre sozinho; o que já tinha transcrição não se transcreve outra vez.
    let v = vista(&f, falhado);
    assert_eq!((v.estado, v.erro.as_deref(), fase(&v, Etapa::Audio)), (EstadoJob::Falhou, Some("Este vídeo não tem som."), Fase::Falhou));
    assert_eq!(*c.s.audios_abertos.lock().unwrap(), ["v2.mp4"]);
    assert!(f.recuperar().is_empty(), "chamar outra vez não faz nada");
    assert_eq!(f.estado().len(), 3);
}

#[test]
fn fechar_a_app_a_meio_nao_conta_como_queda_e_o_trabalho_volta() {
    let c = Caso::novo();
    let aula = c.aula(1);
    for _ in 0..4 {
        let portao = c.s.prender_o_motor();
        let f = c.fila();
        f.recuperar();
        f.juntar(job(&aula, false));
        portao.esperar_chegada();
        drop(f);
        assert_eq!(c.guardados(), ["Aula 1 emEspera"]);
        assert_eq!((c.s.acordado(), c.s.vivos()), (0, 0));
        assert!(!aula.join("transcricao.json").exists() && !aula.join("transcricao.txt").exists());
    }
    let f = c.fila();
    f.recuperar();
    esperar(&f, f.estado()[0].id, EstadoJob::Concluido);
}

#[test]
fn um_trabalho_que_deita_a_app_abaixo_duas_vezes_volta_como_falhado() {
    let c = Caso::novo();
    let aula = c.aula(1);
    let mut ficheiro = c.ficheiro();
    for queda in 1..=2 {
        let portao = c.s.prender_o_motor();
        let f = c.fila_em(&ficheiro);
        f.recuperar();
        let id = f.juntar(job(&aula, false));
        portao.esperar_chegada();
        assert_eq!(vista(&f, id).estado, EstadoJob::ACorrer);
        let copia = c.pasta.caminho(&format!("queda-{queda}.json"));
        fs::copy(&ficheiro, &copia).unwrap();
        ficheiro = copia;
    }
    let f = c.fila_em(&ficheiro);
    f.recuperar();
    let v = f.estado().remove(0);
    assert_eq!(v.estado, EstadoJob::Falhou);
    assert!(v.erro.unwrap().starts_with("O Recap fechou-se duas vezes seguidas"));
    let pedidos = c.s.contas.pedidos.lock().unwrap().len();
    assert_eq!(pedidos, 2);
    f.repetir(v.id);
    esperar(&f, v.id, EstadoJob::Concluido);
}

/// A app morreu com os apontamentos já escritos, antes de a fila o saber: gerar outra vez pagava-se duas vezes e punha
/// os novos por cima da cópia dos antigos.
#[test]
fn os_apontamentos_que_ficaram_feitos_nao_se_geram_outra_vez() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    escrever(&aula.join("apontamentos.md"), "antigos");
    c.s.claude.responder(resposta(NOTAS));
    let (ficheiro, copia) = (c.ficheiro(), c.pasta.caminho("morreu.json"));
    let destino = copia.clone();
    c.s.claude.a_meio(move |_, _| {
        fs::copy(&ficheiro, &destino).unwrap();
    });
    let f = c.fila();
    esperar(&f, f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1")), EstadoJob::Concluido);
    drop(f);
    let f = c.fila_em(&copia);
    f.recuperar();
    let id = f.estado()[0].id;
    assert!(esperar(&f, id, EstadoJob::Concluido).avisos.is_empty());
    assert_eq!(fs::read_to_string(aula.join("apontamentos.anterior.md")).unwrap(), "antigos");
    assert_eq!(c.s.claude.pedidos_de_notas(), 1);
    // Pedir de novo, já com a fila a saber como ficaram, gera como sempre.
    c.s.claude.a_meio(|_, _| ());
    c.s.claude.responder(resposta("# outra\n\nX"));
    esperar(&f, f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1")), EstadoJob::Concluido);
    assert_eq!(c.s.claude.pedidos_de_notas(), 2);
}

/// O mesmo, mas a app morreu entre o `apontamentos.md` e o `aula.json`: a geração não ficou registada, e os apontamentos já
/// não são os que lá estavam ao começar.
#[test]
fn se_a_app_morreu_entre_os_apontamentos_e_o_aula_json_a_copia_dos_antigos_fica() {
    for antigos in [Some("antigos"), None] {
        let c = Caso::novo();
        let aula = c.aula(1);
        escrever_transcricao(&aula);
        if let Some(a) = antigos {
            escrever(&aula.join("apontamentos.md"), a);
        }
        c.s.claude.responder(resposta(NOTAS));
        let (ficheiro, copia) = (c.ficheiro(), c.pasta.caminho("morreu.json"));
        let (destino, meta_antes) = (copia.clone(), c.pasta.caminho("aula-antes.json"));
        let (de, para) = (aula.join("aula.json"), meta_antes.clone());
        // Antes de a resposta chegar (o que se sabe depois está em `os_apontamentos_ja_escritos_reconhecem_se_ao_reabrir`).
        c.s.claude.a_meio(move |pedido, _| {
            if !e_revisao(pedido) {
                fs::copy(&ficheiro, &destino).unwrap();
                fs::copy(&de, &para).unwrap();
            }
        });
        let f = c.fila();
        esperar(&f, f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1")), EstadoJob::Concluido);
        drop(f);
        fs::copy(&meta_antes, aula.join("aula.json")).unwrap();
        let novos = fs::read_to_string(aula.join("apontamentos.md")).unwrap();

        // Com o disco das aulas desligado ao abrir, o que se sabia não se perde.
        fs::rename(c.pasta.caminho("Aulas"), c.pasta.caminho("Desligado")).unwrap();
        let f = c.fila_em(&copia);
        f.recuperar();
        let id = f.estado()[0].id;
        esperar(&f, id, EstadoJob::Falhou);
        drop(f);
        fs::rename(c.pasta.caminho("Desligado"), c.pasta.caminho("Aulas")).unwrap();

        let f = c.fila_em(&copia);
        f.recuperar();
        f.repetir(id);
        let v = esperar(&f, id, EstadoJob::Concluido);
        assert_eq!(v.avisos, ["Os apontamentos já tinham mudado; não se geraram outra vez."]);
        assert_eq!(c.s.claude.pedidos_de_notas(), 1);
        assert_eq!(fs::read_to_string(aula.join("apontamentos.md")).unwrap(), novos);
        assert_eq!(fs::read_to_string(aula.join("apontamentos.anterior.md")).ok().as_deref(), antigos);
    }
}

/// Uma geração interrompida que não chegou a trocar nada esquece-se logo: se o trabalho ficar à espera do Claude e o
/// utilizador editar os apontamentos, não se podem tomar essas edições pela geração.
#[test]
fn editar_os_apontamentos_de_um_trabalho_em_pausa_nao_conta_como_gerado() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    [&a, &b].into_iter().for_each(|x| escrever_transcricao(x));
    escrever(&b.join("apontamentos.md"), "antigos");
    c.s.claude.responder(Err(ErroClaude::RespostaVazia));
    c.s.claude.responder(resposta(NOTAS));
    let (ficheiro, copia) = (c.ficheiro(), c.pasta.caminho("morreu.json"));
    let destino = copia.clone();
    let portao = Arc::new(Portao::default());
    let p = portao.clone();
    c.s.claude.a_meio(move |_, cancelado| {
        let texto = fs::read_to_string(&ficheiro).unwrap();
        if texto.contains("falhou") {
            // A aula 1 já falhou e é a 2 que está a meio: a app morre aqui. Ao voltar, a 1 corre primeiro.
            fs::write(&destino, texto.replace("\"falhou\"", "\"emEspera\"")).unwrap();
            p.passar(cancelado);
        }
    });
    let f = c.fila();
    esperar(&f, f.juntar(Job::so_apontamentos(a, "Aula 1")), EstadoJob::Falhou);
    f.juntar(Job::so_apontamentos(b.clone(), "Aula 2"));
    portao.esperar_chegada();
    drop(f);

    c.s.claude.a_meio(|_, _| ());
    c.s.claude.notas.lock().unwrap().clear();
    c.s.claude.responder(Err(ErroClaude::SemSessao("x".into())));
    let f = c.fila_em(&copia);
    f.recuperar();
    let id = f.estado()[1].id;
    esperar(&f, id, EstadoJob::Pausado);
    fs::write(b.join("apontamentos.md"), "antigos, editados").unwrap();
    c.s.claude.responder(resposta(NOTAS));
    f.repetir(id);
    assert!(esperar(&f, id, EstadoJob::Concluido).avisos.is_empty());
    assert!(fs::read_to_string(b.join("apontamentos.md")).unwrap().starts_with("# Aula 2 · Derivadas"));
    assert_eq!(fs::read_to_string(b.join("apontamentos.anterior.md")).unwrap(), "antigos, editados");
}

// ---------------------------------------------------------------------------
// Fechar a app com a resposta do Claude já completa
// ---------------------------------------------------------------------------

/// Uma aula já transcrita, com os apontamentos "antigos", presa na revisão 💡: a resposta principal já chegou toda.
fn presa_nas_explicacoes(c: &Caso) -> (Fila, Uuid, PathBuf) {
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    escrever(&aula.join("apontamentos.md"), "antigos");
    c.s.claude.responder(resposta(NOTAS));
    let portao = Arc::new(Portao::default());
    let p = portao.clone();
    c.s.claude.a_meio(move |pedido, cancelado| {
        if e_revisao(pedido) {
            p.passar(cancelado);
        }
    });
    let f = c.fila();
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    portao.esperar_chegada();
    (f, id, aula)
}

fn ler_notas(aula: &Path, ficheiro: &str) -> String {
    fs::read_to_string(aula.join(ficheiro)).unwrap()
}

/// O Claude já escreveu e já se pagou: fechar a app não o perde, e ao abrir só falta guardar.
#[test]
fn fechar_durante_as_explicacoes_nao_perde_o_que_o_claude_escreveu() {
    let c = Caso::novo();
    let (f, id, aula) = presa_nas_explicacoes(&c);
    drop(f);
    assert_eq!(c.guardados(), ["Aula 1 emEspera"]);
    assert_eq!(ler_notas(&aula, "apontamentos.md"), "antigos");
    // Mudar de modelo já com a app aberta outra vez não manda pedir outros: ninguém os pediu.
    c.s.opcoes.lock().unwrap().modelo = "claude-opus-5-5".into();
    *c.s.sem_claude.lock().unwrap() = Some(ErroClaude::NaoEncontrado);
    let f = c.fila();
    f.recuperar();
    let v = esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.claude.pedidos_de_notas(), 1);
    assert!(ler_notas(&aula, "apontamentos.md").starts_with("# Aula 1 · Derivadas"));
    assert_eq!(ler_notas(&aula, "apontamentos.anterior.md"), "antigos");
    assert_eq!(meta(&aula).geracoes.len(), 1);
    assert!(v.avisos.iter().any(|a| a.contains("sem as explicações 💡")), "{:?}", v.avisos);
    drop(f);
    assert_eq!(c.guardada(), json!({"jobs": []}), "o texto não fica no fila.json depois de guardado");
}

/// Desenhar as páginas de um PDF pode demorar mais do que se espera ao sair: a app acaba com isto a meio.
#[test]
fn se_a_espera_ao_fechar_se_esgota_os_apontamentos_estao_no_disco() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    escrever(&aula.join("apontamentos.md"), "antigos");
    escrever(&aula.join("slides-professor.pdf"), "%PDF");
    c.s.claude.responder(resposta(NOTAS));
    let portao = Arc::new(Portao::default());
    let p = portao.clone();
    *c.s.a_desenhar.lock().unwrap() = Some(Box::new(move || assert!(p.passar(&Default::default()))));
    let f = c.fila();
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    portao.esperar_chegada();
    let a_sair = std::thread::spawn(move || drop(f));
    ate("a fila guardar-se ao fechar", || c.guardados() == ["Aula 1 emEspera"]);
    let copia = c.copia_da_fila("saiu.json");
    portao.abrir();
    a_sair.join().unwrap();
    assert_eq!(ler_notas(&aula, "apontamentos.md"), "antigos");

    let f = c.fila_em(&copia);
    f.recuperar();
    let v = esperar(&f, id, EstadoJob::Concluido);
    assert_eq!((c.s.claude.pedidos_de_notas(), c.s.claude.pedidos.lock().unwrap().len()), (1, 2));
    assert_eq!(v.avisos, ["Guardaram-se os apontamentos que já estavam feitos."]);
    assert!(ler_notas(&aula, "apontamentos.md").starts_with("# Aula 1 · Derivadas"));
    assert_eq!(ler_notas(&aula, "apontamentos.anterior.md"), "antigos");
}

/// O que mudou com a app fechada (chegou do Mac, editou-se à mão) não se troca sem se perguntar, e os pagos também não se perdem.
#[test]
fn apontamentos_que_mudaram_com_a_app_fechada_nao_se_trocam_sozinhos() {
    let c = Caso::novo();
    let (f, id, aula) = presa_nas_explicacoes(&c);
    drop(f);
    fs::write(aula.join("apontamentos.md"), "editados entretanto").unwrap();
    let f = c.fila();
    f.recuperar();
    let erro = esperar(&f, id, EstadoJob::Falhou).erro.unwrap();
    assert!(erro.contains("mudaram") && erro.contains("Tentar de novo"), "{erro}");
    assert_eq!(ler_notas(&aula, "apontamentos.md"), "editados entretanto");
    assert!(!aula.join("apontamentos.anterior.md").exists());
    drop(f);
    let f = c.fila();
    f.recuperar();
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.claude.pedidos_de_notas(), 1);
    assert!(ler_notas(&aula, "apontamentos.md").starts_with("# Aula 1 · Derivadas"));
    assert_eq!(ler_notas(&aula, "apontamentos.anterior.md"), "editados entretanto");
}

/// A app morreu entre o `apontamentos.md` e o `aula.json`: os que lá estão são os nossos, e trocá-los perdia a cópia dos antigos.
#[test]
fn os_apontamentos_ja_escritos_reconhecem_se_ao_reabrir() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    escrever(&aula.join("apontamentos.md"), "antigos");
    nucleo::aula::completar_transcricao(&aula, &transcricao(&aula)).unwrap();
    c.s.claude.responder(resposta(NOTAS));
    // Com isto há um aviso a meio da troca, já com os novos no lugar e antes do aula.json: é aí que a app morre.
    escrever(&aula.join("sobre-aula.md/ocupado"), "uma pasta com este nome");
    let (ficheiro, copia) = (c.ficheiro(), c.pasta.caminho("morreu.json"));
    let (de, meta_antes) = (aula.join("aula.json"), c.pasta.caminho("aula-antes.json"));
    let (para, destino) = (meta_antes.clone(), copia.clone());
    let fila: Arc<Mutex<Weak<Fila>>> = Arc::default();
    let da_fila = fila.clone();
    let f = Arc::new(Fila::nova(c.ficheiro(), c.s.clone(), Box::new(move || {
        let Some(f) = da_fila.lock().unwrap().upgrade() else { return };
        if !destino.exists() && f.estado().iter().any(|j| j.avisos.iter().any(|a| a.contains("ficaram guardados"))) {
            fs::copy(&ficheiro, &destino).unwrap();
            fs::copy(&de, &para).unwrap();
        }
    })));
    *fila.lock().unwrap() = Arc::downgrade(&f);
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    esperar(&f, id, EstadoJob::Concluido);
    drop(f);
    fs::copy(&meta_antes, aula.join("aula.json")).unwrap();
    assert!(meta(&aula).geracoes.is_empty());

    let f = c.fila_em(&copia);
    f.recuperar();
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.claude.pedidos_de_notas(), 1);
    assert!(ler_notas(&aula, "apontamentos.md").starts_with("# Aula 1 · Derivadas"));
    assert_eq!(ler_notas(&aula, "apontamentos.anterior.md"), "antigos");
}

/// Quem cancela não quer o que o Claude escreveu: pedir outra vez gera de novo, e ao reabrir não há nada na fila.
#[test]
fn cancelar_durante_as_explicacoes_deita_fora_o_que_chegou() {
    let c = Caso::novo();
    let (f, id, aula) = presa_nas_explicacoes(&c);
    f.cancelar(id);
    assert_eq!(c.guardada(), json!({"jobs": []}));
    ate("o trabalho parar", || c.s.acordado() == 0);
    c.s.claude.a_meio(|_, _| ());
    c.s.claude.responder(resposta("# novas\n\nX"));
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.claude.pedidos_de_notas(), 2);
    assert!(ler_notas(&aula, "apontamentos.md").starts_with("# Aula 1 · Novas"));
}

/// Se nem o `fila.json` se consegue gravar, fechar perde-os mesmo, e a app tem de o saber.
#[test]
fn sem_se_gravar_a_fila_fechar_perde_os_apontamentos_por_guardar() {
    let c = Caso::novo();
    escrever(&c.pasta.caminho("Recap"), "um ficheiro no lugar da pasta");
    let (f, id, _) = com_apontamentos_por_guardar(&c);
    let v = vista(&f, id);
    assert!(v.por_guardar && v.perde_se_ao_fechar && v.erro.unwrap().contains("Recap aberto"));
}

/// Os que o disco não deixou guardar também continuam lá depois de fechar, e só se volta a tentar a pedido.
#[test]
fn os_apontamentos_que_nao_se_guardaram_sobrevivem_a_fechar_a_app() {
    let c = Caso::novo();
    let (f, id, aula) = com_apontamentos_por_guardar(&c);
    let v = vista(&f, id);
    assert!(v.por_guardar && !v.perde_se_ao_fechar && !v.erro.unwrap().contains("Recap aberto"));
    drop(f);
    let f = c.fila();
    f.recuperar();
    assert_eq!(vista(&f, id).estado, EstadoJob::Falhou);
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.claude.pedidos_de_notas(), 1);
    assert_eq!(ler_notas(&aula, "apontamentos.anterior.md"), "antigos");
}

// ---------------------------------------------------------------------------
// Trabalho feito que não se conseguiu guardar
// ---------------------------------------------------------------------------

/// Uma resposta paga do Claude não se deita fora por um ficheiro que não se leu naquele momento.
#[test]
fn os_apontamentos_feitos_que_nao_se_guardaram_nao_se_voltam_a_pagar() {
    for por_juntar in [false, true] {
        let c = Caso::novo();
        let aula = c.aula(1);
        escrever_transcricao(&aula);
        escrever(&aula.join("apontamentos.md"), "antigos");
        nucleo::aula::completar_transcricao(&aula, &transcricao(&aula)).unwrap();
        let boa = fs::read(aula.join("aula.json")).unwrap();
        let mut g = resposta(NOTAS).unwrap();
        g.geracao.truncada = true;
        c.s.claude.responder(Ok(g));
        let ficheiro = aula.join("aula.json");
        c.s.claude.a_meio(move |_, _| fs::write(&ficheiro, "{").unwrap());
        let f = c.fila();
        let mut id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
        let v = esperar(&f, id, EstadoJob::Falhou);
        assert!(v.erro.as_ref().unwrap().contains("Os apontamentos novos não se perderam"), "{v:?}");
        assert_eq!(fs::read_to_string(aula.join("apontamentos.md")).unwrap(), "antigos");
        assert_eq!(fs::read_to_string(aula.join("aula.json")).unwrap(), "{", "um aula.json que não se lê nunca se substitui");
        // Ainda estragado: falha outra vez, sem os perder.
        f.repetir(id);
        ate("falhar outra vez", || vista(&f, id).estado == EstadoJob::Falhou);

        fs::write(aula.join("aula.json"), &boa).unwrap();
        // O Claude já nem está disponível: para guardar não faz falta.
        *c.s.sem_claude.lock().unwrap() = Some(ErroClaude::NaoEncontrado);
        if por_juntar {
            id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
        } else {
            f.repetir(id);
        }
        let v = esperar(&f, id, EstadoJob::Concluido);
        assert_eq!(c.s.claude.pedidos_de_notas(), 1);
        assert!(fs::read_to_string(aula.join("apontamentos.md")).unwrap().starts_with("# Aula 1 · Derivadas"));
        assert_eq!(fs::read_to_string(aula.join("apontamentos.anterior.md")).unwrap(), "antigos");
        assert_eq!(meta(&aula).geracoes.len(), 1);
        assert_eq!(v.avisos.len(), 2, "{:?}", v.avisos);
        assert!(v.avisos[0].contains("ficaram incompletos"), "o aviso da resposta cortada continua lá");
        assert_eq!(v.avisos[1], "Guardaram-se os apontamentos que já estavam feitos.");
    }
}

/// Se a aula tem outra transcrição, os apontamentos por guardar eram da antiga: quem os pede de novo quer os desta.
#[test]
fn apontamentos_por_guardar_de_outra_transcricao_nao_servem() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    escrever(&aula.join("apontamentos.anterior.md/ocupado"), "não deixa guardar a cópia");
    escrever(&aula.join("apontamentos.md"), "antigos");
    c.s.claude.responder(resposta(NOTAS));
    let f = c.fila();
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    esperar(&f, id, EstadoJob::Falhou);
    fs::remove_dir_all(aula.join("apontamentos.anterior.md")).unwrap();
    let outra = fs::read_to_string(aula.join("transcricao.json")).unwrap().replace("10:00:00Z", "11:00:00Z");
    fs::write(aula.join("transcricao.json"), outra).unwrap();
    c.s.claude.responder(resposta("# novas\n\nX"));
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    esperar(&f, id, EstadoJob::Concluido);
    assert!(fs::read_to_string(aula.join("apontamentos.md")).unwrap().starts_with("# Aula 1 · Novas"));
}

/// O vídeo pode já não estar lá, e o trabalho pode ter sido pedido outra vez: a transcrição por gravar serve na mesma.
#[test]
fn a_transcricao_por_gravar_resiste_a_falhas_ao_video_em_falta_e_a_um_pedido_novo() {
    let c = Caso::novo();
    let aula = c.aula(1);
    let (aqui, fora) = (c.pasta.caminho("Aulas"), c.pasta.caminho("Desligado"));
    let (de, para) = (aqui.clone(), fora.clone());
    // O disco das aulas desliga-se enquanto se transcreve.
    c.s.passo(move |_, _| {
        fs::rename(&de, &para).unwrap();
        Ok(vec![seg(0.0, 1.0, "Horas de trabalho.")])
    });
    let f = c.fila();
    let id = f.juntar(job(&aula, false));
    assert!(esperar(&f, id, EstadoJob::Falhou).erro.unwrap().contains("não se perdeu"));
    // Repetir ainda sem o disco não a gasta.
    f.repetir(id);
    ate("falhar outra vez", || vista(&f, id).estado == EstadoJob::Falhou);
    fs::rename(&fora, &aqui).unwrap();
    fs::remove_file(c.pasta.caminho("v1.mp4")).unwrap();
    let novo = f.juntar(job(&aula, false));
    esperar(&f, novo, EstadoJob::Concluido);
    assert_eq!(transcricao(&aula).segmentos[0].texto, "Horas de trabalho.");
    assert_eq!(c.s.contas.pedidos.lock().unwrap().len(), 1);
}

/// Com o disco cheio, o remédio é mudar o vídeo de sítio: é o mesmo, e não se transcreve outra vez.
#[test]
fn a_transcricao_por_gravar_serve_para_o_video_mudado_de_sitio() {
    // (o original sai de lá, o que há no sítio novo, pedidos ao motor no fim)
    for (sai, conteudo, pedidos) in [(true, "vídeo", 1), (true, "outro vídeo", 2), (false, "vídeo", 2)] {
        let c = Caso::novo();
        let aula = c.aula(1);
        escrever(&aula.join("transcricao.txt/ocupado"), "não deixa gravar");
        let f = c.fila();
        let id = f.juntar(job(&aula, false));
        esperar(&f, id, EstadoJob::Falhou);
        fs::remove_dir_all(aula.join("transcricao.txt")).unwrap();
        let novo = c.pasta.caminho("Vídeos/aula.mp4");
        escrever(&novo, conteudo);
        if sai {
            fs::remove_file(c.pasta.caminho("v1.mp4")).unwrap();
        }
        nucleo::biblioteca::alterar_aula(&aula, |m| m.video.as_mut().unwrap().caminho = novo.to_string_lossy().into_owned()).unwrap();
        f.repetir(id);
        esperar(&f, id, EstadoJob::Concluido);
        assert_eq!(c.s.contas.pedidos.lock().unwrap().len(), pedidos, "{sai} {conteudo}");
    }
}

/// Se entretanto a aula ganhou outra transcrição, a que estava por gravar já não volta.
#[test]
fn a_transcricao_por_gravar_esquece_se_quando_ha_outra() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever(&aula.join("transcricao.txt/ocupado"), "não deixa gravar");
    let f = c.fila();
    let id = f.juntar(job(&aula, false));
    esperar(&f, id, EstadoJob::Falhou);
    fs::remove_dir_all(aula.join("transcricao.txt")).unwrap();
    escrever_transcricao(&aula);
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    // Apagar a transcrição é pedir que se refaça.
    fs::remove_file(aula.join("transcricao.json")).unwrap();
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.contas.pedidos.lock().unwrap().len(), 2);
}

/// Uma aula com apontamentos feitos que não se conseguiram guardar, e já com o que o impedia resolvido.
fn com_apontamentos_por_guardar(c: &Caso) -> (Fila, Uuid, PathBuf) {
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    escrever(&aula.join("apontamentos.md"), "antigos");
    escrever(&aula.join("apontamentos.anterior.md/ocupado"), "não deixa guardar a cópia");
    c.s.claude.responder(resposta(NOTAS));
    let f = c.fila();
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    esperar(&f, id, EstadoJob::Falhou);
    fs::remove_dir_all(aula.join("apontamentos.anterior.md")).unwrap();
    (f, id, aula)
}

/// Mudar o modelo, o esforço ou a língua e pedir outra vez é querer outros apontamentos. "Tentar de novo" é só guardar os que já se
/// pagaram, tenha mudado o que mudar.
#[test]
fn apontamentos_por_guardar_feitos_com_outras_escolhas_nao_servem() {
    let modelo = |c: &Caso| c.s.opcoes.lock().unwrap().modelo = "claude-opus-5-5".into();
    let esforco = |c: &Caso| c.s.opcoes.lock().unwrap().esforco = nucleo::Esforco::Max;
    let lingua = |c: &Caso| escrever(&c.pasta.caminho("Aulas/_recap/definicoes.json"), r#"{"linguaApontamentos":"en"}"#);
    let nada = |_: &Caso| ();
    let casos: [(&str, &dyn Fn(&Caso), usize); 4] = [("modelo", &modelo, 2), ("esforço", &esforco, 2), ("língua", &lingua, 2), ("nada", &nada, 1)];
    for (o_que, mudar, pedidos) in casos {
        for por_juntar in [true, false] {
            let c = Caso::novo();
            let (f, mut id, aula) = com_apontamentos_por_guardar(&c);
            mudar(&c);
            c.s.claude.responder(resposta("# novas\n\nX"));
            let pedidos = if por_juntar { pedidos } else { 1 };
            if por_juntar {
                id = f.juntar(Job::so_apontamentos(aula, "Aula 1"));
            } else {
                f.repetir(id);
            }
            let v = esperar(&f, id, EstadoJob::Concluido);
            assert_eq!(c.s.claude.pedidos_de_notas(), pedidos, "{o_que}, {por_juntar}");
            assert_eq!(v.avisos.len(), 2 - pedidos, "{o_que}, {por_juntar}: {:?}", v.avisos);
        }
    }
}

/// O pedido novo aceitou os que havia e voltou a não os conseguir guardar: a partir daí são os dele.
#[test]
fn tentar_de_novo_depois_de_um_pedido_novo_tambem_os_guarda() {
    let c = Caso::novo();
    let (f, _, aula) = com_apontamentos_por_guardar(&c);
    escrever(&aula.join("apontamentos.anterior.md/ocupado"), "outra vez");
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    esperar(&f, id, EstadoJob::Falhou);
    fs::remove_dir_all(aula.join("apontamentos.anterior.md")).unwrap();
    c.s.opcoes.lock().unwrap().modelo = "claude-opus-5-5".into();
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.claude.pedidos_de_notas(), 1);
}

/// O mesmo depois de a app morrer duas vezes com eles por guardar, ainda que a transcrição já seja outra.
#[test]
fn tentar_de_novo_depois_de_duas_quedas_guarda_os_que_se_pagaram() {
    let c = Caso::novo();
    let (f, id, aula) = presa_nas_explicacoes(&c);
    let copia = c.copia_da_fila("morreu.json");
    f.cancelar(id);
    drop(f);
    let mut guardada: Value = serde_json::from_slice(&fs::read(&copia).unwrap()).unwrap();
    assert_eq!(guardada["jobs"][0]["estado"], "aCorrer");
    guardada["jobs"][0]["quedas"] = json!(1);
    fs::write(&copia, guardada.to_string()).unwrap();
    let outra = fs::read_to_string(aula.join("transcricao.json")).unwrap().replace("10:00:00Z", "11:00:00Z");
    fs::write(aula.join("transcricao.json"), outra).unwrap();
    c.s.opcoes.lock().unwrap().modelo = "claude-opus-5-5".into();
    let f = c.fila_em(&copia);
    f.recuperar();
    assert!(vista(&f, id).erro.unwrap().contains("duas vezes"));
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.claude.pedidos_de_notas(), 1);
    assert!(ler_notas(&aula, "apontamentos.md").starts_with("# Aula 1 · Derivadas"));
}

/// O `fila.json` é a única cópia: a aula mudar de sítio, ou faltar por uns tempos, não a apaga.
#[test]
fn uma_aula_que_mudou_de_sitio_nao_perde_os_apontamentos_por_guardar() {
    for falhado in [false, true] {
        let c = Caso::novo();
        let (f, id, aula) = if falhado { com_apontamentos_por_guardar(&c) } else { presa_nas_explicacoes(&c) };
        drop(f);
        let fora = c.pasta.caminho("Aulas/Outra cadeira/mudou");
        fs::create_dir_all(fora.parent().unwrap()).unwrap();
        fs::rename(&aula, &fora).unwrap();
        // Abrir e fechar duas vezes, e tentar ainda sem ela.
        for _ in 0..2 {
            let f = c.fila();
            assert!(f.recuperar().is_empty());
            for tentar in [false, true] {
                if tentar {
                    f.repetir(id);
                }
                let v = esperar(&f, id, EstadoJob::Falhou);
                assert!(v.por_guardar && !v.perde_se_ao_fechar, "{v:?}");
                let erro = v.erro.unwrap();
                assert!(erro.contains("já não está onde estava") && erro.contains("Tentar de novo"), "{erro}");
                assert!(!aula.exists());
            }
        }
        fs::rename(&fora, &aula).unwrap();
        let f = c.fila();
        f.recuperar();
        f.repetir(id);
        esperar(&f, id, EstadoJob::Concluido);
        assert_eq!(c.s.claude.pedidos_de_notas(), 1);
        assert!(ler_notas(&aula, "apontamentos.md").starts_with("# Aula 1 · Derivadas"));
        assert_eq!(ler_notas(&aula, "apontamentos.anterior.md"), "antigos");
    }
}

/// Só quem tira o trabalho da fila os deita fora.
#[test]
fn tirar_da_fila_uma_aula_que_mudou_de_sitio_esquece_os_apontamentos() {
    let c = Caso::novo();
    let (f, id, aula) = com_apontamentos_por_guardar(&c);
    drop(f);
    fs::remove_dir_all(&aula).unwrap();
    let f = c.fila();
    f.recuperar();
    f.remover(id);
    assert_eq!(c.guardada(), json!({"jobs": []}));
}

/// Quem cancela e pede de novo quer uma geração nova, e não a que deitou fora.
#[test]
fn os_apontamentos_por_guardar_de_um_cancelado_nao_passam_para_o_pedido_novo() {
    let c = Caso::novo();
    let (f, id, aula) = com_apontamentos_por_guardar(&c);
    let portao = c.s.prender_o_motor();
    f.juntar(job(&c.aula(2), false));
    portao.esperar_chegada();
    f.repetir(id);
    f.cancelar(id);
    c.s.claude.responder(resposta("# novas\n\nX"));
    let novo = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    portao.abrir();
    esperar(&f, novo, EstadoJob::Concluido);
    assert!(fs::read_to_string(aula.join("apontamentos.md")).unwrap().starts_with("# Aula 1 · Novas"));
}

/// Com outra língua, ou outro vídeo, a transcrição por gravar já não é a que se quer.
#[test]
fn a_transcricao_por_gravar_noutra_lingua_nao_serve() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever(&aula.join("transcricao.txt/ocupado"), "não deixa gravar");
    let f = c.fila();
    let id = f.juntar(job(&aula, false));
    esperar(&f, id, EstadoJob::Falhou);
    fs::remove_dir_all(aula.join("transcricao.txt")).unwrap();
    escrever(&c.pasta.caminho("Aulas/Cálculo/cadeira.json"), r#"{"idioma":"fr"}"#);
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(transcricao(&aula).idioma, "fr");
    assert_eq!(c.s.contas.pedidos.lock().unwrap().len(), 2);
}

// ---------------------------------------------------------------------------
// O que chega do Mac enquanto se trabalha
// ---------------------------------------------------------------------------

#[test]
fn uma_transcricao_que_chega_entretanto_fica_e_usa_se() {
    let c = Caso::novo();
    let aula = c.aula(1);
    let destino = aula.clone();
    c.s.passo(move |_, _| {
        escrever_transcricao(&destino);
        Ok(vec![seg(0.0, 1.0, "A daqui.")])
    });
    c.s.claude.responder(resposta(NOTAS));
    let f = c.fila();
    let v = esperar(&f, f.juntar(job(&aula, true)), EstadoJob::Concluido);
    assert_eq!(transcricao(&aula).modelo, "do-mac");
    assert_eq!(fs::read_to_string(aula.join("transcricao.txt")).unwrap(), "[00:00] La derivada.");
    assert_eq!(fase(&v, Etapa::Transcricao), Fase::Saltada);

    // Uma que está a meio de chegar também não se substitui, e a nossa não se perde.
    let aula = c.aula(2);
    let destino = aula.clone();
    c.s.passo(move |_, _| {
        escrever(&destino.join("transcricao.json"), "{\"a meio");
        Ok(vec![seg(0.0, 1.0, "A daqui.")])
    });
    let id = f.juntar(job(&aula, false));
    esperar(&f, id, EstadoJob::Falhou);
    assert_eq!(fs::read_to_string(aula.join("transcricao.json")).unwrap(), "{\"a meio");
    fs::remove_file(aula.join("transcricao.json")).unwrap();
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(transcricao(&aula).segmentos[0].texto, "A daqui.");
    assert_eq!(c.s.contas.pedidos.lock().unwrap().len(), 2);
}

#[test]
fn apontamentos_com_guia_que_chegam_do_mac_entretanto_nao_se_trocam() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever_transcricao(&aula);
    c.s.claude.responder(resposta(NOTAS));
    let destino = aula.clone();
    c.s.claude.a_meio(move |_, _| {
        escrever(&destino.join("guia-aula.json"), "{}");
        escrever(&destino.join("apontamentos.md"), "do Mac, com o guia");
    });
    let f = c.fila();
    let id = f.juntar(Job::so_apontamentos(aula.clone(), "Aula 1"));
    let erro = esperar(&f, id, EstadoJob::Falhou).erro.unwrap();
    assert!(erro.contains("chegaram do Mac") && erro.contains("Ficaram os do Mac"), "{erro}");
    assert!(!erro.contains("Tentar de novo"), "repetir não trocava os do Mac: {erro}");
    assert_eq!(fs::read_to_string(aula.join("apontamentos.md")).unwrap(), "do Mac, com o guia");
    assert!(!aula.join("apontamentos.anterior.md").exists());
    // Tirados os do Mac, repetir guarda os daqui sem os voltar a pagar.
    fs::remove_file(aula.join("guia-aula.json")).unwrap();
    f.repetir(id);
    esperar(&f, id, EstadoJob::Concluido);
    assert_eq!(c.s.claude.pedidos_de_notas(), 1);
    assert_eq!(fs::read_to_string(aula.join("apontamentos.anterior.md")).unwrap(), "do Mac, com o guia");
}

#[test]
fn os_avisos_da_transcricao_sobrevivem_a_fechar_a_app() {
    let c = Caso::novo();
    let aula = c.aula(1);
    c.s.audios.lock().unwrap().insert("v1.mp4".into(), Ok((600.0, 2.0)));
    c.s.claude.responder(Err(ErroClaude::RespostaVazia));
    let f = c.fila();
    let id = f.juntar(job(&aula, true));
    esperar(&f, id, EstadoJob::Falhou);
    drop(f);
    let f = c.fila();
    f.recuperar();
    assert_eq!(vista(&f, id).avisos.len(), 1);
    c.s.claude.responder(resposta(NOTAS));
    f.repetir(id);
    assert!(esperar(&f, id, EstadoJob::Concluido).avisos[0].starts_with("O vídeo diz ter 10 min"));
}

#[test]
fn uma_aula_apagada_sai_da_fila_com_um_aviso_mas_nao_se_a_pasta_das_aulas_faltar() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    let portao = c.s.prender_o_motor();
    let f = c.fila();
    f.juntar(job(&a, false));
    f.juntar(job(&b, false));
    portao.esperar_chegada();
    let copia = c.copia_da_fila("morreu.json");
    let outra = c.copia_da_fila("morreu-2.json");
    drop(f);

    // O disco das aulas não está ligado: ninguém diz que as aulas foram apagadas.
    let (aqui, fora) = (c.pasta.caminho("Aulas"), c.pasta.caminho("Desligado"));
    fs::rename(&aqui, &fora).unwrap();
    let f = c.fila_em(&outra);
    assert!(f.recuperar().is_empty());
    ate("falharem os dois", || f.estado().iter().all(|j| j.estado == EstadoJob::Falhou));
    assert_eq!(f.estado().len(), 2);
    drop(f);
    fs::rename(&fora, &aqui).unwrap();

    fs::remove_dir_all(&a).unwrap();
    let f = c.fila_em(&copia);
    assert_eq!(f.recuperar(), ["A aula \"Aula 1\" já não está na pasta das aulas e saiu da fila."]);
    assert_eq!(f.avisos().len(), 1);
    assert_eq!(f.estado().len(), 1);
    esperar(&f, f.estado()[0].id, EstadoJob::Concluido);
}

#[test]
fn um_fila_json_que_nao_se_le_guarda_se_ao_lado() {
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever(&c.ficheiro(), "{\"jobs\": [estragado");
    let f = c.fila();
    let avisos = f.recuperar();
    assert_eq!(avisos.len(), 1);
    assert!(avisos[0].contains("fila.por-ler.json"), "{avisos:?}");
    assert_eq!(fs::read_to_string(c.pasta.caminho("Recap/fila.por-ler.json")).unwrap(), "{\"jobs\": [estragado");
    esperar(&f, f.juntar(job(&aula, false)), EstadoJob::Concluido);
    drop(f);
    escrever(&c.ficheiro(), "outra vez");
    c.fila().recuperar();
    assert_eq!(fs::read_to_string(c.pasta.caminho("Recap/fila.por-ler-2.json")).unwrap(), "outra vez");
    assert_eq!(fs::read_to_string(c.pasta.caminho("Recap/fila.por-ler.json")).unwrap(), "{\"jobs\": [estragado");
}

/// Um `fila.json` que não se lê nem se consegue pôr de lado não se substitui; assim que ele sair dali, volta-se a guardar.
#[cfg(unix)]
#[test]
fn se_o_fila_json_que_nao_se_le_desaparecer_volta_se_a_guardar() {
    use std::os::unix::fs::PermissionsExt;
    let c = Caso::novo();
    let aula = c.aula(1);
    escrever(&c.ficheiro(), "{estragado");
    let pasta = c.pasta.caminho("Recap");
    let modo = |m| fs::set_permissions(&pasta, fs::Permissions::from_mode(m)).unwrap();
    modo(0o555);
    if fs::write(pasta.join("teste"), "").is_ok() {
        modo(0o755);
        return; // quem corre como administrador escreve em todo o lado
    }
    let f = c.fila();
    assert!(f.recuperar()[0].contains("não se guarda enquanto"));
    modo(0o755);
    fs::remove_file(c.ficheiro()).unwrap();
    let portao = c.s.prender_o_motor();
    f.juntar(job(&aula, false));
    portao.esperar_chegada();
    assert_eq!(c.guardados(), ["Aula 1 aCorrer"]);
}

/// Juntar uma aula sem ter recuperado primeiro não pode gravar por cima do que lá estava.
#[test]
fn juntar_antes_de_recuperar_nao_perde_os_trabalhos_guardados() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    let portao = c.s.prender_o_motor();
    let f = c.fila();
    let ia = f.juntar(job(&a, false));
    portao.esperar_chegada();
    drop(f);
    drop(c.fila()); // abrir e fechar sem fazer nada também não
    let f = c.fila();
    let ib = f.juntar(job(&b, false));
    assert_eq!(f.estado().iter().map(|j| j.id).collect::<Vec<_>>(), [ia, ib]);
    esperar(&f, ib, EstadoJob::Concluido);
}

#[test]
fn se_a_fila_nao_se_consegue_gravar_avisa_e_continua() {
    let c = Caso::novo();
    let aula = c.aula(1);
    let f = c.fila();
    assert!(f.recuperar().is_empty());
    assert!(!c.ficheiro().exists(), "uma fila vazia não escreve nada");
    escrever(&c.pasta.caminho("Recap"), "um ficheiro no lugar da pasta");
    esperar(&f, f.juntar(job(&aula, false)), EstadoJob::Concluido);
    assert!(f.avisos().iter().any(|a| a.starts_with("Não foi possível guardar a fila")), "{:?}", f.avisos());
    f.esquecer_avisos();
    assert!(f.avisos().is_empty());
}

// ---------------------------------------------------------------------------
// O modelo em memória e o PC acordado
// ---------------------------------------------------------------------------

/// Garante que a fila parada já olhou para as horas de agora e já decidiu: pede-lhe duas vezes que veja.
fn rever(c: &Caso, f: &Fila) {
    for _ in 0..2 {
        let antes = c.s.horas_vistas.load(SeqCst);
        f.acordar();
        ate("a fila ver as horas", || c.s.horas_vistas.load(SeqCst) > antes || c.s.vivos() == 0);
    }
}

#[test]
fn o_motor_fecha_300_segundos_depois_de_a_fila_esvaziar() {
    let c = Caso::novo();
    let aula = c.aula(1);
    let f = c.fila();
    esperar(&f, f.juntar(job(&aula, false)), EstadoJob::Concluido);
    rever(&c, &f);
    c.s.avancar(299);
    rever(&c, &f);
    assert_eq!(c.s.vivos(), 1);
    // Outro trabalho a meio da espera volta a contar do princípio.
    esperar(&f, f.juntar(job(&aula, false)), EstadoJob::Concluido);
    let outra = c.aula(2);
    esperar(&f, f.juntar(job(&outra, false)), EstadoJob::Concluido);
    rever(&c, &f);
    c.s.avancar(299);
    rever(&c, &f);
    assert_eq!((c.s.vivos(), c.s.motores_abertos().len()), (1, 1));
    c.s.avancar(1);
    f.acordar();
    ate("o motor fechar", || c.s.vivos() == 0);
}

#[test]
fn escolher_outro_modelo_fecha_logo_o_que_estava_aberto() {
    let c = Caso::novo();
    let (a, b) = (c.aula(1), c.aula(2));
    let f = c.fila();
    esperar(&f, f.juntar(job(&a, false)), EstadoJob::Concluido);
    assert_eq!(c.s.vivos(), 1);
    *c.s.modelo.lock().unwrap() = ModeloWhisper::SmallQ5;
    f.acordar();
    ate("o motor fechar", || c.s.vivos() == 0);
    esperar(&f, f.juntar(job(&b, false)), EstadoJob::Concluido);
    assert_eq!(transcricao(&b).modelo, "ggml-small-q5_1.bin");
    assert_eq!(c.s.motores_abertos()[1].0, "ggml-small-q5_1.bin");
}

#[test]
fn o_pc_fica_acordado_so_enquanto_ha_trabalho() {
    let c = Caso::novo();
    let aulas: Vec<PathBuf> = (1..=3).map(|d| c.aula(d)).collect();
    let f = c.fila();
    assert_eq!(c.s.acordado(), 0);
    // Acabar, falhar e cancelar.
    for (i, aula) in aulas.iter().enumerate() {
        let portao = c.s.prender_o_motor();
        if i == 1 {
            c.s.audios.lock().unwrap().insert("v2.mp4".into(), Err(ErroAudio::SemSom));
        }
        let id = f.juntar(job(aula, false));
        if i != 1 {
            portao.esperar_chegada();
            assert_eq!(c.s.acordado(), 1);
        }
        match i {
            0 => portao.abrir(),
            1 => c.s.contas.passos.lock().unwrap().clear(),
            _ => f.cancelar(id),
        }
        ate("o PC poder adormecer", || vista(&f, id).estado != EstadoJob::ACorrer && vista(&f, id).estado != EstadoJob::EmEspera && c.s.acordado() == 0);
    }
}

// ---------------------------------------------------------------------------
// Vista
// ---------------------------------------------------------------------------

/// A app partilha a fila entre os comandos, que correm em várias threads.
#[test]
fn a_fila_partilha_se_entre_threads() {
    fn partilha<T: Send + Sync>() {}
    partilha::<Fila>();
}

/// A interface recebe isto em JSON: os nomes são um contrato.
#[test]
fn a_vista_em_json() {
    let c = Caso::novo();
    let aula = c.aula(1);
    c.s.audios.lock().unwrap().insert("v1.mp4".into(), Err(ErroAudio::SemSom));
    let f = c.fila();
    let id = f.juntar(job(&aula, true));
    let v = serde_json::to_value(esperar(&f, id, EstadoJob::Falhou)).unwrap();
    assert_eq!(
        v,
        json!({
            "id": id.to_string(), "pastaAula": aula.to_string_lossy(), "titulo": "Aula 1", "estado": "falhou",
            "erro": "Este vídeo não tem som.", "avisos": [], "texto": "", "gerarApontamentos": true, "soApontamentos": false, "porGuardar": false,
            "etapas": [
                {"etapa": "audio", "nome": "Extrair áudio", "fase": "falhou", "progresso": null, "detalhe": null},
                {"etapa": "transcricao", "nome": "Transcrever", "fase": "pendente", "progresso": null, "detalhe": null},
                {"etapa": "apontamentos", "nome": "Gerar apontamentos", "fase": "pendente", "progresso": null, "detalhe": null},
            ],
        })
    );
}

/// Os passos pequenos do Whisper não redesenham a fila; somados, passam a contar (`JobTests.swift`).
#[test]
fn o_progresso_so_muda_quando_se_ve() {
    let c = Caso::novo();
    let aula = c.aula(1);
    let vistos = Arc::new(Mutex::new(Vec::new()));
    let (fila, v) = (Arc::new(Mutex::new(None::<Arc<Fila>>)), vistos.clone());
    let f2 = fila.clone();
    c.s.passo(move |_, progresso| {
        let f = f2.lock().unwrap().clone().unwrap();
        for p in [0.001, 0.004, 0.006, 0.5] {
            progresso(p);
            v.lock().unwrap().push(f.estado()[0].etapas[1].progresso.unwrap());
        }
        Ok(vec![seg(0.0, 1.0, "x")])
    });
    let f = Arc::new(c.fila());
    *fila.lock().unwrap() = Some(f.clone());
    let id = f.juntar(job(&aula, false));
    esperar(&f, id, EstadoJob::Concluido);
    let vistos = vistos.lock().unwrap().clone();
    assert_eq!(vistos[..2], [0.0, 0.0]);
    assert!((vistos[2] - 0.006).abs() < 1e-6 && (vistos[3] - 0.5).abs() < 1e-6, "{vistos:?}");
    fila.lock().unwrap().take();
}
