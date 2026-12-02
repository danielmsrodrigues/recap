//! Os PDFs de slides publicados pelo professor e juntados à aula (`PDFProfessor` e `Disco.pdfsProfessor` do Mac).
//! Uma aula pode ter vários (um por tema, por exemplo); cada um pode ter sido dado só em parte, ou nada, nesta aula.
//!
//! ```text
//! slides-professor.pdf     → páginas em slides-pdf/pagina-NN.jpg    (PDF 1, o único das aulas antigas)
//! slides-professor-2.pdf   → páginas em slides-pdf-2/pagina-NN.jpg  (PDF 2)
//! ```

use crate::biblioteca::numero_pdf_professor;
use crate::disco::{caminho_fs, listar, ErroDisco};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfProfessor {
    /// Número do PDF na aula. Não muda quando se remove outro: os apontamentos já feitos apontam para as páginas dele.
    pub numero: u32,
    /// Nome do ficheiro original (as aulas antigas não o guardaram).
    pub nome: Option<String>,
}

impl PdfProfessor {
    pub fn ficheiro(&self) -> String {
        if self.numero == 1 {
            "slides-professor.pdf".to_string()
        } else {
            format!("slides-professor-{}.pdf", self.numero)
        }
    }

    /// A pasta das imagens das páginas, relativa à pasta da aula.
    pub fn pasta_paginas(&self) -> String {
        if self.numero == 1 {
            "slides-pdf".to_string()
        } else {
            format!("slides-pdf-{}", self.numero)
        }
    }

    /// Como aparece na app: o nome original, sem a extensão.
    pub fn titulo(&self) -> String {
        match self.nome.as_deref() {
            Some(nome) if !nome.is_empty() => sem_extensao(nome).to_string(),
            _ => format!("PDF {}", self.numero),
        }
    }

    pub fn caminho(&self, aula: &Path) -> PathBuf {
        aula.join(self.ficheiro())
    }

    /// O número do PDF a partir do nome do ficheiro na pasta da aula, ou `None` se não é um PDF do professor.
    pub fn numero_do_ficheiro(nome: &str) -> Option<u32> {
        numero_pdf_professor(nome)
    }
}

/// O nome sem a última extensão (`deletingPathExtension`): "Tema 3.1.PDF" fica "Tema 3.1".
fn sem_extensao(nome: &str) -> &str {
    match nome.rfind('.') {
        Some(i) if i > 0 && i + 1 < nome.len() => &nome[..i],
        _ => nome,
    }
}

/// Os PDFs do professor da aula, pelo número. `nomes` são os de `aula.json` (`nomesPDFs`).
pub fn pdfs_professor(aula: &Path, nomes: &BTreeMap<String, String>) -> Result<Vec<PdfProfessor>, ErroDisco> {
    let mut numeros: Vec<u32> = listar(aula)?.iter().filter_map(|e| PdfProfessor::numero_do_ficheiro(&e.nome)).collect();
    numeros.sort_unstable();
    Ok(numeros
        .into_iter()
        .map(|numero| {
            let mut pdf = PdfProfessor { numero, nome: None };
            pdf.nome = nomes.get(&pdf.ficheiro()).cloned();
            pdf
        })
        .collect())
}

/// Os bytes dos PDFs do professor da aula (o que um ficheiro que não se lê conta como zero).
pub fn tamanho_pdfs(aula: &Path) -> Result<u64, ErroDisco> {
    let mut total = 0;
    for pdf in pdfs_professor(aula, &BTreeMap::new())? {
        total += std::fs::metadata(caminho_fs(&pdf.caminho(aula))).map(|m| m.len()).unwrap_or(0);
    }
    Ok(total)
}
