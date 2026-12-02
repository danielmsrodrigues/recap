//! Os slides nos apontamentos (marcas, imagens das páginas dos PDFs) e o título das aulas.

mod comum;

use comum::*;
use nucleo::modelos::{Extra, Slide};
use nucleo::pdfs::{pdfs_professor, PdfProfessor};
use nucleo::slides::{apagar_paginas, garantir_paginas, garantir_paginas_de_todos, imagens, nome_pagina, resolver, PaginasPdf, Referencia};
use nucleo::titulo::{proximo, separar, tema, titulo, trocar_cabecalho};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

fn captura(ficheiro: &str, inicio: f64) -> Slide {
    Slide { ficheiro: ficheiro.to_string(), inicio, fim: inicio + 1.0, reaparicoes: vec![], extra: Extra::new() }
}

// ---------------------------------------------------------------------------
// Marcas
// ---------------------------------------------------------------------------

#[test]
fn troca_marcas_pelos_ficheiros() {
    let md = "## Classes [18:25]\n\n![Slide 6 — Clases de empresa](slide:1/6)\n\nTexto.\n![Slide 99](slide:1/99)\nFim.";
    let imgs = imagens(&HashMap::from([(1, 36)]), &[]);
    let r = resolver(md, &imgs);
    assert!(r.contains("![Slide 6 — Clases de empresa](slides-pdf/pagina-06.jpg)\n"));
    // Um slide que não existe sai, com a sua linha.
    assert!(!r.contains("99"));
    assert!(r.ends_with("Texto.\nFim."));
}

#[test]
fn uma_pagina_do_segundo_pdf_vai_para_a_pasta_dele() {
    let imgs = imagens(&HashMap::from([(2, 10)]), &[]);
    assert_eq!(resolver("![Slide 7 — x](slide:2/7)", &imgs), "![Slide 7 — x](slides-pdf-2/pagina-07.jpg)");
}

#[test]
fn capturas_pela_ordem() {
    let capturas = [captura("slide_01_00-00.jpg", 0.0), captura("slide_02_24-26.jpg", 1.0)];
    let imgs = imagens(&HashMap::new(), &capturas);
    assert_eq!(resolver("![Slide 2](slide:2)", &imgs), "![Slide 2](slides/slide_02_24-26.jpg)");
}

#[test]
fn varios_pdfs_e_capturas_sem_ambiguidade() {
    let imgs = imagens(&HashMap::from([(1, 10), (3, 5)]), &[captura("slide_01_00-00.jpg", 0.0)]);
    let md = "![a](slide:1/7)\n![b](slide: 3 / 5)\n![c](slide:1)\n![d](slide:2/1)\n![e](slide:3/6)\nFim.";
    assert_eq!(
        resolver(md, &imgs),
        "![a](slides-pdf/pagina-07.jpg)\n![b](slides-pdf-3/pagina-05.jpg)\n![c](slides/slide_01_00-00.jpg)\nFim."
    );
}

#[test]
fn a_marca_no_meio_da_linha_e_o_texto_em_volta_ficam() {
    let imgs = imagens(&HashMap::from([(1, 3)]), &[]);
    // A marca leva consigo os espaços e a quebra de linha que a seguem, e nada mais.
    assert_eq!(resolver("antes ![a](slide:1/2)  \t\ndepois", &imgs), "antes ![a](slides-pdf/pagina-02.jpg)\ndepois");
    assert_eq!(resolver("antes ![a](slide:1/9) depois", &imgs), "antes depois");
    // A legenda não atravessa linhas; o que não é marca não se toca.
    assert_eq!(resolver("![a\nb](slide:1/1)", &imgs), "![a\nb](slide:1/1)");
    assert_eq!(resolver("![a](slide:um)", &imgs), "![a](slide:um)");
    assert_eq!(resolver("![a](slides/x.jpg) e [b](slide:1/1)", &imgs), "![a](slides/x.jpg) e [b](slide:1/1)");
    assert_eq!(resolver("![](slide:1/1)", &imgs), "![](slides-pdf/pagina-01.jpg)");
    // Números enormes não rebentam: simplesmente não existem.
    assert_eq!(resolver("![a](slide:99999999999999999999/1)\nx", &imgs), "x");
}

#[test]
fn as_imagens_das_paginas_levam_o_numero_com_dois_digitos() {
    assert_eq!(nome_pagina(7), "pagina-07.jpg");
    assert_eq!(nome_pagina(123), "pagina-123.jpg");
    let r = Referencia { pdf: Some(2), numero: 7 };
    assert_eq!(imagens(&HashMap::from([(2, 7)]), &[]).get(&r).map(String::as_str), Some("slides-pdf-2/pagina-07.jpg"));
}

// ---------------------------------------------------------------------------
// PDFs do professor
// ---------------------------------------------------------------------------

#[test]
fn numero_pelo_nome_do_ficheiro() {
    assert_eq!(PdfProfessor::numero_do_ficheiro("slides-professor.pdf"), Some(1));
    assert_eq!(PdfProfessor::numero_do_ficheiro("slides-professor-12.pdf"), Some(12));
    assert_eq!(PdfProfessor::numero_do_ficheiro("slides-professor-02.pdf"), None);
    assert_eq!(PdfProfessor::numero_do_ficheiro("slides-professor-1.pdf"), None);
    assert_eq!(PdfProfessor::numero_do_ficheiro("apontamentos.pdf"), None);
    let doze = PdfProfessor { numero: 12, nome: None };
    assert_eq!(doze.ficheiro(), "slides-professor-12.pdf");
    assert_eq!(doze.pasta_paginas(), "slides-pdf-12");
    assert_eq!(PdfProfessor { numero: 1, nome: None }.ficheiro(), "slides-professor.pdf");
    assert_eq!(PdfProfessor { numero: 1, nome: None }.pasta_paginas(), "slides-pdf");
}

#[test]
fn o_titulo_e_o_nome_original_sem_a_extensao() {
    assert_eq!(PdfProfessor { numero: 3, nome: None }.titulo(), "PDF 3");
    assert_eq!(PdfProfessor { numero: 3, nome: Some(String::new()) }.titulo(), "PDF 3");
    assert_eq!(PdfProfessor { numero: 3, nome: Some("Tema 3.pdf".into()) }.titulo(), "Tema 3");
    assert_eq!(PdfProfessor { numero: 3, nome: Some("Tema 3.1.PDF".into()) }.titulo(), "Tema 3.1");
    assert_eq!(PdfProfessor { numero: 3, nome: Some("Tema 3".into()) }.titulo(), "Tema 3");
}

#[test]
fn lista_os_pdfs_por_numero_com_os_nomes_do_aula_json() {
    let p = Pasta::nova();
    for f in ["slides-professor-10.pdf", "slides-professor.pdf", "slides-professor-2.pdf", "apontamentos.pdf", "slides-professor-02.pdf"] {
        escrever(&p.caminho(f), "x");
    }
    let nomes = BTreeMap::from([("slides-professor-2.pdf".to_string(), "Tema 2.pdf".to_string())]);
    let pdfs = pdfs_professor(&p.0, &nomes).unwrap();
    assert_eq!(pdfs.iter().map(|p| p.numero).collect::<Vec<_>>(), vec![1, 2, 10]);
    assert_eq!(pdfs[1].titulo(), "Tema 2");
    assert_eq!(pdfs[0].titulo(), "PDF 1");
    assert!(pdfs_professor(&p.caminho("nao-existe"), &nomes).unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// Imagens das páginas
// ---------------------------------------------------------------------------

/// Gera uma imagem por página, regista os pedidos e falha nas páginas que se lhe disser.
struct Motor {
    paginas: Result<u32, String>,
    falha_na: Option<u32>,
    pedidos: RefCell<Vec<(u32, u32)>>,
}

impl Motor {
    fn com(paginas: u32) -> Motor {
        Motor { paginas: Ok(paginas), falha_na: None, pedidos: RefCell::new(vec![]) }
    }
}

impl PaginasPdf for Motor {
    fn paginas(&self, _: &Path) -> Result<u32, String> {
        self.paginas.clone()
    }
    fn imagem(&self, _: &Path, pagina: u32, largura: u32) -> Result<Vec<u8>, String> {
        self.pedidos.borrow_mut().push((pagina, largura));
        if self.falha_na == Some(pagina) {
            return Err("não se desenhou".into());
        }
        Ok(format!("pagina {pagina}").into_bytes())
    }
}

fn aula_com_pdf(p: &Pasta, numero: u32) -> PdfProfessor {
    let pdf = PdfProfessor { numero, nome: None };
    escrever(&p.caminho(&pdf.ficheiro()), "%PDF");
    pdf
}

#[test]
fn cria_uma_imagem_por_pagina_a_1600_de_largura() {
    let p = Pasta::nova();
    let pdf = aula_com_pdf(&p, 1);
    let motor = Motor::com(3);
    assert_eq!(garantir_paginas(&pdf, &p.0, &motor).unwrap().total, 3);
    assert_eq!(*motor.pedidos.borrow(), vec![(1, 1600), (2, 1600), (3, 1600)]);
    assert_eq!(fs::read(p.caminho("slides-pdf/pagina-03.jpg")).unwrap(), b"pagina 3");
    assert_eq!(nomes_na_pasta(&p.caminho("slides-pdf")), vec!["pagina-01.jpg", "pagina-02.jpg", "pagina-03.jpg"]);
}

#[test]
fn se_ja_existem_todas_nao_volta_a_desenhar() {
    let p = Pasta::nova();
    let pdf = aula_com_pdf(&p, 2);
    assert_eq!(garantir_paginas(&pdf, &p.0, &Motor::com(2)).unwrap().total, 2);
    let motor = Motor::com(2);
    assert_eq!(garantir_paginas(&pdf, &p.0, &motor).unwrap().total, 2);
    assert!(motor.pedidos.borrow().is_empty());
    assert!(p.caminho("slides-pdf-2/pagina-02.jpg").exists());
}

#[test]
fn so_refaz_as_que_faltam() {
    let p = Pasta::nova();
    let pdf = aula_com_pdf(&p, 1);
    garantir_paginas(&pdf, &p.0, &Motor::com(3)).unwrap();
    fs::remove_file(p.caminho("slides-pdf/pagina-02.jpg")).unwrap();
    let motor = Motor::com(3);
    assert_eq!(garantir_paginas(&pdf, &p.0, &motor).unwrap().total, 3);
    assert_eq!(*motor.pedidos.borrow(), vec![(2, 1600)]);
}

#[test]
fn uma_pagina_que_falha_fica_de_fora_e_as_outras_ficam() {
    let p = Pasta::nova();
    let pdf = aula_com_pdf(&p, 1);
    let motor = Motor { paginas: Ok(3), falha_na: Some(2), pedidos: RefCell::new(vec![]) };
    let r = garantir_paginas(&pdf, &p.0, &motor).unwrap();
    assert_eq!((r.total, r.em_falta.clone()), (3, vec![2]));
    assert_eq!(r.avisos.len(), 1);
    assert!(r.avisos[0].contains("página 2") && r.avisos[0].contains("não se desenhou"), "{:?}", r.avisos);
    assert_eq!(nomes_na_pasta(&p.caminho("slides-pdf")), vec!["pagina-01.jpg", "pagina-03.jpg"], "sem temporários");
    // Um PDF que não abre: erro com o nome do PDF.
    let cifrado = Motor { paginas: Err("cifrado".into()), falha_na: None, pedidos: RefCell::new(vec![]) };
    let erro = garantir_paginas(&PdfProfessor { numero: 1, nome: Some("Tema 1.pdf".into()) }, &p.0, &cifrado).unwrap_err();
    assert!(erro.contains("Tema 1") && erro.contains("cifrado"), "{erro}");
}

#[test]
fn as_marcas_para_paginas_que_faltam_saem_e_as_outras_ficam() {
    let p = Pasta::nova();
    aula_com_pdf(&p, 1);
    let motor = Motor { paginas: Ok(3), falha_na: Some(2), pedidos: RefCell::new(vec![]) };
    let feito = garantir_paginas_de_todos(&p.0, &BTreeMap::new(), &motor);
    assert_eq!(feito.paginas, HashMap::from([(1, 3)]));
    assert_eq!(feito.avisos.len(), 1);
    let imgs = feito.imagens(&[]);
    let md = "a ![1](slide:1/1)\nb ![2](slide:1/2)\nc ![3](slide:1/3)\nfim";
    assert_eq!(resolver(md, &imgs), "a ![1](slides-pdf/pagina-01.jpg)\nb c ![3](slides-pdf/pagina-03.jpg)\nfim");
}

#[test]
fn as_paginas_de_todos_os_pdfs_e_uma_pagina_que_falha_so_fica_sem_imagem() {
    let p = Pasta::nova();
    aula_com_pdf(&p, 1);
    aula_com_pdf(&p, 3);
    // O PDF 1 desenha-se; no 3 falha a segunda página.
    struct Misto;
    impl PaginasPdf for Misto {
        fn paginas(&self, pdf: &Path) -> Result<u32, String> {
            Ok(if pdf.ends_with("slides-professor.pdf") { 2 } else { 4 })
        }
        fn imagem(&self, pdf: &Path, pagina: u32, _: u32) -> Result<Vec<u8>, String> {
            if pdf.ends_with("slides-professor-3.pdf") && pagina == 2 {
                Err("falhou".into())
            } else {
                Ok(vec![1])
            }
        }
    }
    let mapa = garantir_paginas_de_todos(&p.0, &BTreeMap::new(), &Misto);
    assert_eq!(mapa.paginas, HashMap::from([(1, 2), (3, 4)]));
    assert_eq!(mapa.avisos.len(), 1);
    assert!(mapa.avisos[0].contains("PDF 3") && mapa.avisos[0].contains("página 2"), "{:?}", mapa.avisos);
    // O que se fez fica, e as páginas boas do que falhou não atrapalham.
    assert!(p.caminho("slides-pdf/pagina-02.jpg").exists());
}

#[test]
fn apagar_as_paginas_de_um_pdf_tira_so_a_pasta_dele() {
    let p = Pasta::nova();
    escrever(&p.caminho("slides-pdf-2/pagina-01.jpg"), "x");
    escrever(&p.caminho("slides-pdf/pagina-01.jpg"), "x");
    apagar_paginas(&PdfProfessor { numero: 2, nome: None }, &p.0).unwrap();
    assert!(!p.caminho("slides-pdf-2").exists());
    assert!(p.caminho("slides-pdf/pagina-01.jpg").exists());
    apagar_paginas(&PdfProfessor { numero: 2, nome: None }, &p.0).unwrap(); // já não existe: não falha
}

// ---------------------------------------------------------------------------
// Título das aulas (TituloAulaTests)
// ---------------------------------------------------------------------------

#[test]
fn tema_do_cabecalho() {
    assert_eq!(tema("# O que é uma empresa e como se classifica\n\n## Resumo").as_deref(), Some("O que é uma empresa e como se classifica"));
    assert_eq!(tema("# Fundamentos de Empresas — Aula 1: o que é uma empresa\n").as_deref(), Some("O que é uma empresa"));
    assert_eq!(tema("Sem título\n# Depois"), None);
    assert_eq!(tema("# Aula 3"), None);
    assert_eq!(tema("# clase 2 — Matrices").as_deref(), Some("Matrices"));
    assert_eq!(tema("# Lecture 3 · Matrices").as_deref(), Some("Matrices"));
    assert_eq!(tema("# Classes of firms").as_deref(), Some("Classes of firms"));
    // O prefixo mais comprido que dá certo ganha (como o `.*` do Swift), e o fim da linha também fecha a expressão.
    assert_eq!(tema("# Gestión - Sesión 4 - Costes").as_deref(), Some("Costes"));
    assert_eq!(tema("# Sesión 4 - Sesión 5 - Costes").as_deref(), Some("Costes"));
    assert_eq!(tema("# SESION 4: Costes").as_deref(), Some("Costes"));
    // "Sessão" (com o «ã») não está na lista do Swift.
    assert_eq!(tema("# Sessão 4 - Custos").as_deref(), Some("Sessão 4 - Custos"));
    assert_eq!(tema("# Gestão — Lição 12").as_deref(), None);
    assert_eq!(tema("# Aula 12: custos. ").as_deref(), Some("Custos"));
    // Um número colado ao tema não é número de aula.
    assert_eq!(tema("# Aula 12x").as_deref(), Some("Aula 12x"));
    assert_eq!(tema("#  ótica geométrica.").as_deref(), Some("Ótica geométrica"));
    assert_eq!(tema("# \n"), None);
    assert_eq!(tema(""), None);
}

#[test]
fn numero_do_titulo_em_qualquer_lingua() {
    assert_eq!(separar("Aula 1 · Conceito de empresa"), Some((1, "Conceito de empresa".to_string())));
    assert_eq!(separar("Clase 2 · Formas jurídicas · fiscalidad"), Some((2, "Formas jurídicas · fiscalidad".to_string())));
    assert_eq!(separar("Lecture 10 · Strategy"), Some((10, "Strategy".to_string())));
    assert_eq!(separar("Revisões para o exame"), None);
    assert_eq!(separar("Aula prática · Matrizes"), None);
    assert_eq!(titulo(3, "Matrices", "Lecture"), "Lecture 3 · Matrices");
    assert_eq!(titulo(3, "Matrizes", "Aula"), "Aula 3 · Matrizes");
}

#[test]
fn troca_so_o_primeiro_cabecalho() {
    let md = "# Tema\n\n## Resumo\n# Outro";
    assert_eq!(trocar_cabecalho(md, "Aula 2 · Tema"), "# Aula 2 · Tema\n\n## Resumo\n# Outro");
    assert_eq!(trocar_cabecalho("Sem título\n\n# Depois\nx", "Novo"), "Sem título\n\n# Novo\nx");
    assert_eq!(trocar_cabecalho("## Só secções", "Novo"), "## Só secções");
    assert_eq!(trocar_cabecalho("#Colado\n# Certo", "Novo"), "#Colado\n# Novo");
}

#[test]
fn a_aula_nova_leva_o_numero_a_seguir() {
    assert_eq!(proximo::<&str>(&[]), "Aula 1");
    assert_eq!(proximo(&["Aula 3 · A", "Aula 1 · B"]), "Aula 4");
    // Sem números nos títulos, conta as aulas.
    assert_eq!(proximo(&["Revisões", "Prática"]), "Aula 3");
    // Mais aulas do que o maior número.
    assert_eq!(proximo(&["Aula 1 · A", "Extra", "Outra"]), "Aula 4");
}
