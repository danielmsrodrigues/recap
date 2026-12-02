//! Apoio aos testes da biblioteca e da procura: pastas temporárias e aulas inventadas.
#![allow(dead_code)]

use chrono::{DateTime, Local, TimeZone, Utc};
use nucleo::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Pasta temporária que se apaga sozinha.
pub struct Pasta(pub PathBuf);

impl Pasta {
    pub fn nova() -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("recap-bib-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }
    pub fn caminho(&self, nome: &str) -> PathBuf {
        self.0.join(nome)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Meio-dia local de um dia.
pub fn dia(ano: i32, mes: u32, dia: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(ano, mes, dia, 12, 0, 0).unwrap()
}

/// Escreve `pasta/aula.json` (cria a pasta) com o título e a data.
pub fn escrever_aula(pasta: &Path, titulo: &str, data: DateTime<Local>) {
    fs::create_dir_all(pasta).unwrap();
    let meta = AulaMeta::nova(titulo, data.with_timezone(&Utc), None);
    gravar(&pasta.join("aula.json"), &Documento::novo(meta)).unwrap();
}

/// Como acima, com a data de criação à escolha (para desempates).
pub fn escrever_aula_criada(pasta: &Path, titulo: &str, data: DateTime<Local>, criada: DateTime<Local>) {
    fs::create_dir_all(pasta).unwrap();
    let mut meta = AulaMeta::nova(titulo, data.with_timezone(&Utc), None);
    meta.criada_em = criada.with_timezone(&Utc);
    gravar(&pasta.join("aula.json"), &Documento::novo(meta)).unwrap();
}

pub fn escrever(caminho: &Path, texto: &str) {
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    fs::write(caminho, texto).unwrap();
}

pub fn nomes_na_pasta(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}
