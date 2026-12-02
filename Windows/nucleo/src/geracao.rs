//! Os apontamentos de uma aula já transcrita (`PipelineRunner.gerarApontamentos`, sem o guia, as pistas de exame e as
//! ligações, que são da fase 3): o pedido ao Claude, as explicações 💡, os slides, o título e a secção da cadeira.
//!
//! Tudo se junta em memória e só no fim se escreve, com os apontamentos anteriores já copiados. Cancelar ou falhar
//! antes disso não altera nenhum ficheiro.

use crate::aula::{self, ErroAula, AULA_JSON};
use crate::biblioteca::{alterar_aula, Biblioteca};
use crate::claude::{Claude, ErroClaude, Esforco, Evento, Pedido};
use crate::disco::{e_ficheiro, falta, gravar_bytes, ler, ler_bytes, ErroDisco};
use crate::explicacoes;
use crate::ficha::{escrever_excerto, separar};
use crate::lingua::Rotulos;
use crate::modelos::{formatar_inteiro, AulaMeta, Geracao, Slide};
use crate::pedido::{conteudo, ContextoAula};
use crate::prompts::{aplicar, SISTEMA_NOTAS};
use crate::slides::{garantir_paginas_de_todos, resolver, PaginasPdf};
use crate::titulo;
use crate::transcricao::IdiomaAula;
use std::cell::Cell;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub const APONTAMENTOS_MD: &str = "apontamentos.md";
/// A versão anterior, guardada antes de cada regeneração.
pub const APONTAMENTOS_ANTERIOR_MD: &str = "apontamentos.anterior.md";
/// As secções do guia que a aula tocou: só o Mac o escreve (`SeccoesGuardadas`).
const GUIA_AULA_JSON: &str = "guia-aula.json";
const PROGRAMA_PDF: &str = "programa.pdf";
/// O tecto da resposta (`NotesGenerator.maxTokens`).
pub const MAX_TOKENS: u32 = 64_000;

// ---------------------------------------------------------------------------
// Pode-se gerar?
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PodeGerar {
    Sim,
    /// A cadeira tem guia de estudo, que o Windows ainda não usa: avisa-se antes.
    SimSemGuia,
    /// Há apontamentos que o Mac fez com o guia: gerá-los aqui perdia as citações.
    NaoTemGuiaDoMac,
}

impl PodeGerar {
    /// O que dizer a quem vai gerar.
    pub fn mensagem(self) -> Option<&'static str> {
        match self {
            PodeGerar::Sim => None,
            PodeGerar::SimSemGuia => {
                Some("Esta cadeira tem guia de estudo, mas o Recap para Windows ainda não o usa: os apontamentos saem sem as citações do guia.")
            }
            PodeGerar::NaoTemGuiaDoMac => {
                Some("Estes apontamentos usam o guia de estudo. Volta a gerá-los no Mac, para não perderes as citações do guia.")
            }
        }
    }
}

/// Só impede voltar a gerar: sem `apontamentos.md` não há citações a perder. Um ficheiro que não se consegue ver conta
/// como existente.
pub fn pode_gerar(aula: &Path, cadeira: &Path) -> PodeGerar {
    if !falta(&aula.join(GUIA_AULA_JSON)) && !falta(&aula.join(APONTAMENTOS_MD)) {
        PodeGerar::NaoTemGuiaDoMac
    } else if e_ficheiro(&cadeira.join(PROGRAMA_PDF)) {
        PodeGerar::SimSemGuia
    } else {
        PodeGerar::Sim
    }
}

// ---------------------------------------------------------------------------
// Opções, progresso e erros
// ---------------------------------------------------------------------------

/// O que se escolhe nas Definições. Por defeito, o mesmo do Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpcoesGeracao {
    pub modelo: String,
    pub esforco: Esforco,
    /// O nome do motor, para mostrar (`MotorTipo.nome`).
    pub motor: String,
}

impl Default for OpcoesGeracao {
    fn default() -> Self {
        OpcoesGeracao { modelo: "claude-sonnet-5-5".to_string(), esforco: Esforco::High, motor: "Claude Code (subscrição)".to_string() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progresso {
    /// O que se está a fazer.
    Detalhe(String),
    /// Mais um bocado dos apontamentos, a chegar do Claude.
    Texto(String),
    /// O texto que chegou até agora não vale.
    Recomecar,
    /// Os apontamentos saem, mas há algo que o utilizador deve saber.
    Aviso(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ErroGeracao {
    Aula(ErroAula),
    GuiaDoMac,
    SemTranscricao,
    Claude(ErroClaude),
    /// Não se conseguiu guardar os apontamentos (ou a cópia dos anteriores): os que lá estavam ficaram.
    Disco(ErroDisco),
    Cancelado,
}

impl fmt::Display for ErroGeracao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroGeracao::Aula(e) => e.fmt(f),
            ErroGeracao::GuiaDoMac => f.write_str(PodeGerar::NaoTemGuiaDoMac.mensagem().unwrap_or_default()),
            ErroGeracao::SemTranscricao => write!(f, "Esta aula ainda não tem transcrição."),
            ErroGeracao::Claude(e) => e.fmt(f),
            ErroGeracao::Disco(e) => write!(f, "Não foi possível guardar os apontamentos: {e}."),
            ErroGeracao::Cancelado => write!(f, "Cancelado."),
        }
    }
}

impl std::error::Error for ErroGeracao {}

impl From<ErroAula> for ErroGeracao {
    fn from(e: ErroAula) -> Self {
        ErroGeracao::Aula(e)
    }
}

impl From<ErroClaude> for ErroGeracao {
    fn from(e: ErroClaude) -> Self {
        match e {
            ErroClaude::Cancelado => ErroGeracao::Cancelado,
            outro => ErroGeracao::Claude(outro),
        }
    }
}

// ---------------------------------------------------------------------------
// Gerar
// ---------------------------------------------------------------------------

/// Gera os apontamentos com as opções por defeito (ver `gerar_apontamentos_com`).
pub fn gerar_apontamentos(
    aula: &Path,
    b: &Biblioteca,
    claude: &dyn Claude,
    pdf: &dyn PaginasPdf,
    aviso: &dyn Fn(Progresso),
    cancelado: &AtomicBool,
) -> Result<Geracao, ErroGeracao> {
    gerar_apontamentos_com(aula, b, claude, pdf, &OpcoesGeracao::default(), aviso, cancelado)
}

/// Gera os apontamentos de uma aula transcrita e guarda-os. Bloqueia durante minutos: corre-se numa thread à parte e
/// cancela-se com `cancelado`. `aviso` corre nesta thread.
pub fn gerar_apontamentos_com(
    pasta: &Path,
    b: &Biblioteca,
    claude: &dyn Claude,
    pdf: &dyn PaginasPdf,
    opcoes: &OpcoesGeracao,
    aviso: &dyn Fn(Progresso),
    cancelado: &AtomicBool,
) -> Result<Geracao, ErroGeracao> {
    let verificar = || if cancelado.load(Ordering::SeqCst) { Err(ErroGeracao::Cancelado) } else { Ok(()) };
    let detalhe = |d: &str| aviso(Progresso::Detalhe(d.to_string()));

    verificar()?;
    detalhe("A preparar o pedido…");
    let aberta = aula::abrir(b, pasta)?;
    if pode_gerar(pasta, &aberta.cadeira.pasta) == PodeGerar::NaoTemGuiaDoMac {
        return Err(ErroGeracao::GuiaDoMac);
    }
    let transcricao = aula::ler_transcricao(pasta)?.ok_or(ErroGeracao::SemTranscricao)?;
    let lingua = aberta.lingua();
    let sistema = aplicar(SISTEMA_NOTAS, IdiomaAula::de_codigo(&transcricao.idioma), &aberta.preferencias.definicoes.contexto_curso, lingua);

    let (pedido, capturas) = {
        let mut contexto = ContextoAula::carregar(&aberta.aula, &aberta.cadeira, transcricao, pdf);
        std::mem::take(&mut contexto.avisos).into_iter().for_each(|a| aviso(Progresso::Aviso(a)));
        let capturas: Vec<Slide> = contexto.slides.iter().map(|s| s.slide.clone()).collect();
        let pedido =
            Pedido { sistema, conteudo: conteudo(&contexto), modelo: opcoes.modelo.clone(), esforco: opcoes.esforco, max_tokens: MAX_TOKENS };
        (pedido, capturas)
    };
    verificar()?;

    let a_gerar = format!("A gerar com {} via {}…", opcoes.modelo, opcoes.motor);
    detalhe(&a_gerar);
    let a_repetir = Cell::new(false);
    let ao_receber = |e: Evento| match e {
        Evento::Texto(t) => {
            if a_repetir.replace(false) {
                detalhe(&a_gerar);
            }
            aviso(Progresso::Texto(t));
        }
        Evento::Recomecar => aviso(Progresso::Recomecar),
        Evento::Repetir { tentativa, espera_s } => {
            a_repetir.set(true);
            detalhe(&format!("A ligação ao Claude falhou. Nova tentativa ({}) daqui a {espera_s} s.", tentativa + 1));
        }
    };
    let resposta = claude.gerar(&pedido, &ao_receber, cancelado)?;
    // Os PDFs em base64 são dezenas de MB e já não fazem falta.
    drop(pedido);
    verificar()?;

    // O que a aula disse sobre a cadeira não fica nos apontamentos.
    let (mut notas, sobre) = separar(&resposta.texto);
    if notas.trim().is_empty() {
        return Err(ErroGeracao::Claude(ErroClaude::RespostaVazia));
    }
    let mut geracao = resposta.geracao;
    let truncada = geracao.truncada;

    // O que o professor deixou vago ganha uma 💡 na mesma linha. Se falhar, ficam os apontamentos sem elas.
    detalhe("A acrescentar explicações 💡…");
    match explicacoes::rever(&notas, lingua, claude, &opcoes.modelo, cancelado) {
        Ok((revistas, g)) => {
            notas = revistas;
            geracao.somar(&g);
        }
        Err(ErroClaude::Cancelado) => return Err(ErroGeracao::Cancelado),
        Err(e) => aviso(Progresso::Aviso(format!("Não foi possível acrescentar as explicações 💡: {e}"))),
    }
    verificar()?;

    // As páginas dos PDFs só se desenham agora, com o texto já feito: cancelar antes não deixa nada na pasta.
    let garantidas = {
        let paginas = PaginasCancelaveis { pdf, cancelado };
        garantir_paginas_de_todos(pasta, &aberta.aula.meta.nomes_pdfs.clone().unwrap_or_default(), &paginas)
    };
    verificar()?;
    garantidas.avisos.iter().for_each(|a| aviso(Progresso::Aviso(a.clone())));
    let imagens = garantidas.imagens(&capturas);
    notas = resolver(&notas, &imagens);
    let sobre = sobre.map(|s| resolver(&s, &imagens));

    // Lido de novo: o título pode ter sido mudado à mão enquanto o Claude escrevia. E tem de se conseguir ler já, antes
    // de trocar os apontamentos: falhar depois fazia repetir a geração, e a cópia dos antigos perdia-se.
    let meta = ler::<AulaMeta>(&pasta.join(AULA_JSON)).map_err(ErroAula::PorLer)?.valor;
    let mut titulo_novo = None;
    if meta.titulo_manual != Some(true) {
        if let Some(tema) = titulo::tema(&notas) {
            match b.numero_da_aula(pasta) {
                Ok(n) => {
                    let t = titulo::titulo(n as u32, &tema, &Rotulos::rotulo("Aula", lingua));
                    notas = titulo::trocar_cabecalho(&notas, &t);
                    titulo_novo = Some(t);
                }
                Err(e) => aviso(Progresso::Aviso(format!("Não foi possível ver que número tem esta aula, e o título ficou como estava: {e}."))),
            }
        }
    }
    if truncada {
        aviso(Progresso::Aviso(format!(
            "Os apontamentos atingiram o limite de {} tokens e ficaram incompletos.",
            formatar_inteiro(i64::from(MAX_TOKENS))
        )));
    }
    verificar()?;
    escrever(pasta, &notas, sobre.as_deref(), &geracao, titulo_novo, aviso)?;
    Ok(geracao)
}

/// A cópia dos apontamentos atuais, os novos, o excerto da cadeira e o `aula.json`, por esta ordem: pare-se onde se
/// parar, os anteriores estão num dos dois ficheiros. Com os novos já no lugar, o que falhar a seguir é só um aviso.
fn escrever(
    pasta: &Path,
    notas: &str,
    sobre: Option<&str>,
    geracao: &Geracao,
    titulo: Option<String>,
    aviso: &dyn Fn(Progresso),
) -> Result<(), ErroGeracao> {
    let ficheiro = pasta.join(APONTAMENTOS_MD);
    match ler_bytes(&ficheiro) {
        Ok(atuais) => gravar_bytes(&pasta.join(APONTAMENTOS_ANTERIOR_MD), &atuais).map_err(ErroGeracao::Disco)?,
        Err(ErroDisco::NaoExiste) => {}
        Err(e) => return Err(ErroGeracao::Disco(e)),
    }
    gravar_bytes(&ficheiro, notas.as_bytes()).map_err(ErroGeracao::Disco)?;
    if let Err(e) = escrever_excerto(sobre, pasta) {
        aviso(Progresso::Aviso(format!("Os apontamentos ficaram guardados, mas não o que a aula disse sobre a cadeira: {e}.")));
    }
    let gravada = alterar_aula(pasta, |m| {
        m.geracoes.push(geracao.clone());
        if let Some(t) = titulo.filter(|_| m.titulo_manual != Some(true)) {
            m.titulo = t;
        }
    });
    if let Err(e) = gravada {
        aviso(Progresso::Aviso(format!("Os apontamentos ficaram guardados, mas não o título novo nem o registo desta geração: {e}.")));
    }
    Ok(())
}

/// Deixa de desenhar páginas assim que se cancela (um PDF grande leva um minuto).
struct PaginasCancelaveis<'a> {
    pdf: &'a dyn PaginasPdf,
    cancelado: &'a AtomicBool,
}

impl PaginasCancelaveis<'_> {
    fn seguir(&self) -> Result<(), String> {
        if self.cancelado.load(Ordering::SeqCst) {
            Err("cancelado".to_string())
        } else {
            Ok(())
        }
    }
}

impl PaginasPdf for PaginasCancelaveis<'_> {
    fn paginas(&self, pdf: &Path) -> Result<u32, String> {
        self.seguir()?;
        self.pdf.paginas(pdf)
    }
    fn imagem(&self, pdf: &Path, pagina: u32, largura: u32) -> Result<Vec<u8>, String> {
        self.seguir()?;
        self.pdf.imagem(pdf, pagina, largura)
    }
}
