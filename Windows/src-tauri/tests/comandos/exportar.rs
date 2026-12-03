//! Guardar os apontamentos noutro sítio: o Markdown com as imagens, e o PDF (aqui sem browser: só o que se faz com ele).

use super::*;
use recap_lib::exportar::imagens_usadas;

const PDF: &[u8] = b"%PDF-1.4 a fingir";

struct Aula {
    b: Banco,
    pasta: String,
    fora: PathBuf,
}

fn aula(notas: &str) -> Aula {
    let b = banco();
    let a = b.aula("Cálculo", "2026-10-01_Derivadas", "Aula 4: Derivadas", dia(2026, 10, 1));
    escrever(&a.join("apontamentos.md"), notas);
    escrever(&a.join("slides-pdf/pagina-07.jpg"), "imagem 7");
    escrever(&a.join("slides/uma captura.png"), "captura");
    escrever(&a.join("slides-pdf/pagina-08.jpg"), "imagem 8");
    let fora = b.pasta.caminho("Fora");
    fs::create_dir_all(&fora).unwrap();
    Aula { pasta: s(&a), b, fora }
}

impl Aula {
    fn destino(&self, nome: &str) -> String {
        self.b.app.escolhido(&self.pasta, nome.ends_with(".pdf"), self.fora.join(nome)).unwrap().id
    }
    fn ler(&self, nome: &str) -> String {
        fs::read_to_string(self.fora.join(nome)).unwrap()
    }
}

#[test]
fn encontra_as_imagens_dos_apontamentos_e_so_elas() {
    let md = "![a](slides/a.png) ![b](<slides/b c.png> \"t\") ![c](x(1).png 'título') [link](l.png)\n<img alt=\"x\" src=\"d.png\"> ![](https://x/y.png)\n```\n![não](e.png)\n```\n![$a[0]$ q](f%20g.png)\n";
    let vistas: Vec<&str> = imagens_usadas(md).into_iter().map(|r| &md[r]).collect();
    assert_eq!(vistas, ["slides/a.png", "<slides/b c.png>", "x(1).png", "d.png", "https://x/y.png", "f%20g.png"]);
}

#[test]
fn o_markdown_sem_imagens_e_uma_copia_exata() {
    let a = aula("# Derivadas\r\n\r\nTexto.\n");
    assert_eq!(a.b.app.nome_para_exportar(&a.pasta, false).unwrap(), "Aula 4- Derivadas.md");
    a.b.app.exportar_markdown(&a.destino("x.md")).unwrap();
    assert_eq!(a.ler("x.md"), "# Derivadas\r\n\r\nTexto.\n");
    assert_eq!(nomes_na_pasta(&a.fora), ["x.md"]);
}

#[test]
fn com_imagens_vao_numa_pasta_ao_lado_e_o_texto_aponta_para_la() {
    let a = aula("![Slide 7](slides-pdf/pagina-07.jpg)\n\n![c](<slides/uma captura.png>) ![não há](slides/outra.png) ![fora](../../segredo.png)\n");
    escrever(&a.b.raiz.join("segredo.png"), "segredo");
    a.b.app.exportar_markdown(&a.destino("Aula 4.md")).unwrap();
    assert_eq!(
        a.ler("Aula 4.md"),
        "![Slide 7](<Aula 4 - imagens/slides-pdf/pagina-07.jpg>)\n\n![c](<Aula 4 - imagens/slides/uma captura.png>) ![não há](slides/outra.png) ![fora](../../segredo.png)\n"
    );
    assert_eq!(a.ler("Aula 4 - imagens/slides-pdf/pagina-07.jpg"), "imagem 7");
    assert_eq!(a.ler("Aula 4 - imagens/slides/uma captura.png"), "captura");
    // Só as que se usam.
    assert_eq!(nomes_na_pasta(&a.fora.join("Aula 4 - imagens/slides-pdf")), ["pagina-07.jpg"]);

    // Guardar por cima (a janela do sistema já perguntou) usa a mesma pasta.
    a.b.app.exportar_markdown(&a.destino("Aula 4.md")).unwrap();
    assert_eq!(nomes_na_pasta(&a.fora), ["Aula 4 - imagens", "Aula 4.md"]);
    // Uma pasta com esse nome que já lá estava e não é desta exportação não se toca.
    escrever(&a.fora.join("Outra - imagens/slides-pdf/pagina-07.jpg"), "de outra pessoa");
    a.b.app.exportar_markdown(&a.destino("Outra.md")).unwrap();
    assert_eq!(a.ler("Outra - imagens/slides-pdf/pagina-07.jpg"), "de outra pessoa");
    assert!(a.ler("Outra.md").contains("<Outra - imagens (2)/slides-pdf/pagina-07.jpg>"));
}

#[test]
fn nunca_se_exporta_para_dentro_da_pasta_das_aulas() {
    let a = aula("x");
    let app = &a.b.app;
    let dentro = Path::new(&a.pasta).join("apontamentos.md");
    assert_eq!(app.escolhido(&a.pasta, false, dentro.clone()).unwrap_err().codigo, "exportar");
    assert_eq!(app.escolhido(&a.pasta, true, a.b.raiz.join("x.pdf")).unwrap_err().codigo, "exportar");
    assert_eq!(fs::read_to_string(dentro).unwrap(), "x");
    // Sem a extensão certa, "Abrir" podia correr outra coisa; e sobre esse nome ninguém perguntou se era para substituir.
    assert_eq!(app.escolhido(&a.pasta, true, a.fora.join("x.exe")).unwrap().nome, "x.exe.pdf");
    escrever(&a.fora.join("y.pdf"), "outro");
    assert_eq!(app.escolhido(&a.pasta, true, a.fora.join("y")).unwrap_err().codigo, "exportar");
}

#[test]
fn o_pdf_guarda_se_inteiro_ou_nao_se_guarda() {
    let a = aula("# Derivadas\n");
    let app = &a.b.app;
    escrever(&a.fora.join("x.pdf"), "o de antes");
    let id = a.destino("x.pdf");
    // Falhou, ou não é um PDF: fica o de antes, e nada a meio.
    let e = app.exportar_pdf(&id, &|_, _| Err("a página não respondeu".into())).unwrap_err();
    assert!(e.codigo == "exportar" && e.mensagem.contains("a página não respondeu"), "{e:?}");
    assert!(app.exportar_pdf(&id, &|_, _| Ok(b"isto nao e".to_vec())).is_err());
    assert_eq!((a.ler("x.pdf"), nomes_na_pasta(&a.fora).len()), ("o de antes".into(), 1));
    assert_eq!(app.abrir_exportado(&id, false).unwrap_err().codigo, "exportar", "ainda não há nada para abrir");

    let visto = Mutex::new(String::new());
    app.exportar_pdf(&id, &|md, base| {
        *visto.lock().unwrap() = format!("{md}|{base}");
        let imagens = base.trim_start_matches("recap-aula://").trim_end_matches('/');
        assert!(app.pasta_mostrada(imagens).is_some());
        Ok(PDF.to_vec())
    })
    .unwrap();
    assert!(visto.lock().unwrap().starts_with("# Derivadas\n|recap-aula://"));
    assert_eq!(fs::read(a.fora.join("x.pdf")).unwrap(), PDF);
    // Como no Mac, fica também o da aula, que o iPhone partilha.
    assert_eq!(fs::read(Path::new(&a.pasta).join("apontamentos.pdf")).unwrap(), PDF);

    app.abrir_exportado(&id, false).unwrap();
    app.abrir_exportado(&id, true).unwrap();
    let f = a.fora.join("x.pdf");
    assert_eq!(*a.b.sistema.ficheiros.lock().unwrap(), [(f.clone(), Abrir::NaApp), (f, Abrir::NaPasta)]);
}

#[test]
fn se_os_apontamentos_mudam_enquanto_se_faz_o_pdf_o_da_aula_nao_fica_desatualizado() {
    let a = aula("# Antes\n");
    let notas = Path::new(&a.pasta).join("apontamentos.md");
    a.b.app.exportar_pdf(&a.destino("x.pdf"), &|_, _| {
        escrever(&notas, "# Depois\n");
        Ok(PDF.to_vec())
    })
    .unwrap();
    assert!(a.fora.join("x.pdf").exists());
    assert!(!Path::new(&a.pasta).join("apontamentos.pdf").exists());
}

#[test]
fn um_pdf_de_cada_vez_e_so_com_apontamentos() {
    let a = aula("x");
    let id = a.destino("x.pdf");
    let app = a.b.app.clone();
    app.exportar_pdf(&id, &|_, _| {
        assert_eq!(app.exportar_pdf(&id, &|_, _| Ok(PDF.to_vec())).unwrap_err().codigo, "exportar");
        Ok(PDF.to_vec())
    })
    .unwrap();
    fs::remove_file(Path::new(&a.pasta).join("apontamentos.md")).unwrap();
    assert!(app.exportar_pdf(&id, &|_, _| Ok(PDF.to_vec())).unwrap_err().mensagem.contains("não tem apontamentos"));
    assert_eq!(app.exportar_markdown("inventado").unwrap_err().codigo, "exportar");
}

/// Um erro inesperado a meio de um PDF não deixa os seguintes à espera dele até se fechar o Recap.
#[test]
fn depois_de_um_panico_a_meio_de_um_pdf_continua_a_poder_exportar_se() {
    let a = aula("x");
    let id = a.destino("x.pdf");
    let app = a.b.app.clone();
    let panico = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.exportar_pdf(&id, &|_, _| panic!("a fingir"))));
    assert!(panico.is_err());
    assert!(app.motivos_para_nao_instalar().is_empty());
    app.exportar_pdf(&id, &|_, _| {
        assert_eq!(app.motivos_para_nao_instalar(), ["aExportar"]);
        Ok(PDF.to_vec())
    })
    .unwrap();
}
