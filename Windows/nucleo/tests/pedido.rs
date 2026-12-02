//! O pedido ao Claude para uma aula: o que se monta (iguais ao Mac), o que se carrega do disco e o que se avisa.

mod comum;

use chrono::{NaiveDate, Utc};
use comum::swift::{self, bloco_apos, literais};
use comum::*;
use nucleo::claude::Bloco;
use nucleo::modelos::{Extra, IntervaloNaoPercebi, Segmento, Slide, Transcricao};
use nucleo::pdfs::PdfProfessor;
use nucleo::pedido::{capturas_que_cabem, conteudo, data_por_extenso, materiais, ContextoAula, PdfComDados, SlideComImagem};
use nucleo::pedido_textos as t;
use nucleo::slides::PaginasPdf;
use nucleo::{Aula, Biblioteca, Cadeira};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

// ---------------------------------------------------------------------------
// Apoio
// ---------------------------------------------------------------------------

fn transcricao(segmentos: &[(f64, f64, &str, Option<&str>)]) -> Transcricao {
    Transcricao {
        idioma: "es".into(),
        modelo: "m".into(),
        duracao: 60.0,
        criada_em: Utc::now(),
        segmentos: segmentos
            .iter()
            .map(|&(inicio, fim, texto, orador)| Segmento {
                inicio,
                fim,
                texto: texto.to_string(),
                orador: orador.map(String::from),
                extra: Extra::new(),
            })
            .collect(),
        extra: Extra::new(),
    }
}

fn contexto() -> ContextoAula {
    ContextoAula::nova("C", "T", Utc::now(), "", transcricao(&[(0.0, 2.0, "Hola", None)]))
}

fn slide(ficheiro: &str, inicio: f64) -> Slide {
    Slide { ficheiro: ficheiro.to_string(), inicio, fim: inicio + 1.0, reaparicoes: vec![], extra: Extra::new() }
}

fn captura(ficheiro: &str, inicio: f64, bytes: &[u8]) -> SlideComImagem {
    SlideComImagem::novo(slide(ficheiro, inicio), bytes)
}

/// O texto de todos os blocos de texto, um por linha.
fn textos(blocos: &[Bloco]) -> Vec<String> {
    blocos.iter().filter_map(|b| if let Bloco::Texto(t) = b { Some(t.clone()) } else { None }).collect()
}

fn json(blocos: &[Bloco]) -> String {
    serde_json::to_string(blocos).unwrap()
}

/// Os motores de PDF não correm no Mac nem nos testes: este responde com o que se lhe disser.
#[derive(Default)]
struct PdfFalso {
    paginas: HashMap<String, Result<u32, String>>,
}

impl PaginasPdf for PdfFalso {
    fn paginas(&self, pdf: &Path) -> Result<u32, String> {
        let nome = pdf.file_name().unwrap().to_string_lossy().into_owned();
        self.paginas.get(&nome).cloned().unwrap_or(Err("PDF desconhecido".into()))
    }
    fn imagem(&self, _pdf: &Path, pagina: u32, largura: u32) -> Result<Vec<u8>, String> {
        Ok(format!("jpeg {pagina} {largura}").into_bytes())
    }
}

/// Uma aula criada de verdade numa pasta temporária, com a cadeira "Gestão".
fn aula_em_disco(p: &Pasta) -> (Aula, Cadeira) {
    let bib = Biblioteca::abrir(p.0.clone());
    bib.criar_aula("", "Gestão", "Aula 1", dia(2026, 10, 24), None).unwrap();
    let cadeira = bib.cadeiras("").unwrap().into_iter().find(|c| c.nome == "Gestão").unwrap();
    let aula = cadeira.aulas[0].clone();
    (aula, cadeira)
}

fn recarregar(p: &Pasta) -> (Aula, Cadeira) {
    let cadeira = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap().into_iter().find(|c| c.nome == "Gestão").unwrap();
    (cadeira.aulas[0].clone(), cadeira)
}

// ---------------------------------------------------------------------------
// Iguais ao Mac
// ---------------------------------------------------------------------------

type Caso = (&'static str, &'static [&'static str], Vec<String>);

fn casos() -> Vec<Caso> {
    let v = |a: &[&str]| -> Vec<String> { a.iter().map(|s| s.to_string()).collect() };
    let imagem_ou_captura = format!("c.pdfsProfessor.isEmpty ? \"{}\" : \"{}\"", t::PALAVRA_IMAGEM[0], t::PALAVRA_CAPTURA_MARCA[0]);
    let slide_ou_captura = format!("c.pdfsProfessor.isEmpty ? \"{}\" : \"{}\"", t::PALAVRA_SLIDE[0], t::PALAVRA_CAPTURA[0]);
    let marcas = format!("marcas.joined(separator: \"{}\")", t::SEPARADOR_MARCAS[0]);
    let paginas = format!("p.paginas.map {{ \"{}\\($0){}\" }} ?? \"\"", t::PAGINAS_DO_PDF[0], t::PAGINAS_DO_PDF[1]);
    let data = "c.data.formatted(.dateTime.day().month(.wide).year().locale(Locale(identifier: \"pt_PT\")))";
    vec![
        ("NotesGenerator.conteudo: o pedido", t::BASE, v(&[])),
        ("NotesGenerator.conteudo: a ficha no pedido", t::FICHA_NO_PEDIDO, v(&[])),
        ("NotesGenerator.conteudo: marca de um slide de PDF", t::MARCA_PDF, v(&[])),
        ("NotesGenerator.conteudo: marca de uma captura", t::MARCA_CAPTURA, vec![imagem_ou_captura]),
        ("NotesGenerator.conteudo: «imagem»", t::PALAVRA_IMAGEM, v(&[])),
        ("NotesGenerator.conteudo: «captura»", t::PALAVRA_CAPTURA_MARCA, v(&[])),
        ("NotesGenerator.conteudo: slides dentro dos apontamentos", t::SLIDES_INTRO, vec![marcas]),
        ("NotesGenerator.conteudo: separador das marcas", t::SEPARADOR_MARCAS, v(&[])),
        ("NotesGenerator.conteudo: preferir o PDF", t::SLIDES_PREFERE_PDF, v(&[])),
        ("NotesGenerator.conteudo: regras dos slides", t::SLIDES_REGRAS, v(&[])),
        ("NotesGenerator.conteudo: páginas dadas de cada PDF", t::SLIDES_PAGINAS_PDF, v(&[])),
        ("NotesGenerator.conteudo: outros materiais", t::MATERIAIS_NO_PEDIDO, v(&[])),
        ("NotesGenerator.conteudo: «Não percebi» com fim", t::NAO_PERCEBI_ATE, v(&["Timestamp.format(b.inicio)", "Timestamp.format($0)"])),
        ("NotesGenerator.conteudo: «Não percebi» aberto", t::NAO_PERCEBI_DESDE, v(&["Timestamp.format(b.inicio)"])),
        ("NotesGenerator.conteudo: separador dos bocados", t::NAO_PERCEBI_SEPARADOR, v(&[])),
        ("NotesGenerator.conteudo: o que o aluno não percebeu", t::NAO_PERCEBI, v(&["bocados"])),
        (
            "NotesGenerator.materiais: o cabeçalho",
            t::CABECALHO,
            vec!["c.cadeira".into(), "c.titulo".into(), data.into(), "Timestamp.duracao(c.transcricao.duracao)".into()],
        ),
        ("NotesGenerator.materiais: o glossário", t::GLOSSARIO, v(&["glossario"])),
        ("NotesGenerator.materiais: a ficha", t::FICHA, v(&["ficha"])),
        ("NotesGenerator.materiais: um PDF", t::UM_PDF, v(&[])),
        ("NotesGenerator.materiais: vários PDFs", t::VARIOS_PDFS, v(&["c.pdfsProfessor.count"])),
        ("NotesGenerator.materiais: pela transcrição", t::PELA_TRANSCRICAO, v(&[])),
        ("NotesGenerator.materiais: pela transcrição e pelas capturas", t::PELA_TRANSCRICAO_E_CAPTURAS, v(&[])),
        ("NotesGenerator.materiais: os PDFs do professor", t::PDFS_INTRO, v(&["quantos", "pelas"])),
        ("NotesGenerator.materiais: o nome de um PDF", t::NOME_DO_PDF, v(&["p.pdf.titulo"])),
        ("NotesGenerator.materiais: a linha de um PDF", t::PDF_LINHA, vec!["p.pdf.numero".into(), "nome".into(), paginas]),
        ("NotesGenerator.materiais: as páginas de um PDF", t::PAGINAS_DO_PDF, v(&["$0"])),
        ("NotesGenerator.materiais: os outros materiais", t::MATERIAIS_INTRO, v(&[])),
        ("NotesGenerator.materiais: slides projetados", t::SLIDES_PROJETADOS, v(&["c.slides.count"])),
        ("NotesGenerator.materiais: capturas do ecrã", t::CAPTURAS_DO_ECRA, v(&["c.slides.count"])),
        (
            "NotesGenerator.materiais: a legenda de cada captura",
            t::LEGENDA,
            vec!["Timestamp.format(s.slide.inicio)".into(), slide_ou_captura, "i + 1".into()],
        ),
        ("NotesGenerator.materiais: «Slide»", t::PALAVRA_SLIDE, v(&[])),
        ("NotesGenerator.materiais: «Captura»", t::PALAVRA_CAPTURA, v(&[])),
        ("NotesGenerator.materiais: volta a aparecer", t::REAPARICOES_INICIO, v(&[])),
        ("NotesGenerator.materiais: um momento em que volta", t::REAPARICAO, v(&["Timestamp.format($0)"])),
        ("NotesGenerator.materiais: separador dos momentos", t::REAPARICOES_SEPARADOR, v(&[])),
        ("NotesGenerator.materiais: fim dos momentos", t::REAPARICOES_FIM, v(&[])),
        ("NotesGenerator.materiais: com identificação de voz", t::VOZES_COM, v(&[])),
        ("NotesGenerator.materiais: sem identificação de voz", t::VOZES_SEM, v(&[])),
        (
            "NotesGenerator.materiais: a transcrição",
            t::TRANSCRICAO,
            v(&["IdiomaAula(codigo: c.transcricao.idioma).nomeNoPrompt", "vozes", "c.transcricao.textoComTimestamps"]),
        ),
    ]
}

/// Os literais do Swift que não são texto do pedido (o Mac usa-os no código à volta).
const ESTRUTURAIS: [&str; 3] = ["", "pt_PT", "image/jpeg"];

/// Compara o pedido com o Swift: cada caso tem de existir tal e qual, e cada literal de `conteudo` e `materiais`
/// tem de ter um caso (ou ser estrutural): uma frase acrescentada no Mac sem passar para o Rust é apanhada.
fn conferir_pedido(fonte: &str) -> Result<(), String> {
    let lits = literais(fonte);
    let casos = casos();
    for (simbolo, pecas, exprs) in &casos {
        let exprs: Vec<&str> = exprs.iter().map(String::as_str).collect();
        swift::verificar(simbolo, &lits, pecas, &exprs)?;
    }
    for ancora in ["static func conteudo(_ c: ContextoAula) -> [BlocoConteudo] {", "static func materiais(_ c: ContextoAula) -> [BlocoConteudo] {"] {
        let corpo = bloco_apos(fonte, ancora);
        // As linhas dos literais contam-se a partir do início do corpo: soma-se a linha onde ele começa.
        let antes = fonte.find(ancora).map(|i| fonte[..i].matches('\n').count()).unwrap_or(0);
        for l in literais(&corpo) {
            let coberto = casos.iter().any(|(_, pecas, _)| l.pecas.iter().map(String::as_str).eq(pecas.iter().copied()))
                || (l.exprs.is_empty() && ESTRUTURAIS.contains(&l.pecas[0].as_str()));
            if !coberto {
                return Err(format!(
                    "NotesGenerator.swift, linha {}: o texto «{}» não está no Rust (pedido_textos.rs) nem é estrutural. Acrescenta-o ao pedido e a este teste.",
                    l.linha + antes,
                    l.pecas.join("…")
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn o_pedido_e_igual_ao_do_swift() {
    if let Err(e) = conferir_pedido(&swift::fonte("Apontamentos/Services/NotesGenerator.swift")) {
        panic!("{e}");
    }
}

#[test]
fn o_verificador_apanha_o_que_se_acrescenta_ou_muda_no_swift() {
    let fonte = swift::fonte("Apontamentos/Services/NotesGenerator.swift");
    // Uma frase nova no pedido do Mac.
    let ancora = "        if !c.naoPercebi.isEmpty {";
    assert!(fonte.contains(ancora));
    let com_frase = fonte.replacen(ancora, "        pedido += \"\\n\\nUma frase nova do Mac.\"\n        if !c.naoPercebi.isEmpty {", 1);
    let erro = conferir_pedido(&com_frase).unwrap_err();
    let linha_real = com_frase.lines().position(|l| l.contains("Uma frase nova do Mac.")).unwrap() + 1;
    assert!(erro.contains("Uma frase nova do Mac.") && erro.contains(&format!("linha {linha_real}:")), "{erro} (esperava a linha {linha_real})");
    // Uma frase nova no cabeçalho do material.
    let com_outra = fonte.replacen("        var blocos: [BlocoConteudo] = [.texto(cabecalho)]", "        blocos.append(.texto(\"Outra frase.\"))\n        var blocos: [BlocoConteudo] = [.texto(cabecalho)]", 1);
    let erro = conferir_pedido(&com_outra).unwrap_err();
    let linha_real = com_outra.lines().position(|l| l.contains("Outra frase.")).unwrap() + 1;
    assert!(erro.contains("Outra frase.") && erro.contains(&format!("linha {linha_real}:")), "{erro}");
    // Uma letra mudada num texto que já existe.
    let mudada = fonte.replacen("seguindo as instruções.", "seguindo as instruçoes.", 1);
    assert!(conferir_pedido(&mudada).unwrap_err().contains("instruçoes"));
    // E o original passa.
    conferir_pedido(&fonte).unwrap();
}

// ---------------------------------------------------------------------------
// O que vai no pedido (ClaudeTests.pdfsECapturasNoPedido)
// ---------------------------------------------------------------------------

#[test]
fn pdfs_e_capturas_no_pedido() {
    let mut c = contexto();
    c.slides = vec![captura("s.jpg", 0.0, &[1, 2, 3])];
    let sem_pdf = json(&conteudo(&c));
    assert!(sem_pdf.contains("\"image\""));
    assert!(!sem_pdf.contains("\"document\""));
    assert!(sem_pdf.contains("(slide:N)") && !sem_pdf.contains("slide:P/N"));

    c.pdfs_professor = vec![
        PdfComDados::novo(PdfProfessor { numero: 1, nome: Some("Tema 1.pdf".into()) }, b"%PDF-1.4", Some(2)),
        PdfComDados::novo(PdfProfessor { numero: 3, nome: None }, b"%PDF-1.4", None),
    ];
    let com_pdf = json(&conteudo(&c));
    assert_eq!(com_pdf.split("\"document\"").count(), 3);
    assert!(com_pdf.contains("application/pdf"));
    // As capturas continuam, para se saber que páginas foram dadas, e podem ser citadas à parte.
    assert!(com_pdf.contains("\"image\""));
    assert!(com_pdf.contains("Captura 1"));
    assert!(com_pdf.contains("PDF 1 \\\"Tema 1\\\" (2 páginas):"));
    assert!(com_pdf.contains("PDF 3:"));
    assert!(com_pdf.contains("slide:P/N") && com_pdf.contains("(slide:N)"));
    assert!(com_pdf.contains("fica de fora por completo"));
}

#[test]
fn a_ordem_dos_blocos_e_a_do_mac() {
    let mut c = ContextoAula::nova("Gestão", "Aula 1", dia(2026, 10, 24).with_timezone(&Utc), "custo = coste", transcricao(&[(0.0, 2.0, "Hola", None)]));
    c.ficha_cadeira = Some(" Programa\n ".into());
    c.pdfs_professor = vec![PdfComDados::novo(PdfProfessor { numero: 1, nome: Some("Tema 1.pdf".into()) }, b"%PDF", Some(12))];
    c.slides = vec![captura("s.jpg", 65.0, b"jpg")];
    c.slides[0].slide.reaparicoes = vec![125.0, 3725.0];
    c.materiais_professor = vec![Bloco::Texto("Ficheiro \"x.csv\":".into())];
    let b = conteudo(&c);

    let esperados = "TTTTPTTTTITT";
    let tipos: String = b
        .iter()
        .map(|x| match x {
            Bloco::Texto(_) => 'T',
            Bloco::Pdf { .. } => 'P',
            Bloco::Imagem { .. } => 'I',
        })
        .collect();
    assert_eq!(tipos, esperados);
    let t = textos(&b);
    assert_eq!(t[0], "Cadeira: Gestão\nAula: Aula 1\nData: 24 de outubro de 2026\nDuração: 1 min\n\nGlossário da cadeira (termos que costumam aparecer; usa-os para corrigir a transcrição):\ncusto = coste");
    assert_eq!(
        t[1],
        "Ficha da cadeira até agora (programa, avaliação, datas e avisos, do programa oficial e das aulas anteriores):\n\n<ficha>\nPrograma\n</ficha>"
    );
    assert!(t[2].starts_with("Slides publicados pelo professor (1 PDF). Usa-os como fonte principal"));
    assert!(t[2].contains("identifica pela transcrição e pelas capturas do ecrã que páginas"));
    assert_eq!(t[3], "PDF 1 \"Tema 1\" (12 páginas):");
    assert!(t[4].starts_with("Outros materiais do professor para esta aula"));
    assert_eq!(t[5], "Ficheiro \"x.csv\":");
    assert_eq!(t[6], "Capturas do ecrã durante a aula (1), cada uma precedida do momento em que apareceu. Mostram que páginas dos PDFs foram projetadas e quando:");
    assert_eq!(t[7], "[01:05] Captura 1 (volta a aparecer em [02:05], [62:05])");
    let Bloco::Imagem { tipo, base64 } = &b[9] else { panic!("esperava uma imagem") };
    assert_eq!(tipo, "image/jpeg");
    assert_eq!(base64, "anBn");
    assert!(t[8].starts_with("Transcrição automática da aula (espanhol), um segmento por linha com o seu timestamp. Esta transcrição não tem identificação de voz: deduz pelo contexto quem fala.\n\n<transcricao>\n[00:00] Hola\n</transcricao>"));
    assert!(t[9].starts_with("Escreve os apontamentos desta aula seguindo as instruções.\n\nA ficha da cadeira serve"));
    // As perguntas do chat usam o que se sabe da aula, sem o pedido final.
    assert_eq!(materiais(&c).len(), b.len() - 1);
}

#[test]
fn sem_pdfs_nem_capturas_o_pedido_nao_fala_de_slides() {
    let b = conteudo(&contexto());
    let t = textos(&b);
    assert_eq!(b.len(), 3);
    assert!(t[0].starts_with("Cadeira: C\nAula: T\nData: "));
    assert!(t[0].ends_with("\nDuração: 1 min"));
    assert_eq!(t[2], "Escreve os apontamentos desta aula seguindo as instruções.");
    assert!(!json(&b).contains("slide:"));
}

#[test]
fn capturas_e_pdfs_dizem_como_citar_cada_um() {
    let mut c = contexto();
    c.slides = vec![captura("s.jpg", 0.0, b"x")];
    let pedido = textos(&conteudo(&c)).pop().unwrap();
    assert!(pedido.contains("para a imagem N da lista acima"));
    assert!(pedido.contains("Slides dentro dos apontamentos:\n- Para mostrar um slide, escreve numa linha própria `![Slide N — <título curto>](slide:N)` para a imagem N da lista acima."));
    assert!(!pedido.contains("Prefere sempre a página do PDF"));
    assert!(pedido.contains("slides só com logótipos"));
    assert!(!pedido.contains("Em \"Sobre a cadeira\", diz de cada PDF"));

    c.pdfs_professor = vec![PdfComDados::novo(PdfProfessor { numero: 2, nome: None }, b"%PDF", None)];
    let pedido = textos(&conteudo(&c)).pop().unwrap();
    assert!(pedido.contains("`![Slide N — <título curto>](slide:P/N)` para a página N do PDF P (a primeira página de cada PDF é 1), ou `![Slide N — <título curto>](slide:N)` para a captura N da lista acima."));
    assert!(pedido.contains("\n- Prefere sempre a página do PDF."));
    assert!(pedido.contains("(por exemplo \"PDF 2 (Tema 3): páginas 4–18; 19–30 ainda por dar\")"));

    c.slides.clear();
    let pedido = textos(&conteudo(&c)).pop().unwrap();
    assert!(!pedido.contains("slide:N") && pedido.contains("slide:P/N"));
    assert!(!pedido.contains("Prefere sempre"));
}

#[test]
fn a_ficha_vazia_ainda_pede_para_situar_a_aula_mas_nao_vai_no_pedido() {
    // Como no Mac: o pedido fala da ficha se ela existe, e só a envia se tiver texto.
    let mut c = contexto();
    c.ficha_cadeira = Some("  \n".into());
    let b = conteudo(&c);
    assert!(textos(&b).last().unwrap().contains("A ficha da cadeira serve para situares esta aula no programa"));
    assert!(!json(&b).contains("<ficha>"));
}

#[test]
fn a_transcricao_diz_se_ha_identificacao_de_voz() {
    let mut c = contexto();
    c.transcricao = transcricao(&[(0.0, 2.0, "Hola", Some("professor")), (3.0, 4.0, "¿Qué?", Some("aluno"))]);
    let b = textos(&conteudo(&c));
    assert!(b[1].contains("A identificação de voz marcou com (aluno) as linhas ditas por alunos; as restantes são do professor. Pode falhar."));
    assert!(b[1].contains("[00:03] (aluno) ¿Qué?"));
}

#[test]
fn a_data_por_extenso_e_a_portuguesa() {
    assert_eq!(data_por_extenso(NaiveDate::from_ymd_opt(2026, 10, 24).unwrap()), "24 de outubro de 2026");
    assert_eq!(data_por_extenso(NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()), "1 de março de 2027");
    assert_eq!(data_por_extenso(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()), "31 de dezembro de 2026");
}

// ---------------------------------------------------------------------------
// «Não estou a perceber» (NaoPercebiTests)
// ---------------------------------------------------------------------------

fn com_marcas(marcas: &[(f64, Option<f64>)]) -> ContextoAula {
    let mut c = ContextoAula::nova(
        "Cálculo",
        "Aula 1",
        Utc::now(),
        "",
        transcricao(&[(10.0, 20.0, "Hola.", Some("professor")), (125.0, 130.0, "Los límites…", Some("professor"))]),
    );
    c.nao_percebi = marcas.iter().map(|&(inicio, fim)| IntervaloNaoPercebi { inicio, fim, extra: Extra::new() }).collect();
    c
}

#[test]
fn os_apontamentos_pedem_uma_explicacao_dos_bocados_marcados() {
    let pedido = textos(&conteudo(&com_marcas(&[(125.0, Some(725.0)), (3725.0, Some(3800.0))]))).join("\n");
    assert!(pedido.contains("de [02:05] a [12:05]"));
    // Depois da primeira hora, os minutos continuam a contar, como na transcrição.
    assert!(pedido.contains("[62:05]"));
    assert!(pedido.contains("🤔"));
    assert!(pedido.contains("o aluno marcou que não estava a perceber nestes bocados: de [02:05] a [12:05]; de [62:05] a [63:20]."));
}

#[test]
fn os_bocados_vao_por_ordem_e_um_aberto_diz_a_partir_de_quando() {
    let pedido = textos(&conteudo(&com_marcas(&[(900.0, None), (60.0, Some(90.0))]))).join("\n");
    assert!(pedido.contains("nestes bocados: de [01:00] a [01:30]; a partir de [15:00]."));
}

#[test]
fn sem_marcas_o_pedido_nao_fala_disso() {
    assert!(!textos(&conteudo(&com_marcas(&[]))).join("\n").contains("🤔"));
}

// ---------------------------------------------------------------------------
// Capturas que cabem (MelhoriasApontamentosTests)
// ---------------------------------------------------------------------------

fn cem_capturas() -> Vec<SlideComImagem> {
    (0..100).map(|i| captura(&format!("{i}.jpg"), i as f64, &[0u8; 10])).collect()
}

#[test]
fn capturas_espalhadas_ate_ao_limite() {
    let capturas = cem_capturas();
    let quarenta = capturas_que_cabem(&capturas, 10_000, 40);
    assert_eq!(quarenta.len(), 40);
    assert_eq!(quarenta.first().unwrap().slide.ficheiro, "0.jpg");
    assert_eq!(quarenta.last().unwrap().slide.ficheiro, "99.jpg");
    let mut nomes: Vec<&str> = quarenta.iter().map(|s| s.slide.ficheiro.as_str()).collect();
    nomes.dedup();
    assert_eq!(nomes.len(), 40);
    assert_eq!(capturas_que_cabem(&capturas, 50, 40).len(), 5);
    assert!(capturas_que_cabem(&capturas, 5, 40).is_empty());
    assert!(capturas_que_cabem(&capturas, 0, 40).is_empty());
    assert_eq!(capturas_que_cabem(&capturas[..7], 10_000, 40).len(), 7);
    // Uma só: a primeira.
    assert_eq!(capturas_que_cabem(&capturas, 10, 40).iter().map(|s| s.slide.ficheiro.as_str()).collect::<Vec<_>>(), vec!["0.jpg"]);
    // Sem limite de quantas, quando não há PDFs.
    assert_eq!(capturas_que_cabem(&capturas, 10_000, usize::MAX).len(), 100);
}

// ---------------------------------------------------------------------------
// Carregar a aula do disco
// ---------------------------------------------------------------------------

#[test]
fn carregar_a_aula_le_os_materiais_a_ficha_e_o_glossario() {
    let p = Pasta::nova();
    let (aula, _) = aula_em_disco(&p);
    let origem = p.caminho("origem/Custos.csv");
    escrever(&origem, "Mesa;120");
    nucleo::materiais::juntar(&[origem], &aula.pasta).unwrap();
    fs::write(p.caminho("Gestão/sobre.md"), "# Sobre a cadeira\n- Exame: 60 %\n").unwrap();
    fs::write(p.caminho("Gestão/cadeira.json"), r#"{"glossario":"coste = custo"}"#).unwrap();
    let (aula, cadeira) = recarregar(&p);

    let c = ContextoAula::carregar(&aula, &cadeira, transcricao(&[(0.0, 5.0, "Hola", None)]), &PdfFalso::default());
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    assert_eq!(c.cadeira, "Gestão");
    assert_eq!(c.titulo, "Aula 1");
    assert_eq!(c.glossario, "coste = custo");
    assert_eq!(c.ficha_cadeira.as_deref(), Some("# Sobre a cadeira\n- Exame: 60 %\n"));
    assert!(c.materiais_professor.iter().any(|b| matches!(b, Bloco::Texto(s) if s.contains("Mesa;120"))));
    let pedido = textos(&conteudo(&c));
    assert!(pedido.iter().any(|s| s.contains("Custos.csv") && s.contains("Mesa;120")));
    assert!(pedido.iter().any(|s| s.contains("- Exame: 60 %")));
}

#[test]
fn carregar_junta_os_pdfs_pelo_numero_com_o_nome_e_as_paginas() {
    let p = Pasta::nova();
    let (aula, _) = aula_em_disco(&p);
    fs::write(aula.pasta.join("slides-professor-10.pdf"), b"%PDF-dez").unwrap();
    fs::write(aula.pasta.join("slides-professor.pdf"), b"%PDF-um").unwrap();
    fs::write(aula.pasta.join("slides-professor-2.pdf"), b"%PDF-dois").unwrap();
    // Os nomes originais estão no aula.json.
    let aula_json = fs::read_to_string(aula.pasta.join("aula.json")).unwrap();
    let aula_json = aula_json.replacen("{", r#"{"nomesPDFs":{"slides-professor-2.pdf":"Tema 2.pdf"},"#, 1);
    fs::write(aula.pasta.join("aula.json"), aula_json).unwrap();
    let (aula, cadeira) = recarregar(&p);

    let mut motor = PdfFalso::default();
    motor.paginas.insert("slides-professor.pdf".into(), Ok(36));
    motor.paginas.insert("slides-professor-2.pdf".into(), Err("PDF cifrado".into()));
    motor.paginas.insert("slides-professor-10.pdf".into(), Ok(2));
    let c = ContextoAula::carregar(&aula, &cadeira, transcricao(&[(0.0, 5.0, "Hola", None)]), &motor);

    assert_eq!(c.avisos.len(), 1, "{:?}", c.avisos);
    assert!(c.avisos[0].contains("Tema 2") && c.avisos[0].contains("PDF cifrado") && c.avisos[0].contains("páginas"), "{:?}", c.avisos);
    let numeros: Vec<u32> = c.pdfs_professor.iter().map(|p| p.pdf.numero).collect();
    assert_eq!(numeros, vec![1, 2, 10]);
    assert_eq!(c.pdfs_professor[1].pdf.nome.as_deref(), Some("Tema 2.pdf"));
    assert_eq!(c.pdfs_professor[0].paginas, Some(36));
    assert_eq!(c.pdfs_professor[1].paginas, None, "sem se conseguir contar, o pedido não diz quantas são");
    let linhas = textos(&conteudo(&c));
    assert!(linhas.contains(&"PDF 1 (36 páginas):".to_string()));
    assert!(linhas.contains(&"PDF 2 \"Tema 2\":".to_string()));
    assert!(linhas.contains(&"PDF 10 (2 páginas):".to_string()));
    let pdfs = conteudo(&c).iter().filter(|b| matches!(b, Bloco::Pdf { .. })).count();
    assert_eq!(pdfs, 3);
    assert!(json(&conteudo(&c)).contains("JVBERi11bQ=="), "o PDF 1 vai em base64");
}

#[test]
fn carregar_as_capturas_e_encolhe_as_que_nao_cabem_com_os_pdfs() {
    let p = Pasta::nova();
    let (aula, _) = aula_em_disco(&p);
    let slides: Vec<Slide> = (0..3).map(|i| slide(&format!("slide_0{i}.jpg"), i as f64)).collect();
    fs::create_dir_all(aula.pasta.join("slides")).unwrap();
    for s in &slides {
        fs::write(aula.pasta.join("slides").join(&s.ficheiro), vec![7u8; 100]).unwrap();
    }
    nucleo::disco::gravar(&aula.pasta.join("slides.json"), &nucleo::disco::Documento::novo(slides)).unwrap();
    let (aula, cadeira) = recarregar(&p);

    let c = ContextoAula::carregar(&aula, &cadeira, transcricao(&[(0.0, 5.0, "Hola", None)]), &PdfFalso::default());
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    assert_eq!(c.slides.len(), 3);
    assert_eq!(c.slides[0].slide.ficheiro, "slide_00.jpg");
    assert_eq!(c.slides[0].bytes, 100);

    // Com um PDF quase no limite dos 24 MB, só cabem as capturas que sobram.
    let grande = fs::File::create(aula.pasta.join("slides-professor.pdf")).unwrap();
    grande.set_len(24 * 1024 * 1024 - 150).unwrap();
    drop(grande);
    let (aula, cadeira) = recarregar(&p);
    let mut motor = PdfFalso::default();
    motor.paginas.insert("slides-professor.pdf".into(), Ok(5));
    let c = ContextoAula::carregar(&aula, &cadeira, transcricao(&[(0.0, 5.0, "Hola", None)]), &motor);
    assert_eq!(c.pdfs_professor.len(), 1);
    assert_eq!(c.slides.len(), 1, "sobram 150 bytes: cabe uma captura de 100");
}

#[test]
fn o_que_existe_e_nao_se_le_fica_de_fora_mas_com_aviso() {
    let p = Pasta::nova();
    let (aula, _) = aula_em_disco(&p);
    // Um PDF que é uma pasta (não se lê), uma ficha que é uma pasta e um `slides.json` estragado.
    fs::create_dir_all(aula.pasta.join("slides-professor-3.pdf")).unwrap();
    fs::create_dir_all(p.caminho("Gestão/sobre.md")).unwrap();
    fs::write(aula.pasta.join("slides.json"), "isto não é json").unwrap();
    fs::write(aula.pasta.join("slides-professor.pdf"), b"%PDF-bom").unwrap();
    let (aula, cadeira) = recarregar(&p);
    let mut motor = PdfFalso::default();
    motor.paginas.insert("slides-professor.pdf".into(), Ok(1));

    let c = ContextoAula::carregar(&aula, &cadeira, transcricao(&[(0.0, 5.0, "Hola", None)]), &motor);

    assert_eq!(c.pdfs_professor.len(), 1, "o PDF bom entra");
    assert!(c.slides.is_empty());
    assert!(c.ficha_cadeira.is_none());
    assert_eq!(c.avisos.len(), 3, "{:#?}", c.avisos);
    assert!(c.avisos.iter().any(|a| a.contains("slides-professor-3.pdf") && a.contains("PDF")), "{:#?}", c.avisos);
    assert!(c.avisos.iter().any(|a| a.contains("sobre.md") && a.contains("ficha")), "{:#?}", c.avisos);
    assert!(c.avisos.iter().any(|a| a.contains("slides.json") && a.contains("capturas")), "{:#?}", c.avisos);
}

#[cfg(unix)]
#[test]
fn um_material_que_nao_se_le_vai_com_aviso_e_o_pedido_diz_ao_claude_ao_claude() {
    let p = Pasta::nova();
    let (aula, _) = aula_em_disco(&p);
    escrever(&aula.pasta.join("materiais/Notas.csv"), "a;b");
    escrever(&aula.pasta.join("materiais/Bom.csv"), "c;d");
    let Some(_sem_acesso) = SemAcesso::tirar(&aula.pasta.join("materiais/Notas.csv")) else { return };
    let (aula, cadeira) = recarregar(&p);

    let c = ContextoAula::carregar(&aula, &cadeira, transcricao(&[(0.0, 5.0, "Hola", None)]), &PdfFalso::default());

    assert_eq!(c.avisos.len(), 1, "{:#?}", c.avisos);
    assert!(c.avisos[0].contains("Notas.csv") && c.avisos[0].contains("material"));
    let t = textos(&c.materiais_professor);
    assert!(t.contains(&"Ficheiro \"Notas.csv\": não foi possível lê-lo.".to_string()));
    assert!(t.iter().any(|s| s.contains("c;d")));
}

#[test]
fn nomes_de_pdf_e_slides_vazios_nao_dao_avisos() {
    let p = Pasta::nova();
    let (aula, cadeira) = aula_em_disco(&p);
    let c = ContextoAula::carregar(&aula, &cadeira, transcricao(&[(0.0, 5.0, "Hola", None)]), &PdfFalso::default());
    assert!(c.avisos.is_empty());
    assert!(c.pdfs_professor.is_empty() && c.slides.is_empty() && c.materiais_professor.is_empty() && c.ficha_cadeira.is_none());
    assert!(c.nao_percebi.is_empty());
}

#[test]
fn carregar_leva_as_marcas_de_nao_percebi_da_aula() {
    let p = Pasta::nova();
    let (aula, _) = aula_em_disco(&p);
    let aula_json = fs::read_to_string(aula.pasta.join("aula.json")).unwrap();
    let aula_json = aula_json.replacen("{", r#"{"naoPercebi":[{"inicio":3,"fim":6},{"inicio":9}],"#, 1);
    fs::write(aula.pasta.join("aula.json"), aula_json).unwrap();
    let (aula, cadeira) = recarregar(&p);
    let c = ContextoAula::carregar(&aula, &cadeira, transcricao(&[(0.0, 5.0, "Hola", None)]), &PdfFalso::default());
    assert_eq!(c.nao_percebi.iter().map(|m| (m.inicio, m.fim)).collect::<Vec<_>>(), vec![(3.0, Some(6.0)), (9.0, None)]);
}
