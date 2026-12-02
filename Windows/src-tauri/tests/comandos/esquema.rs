//! O que se serve à página dos apontamentos: ela própria e as imagens da aula aberta.

use super::*;
use recap_lib::esquema::{imagem, pagina, CSP_DAS_NOTAS};
use tauri::http::{Method, Request, Response};

fn pedido(uri: &str) -> Request<Vec<u8>> {
    Request::builder().uri(uri).body(vec![]).unwrap()
}

fn cabecalho<'a>(r: &'a Response<Vec<u8>>, nome: &str) -> &'a str {
    r.headers().get(nome).map(|v| v.to_str().unwrap()).unwrap_or("")
}

/// Uma recusa é sempre a mesma, sem dizer porquê.
fn recusada(r: Response<Vec<u8>>) -> bool {
    r.status() == 404 && r.body().is_empty()
}

struct ComImagens {
    b: Banco,
    aula: PathBuf,
    base: String,
}

fn com_imagens() -> ComImagens {
    let b = banco();
    let aula = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    escrever(&aula.join("slides-pdf/pagina-07.jpg"), "sete");
    escrever(&aula.join("slides/slide-001.png"), "um");
    escrever(&aula.join("segredo.txt"), "x");
    escrever(&aula.join("apontamentos.md"), "# A\n");
    let base = b.app.aula(&s(&aula)).unwrap().imagens;
    ComImagens { b, aula, base }
}

impl ComImagens {
    fn pedir(&self, caminho: &str) -> Response<Vec<u8>> {
        imagem(&pedido(&format!("{}{caminho}", self.base)), |id| self.b.app.pasta_mostrada(id))
    }
    /// Como o WebView2 o entrega: `http://recap-aula.localhost/<id>/…` chega como `recap-aula://localhost/<id>/…`.
    fn pelo_windows(&self, caminho: &str) -> Response<Vec<u8>> {
        let id = self.base.strip_prefix("recap-aula://").unwrap();
        imagem(&pedido(&format!("recap-aula://localhost/{id}{caminho}")), |id| self.b.app.pasta_mostrada(id))
    }
}

#[test]
fn as_imagens_da_aula_servem_se_nas_duas_formas_e_nunca_ficam_em_cache() {
    let c = com_imagens();
    for r in [c.pedir("slides-pdf/pagina-07.jpg"), c.pelo_windows("slides-pdf/pagina-07.jpg")] {
        assert_eq!((r.status().as_u16(), r.body().as_slice()), (200, &b"sete"[..]));
        assert_eq!((cabecalho(&r, "content-type"), cabecalho(&r, "cache-control")), ("image/jpeg", "no-store"));
        assert_eq!(cabecalho(&r, "x-content-type-options"), "nosniff");
    }
    assert_eq!(cabecalho(&c.pedir("slides/slide-001.png"), "content-type"), "image/png");
}

#[test]
fn fora_da_aula_ou_do_que_e_imagem_nao_se_serve_nada() {
    let c = com_imagens();
    let outra = c.b.aula("Álgebra", "2026-10-08_Aula 2", "Aula 2", dia(2026, 10, 8));
    escrever(&outra.join("slides/slide-001.png"), "outra");
    escrever(&c.b.raiz.join("fora.png"), "fora");
    escrever(&c.aula.join("desenho.svg"), "<svg/>");
    escrever(&c.aula.join(".escondida.png"), "x");
    for mau in [
        "../fora.png", "..%2F..%2Ffora.png", "%2e%2e/%2e%2e/fora.png", "slides/../../2026-10-08_Aula%202/slides/slide-001.png", "..%5C..%5Cfora.png",
        "slides%5Cslide-001.png", "slides//slide-001.png", "/slides/slide-001.png", "./slides/slide-001.png", "C:%5Cfora.png", "C:/fora.png", "", "slides", "slides/",
        "segredo.txt", "apontamentos.md", "aula.json", "desenho.svg", ".escondida.png", "slides/slide-001.png:fluxo.png", "slides/slide-001.png%00.png",
        "slides/slide-001.png.", "slides/slide-001.png%20", "NUL.png", "nao-ha.png", "%FF.png", "slides/slide-001.png%",
    ] {
        assert!(recusada(c.pedir(mau)), "{mau}");
        assert!(recusada(c.pelo_windows(mau)), "{mau}");
    }
    let certo = format!("{}slides/slide-001.png", c.base);
    for metodo in [Method::POST, Method::PUT, Method::DELETE, Method::OPTIONS, Method::HEAD] {
        let p = Request::builder().method(metodo).uri(&certo).body(vec![]).unwrap();
        assert!(recusada(imagem(&p, |id| c.b.app.pasta_mostrada(id))));
    }
    assert!(recusada(imagem(&pedido("recap-aula://localhost/outro/slides/slide-001.png"), |id| c.b.app.pasta_mostrada(id))));
}

/// A página pede duas aulas ao mesmo tempo (sai-se de uma e abre-se outra) e o último pedido a acabar pode ser o da de que se
/// saiu: servem-se as imagens das últimas que se pediram, e só dessas.
#[test]
fn as_das_ultimas_aulas_pedidas_seja_qual_for_a_ordem_das_respostas() {
    let c = com_imagens();
    let aula = |n: u32| {
        let a = c.b.aula("Álgebra", &format!("2026-11-{n:02}_Aula {n}"), "Aula", dia(2026, 11, n));
        escrever(&a.join("slides/slide-001.png"), &format!("da {n}"));
        a
    };
    let ver = |base: &str| imagem(&pedido(&format!("{base}slides/slide-001.png")), |id| c.b.app.pasta_mostrada(id));
    let outra = aula(1);
    let base = c.b.app.aula(&s(&outra)).unwrap().imagens;
    assert_ne!(base, c.base);
    // A resposta atrasada da primeira, depois da segunda.
    assert_eq!(c.b.app.aula(&s(&c.aula)).unwrap().imagens, c.base);
    assert_eq!((ver(&base).body().as_slice(), ver(&c.base).body().as_slice()), (&b"da 1"[..], &b"um"[..]));
    // Nem o endereço diz onde está.
    assert!(!base.contains("lgebra") && !base.contains("Aula"));
    // Ficam poucas: ver muitas aulas não deixa as pastas todas à mostra.
    let bases: Vec<String> = (2..8).map(|n| c.b.app.aula(&s(&aula(n))).unwrap().imagens).collect();
    assert!(recusada(ver(&base)) && recusada(ver(&c.base)));
    assert_eq!(bases.iter().filter(|b| ver(b).status() == 200).count(), 4);
}

#[test]
fn com_outras_paginas_no_lugar_o_endereco_muda() {
    let c = com_imagens();
    assert_eq!(c.b.app.aula(&s(&c.aula)).unwrap().imagens, c.base);
    escrever(&c.aula.join("slides-pdf/pagina-07.jpg"), "outro PDF");
    let nova = c.b.app.aula(&s(&c.aula)).unwrap().imagens;
    assert_ne!(nova, c.base);
    // Mexer só no texto não manda carregar as imagens outra vez.
    escrever(&c.aula.join("apontamentos.md"), "# B\n");
    assert_eq!(c.b.app.aula(&s(&c.aula)).unwrap().imagens, nova);
}

#[test]
fn acentos_compostos_ou_decompostos_dao_no_mesmo_ficheiro() {
    let c = com_imagens();
    escrever(&c.aula.join("slides-pdf-2/pa\u{0301}gina 1.JPG"), "do Mac");
    escrever(&c.aula.join("slides-pdf-2/p\u{e2}gina.webp"), "daqui");
    assert_eq!(c.pedir("slides-pdf-2/p%C3%A1gina%201.JPG").body(), b"do Mac");
    assert_eq!(c.pedir("slides-pdf-2/pa%CC%81gina%201.JPG").body(), b"do Mac");
    assert_eq!(c.pedir("slides-pdf-2/pa%CC%82gina.webp").body(), b"daqui");
}

#[cfg(unix)]
#[test]
fn uma_ligacao_para_fora_nao_se_segue() {
    use std::os::unix::fs::symlink;
    let c = com_imagens();
    escrever(&c.b.raiz.join("fora/a.png"), "fora");
    symlink(c.b.raiz.join("fora/a.png"), c.aula.join("slides/ligacao.png")).unwrap();
    symlink(c.b.raiz.join("fora"), c.aula.join("slides-pdf-9")).unwrap();
    assert!(recusada(c.pedir("slides/ligacao.png")));
    assert!(recusada(c.pedir("slides-pdf-9/a.png")));
}

/// Uma junção não pede privilégios: é por aí que uma pasta partilhada podia apontar para outro sítio.
#[cfg(windows)]
#[test]
fn uma_juncao_para_fora_nao_se_segue() {
    let c = com_imagens();
    escrever(&c.b.raiz.join("fora/a.png"), "fora");
    let feita = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(c.aula.join("slides-pdf-9")).arg(c.b.raiz.join("fora")).output().unwrap();
    assert!(feita.status.success(), "{feita:?}");
    assert!(recusada(c.pedir("slides-pdf-9/a.png")));
}

#[cfg(windows)]
#[test]
fn caminhos_compridos_tambem() {
    let c = com_imagens();
    let pasta = format!("slides-pdf-{}", "a".repeat(120));
    let nome = format!("{}.png", "b".repeat(120));
    nucleo::disco::criar_pastas(&c.aula.join(&pasta)).unwrap();
    nucleo::gravar_bytes(&c.aula.join(&pasta).join(&nome), b"longe").unwrap();
    assert_eq!(c.pedir(&format!("{pasta}/{nome}")).body(), b"longe");
}

// ---------------------------------------------------------------------------
// A página
// ---------------------------------------------------------------------------

fn web(nome: &str) -> Option<Vec<u8>> {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Web");
    // As nossas fazem-se em `scripts/partilhados.mjs`.
    match nome {
        "notas.html" | "ponte.js" | "html.js" | "blocos.js" | "notas.css" => Some(nome.as_bytes().to_vec()),
        _ => fs::read(pasta.join(nome)).ok(),
    }
}

#[test]
fn a_pagina_so_tem_os_ficheiros_dela() {
    let pedir = |uri: &str| pagina(&pedido(uri), web);
    for (caminho, tipo) in [
        ("notas.html", "text/html; charset=utf-8"), ("ponte.js", "text/javascript; charset=utf-8"), ("html.js", "text/javascript; charset=utf-8"), ("blocos.js", "text/javascript; charset=utf-8"), ("notas.css", "text/css; charset=utf-8"),
        ("notes.js", "text/javascript; charset=utf-8"), ("notes.css", "text/css; charset=utf-8"), ("marked.umd.js", "text/javascript; charset=utf-8"),
        ("katex/katex.min.js", "text/javascript; charset=utf-8"), ("katex/katex.min.css", "text/css; charset=utf-8"),
        ("katex/fonts/KaTeX_Main-Regular.woff2", "font/woff2"), ("mermaid/mermaid.min.js", "text/javascript; charset=utf-8"),
        ("turndown/turndown.js", "text/javascript; charset=utf-8"), ("turndown/turndown-plugin-gfm.js", "text/javascript; charset=utf-8"),
    ] {
        // No Windows e no Mac.
        for anfitriao in ["pagina.localhost", "pagina"] {
            let r = pedir(&format!("recap-notas://{anfitriao}/{caminho}"));
            assert_eq!((r.status().as_u16(), cabecalho(&r, "content-type")), (200, tipo), "{caminho}");
            assert_eq!(cabecalho(&r, "x-content-type-options"), "nosniff");
            assert!(!r.body().is_empty());
        }
    }
    for mau in [
        "recap-notas://pagina/", "recap-notas://pagina/index.html", "recap-notas://pagina/web/notes.js", "recap-notas://pagina/../index.html",
        "recap-notas://pagina/assets/index.js", "recap-notas://pagina/katex/fonts/../katex.min.js", "recap-notas://pagina/katex/fonts/x.woff2",
        "recap-notas://pagina/notes.html", "recap-notas://pagina/notas%2Ehtml",
        // Este é o nome que o Tauri toma por uma página da app: aqui não há nada.
        "recap-notas://localhost/notas.html",
    ] {
        assert!(recusada(pedir(mau)), "{mau}");
    }
    let p = Request::builder().method("POST").uri("recap-notas://pagina/notas.html").body(vec![]).unwrap();
    assert!(recusada(pagina(&p, web)));
}

#[test]
fn a_pagina_leva_a_csp_dela() {
    let r = pagina(&pedido("recap-notas://pagina/notas.html"), web);
    let csp = cabecalho(&r, "content-security-policy");
    assert!(csp.starts_with(CSP_DAS_NOTAS), "{csp}");
    assert!(csp.contains("frame-ancestors http://tauri.localhost"), "{csp}");
    assert!(CSP_DAS_NOTAS.contains("script-src 'self';") && CSP_DAS_NOTAS.contains("connect-src 'none'"));
}
