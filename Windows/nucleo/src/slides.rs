//! Slides dentro dos apontamentos. O Claude marca onde entra cada slide com `![Slide 7 — título](slide:2/7)` (página
//! 7 do PDF 2 do professor) ou `![Slide 7 — título](slide:7)` (captura 7), e a app troca a marca pelo caminho da
//! imagem, relativo à pasta da aula (`slides-pdf-2/pagina-07.jpg`, `slides/<ficheiro>`). `SlidesNosApontamentos` do Mac.
//!
//! Desenhar as páginas dos PDFs é do sistema (no Windows, `Windows.Data.Pdf`, em `src-tauri/src/plataforma/pdf.rs`):
//! aqui só se pede, pelo `PaginasPdf`, e se guardam as imagens.

use crate::disco::{caminho_fs, criar_pastas, existe, gravar_bytes, ErroDisco};
use crate::modelos::Slide;
use crate::pdfs::{pdfs_professor, PdfProfessor};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Largura das imagens das páginas: nítidas no ecrã e no PDF, sem pesar.
pub const LARGURA_PAGINA: u32 = 1600;
/// A pasta das capturas dos slides.
pub const PASTA_SLIDES: &str = "slides";

/// Quem sabe ler PDFs: conta as páginas e desenha cada uma em JPEG. As páginas contam-se a partir de 1.
pub trait PaginasPdf {
    fn paginas(&self, pdf: &Path) -> Result<u32, String>;
    /// A página `pagina` (a primeira é 1) em JPEG, com `largura` píxeis de largura.
    fn imagem(&self, pdf: &Path, pagina: u32, largura: u32) -> Result<Vec<u8>, String>;
}

/// Um slide citado nos apontamentos: a página de um PDF do professor, ou uma captura (`pdf` vazio).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Referencia {
    pub pdf: Option<u32>,
    pub numero: u32,
}

pub fn nome_pagina(n: u32) -> String {
    format!("pagina-{n:02}.jpg")
}

/// Slide citado → caminho da imagem, com a mesma numeração que o Claude recebeu (PDF e página, ou capturas pela
/// ordem de `slides.json`).
pub fn imagens(paginas_pdf: &HashMap<u32, u32>, capturas: &[Slide]) -> HashMap<Referencia, String> {
    let mut mapa = HashMap::new();
    for (&numero, &total) in paginas_pdf {
        let pasta = PdfProfessor { numero, nome: None }.pasta_paginas();
        for pagina in 1..=total {
            mapa.insert(Referencia { pdf: Some(numero), numero: pagina }, format!("{pasta}/{}", nome_pagina(pagina)));
        }
    }
    for (i, s) in capturas.iter().enumerate() {
        mapa.insert(Referencia { pdf: None, numero: i as u32 + 1 }, format!("{PASTA_SLIDES}/{}", s.ficheiro));
    }
    mapa
}

/// Troca cada `![…](slide:P/N)` ou `![…](slide:N)` pelo caminho da imagem. As marcas de slides que não existem saem
/// do texto (com os espaços e a quebra de linha que as seguem).
///
/// A marca é `!\[([^\]\n]*)\]\(\s*slide:\s*(?:(\d+)\s*/\s*)?(\d+)\s*\)[ \t]*\n?`.
pub fn resolver(markdown: &str, imagens: &HashMap<Referencia, String>) -> String {
    let c: Vec<char> = markdown.chars().collect();
    let mut saida = String::with_capacity(markdown.len());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '!' {
            if let Some(m) = marca_em(&c, i) {
                if let Some(caminho) = m.referencia().and_then(|r| imagens.get(&r)) {
                    saida.push_str(&format!("![{}]({caminho})", m.legenda));
                    if m.com_quebra {
                        saida.push('\n');
                    }
                }
                i = m.fim;
                continue;
            }
        }
        saida.push(c[i]);
        i += 1;
    }
    saida
}

struct Marca {
    legenda: String,
    pdf: Option<String>,
    numero: String,
    fim: usize,
    com_quebra: bool,
}

impl Marca {
    /// `None` se um número é demasiado grande para existir.
    fn referencia(&self) -> Option<Referencia> {
        let numero = self.numero.parse().ok()?;
        let pdf = match &self.pdf {
            Some(p) => Some(p.parse().ok()?),
            None => None,
        };
        Some(Referencia { pdf, numero })
    }
}

fn marca_em(c: &[char], i: usize) -> Option<Marca> {
    let mut k = i;
    let ler = |k: &mut usize, esperado: &str| -> bool {
        let n = esperado.chars().count();
        if c.len() >= *k + n && c[*k..*k + n].iter().copied().eq(esperado.chars()) {
            *k += n;
            true
        } else {
            false
        }
    };
    let espacos = |k: &mut usize| {
        while *k < c.len() && c[*k].is_whitespace() {
            *k += 1;
        }
    };
    let digitos = |k: &mut usize| -> Option<String> {
        let inicio = *k;
        while *k < c.len() && c[*k].is_ascii_digit() {
            *k += 1;
        }
        (*k > inicio).then(|| c[inicio..*k].iter().collect())
    };
    if !ler(&mut k, "![") {
        return None;
    }
    let inicio_legenda = k;
    while k < c.len() && c[k] != ']' && c[k] != '\n' {
        k += 1;
    }
    let legenda: String = c[inicio_legenda..k].iter().collect();
    if !ler(&mut k, "](") {
        return None;
    }
    espacos(&mut k);
    if !ler(&mut k, "slide:") {
        return None;
    }
    espacos(&mut k);
    let primeiro = digitos(&mut k)?;
    // Com `P/N`: o primeiro número é o do PDF. Senão, é o da captura.
    let depois_do_primeiro = k;
    espacos(&mut k);
    let (pdf, numero) = if ler(&mut k, "/") {
        espacos(&mut k);
        match digitos(&mut k) {
            Some(n) => (Some(primeiro), n),
            None => return None,
        }
    } else {
        k = depois_do_primeiro;
        (None, primeiro)
    };
    espacos(&mut k);
    if !ler(&mut k, ")") {
        return None;
    }
    while k < c.len() && (c[k] == ' ' || c[k] == '\t') {
        k += 1;
    }
    let com_quebra = k < c.len() && c[k] == '\n';
    if com_quebra {
        k += 1;
    }
    Some(Marca { legenda, pdf, numero, fim: k, com_quebra })
}

// ---------------------------------------------------------------------------
// Imagens das páginas
// ---------------------------------------------------------------------------

/// O que se fez com as páginas de um PDF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaginasDoPdf {
    pub total: u32,
    /// As páginas que não se conseguiu desenhar (ou guardar): ficam de fora das imagens, as outras seguem.
    pub em_falta: Vec<u32>,
    pub avisos: Vec<String>,
}

/// As imagens das páginas de um PDF, na pasta dele. Só desenha as que faltam (apagar a pasta obriga a refazer).
/// Uma página que não se desenha não deita fora as outras: fica em `em_falta`, com um aviso. Só é erro o PDF não abrir
/// ou a pasta não se poder criar.
pub fn garantir_paginas(pdf: &PdfProfessor, aula: &Path, motor: &dyn PaginasPdf) -> Result<PaginasDoPdf, String> {
    let ficheiro = pdf.caminho(aula);
    let total = motor.paginas(&ficheiro).map_err(|e| format!("Não foi possível abrir o PDF dos slides {}: {e}", pdf.titulo()))?;
    let destino = aula.join(pdf.pasta_paginas());
    let faltam: Vec<u32> = (1..=total).filter(|&n| !existe(&destino.join(nome_pagina(n)))).collect();
    let mut feito = PaginasDoPdf { total, em_falta: Vec::new(), avisos: Vec::new() };
    if faltam.is_empty() {
        return Ok(feito);
    }
    criar_pastas(&destino).map_err(|e| format!("Não foi possível criar a pasta das páginas do PDF {}: {e}", pdf.titulo()))?;
    for n in faltam {
        let guardada = motor
            .imagem(&ficheiro, n, LARGURA_PAGINA)
            .map_err(|e| format!("Não foi possível desenhar a página {n} do PDF {}: {e}", pdf.titulo()))
            .and_then(|jpeg| {
                gravar_bytes(&destino.join(nome_pagina(n)), &jpeg)
                    .map_err(|e| format!("Não foi possível guardar a página {n} do PDF {}: {e}", pdf.titulo()))
            });
        if let Err(aviso) = guardada {
            feito.em_falta.push(n);
            feito.avisos.push(aviso);
        }
    }
    Ok(feito)
}

/// O que se conseguiu: o número de páginas de cada PDF (pelo número do PDF), as que faltam e o que correu mal.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PaginasGarantidas {
    pub paginas: HashMap<u32, u32>,
    pub em_falta: HashMap<u32, Vec<u32>>,
    pub avisos: Vec<String>,
}

impl PaginasGarantidas {
    /// O mapa das imagens para `resolver`, sem as páginas que não se desenharam: uma marca para elas sai do texto.
    pub fn imagens(&self, capturas: &[Slide]) -> HashMap<Referencia, String> {
        let mut mapa = imagens(&self.paginas, capturas);
        for (&pdf, faltam) in &self.em_falta {
            for &n in faltam {
                mapa.remove(&Referencia { pdf: Some(pdf), numero: n });
            }
        }
        mapa
    }
}

/// As imagens de todos os PDFs da aula, sem falhar: sem imagens os apontamentos fazem-se na mesma, só sem esses
/// slides. Um PDF que não abre fica de fora do mapa e com um aviso; um que abre mas tem páginas que não se desenham
/// fica, só sem essas páginas.
pub fn garantir_paginas_de_todos(aula: &Path, nomes: &BTreeMap<String, String>, motor: &dyn PaginasPdf) -> PaginasGarantidas {
    let mut feito = PaginasGarantidas::default();
    let pdfs = match pdfs_professor(aula, nomes) {
        Ok(p) => p,
        Err(e) => {
            feito.avisos.push(format!("Não foi possível ver os PDFs dos slides desta aula: {e}"));
            return feito;
        }
    };
    for pdf in pdfs {
        match garantir_paginas(&pdf, aula, motor) {
            Ok(r) => {
                feito.paginas.insert(pdf.numero, r.total);
                if !r.em_falta.is_empty() {
                    feito.em_falta.insert(pdf.numero, r.em_falta);
                }
                feito.avisos.extend(r.avisos);
            }
            Err(e) => feito.avisos.push(e),
        }
    }
    feito
}

/// Apaga as imagens das páginas de um PDF (o PDF foi removido ou trocado): refazem-se do PDF quando for preciso.
/// Se não se conseguem apagar é erro: páginas velhas ao lado de um PDF novo seriam páginas trocadas.
pub fn apagar_paginas(pdf: &PdfProfessor, aula: &Path) -> Result<(), ErroDisco> {
    match std::fs::remove_dir_all(caminho_fs(&aula.join(pdf.pasta_paginas()))) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ErroDisco::Escrita(e.to_string())),
    }
}
