//! Uma aula aberta para trabalhar: a pasta dela, a cadeira e as preferências do curso a que pertence, relidas do disco
//! de cada vez. Sem saber ao certo a língua e o glossário não se começa: uma transcrição na língua errada é para sempre.

use crate::biblioteca::{alterar_aula, mesmo_caminho, Aula, Biblioteca, Cadeira, Preferencias};
use crate::disco::{existe, falta, gravar, gravar_bytes, insistir, ler, remover_ficheiro, Documento, ErroDisco};
use crate::lingua::LinguaApontamentos;
use crate::modelos::Transcricao;
use crate::transcricao::IdiomaAula;
use std::fmt;
use std::path::Path;

pub const AULA_JSON: &str = "aula.json";
pub const TRANSCRICAO_JSON: &str = "transcricao.json";
pub const TRANSCRICAO_TXT: &str = "transcricao.txt";

#[derive(Debug, Clone, PartialEq)]
pub enum ErroAula {
    /// A aula não é de nenhum curso da pasta das aulas (mudou-se a pasta, ou a aula saiu dela).
    ForaDaPasta,
    Desapareceu,
    /// `_recap/definicoes.json` existe mas não se leu (`ErroPreferencias.porLer`).
    PreferenciasPorLer,
    /// O `cadeira.json` existe mas não se leu: é ele que diz a língua e o glossário.
    CadeiraPorLer(ErroDisco),
    PorLer(ErroDisco),
    /// Há `transcricao.json`, mas não se lê. Não se refaz por cima.
    TranscricaoPorLer(ErroDisco),
}

impl fmt::Display for ErroAula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroAula::ForaDaPasta => write!(f, "Esta aula já não está na pasta das aulas."),
            ErroAula::Desapareceu => write!(f, "A pasta da aula desapareceu."),
            ErroAula::PreferenciasPorLer => write!(
                f,
                "As definições deste curso ainda não se leram: estão a chegar do iCloud, ou não se consegue ler o ficheiro _recap/definicoes.json. Tenta daqui a pouco."
            ),
            ErroAula::CadeiraPorLer(e) => write!(
                f,
                "As definições desta cadeira ainda não se leram: estão a chegar da nuvem, ou não se consegue ler o ficheiro cadeira.json. Tenta daqui a pouco. ({e})"
            ),
            ErroAula::PorLer(e) => write!(f, "Não foi possível ler esta aula: {e}."),
            ErroAula::TranscricaoPorLer(e) => write!(
                f,
                "Esta aula já tem uma transcrição, mas não se consegue ler o ficheiro transcricao.json ({e}). Se está a chegar da nuvem, tenta daqui a pouco; se está estragado, apaga-o para transcrever de novo."
            ),
        }
    }
}

impl std::error::Error for ErroAula {}

#[derive(Debug, Clone)]
pub struct AulaAberta {
    pub aula: Aula,
    pub cadeira: Cadeira,
    pub preferencias: Preferencias,
}

impl AulaAberta {
    /// A língua em que a cadeira é dada: a dela, se a tiver (e se a conhecermos), ou a das preferências do curso.
    pub fn idioma(&self) -> IdiomaAula {
        let da_cadeira = self.cadeira.meta.idioma.as_deref().and_then(|c| IdiomaAula::TODOS.into_iter().find(|i| i.codigo() == c));
        da_cadeira.unwrap_or_else(|| IdiomaAula::de_codigo(&self.preferencias.definicoes.idioma_aulas))
    }

    /// A língua em que o Claude escreve.
    pub fn lingua(&self) -> LinguaApontamentos {
        LinguaApontamentos::de_texto(&self.preferencias.definicoes.lingua_apontamentos).unwrap_or_default()
    }
}

pub fn abrir(b: &Biblioteca, pasta: &Path) -> Result<AulaAberta, ErroAula> {
    if falta(pasta) {
        return Err(ErroAula::Desapareceu);
    }
    let curso = b.curso_da_aula(pasta).ok_or(ErroAula::ForaDaPasta)?;
    let preferencias = b.preferencias(&curso);
    if preferencias.por_ler.is_some() {
        return Err(ErroAula::PreferenciasPorLer);
    }
    let cadeiras = b.cadeiras(&curso).map_err(ErroAula::PorLer)?;
    let cadeira = cadeiras.into_iter().find(|c| pasta.parent().is_some_and(|p| mesmo_caminho(&c.pasta, p))).ok_or(ErroAula::ForaDaPasta)?;
    if let Some(e) = &cadeira.por_listar {
        return Err(ErroAula::PorLer(e.clone()));
    }
    if let Some(e) = &cadeira.meta_por_ler {
        return Err(ErroAula::CadeiraPorLer(e.clone()));
    }
    if let Some(a) = cadeira.aulas_por_ler.iter().find(|a| mesmo_caminho(&a.pasta, pasta)) {
        return Err(ErroAula::PorLer(a.erro.clone()));
    }
    let aula = cadeira.aulas.iter().find(|a| mesmo_caminho(&a.pasta, pasta)).cloned().ok_or(ErroAula::ForaDaPasta)?;
    Ok(AulaAberta { aula, cadeira, preferencias })
}

/// `None` só se não houver ficheiro: um que existe mas não se lê é um erro, para não se transcrever por cima.
pub fn ler_transcricao(pasta: &Path) -> Result<Option<Transcricao>, ErroAula> {
    match insistir(|| ler::<Transcricao>(&pasta.join(TRANSCRICAO_JSON))) {
        Ok(d) => Ok(Some(d.valor)),
        Err(ErroDisco::NaoExiste) => Ok(None),
        Err(e) => Err(ErroAula::TranscricaoPorLer(e)),
    }
}

/// Guarda a transcrição nova. O `transcricao.json` é o último a entrar e é ele que conta: antes dele não há
/// transcrição, depois dele está inteira. Falhar só o `aula.json` não a deita fora (são horas de trabalho): devolve-se
/// o erro e `completar_transcricao` trata dele quando se voltar a pegar na aula.
pub fn guardar_transcricao(pasta: &Path, t: &Transcricao) -> Result<Result<(), ErroDisco>, ErroDisco> {
    let txt = pasta.join(TRANSCRICAO_TXT);
    gravar_bytes(&txt, t.texto_com_timestamps().as_bytes())?;
    if let Err(e) = gravar(&pasta.join(TRANSCRICAO_JSON), &Documento::novo(t.clone())) {
        let _ = remover_ficheiro(&txt);
        return Err(e);
    }
    Ok(alterar_aula(pasta, |m| {
        m.duracao = Some(t.duracao);
        m.modelo_whisper = Some(t.modelo.clone());
    }))
}

/// O que ficou por gravar de uma transcrição já guardada (a app fechou-se a meio): só escreve o que faltar.
pub fn completar_transcricao(pasta: &Path, t: &Transcricao) -> Result<(), ErroDisco> {
    let txt = pasta.join(TRANSCRICAO_TXT);
    if !existe(&txt) {
        gravar_bytes(&txt, t.texto_com_timestamps().as_bytes())?;
    }
    let meta = ler::<crate::modelos::AulaMeta>(&pasta.join(AULA_JSON))?.valor;
    if meta.duracao.is_some() {
        return Ok(());
    }
    alterar_aula(pasta, |m| {
        m.duracao = Some(t.duracao);
        m.modelo_whisper.get_or_insert_with(|| t.modelo.clone());
    })
}
