//! Testes das páginas de PDF pelo `Windows.Data.Pdf`. Só correm no Windows (no Actions: `windows.yml`).
//!
//! O módulo compila-se aqui diretamente (`#[path]`), sem passar pela biblioteca do Tauri: o executável de testes
//! não leva o Tauri atrás (e por isso não precisa do manifesto do Windows que o Tauri exige). O PDF é escrito pelo
//! próprio teste: duas páginas de 200 × 100 pontos, a primeira com a metade esquerda preta e a segunda com a direita.
#![cfg(windows)]
#![allow(dead_code)]

#[path = "../src/plataforma/pdf.rs"]
mod pdf;

use nucleo::pdfs::PdfProfessor;
use nucleo::slides::{garantir_paginas, PaginasPdf};
use pdf::PaginasWindows;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        // Com acentos e espaços, como a de quem se chama "João".
        let p = std::env::temp_dir().join(format!("recap pdf João {}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Um PDF válido com `rectangulos.len()` páginas de 200 × 100 pontos; cada uma pinta de preto o retângulo dado
/// (x, y, largura, altura).
fn pdf_de_teste(retangulos: &[(u32, u32, u32, u32)]) -> Vec<u8> {
    let paginas = retangulos.len();
    let mut objetos: Vec<String> = Vec::new();
    objetos.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    let filhas: Vec<String> = (0..paginas).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
    objetos.push(format!("<< /Type /Pages /Kids [{}] /Count {paginas} >>", filhas.join(" ")));
    for (i, (x, y, l, a)) in retangulos.iter().enumerate() {
        objetos.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents {} 0 R >>", 4 + 2 * i));
        let conteudo = format!("0 0 0 rg {x} {y} {l} {a} re f");
        objetos.push(format!("<< /Length {} >>\nstream\n{conteudo}\nendstream", conteudo.len() + 1));
    }
    let mut saida = b"%PDF-1.4\n".to_vec();
    let mut deslocamentos = Vec::new();
    for (i, o) in objetos.iter().enumerate() {
        deslocamentos.push(saida.len());
        saida.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let xref = saida.len();
    saida.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objetos.len() + 1).bytes());
    for d in deslocamentos {
        saida.extend(format!("{d:010} 00000 n \n").bytes());
    }
    saida.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objetos.len() + 1).bytes());
    saida
}

fn pdf_com_duas_paginas(p: &Pasta) -> PathBuf {
    let caminho = p.0.join("slides-professor.pdf");
    fs::write(&caminho, pdf_de_teste(&[(0, 0, 100, 100), (100, 0, 100, 100)])).unwrap();
    caminho
}

fn luz(jpeg: &[u8], x: u32, y: u32) -> u8 {
    image::load_from_memory(jpeg).unwrap().to_rgb8().get_pixel(x, y).0[0]
}

#[test]
fn conta_as_paginas() {
    let p = Pasta::nova();
    assert_eq!(PaginasWindows::nova().paginas(&pdf_com_duas_paginas(&p)), Ok(2));
}

#[test]
fn desenha_a_pagina_em_jpeg_a_1600_de_largura_com_fundo_branco() {
    let p = Pasta::nova();
    let motor = PaginasWindows::nova();
    let pdf = pdf_com_duas_paginas(&p);
    let primeira = motor.imagem(&pdf, 1, 1600).unwrap();
    assert_eq!(image::guess_format(&primeira).unwrap(), image::ImageFormat::Jpeg);
    let imagem = image::load_from_memory(&primeira).unwrap();
    assert_eq!((imagem.width(), imagem.height()), (1600, 800));
    // A metade esquerda é preta e a direita branca (não transparente).
    assert!(luz(&primeira, 400, 400) < 60, "esquerda");
    assert!(luz(&primeira, 1200, 400) > 200, "direita");
    let segunda = motor.imagem(&pdf, 2, 1600).unwrap();
    assert!(luz(&segunda, 400, 400) > 200 && luz(&segunda, 1200, 400) < 60);
}

#[test]
fn varias_paginas_do_mesmo_pdf_e_outro_pdf_a_seguir() {
    let p = Pasta::nova();
    let motor = PaginasWindows::nova();
    let primeiro = pdf_com_duas_paginas(&p);
    for _ in 0..3 {
        assert_eq!(motor.imagem(&primeiro, 2, 400).unwrap().is_empty(), false);
    }
    // Outro PDF, e o mesmo caminho com outro conteúdo (o que estava aberto já não serve).
    fs::write(&primeiro, pdf_de_teste(&[(0, 0, 200, 100)])).unwrap();
    assert_eq!(motor.paginas(&primeiro), Ok(1));
    assert!(luz(&motor.imagem(&primeiro, 1, 400).unwrap(), 200, 100) < 60);
}

#[test]
fn uma_pagina_que_nao_existe_da_erro() {
    let p = Pasta::nova();
    let motor = PaginasWindows::nova();
    let pdf = pdf_com_duas_paginas(&p);
    let erro = motor.imagem(&pdf, 3, 1600).unwrap_err();
    assert!(erro.contains("2 páginas"), "{erro}");
    assert!(motor.imagem(&pdf, 0, 1600).is_err());
}

#[test]
fn o_que_nao_e_um_pdf_ou_nao_existe_da_erro_em_texto() {
    let p = Pasta::nova();
    let motor = PaginasWindows::nova();
    let estragado = p.0.join("estragado.pdf");
    fs::write(&estragado, b"isto nao e um pdf").unwrap();
    let erro = motor.paginas(&estragado).unwrap_err();
    assert!(!erro.trim().is_empty());
    assert!(motor.imagem(&estragado, 1, 1600).is_err());
    let erro = motor.paginas(&p.0.join("nao existe.pdf")).unwrap_err();
    assert!(erro.contains("ler o ficheiro"), "{erro}");
    // O leitor continua a funcionar depois dos erros.
    assert_eq!(motor.paginas(&pdf_com_duas_paginas(&p)), Ok(2));
}

#[test]
fn as_paginas_vao_para_a_pasta_do_pdf_pelo_nucleo() {
    let p = Pasta::nova();
    let motor = PaginasWindows::nova();
    pdf_com_duas_paginas(&p);
    let pdf = PdfProfessor { numero: 1, nome: None };
    assert_eq!(garantir_paginas(&pdf, &p.0, &motor).unwrap().total, 2);
    let jpeg = fs::read(p.0.join("slides-pdf").join("pagina-02.jpg")).unwrap();
    assert_eq!(image::load_from_memory(&jpeg).unwrap().width(), 1600);
    // Pedir outra vez não desenha de novo.
    let hora = fs::metadata(p.0.join("slides-pdf").join("pagina-01.jpg")).unwrap().modified().unwrap();
    assert_eq!(garantir_paginas(&pdf, &p.0, &motor).unwrap().total, 2);
    assert_eq!(fs::metadata(p.0.join("slides-pdf").join("pagina-01.jpg")).unwrap().modified().unwrap(), hora);
}

#[test]
fn pode_ser_usado_de_varias_threads() {
    let p = Pasta::nova();
    let motor = std::sync::Arc::new(PaginasWindows::nova());
    let pdf = pdf_com_duas_paginas(&p);
    let trabalhadores: Vec<_> = (0..4)
        .map(|i| {
            let (motor, pdf) = (motor.clone(), pdf.clone());
            std::thread::spawn(move || motor.imagem(&pdf, 1 + i % 2, 800).map(|j| j.len()))
        })
        .collect();
    for t in trabalhadores {
        assert!(t.join().unwrap().unwrap() > 0);
    }
    let _: &Path = &pdf;
}
