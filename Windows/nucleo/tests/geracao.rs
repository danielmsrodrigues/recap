//! Gerar os apontamentos de uma aula com um Claude fingido: o que se escreve, por que ordem, e o que nunca se perde.

mod comum;

use comum::claude_fingido::{e_revisao, geracao, resposta, ClaudeFingido};
use comum::*;
use nucleo::claude::{ErroClaude, Esforco, Evento, Resposta};
use nucleo::geracao::{gerar_apontamentos, gerar_apontamentos_com, pode_gerar, ErroGeracao, OpcoesGeracao, PodeGerar, Progresso};
use nucleo::slides::PaginasPdf;
use nucleo::{ler, AulaMeta, Biblioteca, Geracao};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

struct Pdfs(u32);

impl PaginasPdf for Pdfs {
    fn paginas(&self, _: &Path) -> Result<u32, String> {
        Ok(self.0)
    }
    fn imagem(&self, _: &Path, pagina: u32, _: u32) -> Result<Vec<u8>, String> {
        Ok(format!("jpeg {pagina}").into_bytes())
    }
}

const NOTAS: &str = "# derivadas\n\n## Resumo\n- **Derivada:** o que varia.\n\n## Sobre a cadeira\n- Exame: 60 %\n\n## Regras [00:10]\nMatéria.";

struct Caso {
    pasta: Pasta,
    b: Biblioteca,
    aula: PathBuf,
}

/// Quatro aulas em "Cálculo", a última (a 4) já transcrita e com apontamentos antigos.
fn caso() -> Caso {
    let pasta = Pasta::nova();
    let b = Biblioteca::abrir(pasta.0.clone());
    for d in 1..=3 {
        b.criar_aula("", "Cálculo", &format!("Aula {d}"), dia(2026, 10, d), None).unwrap();
    }
    let aula = b.criar_aula("", "Cálculo", "Aula 4", dia(2026, 10, 24), None).unwrap();
    escrever_transcricao(&aula);
    escrever(&aula.join("apontamentos.md"), "# Aula 4 · Antigos\n");
    Caso { pasta, b, aula }
}

fn escrever_transcricao(aula: &Path) {
    let t = json!({"idioma": "es", "modelo": "m", "duracao": 60, "criadaEm": "2026-10-24T10:00:00Z",
        "segmentos": [{"inicio": 0, "fim": 5, "texto": "La derivada."}]});
    escrever(&aula.join("transcricao.json"), &t.to_string());
}

/// O que está na pasta da aula: caminho relativo → bytes.
fn retrato(aula: &Path) -> BTreeMap<String, Vec<u8>> {
    fn junta(raiz: &Path, p: &Path, m: &mut BTreeMap<String, Vec<u8>>) {
        for e in fs::read_dir(p).unwrap().map(|e| e.unwrap().path()) {
            if e.is_dir() {
                m.insert(format!("{}/", e.strip_prefix(raiz).unwrap().display()), vec![]);
                junta(raiz, &e, m);
            } else {
                m.insert(e.strip_prefix(raiz).unwrap().display().to_string(), fs::read(&e).unwrap());
            }
        }
    }
    let mut m = BTreeMap::new();
    junta(aula, aula, &mut m);
    m
}

struct Corrida {
    r: Result<Geracao, ErroGeracao>,
    progresso: Vec<Progresso>,
}

impl Corrida {
    fn avisos(&self) -> Vec<&str> {
        self.progresso.iter().filter_map(|p| if let Progresso::Aviso(a) = p { Some(a.as_str()) } else { None }).collect()
    }
    fn detalhes(&self) -> Vec<&str> {
        self.progresso.iter().filter_map(|p| if let Progresso::Detalhe(a) = p { Some(a.as_str()) } else { None }).collect()
    }
}

fn gerar(c: &Caso, claude: &ClaudeFingido) -> Corrida {
    gerar_cancelavel(c, claude, &AtomicBool::new(false))
}

fn gerar_cancelavel(c: &Caso, claude: &ClaudeFingido, cancelado: &AtomicBool) -> Corrida {
    let progresso = RefCell::new(Vec::new());
    let r = gerar_apontamentos(&c.aula, &c.b, claude, &Pdfs(3), &|p| progresso.borrow_mut().push(p), cancelado);
    Corrida { r, progresso: progresso.into_inner() }
}

fn texto(c: &Caso, nome: &str) -> String {
    fs::read_to_string(c.aula.join(nome)).unwrap()
}

fn meta(c: &Caso) -> AulaMeta {
    ler::<AulaMeta>(&c.aula.join("aula.json")).unwrap().valor
}

fn mudar_meta(aula: &Path, f: impl Fn(&mut Value)) {
    let mut v: Value = serde_json::from_str(&fs::read_to_string(aula.join("aula.json")).unwrap()).unwrap();
    f(&mut v);
    fs::write(aula.join("aula.json"), v.to_string()).unwrap();
}

#[test]
fn guarda_a_copia_separa_a_cadeira_e_poe_o_titulo() {
    let c = caso();
    mudar_meta(&c.aula, |v| v["campoNovo"] = json!({"a": 1}));
    let claude = ClaudeFingido::com(NOTAS);
    claude.explicar(resposta(r#"[{"linha":4,"explicacao":"A inclinação."}]"#));
    let r = gerar(&c, &claude);
    let g = r.r.as_ref().unwrap();
    assert_eq!(texto(&c, "apontamentos.anterior.md"), "# Aula 4 · Antigos\n");
    assert_eq!(
        texto(&c, "apontamentos.md"),
        "# Aula 4 · Derivadas\n\n## Resumo\n- **Derivada:** o que varia. 💡 *Ext.: A inclinação.*\n\n## Regras [00:10]\nMatéria."
    );
    assert_eq!(texto(&c, "sobre-aula.md"), "- Exame: 60 %");
    let m = meta(&c);
    assert_eq!(m.titulo, "Aula 4 · Derivadas");
    assert_eq!(m.geracoes.iter().map(|x| (x.id, x.output_tokens)).collect::<Vec<_>>(), [(g.id, g.output_tokens)]);
    assert_eq!(m.extra["campoNovo"], json!({"a": 1}));
    // As duas chamadas somam-se numa geração só.
    assert_eq!((g.input_tokens, g.output_tokens, g.custo_equivalente_api), (24_800, 12_200, Some(0.5)));
    assert!(r.avisos().is_empty(), "{:?}", r.avisos());
    // A fase 1 não procura pistas de exame nem atualiza a ficha da cadeira, e nada fica por apagar.
    assert_eq!(
        nomes_na_pasta(&c.aula),
        ["apontamentos.anterior.md", "apontamentos.md", "aula.json", "sobre-aula.md", "transcricao.json"]
    );
    assert!(!c.pasta.caminho("Cálculo/sobre.md").exists());
    let pedidos = claude.pedidos.lock().unwrap();
    assert_eq!(pedidos.len(), 2);
    assert_eq!((pedidos[0].modelo.as_str(), pedidos[0].esforco, pedidos[0].max_tokens), ("claude-sonnet-5-5", Esforco::High, 64_000));
    assert!(!pedidos[0].sistema.contains("{{"));
    assert_eq!((pedidos[1].esforco, e_revisao(&pedidos[1])), (Esforco::Medium, true));
    assert!(format!("{:?}", r.detalhes()).contains("A gerar com claude-sonnet-5-5"));
}

#[test]
fn sem_a_seccao_o_excerto_antigo_apaga_se() {
    let c = caso();
    escrever(&c.aula.join("sobre-aula.md"), "- velho");
    gerar(&c, &ClaudeFingido::com("# T\n\nX")).r.unwrap();
    assert!(!c.aula.join("sobre-aula.md").exists());
}

#[test]
fn na_primeira_vez_nao_ha_copia_e_uma_copia_antiga_fica() {
    let c = caso();
    fs::remove_file(c.aula.join("apontamentos.md")).unwrap();
    escrever(&c.aula.join("apontamentos.anterior.md"), "muito antigos");
    gerar(&c, &ClaudeFingido::com(NOTAS)).r.unwrap();
    assert_eq!(texto(&c, "apontamentos.anterior.md"), "muito antigos");
}

#[test]
fn com_titulo_manual_o_titulo_nao_muda() {
    let c = caso();
    mudar_meta(&c.aula, |v| {
        v["titulo"] = json!("O meu título");
        v["tituloManual"] = json!(true);
    });
    gerar(&c, &ClaudeFingido::com(NOTAS)).r.unwrap();
    assert_eq!(meta(&c).titulo, "O meu título");
    assert!(texto(&c, "apontamentos.md").starts_with("# derivadas\n"));
}

/// O que muda em `aula.json` enquanto o Claude escreve mantém-se, e o título posto à mão nessa altura manda.
#[test]
fn o_que_mudou_a_meio_nao_se_perde() {
    let c = caso();
    let claude = ClaudeFingido::com(NOTAS);
    let aula = c.aula.clone();
    claude.a_meio(move |p, _| {
        if e_revisao(p) {
            mudar_meta(&aula, |v| {
                v["titulo"] = json!("À mão");
                v["tituloManual"] = json!(true);
                v["revista"] = json!(true);
            });
            fs::write(aula.join("apontamentos.md"), "editados a meio").unwrap();
        }
    });
    gerar(&c, &claude).r.unwrap();
    let m = meta(&c);
    assert_eq!((m.titulo.as_str(), m.revista, m.geracoes.len()), ("À mão", true, 1));
    assert!(texto(&c, "apontamentos.md").starts_with("# derivadas\n"));
    assert_eq!(texto(&c, "apontamentos.anterior.md"), "editados a meio", "a cópia é a do momento da troca");
}

#[test]
fn se_a_revisao_falhar_ficam_os_apontamentos_e_um_aviso() {
    let c = caso();
    let claude = ClaudeFingido::com(NOTAS);
    claude.explicar(Err(ErroClaude::Rede("caiu".into())));
    let r = gerar(&c, &claude);
    assert_eq!(r.r.as_ref().unwrap().output_tokens, 6_100);
    assert_eq!(r.avisos(), ["Não foi possível acrescentar as explicações 💡: Falha de rede: caiu"]);
    assert!(texto(&c, "apontamentos.md").starts_with("# Aula 4 · Derivadas"));
}

#[test]
fn cancelar_em_qualquer_altura_nao_altera_nenhum_ficheiro() {
    for na_revisao in [false, true] {
        let c = caso();
        escrever(&c.aula.join("slides-professor.pdf"), "pdf");
        let antes = retrato(&c.aula);
        let claude = ClaudeFingido::com(NOTAS);
        claude.a_meio(move |p, cancelado| {
            if e_revisao(p) == na_revisao {
                cancelado.store(true, Ordering::SeqCst);
            }
        });
        let r = gerar(&c, &claude);
        assert!(matches!(r.r, Err(ErroGeracao::Cancelado)), "{:?}", r.r);
        assert_eq!(retrato(&c.aula), antes);
    }
    // Já cancelado à partida: nem se fala com o Claude.
    let c = caso();
    let claude = ClaudeFingido::default();
    assert!(matches!(gerar_cancelavel(&c, &claude, &AtomicBool::new(true)).r, Err(ErroGeracao::Cancelado)));
    assert!(claude.pedidos.lock().unwrap().is_empty());
}

#[test]
fn um_erro_do_claude_nao_altera_nenhum_ficheiro() {
    for erro in [Err(ErroClaude::SemSessao("x".into())), resposta(" \n"), resposta("## Sobre a cadeira\n- só isto")] {
        let c = caso();
        let antes = retrato(&c.aula);
        let claude = ClaudeFingido::default();
        claude.responder(erro);
        assert!(matches!(gerar(&c, &claude).r, Err(ErroGeracao::Claude(_))));
        assert_eq!(retrato(&c.aula), antes);
    }
}

/// Se o `aula.json` deixou de se ler, falha antes de escrever seja o que for: repetir não pode pôr os apontamentos novos
/// por cima da cópia dos antigos.
#[test]
fn com_o_aula_json_estragado_a_meio_nada_se_escreve() {
    let c = caso();
    let claude = ClaudeFingido::com(NOTAS);
    let aula = c.aula.clone();
    claude.a_meio(move |_, _| fs::write(aula.join("aula.json"), "{").unwrap());
    let r = gerar(&c, &claude);
    assert!(matches!(r.r, Err(ErroGeracao::Aula(_))), "{:?}", r.r);
    assert_eq!(texto(&c, "apontamentos.md"), "# Aula 4 · Antigos\n");
    assert!(!c.aula.join("apontamentos.anterior.md").exists());
}

/// Não se conseguindo guardar a cópia dos antigos, os novos não os substituem.
#[test]
fn sem_copia_nao_ha_troca() {
    let c = caso();
    escrever(&c.aula.join("apontamentos.anterior.md/ocupado"), "uma pasta com este nome");
    let r = gerar(&c, &ClaudeFingido::com(NOTAS));
    assert!(matches!(r.r, Err(ErroGeracao::Disco(_))), "{:?}", r.r);
    assert_eq!(texto(&c, "apontamentos.md"), "# Aula 4 · Antigos\n");
    assert!(meta(&c).geracoes.is_empty());
}

#[test]
fn a_resposta_cortada_fica_com_o_aviso_do_mac() {
    let c = caso();
    let mut g = geracao(1, 64_000);
    g.truncada = true;
    let claude = ClaudeFingido::default();
    claude.responder(Ok(Resposta { texto: NOTAS.into(), geracao: g }));
    let r = gerar(&c, &claude);
    assert_eq!(r.avisos(), ["Os apontamentos atingiram o limite de 64\u{a0}000 tokens e ficaram incompletos."]);
    assert!(r.r.unwrap().truncada);
    assert!(texto(&c, "apontamentos.md").starts_with("# Aula 4 · Derivadas"));
}

#[test]
fn os_slides_do_pdf_ficam_com_o_caminho_da_imagem() {
    let c = caso();
    escrever(&c.aula.join("slides-professor.pdf"), "pdf");
    gerar(&c, &ClaudeFingido::com("# T\n\n![Slide 2 — Regra](slide:1/2)\n![Slide 9](slide:1/9)\n- **A:** b")).r.unwrap();
    assert_eq!(texto(&c, "apontamentos.md"), "# Aula 4 · T\n\n![Slide 2 — Regra](slides-pdf/pagina-02.jpg)\n- **A:** b");
    assert!(c.aula.join("slides-pdf/pagina-03.jpg").exists());
}

#[test]
fn o_texto_a_chegar_e_as_repeticoes_passam_a_quem_chama() {
    let c = caso();
    let claude = ClaudeFingido::com(NOTAS);
    *claude.eventos.lock().unwrap() =
        vec![Evento::Texto("a".into()), Evento::Repetir { tentativa: 1, espera_s: 2 }, Evento::Recomecar, Evento::Texto("b".into())];
    let r = gerar(&c, &claude);
    let i = r.progresso.iter().position(|p| *p == Progresso::Texto("a".into())).unwrap();
    assert_eq!(r.progresso[i + 1], Progresso::Detalhe("A ligação ao Claude falhou. Nova tentativa (2) daqui a 2 s.".into()));
    assert_eq!(r.progresso[i + 2], Progresso::Recomecar);
    assert!(matches!(&r.progresso[i + 3], Progresso::Detalhe(d) if d.starts_with("A gerar com")), "volta ao detalhe normal");
    assert_eq!(r.progresso[i + 4], Progresso::Texto("b".into()));
}

// ---------------------------------------------------------------------------
// O que impede de gerar
// ---------------------------------------------------------------------------

#[test]
fn pode_gerar_conforme_o_guia() {
    let c = caso();
    let cadeira = c.pasta.caminho("Cálculo");
    assert_eq!(pode_gerar(&c.aula, &cadeira), PodeGerar::Sim);
    assert_eq!(PodeGerar::Sim.mensagem(), None);
    escrever(&cadeira.join("programa.pdf"), "pdf");
    assert_eq!(pode_gerar(&c.aula, &cadeira), PodeGerar::SimSemGuia);
    escrever(&c.aula.join("guia-aula.json"), "{}");
    assert_eq!(pode_gerar(&c.aula, &cadeira), PodeGerar::NaoTemGuiaDoMac);
    assert_eq!(
        PodeGerar::NaoTemGuiaDoMac.mensagem(),
        Some("Estes apontamentos usam o guia de estudo. Volta a gerá-los no Mac, para não perderes as citações do guia.")
    );
    // Sem apontamentos (o Mac falhou depois de escolher as secções) não há citações a perder.
    fs::remove_file(c.aula.join("apontamentos.md")).unwrap();
    assert_eq!(pode_gerar(&c.aula, &cadeira), PodeGerar::SimSemGuia);
}

#[test]
fn os_apontamentos_com_guia_do_mac_nao_se_geram_mesmo_que_a_interface_deixe() {
    let c = caso();
    escrever(&c.aula.join("guia-aula.json"), "{}");
    let antes = retrato(&c.aula);
    let claude = ClaudeFingido::default();
    let r = gerar(&c, &claude);
    assert!(matches!(r.r, Err(ErroGeracao::GuiaDoMac)));
    assert_eq!(r.r.unwrap_err().to_string(), PodeGerar::NaoTemGuiaDoMac.mensagem().unwrap());
    assert!(claude.pedidos.lock().unwrap().is_empty());
    assert_eq!(retrato(&c.aula), antes);
}

/// Na primeira geração, o `guia-aula.json` do Mac fica como estava e o `exame.json` também.
#[test]
fn nao_mexe_nos_ficheiros_do_mac() {
    let c = caso();
    fs::remove_file(c.aula.join("apontamentos.md")).unwrap();
    escrever(&c.aula.join("guia-aula.json"), "{\"x\":1}");
    escrever(&c.aula.join("exame.json"), "[1]");
    gerar(&c, &ClaudeFingido::com(NOTAS)).r.unwrap();
    assert_eq!((texto(&c, "guia-aula.json").as_str(), texto(&c, "exame.json").as_str()), ("{\"x\":1}", "[1]"));
}

#[test]
fn com_as_preferencias_por_ler_nao_se_gera() {
    let c = caso();
    escrever(&c.pasta.caminho("_recap/definicoes.json"), "{");
    let r = gerar(&c, &ClaudeFingido::default());
    assert_eq!(
        r.r.unwrap_err().to_string(),
        "As definições deste curso ainda não se leram: estão a chegar do iCloud, ou não se consegue ler o ficheiro _recap/definicoes.json. Tenta daqui a pouco."
    );
}

#[test]
fn sem_transcricao_com_ela_estragada_ou_fora_da_pasta_diz_o_que_se_passa() {
    let c = caso();
    fs::remove_file(c.aula.join("transcricao.json")).unwrap();
    assert_eq!(gerar(&c, &ClaudeFingido::default()).r.unwrap_err().to_string(), "Esta aula ainda não tem transcrição.");
    escrever(&c.aula.join("transcricao.json"), "{");
    assert!(gerar(&c, &ClaudeFingido::default()).r.unwrap_err().to_string().contains("não se consegue ler"));
    let fora = Caso { pasta: Pasta::nova(), b: c.b.clone(), aula: Pasta::nova().0.clone() };
    escrever_aula(&fora.aula, "X", dia(2026, 1, 1));
    assert_eq!(gerar(&fora, &ClaudeFingido::default()).r.unwrap_err().to_string(), "Esta aula já não está na pasta das aulas.");
    let _ = fs::remove_dir_all(&fora.aula);
    assert_eq!(gerar(&fora, &ClaudeFingido::default()).r.unwrap_err().to_string(), "A pasta da aula desapareceu.");
}

/// Uma aula de outro curso leva as línguas e o contexto desse curso.
#[test]
fn usa_as_preferencias_do_curso_da_aula() {
    let c = caso();
    escrever(
        &c.pasta.caminho("_recap/cursos/Engenharia/_recap/definicoes.json"),
        r#"{"linguaApontamentos":"es","contextoCurso":"ingeniería","idiomaAulas":"es"}"#,
    );
    let aula = c.b.criar_aula("Engenharia", "Física", "Aula 1", dia(2026, 10, 1), None).unwrap();
    escrever_transcricao(&aula);
    let claude = ClaudeFingido::com("# Fuerzas\n\nX\n\n## Sobre la asignatura\n- Y");
    let opcoes = OpcoesGeracao { modelo: "claude-opus-5-5".into(), esforco: Esforco::Max, motor: "API da Anthropic".into() };
    let detalhes = RefCell::new(String::new());
    let aviso = |p| {
        if let Progresso::Detalhe(d) = p {
            detalhes.borrow_mut().push_str(&d);
        }
    };
    gerar_apontamentos_com(&aula, &c.b, &claude, &Pdfs(0), &opcoes, &aviso, &AtomicBool::new(false)).unwrap();
    assert!(fs::read_to_string(aula.join("apontamentos.md")).unwrap().starts_with("# Clase 1 · Fuerzas"));
    assert_eq!(fs::read_to_string(aula.join("sobre-aula.md")).unwrap(), "- Y");
    let p = claude.pedidos.lock().unwrap();
    assert!(p[0].sistema.contains("As aulas são de ingeniería."));
    assert_eq!((p[0].modelo.as_str(), p[0].esforco), ("claude-opus-5-5", Esforco::Max));
    assert!(detalhes.borrow().contains("A gerar com claude-opus-5-5 via API da Anthropic…"));
}

#[test]
fn o_resumo_da_geracao_e_o_do_mac() {
    let mut g = geracao(12_400, 6_100);
    assert_eq!(g.resumo(), "subscrição · 12\u{a0}400 + 6100 tokens");
    g.uso_subscricao_5h = Some(0.234);
    assert_eq!(g.resumo(), "subscrição · 12\u{a0}400 + 6100 tokens · 5 h: 23%");
    g.motor = None;
    g.custo_usd = 0.314;
    assert_eq!(g.resumo(), "0,31 US$ (12\u{a0}400 + 6100 tokens)");
    let mut outra = geracao(1, 2);
    outra.custo_equivalente_api = None;
    g.somar(&outra);
    assert_eq!((g.input_tokens, g.output_tokens, g.custo_equivalente_api, g.uso_subscricao_5h), (12_401, 6_102, Some(0.25), Some(0.234)));
    assert_eq!(g.data, outra.data);
}
