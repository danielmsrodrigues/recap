//! Os materiais do professor e os ficheiros juntados às perguntas: o que se aceita, como se guarda e como vai para o
//! Claude (`MateriaisTests` e `AnexosTests` do Mac), mais o que o Windows pede a mais (nomes, HEIC, Office sem Mac).

mod comum;

use comum::*;
use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};
use nucleo::anexos::{self, ErroAnexo, Tipo};
use nucleo::claude::Bloco;
use nucleo::materiais::{self, MAXIMO_CARACTERES, TAMANHO_MAXIMO_PDF};
use nucleo::office;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Apoio
// ---------------------------------------------------------------------------

/// Passa o tempo que o disco precisa para dar datas de criação diferentes (o NTFS arredonda ao milissegundo ou pior).
fn esperar() {
    sleep(Duration::from_millis(60));
}

fn ficheiro(nome: &str, texto: &str, p: &Pasta) -> PathBuf {
    let url = p.caminho("origem").join(nome);
    escrever(&url, texto);
    url
}

fn bytes(nome: &str, dados: &[u8], p: &Pasta) -> PathBuf {
    let url = p.caminho("origem").join(nome);
    fs::create_dir_all(url.parent().unwrap()).unwrap();
    fs::write(&url, dados).unwrap();
    url
}

fn png_de(largura: u32, altura: u32, cor: [u8; 4]) -> Vec<u8> {
    let imagem = RgbaImage::from_pixel(largura, altura, Rgba(cor));
    let mut saida = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(imagem).write_to(&mut saida, ImageFormat::Png).unwrap();
    saida.into_inner()
}

fn png(nome: &str, p: &Pasta) -> PathBuf {
    bytes(nome, &png_de(40, 20, [51, 102, 204, 255]), p)
}

/// Um zip só com estas entradas (um ficheiro do Office é isto).
fn zip(entradas: &[(&str, &str)]) -> Vec<u8> {
    let mut saida = Cursor::new(Vec::new());
    let mut z = zip::ZipWriter::new(&mut saida);
    let opcoes = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (caminho, xml) in entradas {
        z.start_file(*caminho, opcoes).unwrap();
        z.write_all(xml.as_bytes()).unwrap();
    }
    z.finish().unwrap();
    saida.into_inner()
}

fn textos(blocos: &[Bloco]) -> Vec<String> {
    blocos.iter().filter_map(|b| if let Bloco::Texto(t) = b { Some(t.clone()) } else { None }).collect()
}

fn juntar(origens: &[PathBuf], aula: &Path) -> Result<Vec<String>, ErroAnexo> {
    materiais::juntar(origens, aula)
}

// ---------------------------------------------------------------------------
// Materiais
// ---------------------------------------------------------------------------

#[test]
fn ficam_na_pasta_dos_materiais_pela_ordem_em_que_se_juntaram() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let juntados = juntar(&[ficheiro("Notas.csv", "a;b\n1;2", &p), png("Quadro.png", &p)], &aula).unwrap();
    assert_eq!(juntados, vec!["Notas.csv", "Quadro.jpg"]);
    esperar();
    juntar(&[ficheiro("Enunciado.txt", "Exercício 1", &p)], &aula).unwrap();
    assert_eq!(materiais::nomes(&aula).unwrap(), vec!["Notas.csv", "Quadro.jpg", "Enunciado.txt"]);
    assert!(aula.join("materiais/Notas.csv").is_file());
}

#[test]
fn o_mesmo_ficheiro_nao_entra_duas_vezes() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let csv = ficheiro("Notas.csv", "a;b", &p);
    juntar(&[csv.clone()], &aula).unwrap();
    assert!(juntar(&[csv], &aula).unwrap().is_empty());
    assert_eq!(materiais::nomes(&aula).unwrap(), vec!["Notas.csv"]);
    // O mesmo conteúdo com outro nome também é o mesmo ficheiro.
    assert!(juntar(&[ficheiro("Copia.csv", "a;b", &p)], &aula).unwrap().is_empty());
    // Outro conteúdo com o mesmo nome fica com um número.
    assert_eq!(juntar(&[ficheiro("Outra/Notas.csv", "c;d", &p)], &aula).unwrap(), vec!["Notas 2.csv"]);
}

#[test]
fn a_mesma_imagem_nao_entra_duas_vezes() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let imagem = png("Quadro.png", &p);
    juntar(&[imagem.clone()], &aula).unwrap();
    assert!(juntar(&[imagem], &aula).unwrap().is_empty());
    assert_eq!(materiais::nomes(&aula).unwrap(), vec!["Quadro.jpg"]);
}

#[test]
fn nomes_sem_ponto_no_inicio_e_sem_caracteres_do_windows() {
    // No Finder, "Exame 2024/25.xlsx" chama-se "Exame 2024:25.xlsx" no disco; no Windows há mais caracteres proibidos.
    assert_eq!(anexos::nome_guardado("Exame 2024:25.xlsx"), "Exame 2024-25.xlsx");
    assert_eq!(anexos::nome_guardado(".notas.txt"), "notas.txt");
    assert_eq!(anexos::nome_guardado("..."), "ficheiro");
    assert_eq!(anexos::nome_guardado("  "), "ficheiro");
    assert_eq!(anexos::nome_guardado("a<b>c|d?e*f\"g.txt"), "a-b-c-d-e-f-g.txt");
    assert_eq!(anexos::nome_guardado("a\\b/c.txt"), "a-b-c.txt");
    assert_eq!(anexos::nome_guardado("nota.txt. "), "nota.txt");
    assert_eq!(anexos::nome_guardado("tab\tcontrolo\u{7}.txt"), "tab controlo.txt");
    // Nomes que o Windows reserva.
    assert_eq!(anexos::nome_guardado("CON.txt"), "CON_.txt");
    assert_eq!(anexos::nome_guardado("nul"), "nul_");
    assert_eq!(anexos::nome_guardado("com1.csv"), "com1_.csv");
    assert_eq!(anexos::nome_guardado("console.txt"), "console.txt");
    // O que fica, `nome_seguro` aceita sempre.
    for n in ["Exame 2024:25.xlsx", ".notas.txt", "...", "CON.txt", "a\\b.txt", "x\u{0}y"] {
        let g = anexos::nome_guardado(n);
        assert_eq!(anexos::nome_seguro(&g), Some(g.as_str()), "{n} -> {g}");
    }
    // Nomes compridos ficam com a extensão.
    let longo = format!("{}.xlsx", "n".repeat(300));
    let g = anexos::nome_guardado(&longo);
    assert!(g.chars().count() <= 150 && g.ends_with(".xlsx"), "{g}");
}

#[test]
fn nomes_estranhos_juntam_se_e_ficam_utilizaveis() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let juntados = juntar(&[ficheiro(".notas.txt", "x", &p), ficheiro("Dados 2.csv", "y", &p)], &aula).unwrap();
    let mut ordenados = juntados.clone();
    ordenados.sort();
    assert_eq!(ordenados, vec!["Dados 2.csv", "notas.txt"]);
    assert!(materiais::tamanho(&aula).unwrap() > 0);
    // Os que vêm escondidos do sistema (ficheiros temporários, `.DS_Store`) não são materiais.
    escrever(&aula.join("materiais/.DS_Store"), "x");
    escrever(&aula.join("materiais/.Notas.csv.1-0.tmp"), "x");
    let mut nomes = materiais::nomes(&aula).unwrap();
    nomes.sort();
    assert_eq!(nomes, vec!["Dados 2.csv", "notas.txt"]);
}

#[test]
fn conta_o_que_vai_no_pedido_e_nao_o_tamanho_do_ficheiro() {
    // Um CSV de 2 MB vai cortado: conta o que vai.
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let grande = "1234567;".repeat(250_000);
    juntar(&[ficheiro("Dados.csv", &grande, &p)], &aula).unwrap();
    assert!(materiais::tamanho(&aula).unwrap() <= MAXIMO_CARACTERES as u64);
}

#[test]
fn o_texto_de_todos_os_materiais_tem_um_limite_comum() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let texto = "a".repeat(90_000);
    for i in 1..=4 {
        juntar(&[ficheiro(&format!("Folha {i}.csv"), &format!("{texto}{i}"), &p)], &aula).unwrap();
        esperar();
    }
    let caracteres: usize = textos(&materiais::blocos(&aula)).iter().map(|t| t.chars().count()).sum();
    assert!(caracteres <= MAXIMO_CARACTERES + 2_000, "{caracteres}");
    assert!(materiais::tamanho(&aula).unwrap() <= MAXIMO_CARACTERES as u64);
}

#[test]
fn recusa_o_que_nao_sabe_ler() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let erro = juntar(&[ficheiro("filme.mov", "x", &p)], &aula).unwrap_err();
    assert!(matches!(erro, ErroAnexo::TipoNaoSuportado(_)));
    assert_eq!(
        erro.to_string(),
        "\"filme.mov\" não é um tipo de ficheiro que o Recap saiba ler. Funciona com imagens, PDF, Excel, Word, PowerPoint e ficheiros de texto (CSV, código…)."
    );
    assert!(materiais::nomes(&aula).unwrap().is_empty());
}

#[test]
fn heic_e_recusado_com_uma_mensagem_clara_e_nao_se_copia() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let erro = juntar(&[bytes("foto.HEIC", b"\0\0\0 ftypheic", &p)], &aula).unwrap_err();
    assert!(matches!(erro, ErroAnexo::ImagemNaoSuportada(_)), "{erro:?}");
    let msg = erro.to_string();
    assert!(msg.contains("\"foto.HEIC\"") && msg.contains("HEIC") && msg.contains("JPEG"), "{msg}");
    assert!(materiais::nomes(&aula).unwrap().is_empty());
    assert!(!aula.join("materiais/foto.HEIC").exists());
    // Uma imagem estragada com extensão conhecida também não se copia.
    let erro = juntar(&[bytes("estragada.png", b"nao e um png", &p)], &aula).unwrap_err();
    assert_eq!(erro.to_string(), "Não foi possível ler \"estragada.png\".");
    assert!(materiais::nomes(&aula).unwrap().is_empty());
}

#[test]
fn um_heic_que_ja_la_esta_vai_para_o_claude_tal_como_esta() {
    // Vindo do Mac, onde as imagens ficam em JPEG; um HEIC que lá tenha parado não se descodifica, só se envia.
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    escrever(&aula.join("materiais/foto.heic"), "HEIC");
    let b = materiais::blocos(&aula);
    assert_eq!(textos(&b), vec!["Ficheiro \"foto.heic\":"]);
    assert!(matches!(&b[1], Bloco::Imagem { tipo, .. } if tipo == "image/heic"));
}

#[test]
fn os_pdfs_e_os_outros_materiais_dividem_o_limite() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    fs::create_dir_all(&aula).unwrap();
    fs::write(aula.join("slides-professor.pdf"), vec![0u8; TAMANHO_MAXIMO_PDF as usize - 4]).unwrap();
    let erro = juntar(&[ficheiro("Notas.csv", "a;b;c;d;e", &p)], &aula).unwrap_err();
    assert!(matches!(erro, ErroAnexo::LimiteDoPedido(_)));
    assert!(materiais::nomes(&aula).unwrap().is_empty(), "o que passou do limite não fica");
    assert_eq!(
        erro.to_string(),
        "Com \"Notas.csv\", os PDFs e os materiais desta aula ficavam com 24 MB; o máximo é 24 MB."
    );

    fs::remove_file(aula.join("slides-professor.pdf")).unwrap();
    juntar(&[ficheiro("Notas.csv", "a;b;c;d;e", &p)], &aula).unwrap();
    let grande = bytes("grande.pdf", &vec![0u8; TAMANHO_MAXIMO_PDF as usize - 4], &p);
    assert!(materiais::juntar_pdf(&grande, &aula).is_err());
    assert!(!aula.join("slides-professor.pdf").exists());
}

#[test]
fn a_mensagem_do_limite_diz_o_que_ficou_juntado() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    fs::create_dir_all(&aula).unwrap();
    // Sobram 500 kB: cabe o CSV pequeno, não uma imagem de ruído (o JPEG dela passa dos 500 kB).
    fs::write(aula.join("slides-professor.pdf"), vec![0u8; TAMANHO_MAXIMO_PDF as usize - 500_000]).unwrap();
    let pequeno = ficheiro("Pequeno.csv", "a;b", &p);
    let mut estado = 12345u32;
    let ruido = image::RgbImage::from_fn(1500, 1500, |_, _| {
        estado ^= estado << 13;
        estado ^= estado >> 17;
        estado ^= estado << 5;
        image::Rgb([estado as u8, (estado >> 8) as u8, (estado >> 16) as u8])
    });
    let mut dados = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(ruido).write_to(&mut dados, ImageFormat::Bmp).unwrap();
    let imagem = bytes("Ruido.bmp", &dados.into_inner(), &p);
    let erro = juntar(&[pequeno, imagem], &aula).unwrap_err();
    let msg = erro.to_string();
    assert!(msg.starts_with("Com \"Ruido.bmp\", os PDFs e os materiais desta aula ficavam com "), "{msg}");
    assert!(msg.ends_with(" MB; o máximo é 24 MB. Os anteriores (Pequeno.csv) ficaram juntados."), "{msg}");
    assert_eq!(materiais::nomes(&aula).unwrap(), vec!["Pequeno.csv"]);
}

// ---------------------------------------------------------------------------
// PDFs do professor
// ---------------------------------------------------------------------------

#[test]
fn juntar_pdf_da_o_numero_a_seguir_sem_reaproveitar_um_mais_baixo() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    fs::create_dir_all(&aula).unwrap();
    let tema1 = bytes("Tema 1.pdf", b"%PDF-1", &p);
    let tema2 = bytes("Tema 2.pdf", b"%PDF-2", &p);
    let tema3 = bytes("Tema 3.pdf", b"%PDF-3", &p);
    assert_eq!(materiais::juntar_pdf(&tema1, &aula).unwrap(), 1);
    assert_eq!(materiais::juntar_pdf(&tema2, &aula).unwrap(), 2);
    assert!(aula.join("slides-professor.pdf").is_file() && aula.join("slides-professor-2.pdf").is_file());
    // O mesmo PDF outra vez não entra: devolve o número que já tem.
    assert_eq!(materiais::juntar_pdf(&tema2, &aula).unwrap(), 2);
    assert_eq!(nomes_na_pasta(&aula), vec!["slides-professor-2.pdf", "slides-professor.pdf"]);
    // Remover o primeiro não renumera o segundo, e o seguinte não reaproveita o 1 enquanto houver o 2.
    fs::remove_file(aula.join("slides-professor.pdf")).unwrap();
    assert_eq!(materiais::juntar_pdf(&tema3, &aula).unwrap(), 3);
    assert_eq!(fs::read(aula.join("slides-professor-3.pdf")).unwrap(), b"%PDF-3");
}

#[test]
fn juntar_pdf_guarda_o_nome_original_e_nao_perde_o_resto_do_aula_json() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    escrever(
        &aula.join("aula.json"),
        r#"{"titulo":"Aula 1","data":"2026-10-24T10:00:00Z","campoNovo":{"x":[1,2]},"nomesPDFs":{"slides-professor.pdf":"Antigo.pdf"}}"#,
    );
    assert_eq!(materiais::juntar_pdf(&bytes("Tema 2.pdf", b"%PDF-2", &p), &aula).unwrap(), 1);
    let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(aula.join("aula.json")).unwrap()).unwrap();
    assert_eq!(json["nomesPDFs"]["slides-professor.pdf"], "Tema 2.pdf", "o número 1 é o deste PDF: o nome é o dele");
    assert_eq!(json["campoNovo"]["x"][1], 2, "os campos que não conhece ficam");
    assert_eq!(json["titulo"], "Aula 1");

    assert_eq!(materiais::juntar_pdf(&bytes("Tema 3.pdf", b"%PDF-3", &p), &aula).unwrap(), 2);
    let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(aula.join("aula.json")).unwrap()).unwrap();
    assert_eq!(json["nomesPDFs"]["slides-professor-2.pdf"], "Tema 3.pdf");
    assert_eq!(json["nomesPDFs"]["slides-professor.pdf"], "Tema 2.pdf");
}

#[test]
fn juntar_pdf_com_um_aula_json_que_nao_se_le_recusa_sem_copiar_nada() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    escrever(&aula.join("aula.json"), "isto não é json");
    assert!(materiais::juntar_pdf(&bytes("Tema.pdf", b"%PDF", &p), &aula).is_err());
    assert!(!aula.join("slides-professor.pdf").exists());
    assert_eq!(fs::read_to_string(aula.join("aula.json")).unwrap(), "isto não é json");
    // Sem aula.json (uma pasta de teste) junta-se na mesma, só não há onde guardar o nome.
    let outra = p.caminho("outra");
    fs::create_dir_all(&outra).unwrap();
    assert_eq!(materiais::juntar_pdf(&bytes("Tema.pdf", b"%PDF", &p), &outra).unwrap(), 1);
    assert!(!outra.join("aula.json").exists());
}

#[test]
fn juntar_pdf_apaga_as_imagens_antigas_desse_numero() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    escrever(&aula.join("slides-pdf-2/pagina-01.jpg"), "de um PDF removido");
    escrever(&aula.join("slides-pdf/pagina-01.jpg"), "do PDF 1");
    fs::write(aula.join("slides-professor.pdf"), b"%PDF-1").unwrap();
    assert_eq!(materiais::juntar_pdf(&bytes("Tema 2.pdf", b"%PDF-2", &p), &aula).unwrap(), 2);
    assert!(!aula.join("slides-pdf-2").exists());
    assert!(aula.join("slides-pdf/pagina-01.jpg").exists());
}

#[test]
fn o_limite_soma_os_pdfs() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    fs::create_dir_all(&aula).unwrap();
    let metade = TAMANHO_MAXIMO_PDF as usize / 2 + 1;
    let grande = bytes("grande.pdf", &vec![0u8; metade], &p);
    let outro = bytes("outro.pdf", &vec![1u8; metade], &p);
    assert_eq!(materiais::juntar_pdf(&grande, &aula).unwrap(), 1);
    let erro = materiais::juntar_pdf(&outro, &aula).unwrap_err();
    assert!(matches!(erro, ErroAnexo::LimiteDoPedido(_)));
    let msg = erro.to_string();
    assert!(msg.starts_with("Os PDFs desta aula ficavam com 24 MB; o máximo é 24 MB. "), "{msg}");
    assert!(!msg.contains("Pré-visualização") && !msg.contains("Quartz"), "{msg}");
    assert!(msg.contains("tenta de novo."), "{msg}");
    assert!(!aula.join("slides-professor-2.pdf").exists());
    // Sozinho e já grande: a mensagem fala do PDF.
    let so = p.caminho("so");
    fs::create_dir_all(&so).unwrap();
    let enorme = bytes("enorme.pdf", &vec![0u8; TAMANHO_MAXIMO_PDF as usize + 1], &p);
    let msg = materiais::juntar_pdf(&enorme, &so).unwrap_err().to_string();
    assert!(msg.starts_with("O PDF tem 24 MB; o máximo é 24 MB. "), "{msg}");
}

// ---------------------------------------------------------------------------
// Tipos e nomes (AnexosTests)
// ---------------------------------------------------------------------------

#[test]
fn aceita_os_tipos_pela_extensao() {
    assert_eq!(anexos::tipo("Notas.XLSX"), Some(Tipo::Folha));
    assert_eq!(anexos::tipo("macros.xlsm"), Some(Tipo::Folha));
    assert_eq!(anexos::tipo("foto.heic"), Some(Tipo::Imagem));
    assert_eq!(anexos::tipo("Captura de ecrã.png"), Some(Tipo::Imagem));
    assert_eq!(anexos::tipo("tema 3.pdf"), Some(Tipo::Pdf));
    assert_eq!(anexos::tipo("dados.csv"), Some(Tipo::Texto));
    assert_eq!(anexos::tipo("exercicio.py"), Some(Tipo::Texto));
    assert_eq!(anexos::tipo("relatorio.docx"), Some(Tipo::Documento));
    assert_eq!(anexos::tipo("aula.pptx"), Some(Tipo::Apresentacao));
    assert_eq!(anexos::tipo("programa.exe"), None);
    assert_eq!(anexos::tipo("sem extensão"), None);
    assert_eq!(anexos::tipo("velho.doc"), None);
}

#[test]
fn nomes_com_caminho_nao_saem_da_pasta_da_aula() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    fs::create_dir_all(aula.join(anexos::PASTA)).unwrap();
    escrever(&p.caminho("fora.txt"), "segredo");
    for mau in ["../../fora.txt", "sub/x.txt", "..", ".", "", "a\\b.txt", "..\\..\\fora.txt", "C:\\Windows\\x.txt", "c:x.txt", "x\u{0}.txt", "NUL", "con.txt", "a<b.txt", "x.txt ", "x."] {
        assert_eq!(anexos::nome_seguro(mau), None, "{mau:?}");
    }
    assert_eq!(anexos::nome_seguro("notas 2.csv"), Some("notas 2.csv"));
    assert_eq!(anexos::nome_seguro("Exame (final).xlsx"), Some("Exame (final).xlsx"));
    let b = anexos::blocos(&["../../fora.txt".to_string()], &aula, anexos::PASTA, anexos::MAXIMO_CARACTERES);
    assert_eq!(b, vec![Bloco::Texto("Ficheiro \"../../fora.txt\": não foi possível lê-lo.".into())]);
}

#[test]
fn nome_repetido_ganha_um_numero() {
    let p = Pasta::nova();
    let origem = ficheiro("dados.csv", "a,b\n1,2\n", &p);
    let aula = p.caminho("aula");
    assert_eq!(anexos::juntar(&origem, &aula, anexos::PASTA).unwrap(), "dados.csv");
    assert_eq!(anexos::juntar(&origem, &aula, anexos::PASTA).unwrap(), "dados 2.csv");
    assert_eq!(anexos::juntar(&origem, &aula, anexos::PASTA).unwrap(), "dados 3.csv");
    assert!(aula.join("anexos-chat/dados 2.csv").is_file());
}

#[test]
fn recusa_um_tipo_que_nao_sabe_ler() {
    let p = Pasta::nova();
    let origem = bytes("programa.exe", &[0, 1, 2], &p);
    assert!(anexos::juntar(&origem, &p.caminho("aula"), anexos::PASTA).is_err());
}

#[test]
fn um_ficheiro_grande_demais_diz_quantos_mb() {
    let p = Pasta::nova();
    let origem = bytes("grande.csv", &vec![b'a'; 11 * 1_048_576], &p);
    let erro = anexos::juntar(&origem, &p.caminho("aula"), anexos::PASTA).unwrap_err();
    assert_eq!(erro.to_string(), "\"grande.csv\" tem 11 MB; o máximo é 10 MB.");
    assert!(!p.caminho("aula/anexos-chat/grande.csv").exists());
}

// ---------------------------------------------------------------------------
// Imagens
// ---------------------------------------------------------------------------

#[test]
fn imagem_fica_em_jpeg_com_no_maximo_2000_pixeis() {
    let p = Pasta::nova();
    let origem = bytes("Quadro.png", &png_de(3000, 1500, [51, 102, 204, 255]), &p);
    let aula = p.caminho("aula");
    let nome = anexos::juntar(&origem, &aula, anexos::PASTA).unwrap();
    assert_eq!(nome, "Quadro.jpg");
    let guardado = fs::read(aula.join("anexos-chat").join(&nome)).unwrap();
    assert_eq!(image::guess_format(&guardado).unwrap(), ImageFormat::Jpeg);
    let imagem = image::load_from_memory(&guardado).unwrap();
    assert_eq!(imagem.dimensions(), (2000, 1000));
}

#[test]
fn uma_imagem_pequena_nao_aumenta() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let nome = anexos::juntar(&png("Pequena.png", &p), &aula, anexos::PASTA).unwrap();
    let imagem = image::open(aula.join("anexos-chat").join(nome)).unwrap();
    assert_eq!(imagem.dimensions(), (40, 20));
}

#[test]
fn a_transparencia_fica_sobre_fundo_branco() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let origem = bytes("Vazia.png", &png_de(16, 16, [0, 0, 0, 0]), &p);
    let nome = anexos::juntar(&origem, &aula, anexos::PASTA).unwrap();
    let imagem = image::open(aula.join("anexos-chat").join(nome)).unwrap().to_rgb8();
    let [r, g, b] = imagem.get_pixel(8, 8).0;
    assert!(r > 250 && g > 250 && b > 250, "{r} {g} {b}");
}

/// Um JPEG com a etiqueta EXIF de orientação (6 = rodar 90° para a direita).
fn jpeg_com_orientacao(largura: u32, altura: u32, orientacao: u16) -> Vec<u8> {
    let imagem = DynamicImage::ImageRgb8(image::RgbImage::from_fn(largura, altura, |x, _| image::Rgb([if x < largura / 2 { 255 } else { 0 }, 0, 0])));
    let mut jpeg = Cursor::new(Vec::new());
    imagem.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
    let jpeg = jpeg.into_inner();
    // APP1: "Exif\0\0", cabeçalho TIFF (big-endian), uma entrada na primeira IFD.
    let mut exif = b"Exif\0\0MM\0\x2A\0\0\0\x08".to_vec();
    exif.extend([0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1]);
    exif.extend(orientacao.to_be_bytes());
    exif.extend([0, 0, 0, 0, 0, 0]);
    let mut saida = vec![0xFF, 0xD8, 0xFF, 0xE1];
    saida.extend(((exif.len() + 2) as u16).to_be_bytes());
    saida.extend(exif);
    saida.extend(&jpeg[2..]);
    saida
}

#[test]
fn a_orientacao_do_exif_e_respeitada() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let origem = bytes("Telemovel.jpg", &jpeg_com_orientacao(300, 100, 6), &p);
    let nome = anexos::juntar(&origem, &aula, anexos::PASTA).unwrap();
    let imagem = image::open(aula.join("anexos-chat").join(nome)).unwrap();
    assert_eq!(imagem.dimensions(), (100, 300), "a foto de lado é endireitada");
    // O lado esquerdo (vermelho) passa para cima.
    let [r, _, _] = imagem.to_rgb8().get_pixel(50, 20).0;
    assert!(r > 200);
    // Sem etiqueta, fica como está.
    let sem = bytes("Normal.jpg", &jpeg_com_orientacao(300, 100, 1), &p);
    let nome = anexos::juntar(&sem, &aula, anexos::PASTA).unwrap();
    assert_eq!(image::open(aula.join("anexos-chat").join(nome)).unwrap().dimensions(), (300, 100));
}

#[test]
fn os_formatos_que_o_mac_aceita_e_se_leem_aqui() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let base = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(30, 20, image::Rgb([10, 200, 30])));
    for (nome, formato) in [
        ("a.gif", ImageFormat::Gif),
        ("b.bmp", ImageFormat::Bmp),
        ("c.tif", ImageFormat::Tiff),
        ("d.tiff", ImageFormat::Tiff),
        ("e.jpeg", ImageFormat::Jpeg),
        ("f.webp", ImageFormat::WebP),
    ] {
        let mut dados = Cursor::new(Vec::new());
        base.write_to(&mut dados, formato).unwrap_or_else(|e| panic!("{nome}: {e}"));
        let guardado = anexos::juntar(&bytes(nome, &dados.into_inner(), &p), &aula, anexos::PASTA).unwrap();
        assert!(guardado.ends_with(".jpg"), "{nome} -> {guardado}");
    }
}

// ---------------------------------------------------------------------------
// Office
// ---------------------------------------------------------------------------

fn folha_de_exemplo() -> Vec<u8> {
    zip(&[
        (
            "xl/workbook.xml",
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
            <sheets><sheet name="Notas" sheetId="1" r:id="rId1"/><sheet name="Médias" sheetId="2" r:id="rId2"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
            <Relationship Id="rId1" Type="worksheet" Target="worksheets/sheet1.xml"/>
            <Relationship Id="rId2" Type="worksheet" Target="/xl/worksheets/sheet2.xml"/></Relationships>"#,
        ),
        (
            "xl/sharedStrings.xml",
            r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>Nome</t></si><si><t>Nota</t></si>
            <si><r><t>Ana </t></r><r><t>Sousa</t></r></si><si><t>Rui, o "Ruizinho" &amp; cia</t></si></sst>"#,
        ),
        (
            "xl/worksheets/sheet1.xml",
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
            <row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>
            <row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2"><v>17.5</v></c></row>
            <row r="4"><c r="A4" t="s"><v>3</v></c><c r="C4" t="inlineStr"><is><t>falta</t></is></c></row>
            </sheetData></worksheet>"#,
        ),
        (
            "xl/worksheets/sheet2.xml",
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
            <row r="1"><c r="A1" t="str"><f>AVERAGE(Notas!B2:B4)</f><v>17.5</v></c><c r="B1" t="b"><v>1</v></c></row>
            </sheetData></worksheet>"#,
        ),
    ])
}

#[test]
fn folha_de_excel_passa_a_csv_por_folha() {
    let t = office::folha(&folha_de_exemplo(), 100_000).unwrap();
    assert!(!t.cortado);
    assert_eq!(
        t.texto,
        "## Folha \"Notas\"\nNome,Nota\nAna Sousa,17.5\n\"Rui, o \"\"Ruizinho\"\" & cia\",,falta\n\n## Folha \"Médias\"\n17.5,TRUE"
    );
}

#[test]
fn uma_folha_vazia_diz_que_esta_vazia_e_as_referencias_a_strings_que_nao_existem_ficam_vazias() {
    let z = zip(&[
        ("xl/workbook.xml", r#"<workbook xmlns:r="x"><sheets><sheet name="A" r:id="rId1"/><sheet name="B" r:id="rId2"/></sheets></workbook>"#),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="worksheets/nao-existe.xml"/></Relationships>"#,
        ),
        ("xl/worksheets/sheet1.xml", r#"<worksheet><sheetData><row><c r="A1" t="s"><v>7</v></c></row></sheetData></worksheet>"#),
    ]);
    assert_eq!(office::folha(&z, 1000).unwrap().texto, "## Folha \"A\"\n(vazia)\n\n## Folha \"B\"\n(vazia)");
}

#[test]
fn documento_de_word_passa_a_texto_com_paragrafos_e_celulas() {
    let z = zip(&[(
        "word/document.xml",
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
        <w:p><w:r><w:t>Exercício </w:t></w:r><w:r><w:t>1</w:t></w:r></w:p>
        <w:p><w:r><w:t>Calcula</w:t></w:r><w:r><w:tab/><w:t>a média &lt;a, b&gt;.</w:t></w:r></w:p>
        <w:p><w:r><w:t xml:space="preserve">   </w:t></w:r></w:p>
        <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Custo</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>120</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
        <w:p><w:r><w:t>linha</w:t><w:br/><w:t>seguinte</w:t></w:r></w:p>
        </w:body></w:document>"#,
    )]);
    let t = office::documento(&z, 1000).unwrap();
    assert_eq!(t.texto, "Exercício 1\nCalcula\ta média <a, b>.\nCusto\n120\nlinha\nseguinte");
}

#[test]
fn apresentacao_passa_a_texto_por_ordem_dos_slides() {
    let slide = |linhas: &[&str]| {
        format!(
            r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree>{}</p:spTree></p:cSld></p:sld>"#,
            linhas.iter().map(|l| format!("<p:sp><p:txBody><a:p><a:r><a:t>{l}</a:t></a:r></a:p></p:txBody></p:sp>")).collect::<String>()
        )
    };
    let (um, dois, dez) = (slide(&["Regressão"]), slide(&["Mínimos quadrados", "β = (XᵀX)⁻¹Xᵀy"]), slide(&["Resumo"]));
    let sem_texto = slide(&[]);
    let z = zip(&[
        ("ppt/slides/slide10.xml", &dez),
        ("ppt/slides/slide2.xml", &dois),
        ("ppt/slides/slide1.xml", &um),
        ("ppt/slides/slide3.xml", &sem_texto),
        ("ppt/slides/_rels/slide1.xml.rels", "<x/>"),
        ("ppt/slideLayouts/slideLayout1.xml", "<x><a:t>não é um slide</a:t></x>"),
    ]);
    assert_eq!(
        office::apresentacao(&z, 10_000).unwrap().texto,
        "## Slide 1\nRegressão\n\n## Slide 2\nMínimos quadrados\nβ = (XᵀX)⁻¹Xᵀy\n\n## Slide 3\n(sem texto)\n\n## Slide 10\nResumo"
    );
}

#[test]
fn o_office_le_so_ate_ao_limite_e_o_resto_nem_se_le() {
    // Folha com 3 linhas boas e depois lixo que não é XML: com o limite a meio, nunca se chega lá.
    let mut linhas = String::new();
    for i in 1..=3 {
        linhas.push_str(&format!(r#"<row r="{i}"><c r="A{i}"><v>{}</v></c></row>"#, "x".repeat(40)));
    }
    let xml = format!(r#"<worksheet><sheetData>{linhas}<row><c><v>fim</v>&&&<<<lixo"#);
    let z = zip(&[
        ("xl/workbook.xml", r#"<workbook xmlns:r="x"><sheets><sheet name="A" r:id="rId1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#),
        ("xl/worksheets/sheet1.xml", &xml),
    ]);
    let t = office::folha(&z, 60).unwrap();
    assert!(t.cortado);
    assert!(t.texto.chars().count() <= 60, "{}", t.texto.chars().count());
    assert!(t.texto.starts_with("## Folha \"A\"\nxxxx"));
    // Sem limite apertado, o lixo dá erro.
    assert!(office::folha(&z, 100_000).is_err());
}

#[test]
fn uma_folha_enorme_nao_enche_a_memoria() {
    // 20 MB de XML (comprime a quase nada): lê-se até ao limite, não até ao fim.
    let linha = r#"<row><c r="A1"><v>1234567890</v></c><c r="B1"><v>abcdefghij</v></c></row>"#;
    let xml = format!("<worksheet><sheetData>{}</sheetData></worksheet>", linha.repeat(300_000));
    let z = zip(&[
        ("xl/workbook.xml", r#"<workbook xmlns:r="x"><sheets><sheet name="Grande" r:id="rId1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#),
        ("xl/worksheets/sheet1.xml", &xml),
    ]);
    assert!(z.len() < 2_000_000, "o zip de teste tem {} bytes", z.len());
    let inicio = std::time::Instant::now();
    let t = office::folha(&z, 5_000).unwrap();
    assert!(t.cortado && t.texto.chars().count() <= 5_000);
    assert!(inicio.elapsed() < Duration::from_secs(5), "{:?}", inicio.elapsed());
}

#[test]
fn colunas_absurdas_nao_pedem_memoria() {
    let z = zip(&[
        ("xl/workbook.xml", r#"<workbook xmlns:r="x"><sheets><sheet name="A" r:id="rId1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#),
        ("xl/worksheets/sheet1.xml", r#"<worksheet><sheetData><row><c r="A1"><v>1</v></c><c r="ZZZZZZZZZ1"><v>2</v></c></row></sheetData></worksheet>"#),
    ]);
    assert_eq!(office::folha(&z, 1000).unwrap().texto, "## Folha \"A\"\n1");
}

#[test]
fn um_zip_estragado_ou_que_nao_e_do_office_da_erro() {
    assert!(office::folha(b"nao e um zip", 1000).is_err());
    assert!(office::documento(&zip(&[("outra/coisa.xml", "<x/>")]), 1000).is_err());
    assert!(office::folha(&zip(&[("outra/coisa.xml", "<x/>")]), 1000).is_err());
    assert!(office::documento(&zip(&[("word/document.xml", "<w:p><w:t>aberto")]), 1000).is_err());
}

#[test]
fn nomes_de_entradas_do_zip_com_caminhos_estranhos_nao_fazem_mal() {
    // Só se lê dentro do zip: nada é extraído para o disco.
    let z = zip(&[("../../fora.xml", "<x/>"), ("word/document.xml", "<w:p xmlns:w=\"w\"><w:r><w:t>ok</w:t></w:r></w:p>")]);
    assert_eq!(office::documento(&z, 1000).unwrap().texto, "ok");
}

// ---------------------------------------------------------------------------
// Para o Claude
// ---------------------------------------------------------------------------

#[test]
fn cada_tipo_vai_no_bloco_certo() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let csv = ficheiro("dados.csv", "x,y\n1,2", &p);
    let pdf = bytes("Tema 1.pdf", b"%PDF-1.4 falso", &p);
    let imagem = png("quadro.png", &p);
    let nomes: Vec<String> = [csv, pdf, imagem].iter().map(|o| anexos::juntar(o, &aula, anexos::PASTA).unwrap()).collect();

    let b = anexos::blocos(&nomes, &aula, anexos::PASTA, anexos::MAXIMO_CARACTERES);
    assert_eq!(b.len(), 5);
    assert_eq!(b[0], Bloco::Texto("Ficheiro \"dados.csv\":\n\n<ficheiro>\nx,y\n1,2\n</ficheiro>".into()));
    assert_eq!(b[1], Bloco::Texto("Ficheiro \"Tema 1.pdf\":".into()));
    assert_eq!(b[2], Bloco::Pdf { base64: "JVBERi0xLjQgZmFsc28=".into() });
    assert_eq!(b[3], Bloco::Texto("Ficheiro \"quadro.jpg\":".into()));
    assert!(matches!(&b[4], Bloco::Imagem { tipo, .. } if tipo == "image/jpeg"));
}

#[test]
fn o_office_vai_em_texto_e_um_que_nao_se_le_fica_so_com_o_aviso() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let nomes = vec![
        anexos::juntar(&bytes("notas.xlsx", &folha_de_exemplo(), &p), &aula, anexos::PASTA).unwrap(),
        anexos::juntar(&bytes("estragado.docx", b"isto nao e um zip", &p), &aula, anexos::PASTA).unwrap(),
    ];
    let (b, avisos) = anexos::blocos_com_avisos(&nomes, &aula, anexos::PASTA, anexos::MAXIMO_CARACTERES);
    let t = textos(&b);
    assert!(t[0].starts_with("Ficheiro \"notas.xlsx\":\n\n<ficheiro>\n## Folha \"Notas\"\nNome,Nota"));
    assert!(t[0].ends_with("\n</ficheiro>"));
    assert_eq!(t[1], "Ficheiro \"estragado.docx\": não foi possível lê-lo.");
    assert_eq!(avisos.len(), 1);
    assert!(avisos[0].contains("estragado.docx"), "{avisos:?}");
}

#[test]
fn texto_muito_grande_e_cortado() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let origem = ficheiro("log.txt", &"a".repeat(anexos::MAXIMO_CARACTERES + 50), &p);
    let nome = anexos::juntar(&origem, &aula, anexos::PASTA).unwrap();
    let b = anexos::blocos(&[nome], &aula, anexos::PASTA, anexos::MAXIMO_CARACTERES);
    let Bloco::Texto(t) = &b[0] else { panic!("esperava texto") };
    assert!(t.contains("\n… (cortado: o ficheiro tem mais 50 caracteres)\n</ficheiro>"), "{} caracteres", t.chars().count());
    assert!(t.chars().count() < anexos::MAXIMO_CARACTERES + 200);
}

#[test]
fn texto_que_nao_e_utf8_le_se_como_latin1() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let nome = anexos::juntar(&bytes("velho.txt", b"Aten\xE7\xE3o", &p), &aula, anexos::PASTA).unwrap();
    let b = anexos::blocos(&[nome], &aula, anexos::PASTA, 1000);
    assert_eq!(b, vec![Bloco::Texto("Ficheiro \"velho.txt\":\n\n<ficheiro>\nAtenção\n</ficheiro>".into())]);
}

#[test]
fn das_perguntas_anteriores_vao_os_mais_recentes_que_cabem() {
    // Do mais recente para o mais antigo; um que não cabe fica de fora, mas os seguintes mais pequenos ainda entram.
    let escolhidos = anexos::que_cabem(&[("c.png".into(), 600), ("b.pdf".into(), 900), ("a.csv".into(), 300)], 1000);
    assert_eq!(escolhidos, vec!["c.png", "a.csv"]);
    assert!(anexos::que_cabem(&[("a.csv".into(), 10)], 0).is_empty());
}

#[test]
fn os_pdfs_da_aula_tiram_espaco_aos_ficheiros() {
    // Os desta pergunta vão sempre; dos anteriores, os mais recentes que ainda cabem.
    let r = anexos::para_o_pedido(&[("a.png".into(), 300)], &[("b.pdf".into(), 500), ("c.csv".into(), 100)], 450).unwrap();
    assert_eq!(r.0, vec!["a.png"]);
    assert_eq!(r.1, vec!["c.csv"]);
    // Nunca mais do que o máximo de uma pergunta, mesmo com espaço no pedido.
    let grande = anexos::TAMANHO_MAXIMO;
    let r = anexos::para_o_pedido(&[("a.png".into(), grande - 10)], &[("b.png".into(), 20)], 3 * grande).unwrap();
    assert!(r.1.is_empty());
    // Os desta pergunta já não cabem com os PDFs da aula: não se envia.
    assert!(anexos::para_o_pedido(&[("a.png".into(), 300)], &[], 200).is_none());
}

#[test]
fn uma_pagina_em_png_passa_a_jpeg_sem_mudar_de_tamanho() {
    let jpeg = anexos::imagem_para_jpeg(&png_de(160, 90, [0, 0, 0, 0]), 80).unwrap();
    assert_eq!(image::guess_format(&jpeg).unwrap(), ImageFormat::Jpeg);
    let imagem = image::load_from_memory(&jpeg).unwrap();
    assert_eq!(imagem.dimensions(), (160, 90));
    let [r, g, b] = imagem.to_rgb8().get_pixel(80, 45).0;
    assert!(r > 250 && g > 250 && b > 250, "o fundo transparente fica branco");
    assert!(anexos::imagem_para_jpeg(b"nao e uma imagem", 80).is_err());
}

// ---------------------------------------------------------------------------
// Ronda 1 de correções
// ---------------------------------------------------------------------------

fn crc32(dados: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in dados {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// Um PNG de poucos bytes que diz ter `largura` × `altura` (RGBA, 8 bits): só o cabeçalho é verdadeiro.
fn png_que_mente(largura: u32, altura: u32) -> Vec<u8> {
    fn bloco(tipo: &[u8; 4], dados: &[u8]) -> Vec<u8> {
        let mut b = (dados.len() as u32).to_be_bytes().to_vec();
        let mut miolo = tipo.to_vec();
        miolo.extend(dados);
        b.extend(&miolo);
        b.extend(crc32(&miolo).to_be_bytes());
        b
    }
    let mut ihdr = largura.to_be_bytes().to_vec();
    ihdr.extend(altura.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend(bloco(b"IHDR", &ihdr));
    png.extend(bloco(b"IDAT", &[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]));
    png.extend(bloco(b"IEND", &[]));
    png
}

#[test]
fn uma_imagem_com_pixeis_a_mais_e_recusada_antes_de_se_descodificar() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    let origem = bytes("Enorme.png", &png_que_mente(25_000, 25_000), &p);
    assert!(origem.metadata().unwrap().len() < 200);
    let erro = anexos::juntar(&origem, &aula, anexos::PASTA).unwrap_err();
    assert!(matches!(erro, ErroAnexo::ImagemGrandeDemais { .. }), "{erro:?}");
    let msg = erro.to_string();
    assert!(msg.contains("\"Enorme.png\"") && msg.contains("píxeis") && msg.contains("25000"), "{msg}");
    assert!(!aula.join("anexos-chat/Enorme.jpg").exists());
}

fn sheet_zip(partilhadas: &[String], folha: &str) -> Vec<u8> {
    let si: String = partilhadas.iter().map(|t| format!("<si><t>{t}</t></si>")).collect();
    zip(&[
        ("xl/workbook.xml", r#"<workbook xmlns:r="x"><sheets><sheet name="A" r:id="rId1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#),
        ("xl/sharedStrings.xml", &format!("<sst>{si}</sst>")),
        ("xl/worksheets/sheet1.xml", folha),
    ])
}

#[test]
fn uma_linha_enorme_nao_enche_a_memoria_e_fica_cortada() {
    let texto = "y".repeat(200);
    let celulas: String = (0..20_000).map(|_| r#"<c t="s"><v>0</v></c>"#).collect();
    let z = sheet_zip(&[texto], &format!("<worksheet><sheetData><row>{celulas}</row></sheetData></worksheet>"));
    let t = office::folha(&z, 500).unwrap();
    assert!(t.cortado);
    assert!(t.texto.chars().count() <= 500, "{}", t.texto.chars().count());
    assert!(t.texto.contains("yyyy"));
}

#[test]
fn os_textos_partilhados_tem_teto_de_numero_e_de_caracteres_e_o_corte_diz_se() {
    let muitas: Vec<String> = (0..50).map(|i| format!("t{i}")).collect();
    let folha = r#"<worksheet><sheetData><row><c r="A1" t="s"><v>3</v></c><c r="B1" t="s"><v>40</v></c></row></sheetData></worksheet>"#;
    let z = sheet_zip(&muitas, folha);
    let livre = office::folha(&z, 1000).unwrap();
    assert_eq!((livre.cortado, livre.texto.as_str()), (false, "## Folha \"A\"\nt3,t40"));
    let por_numero = office::folha_com_teto(&z, 1000, office::Teto { partilhados: 10, caracteres_partilhados: 1_000_000 }).unwrap();
    assert!(por_numero.cortado);
    assert_eq!(por_numero.texto, "## Folha \"A\"\nt3");
    let compridas: Vec<String> = (0..5).map(|_| "z".repeat(100)).collect();
    let z = sheet_zip(&compridas, r#"<worksheet><sheetData><row><c t="s"><v>4</v></c></row></sheetData></worksheet>"#);
    let por_caracteres = office::folha_com_teto(&z, 1000, office::Teto { partilhados: 1000, caracteres_partilhados: 250 }).unwrap();
    assert!(por_caracteres.cortado);
}

#[test]
fn a_ordem_dos_slides_vem_do_presentation_xml() {
    let slide = |t: &str| format!(r#"<p:sld xmlns:a="a"><a:p><a:r><a:t>{t}</a:t></a:r></a:p></p:sld>"#);
    let z = zip(&[
        (
            "ppt/presentation.xml",
            r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId7"/><p:sldId id="257" r:id="rId3"/></p:sldIdLst></p:presentation>"#,
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationships><Relationship Id="rId3" Target="slides/slide10.xml"/><Relationship Id="rId7" Target="slides/slide2.xml"/><Relationship Id="rId9" Target="slides/slide1.xml"/></Relationships>"#,
        ),
        ("ppt/slides/slide1.xml", &slide("Órfão")),
        ("ppt/slides/slide2.xml", &slide("Primeiro")),
        ("ppt/slides/slide10.xml", &slide("Segundo")),
    ]);
    assert_eq!(office::apresentacao(&z, 1000).unwrap().texto, "## Slide 1\nPrimeiro\n\n## Slide 2\nSegundo");
    // Sem a lista, volta ao número do ficheiro.
    let sem = zip(&[("ppt/slides/slide2.xml", &slide("B")), ("ppt/slides/slide1.xml", &slide("A"))]);
    assert_eq!(office::apresentacao(&sem, 1000).unwrap().texto, "## Slide 1\nA\n\n## Slide 2\nB");
    // A lista estragada também.
    let estragada = zip(&[("ppt/presentation.xml", "<p:presentation><p:sldIdLst>"), ("ppt/slides/slide1.xml", &slide("A"))]);
    assert_eq!(office::apresentacao(&estragada, 1000).unwrap().texto, "## Slide 1\nA");
}

#[test]
fn gravar_um_ficheiro_novo_nunca_substitui_um_que_existe() {
    let p = Pasta::nova();
    let destino = p.caminho("a/x.csv");
    fs::create_dir_all(destino.parent().unwrap()).unwrap();
    nucleo::disco::gravar_bytes_novo(&destino, b"um").unwrap();
    let erro = nucleo::disco::gravar_bytes_novo(&destino, b"dois").unwrap_err();
    assert!(matches!(erro, nucleo::disco::ErroDisco::JaExiste), "{erro:?}");
    assert_eq!(fs::read(&destino).unwrap(), b"um");
    assert_eq!(nomes_na_pasta(&p.caminho("a")), vec!["x.csv"], "sem temporários");
}

#[cfg(unix)]
#[test]
fn um_erro_a_ver_se_o_nome_existe_nao_o_da_como_livre() {
    let p = Pasta::nova();
    let pasta = p.caminho("pasta");
    escrever(&pasta.join("a.csv"), "x");
    let Some(_g) = SemAcesso::tirar(&pasta) else { return };
    let nome = anexos::nome_livre("a.csv", &pasta);
    assert_ne!(nome, "a.csv");
    assert_ne!(nome, "a 2.csv", "nem os seguintes se podem ver");
}

#[cfg(unix)]
#[test]
fn se_nao_se_apagam_as_paginas_antigas_o_pdf_nao_fica() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    escrever(&aula.join("aula.json"), r#"{"titulo":"A","data":"2026-10-24T10:00:00Z"}"#);
    escrever(&aula.join("slides-pdf-2/fundo/pagina-01.jpg"), "antiga");
    fs::write(aula.join("slides-professor.pdf"), b"%PDF-1").unwrap();
    let Some(_g) = SemAcesso::tirar(&aula.join("slides-pdf-2/fundo")) else { return };
    let erro = materiais::juntar_pdf(&bytes("Tema 2.pdf", b"%PDF-2", &p), &aula).unwrap_err();
    assert!(erro.to_string().contains("páginas"), "{erro}");
    assert!(!aula.join("slides-professor-2.pdf").exists(), "o PDF novo nunca chegou a ser escrito");
    assert!(aula.join("slides-pdf-2/fundo").exists());
    assert!(!fs::read_to_string(aula.join("aula.json")).unwrap().contains("nomesPDFs"));
}

// ---------------------------------------------------------------------------
// Ronda 2 de correções
// ---------------------------------------------------------------------------

fn pptx_com_alvos(alvos: &[&str], extras: &[(&str, &str)]) -> Vec<u8> {
    let slide = |t: &str| format!(r#"<p:sld xmlns:a="a"><a:p><a:r><a:t>{t}</a:t></a:r></a:p></p:sld>"#);
    let ids: String = (1..=alvos.len()).map(|i| format!(r#"<p:sldId id="{}" r:id="rId{i}"/>"#, 255 + i)).collect();
    let apresentacao = format!(r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst>{ids}</p:sldIdLst></p:presentation>"#);
    let rels: String = alvos.iter().enumerate().map(|(i, a)| format!(r#"<Relationship Id="rId{}" Target="{a}"/>"#, i + 1)).collect();
    let rels = format!("<Relationships>{rels}</Relationships>");
    let (s1, s2, s3, s4) = (slide("Um"), slide("Dois"), slide("Três"), slide("Quatro"));
    let mut entradas: Vec<(&str, &str)> = vec![
        ("ppt/presentation.xml", &apresentacao),
        ("ppt/_rels/presentation.xml.rels", &rels),
        ("ppt/slides/slide1.xml", &s1),
        ("ppt/slides/slide2.xml", &s2),
        ("ppt/slides/slide3.xml", &s3),
        ("ppt/slides/slide4.xml", &s4),
    ];
    entradas.retain(|(nome, _)| !extras.iter().any(|(e, _)| e == nome));
    entradas.extend_from_slice(extras);
    zip(&entradas)
}

#[test]
fn os_alvos_dos_slides_levam_se_pelo_caminho_normalizado() {
    // Absoluto, com `..`, com `./`, e com `..` a mais (nunca passa da raiz do zip).
    let z = pptx_com_alvos(&["/ppt/slides/slide4.xml", "../ppt/slides/slide3.xml", "./slides/slide2.xml", "slides/../slides/slide1.xml"], &[]);
    assert_eq!(office::apresentacao(&z, 1000).unwrap().texto, "## Slide 1\nQuatro\n\n## Slide 2\nTrês\n\n## Slide 3\nDois\n\n## Slide 4\nUm");
    let acima = pptx_com_alvos(&["../../../ppt/slides/slide3.xml", "slides/slide1.xml"], &[]);
    assert_eq!(office::apresentacao(&acima, 1000).unwrap().texto, "## Slide 1\nTrês\n\n## Slide 2\nUm");
}

#[test]
fn se_um_alvo_nao_se_resolve_volta_a_ordem_dos_ficheiros_sem_perder_slides() {
    let z = pptx_com_alvos(&["slides/slide3.xml", "slides/nao-existe.xml", "slides/slide1.xml"], &[]);
    let t = office::apresentacao(&z, 1000).unwrap().texto;
    assert_eq!(t, "## Slide 1\nUm\n\n## Slide 2\nDois\n\n## Slide 3\nTrês\n\n## Slide 4\nQuatro");
}

#[test]
fn um_slide_listado_que_nao_se_abre_e_erro() {
    // Um slide cujo XML não se lê: o erro sobe (e vira um aviso), o slide não desaparece em silêncio.
    let xml = r#"<p:sld xmlns:a="a"><a:p><a:r><a:t>aberto"#;
    let z = pptx_com_alvos(&["slides/slide1.xml", "slides/slide2.xml"], &[("ppt/slides/slide2.xml", xml)]);
    assert!(office::apresentacao(&z, 1000).is_err());
}

#[test]
fn a_nova_ordem_apaga_as_paginas_antigas_antes_de_escrever_o_pdf() {
    let p = Pasta::nova();
    let aula = p.caminho("aula");
    escrever(&aula.join("aula.json"), r#"{"titulo":"A","data":"2026-10-24T10:00:00Z"}"#);
    escrever(&aula.join("slides-pdf-2/pagina-01.jpg"), "antiga");
    fs::write(aula.join("slides-professor.pdf"), b"%PDF-1").unwrap();
    let falha = |_: &Path, _: &nucleo::modelos::AulaMeta| Err(nucleo::disco::ErroDisco::Escrita("sem espaço".into()));
    let erro = materiais::juntar_pdf_com(&bytes("Tema 2.pdf", b"%PDF-2", &p), &aula, &falha).unwrap_err();
    assert!(erro.to_string().contains("sem espaço"), "{erro}");
    assert!(!aula.join("slides-professor-2.pdf").exists(), "sem PDF");
    assert!(!aula.join("slides-pdf-2").exists(), "sem páginas antigas");
    assert!(!fs::read_to_string(aula.join("aula.json")).unwrap().contains("nomesPDFs"));
    // Tentar outra vez, agora a sério, junta-o.
    assert_eq!(materiais::juntar_pdf(&bytes("Tema 2.pdf", b"%PDF-2", &p), &aula).unwrap(), 2);
}
