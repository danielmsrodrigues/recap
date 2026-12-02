//! O que a app pergunta ao PC fora da fila: onde está o Claude Code, a memória, a placa gráfica, as cores.

use nucleo::claude::processo::EntornoBusca;
use nucleo::ClaudeCode;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// A cor de destaque do Windows, no tom certo para cada tema (`#rrggbb`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cores {
    pub claro: String,
    pub escuro: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abrir {
    /// Na app dele.
    NaApp,
    /// No Bloco de Notas: o que o Windows corria (um `.js`, por exemplo) só se lê.
    ComoTexto,
    /// Escolhido no Explorador.
    NaPasta,
}

pub trait Sistema: Send + Sync {
    fn procurar_claude(&self, caminho: &str) -> Option<PathBuf>;
    /// Corre-o (até 10 s). `None` se não respondeu.
    fn versao_do_claude(&self, claude: &Path) -> Option<String>;
    fn sessao_do_claude(&self) -> bool;
    fn memoria_gb(&self) -> u64;
    fn tem_gpu(&self) -> bool;
    fn cores(&self) -> Option<Cores>;
    /// Abre uma pasta no Explorador.
    fn mostrar_pasta(&self, pasta: &Path) -> Result<(), String>;
    /// Abre um endereço http(s), já confirmado, no browser.
    fn abrir_ligacao(&self, url: &str) -> Result<(), String>;
    /// Abre um ficheiro. Quem chama já confirmou que não é um programa, ou pede `Abrir::ComoTexto`.
    fn abrir_ficheiro(&self, ficheiro: &Path, como: Abrir) -> Result<(), String>;
    /// Manda um ficheiro ou uma pasta para a Reciclagem. Se não der, não se apaga nada.
    fn para_o_lixo(&self, caminho: &Path) -> Result<(), String>;
}

pub struct SistemaReal;

impl Sistema for SistemaReal {
    fn procurar_claude(&self, caminho: &str) -> Option<PathBuf> {
        ClaudeCode::localizar(caminho)
    }

    fn versao_do_claude(&self, claude: &Path) -> Option<String> {
        ClaudeCode::nova(claude.to_path_buf()).versao()
    }

    /// No Windows o Claude Code guarda a sessão neste ficheiro. Só se vê se existe: o que lá está é dele.
    fn sessao_do_claude(&self) -> bool {
        let Some(casa) = EntornoBusca::atual().casa else { return false };
        std::fs::metadata(casa.join(".claude").join(".credentials.json")).is_ok_and(|m| m.is_file() && m.len() > 2)
    }

    fn memoria_gb(&self) -> u64 {
        crate::plataforma::memoria_gb()
    }

    fn tem_gpu(&self) -> bool {
        crate::plataforma::tem_gpu()
    }

    fn cores(&self) -> Option<Cores> {
        crate::plataforma::cores()
    }

    fn mostrar_pasta(&self, pasta: &Path) -> Result<(), String> {
        crate::plataforma::mostrar_pasta(pasta)
    }

    fn abrir_ligacao(&self, url: &str) -> Result<(), String> {
        crate::plataforma::abrir_ligacao(url)
    }

    fn abrir_ficheiro(&self, ficheiro: &Path, como: Abrir) -> Result<(), String> {
        crate::plataforma::abrir_ficheiro(ficheiro, como)
    }

    fn para_o_lixo(&self, caminho: &Path) -> Result<(), String> {
        crate::plataforma::para_o_lixo(caminho)
    }
}
