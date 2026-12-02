//! Os serviços da fila, a sério: o Media Foundation, o motor do Whisper que vem ao lado da app, o Claude das definições,
//! os PDFs do Windows. As definições leem-se em cada chamada, para valerem as de agora.

use crate::definicoes::DefinicoesGuardadas;
use crate::descargas::{Descargas, Quem};
use crate::plataforma;
use crate::sistema::Sistema;
use nucleo::claude::{Claude, ClaudeApi, ClaudeCode, ErroClaude};
use nucleo::modelos_whisper::{sugerido, ErroDescarga, ModeloWhisper};
use nucleo::motor::{ErroMotor, MotorProcesso, OpcoesMotor};
use nucleo::servicos::{Motor, Servicos};
use nucleo::slides::PaginasPdf;
use nucleo::transcricao::{ErroAudio, FonteAudio};
use nucleo::{Biblioteca, OpcoesGeracao};
use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

/// Onde está guardada a chave da API.
pub trait Credenciais: Send + Sync {
    fn chave_api(&self) -> Option<String>;
    /// Se há uma chave; um erro não é o mesmo que não haver.
    fn tem_chave(&self) -> Result<bool, String> {
        Ok(self.chave_api().is_some())
    }
    /// Os erros daqui nunca levam a chave.
    fn guardar(&self, _chave: &str) -> Result<(), String> {
        Err(SEM_COFRE.into())
    }
    fn apagar(&self) -> Result<(), String> {
        Err(SEM_COFRE.into())
    }
}

const SEM_COFRE: &str = "só funciona no Windows";

/// Fora do Windows (a desenvolver) não há onde a guardar: o Gestor de Credenciais está em `plataforma::credenciais`.
pub struct SemCredenciais;

impl Credenciais for SemCredenciais {
    fn chave_api(&self) -> Option<String> {
        None
    }
}

/// O modelo de transcrição em uso: o das definições ou, sem ele, o que se sugere para este PC.
pub struct EscolhaDeModelo {
    definicoes: Arc<DefinicoesGuardadas>,
    sistema: Arc<dyn Sistema>,
    /// Perguntar pela placa gráfica demora: a primeira resposta serve enquanto a app estiver aberta.
    sugerido: OnceLock<ModeloWhisper>,
}

impl EscolhaDeModelo {
    pub fn nova(definicoes: Arc<DefinicoesGuardadas>, sistema: Arc<dyn Sistema>) -> Self {
        EscolhaDeModelo { definicoes, sistema, sugerido: OnceLock::new() }
    }

    pub fn atual(&self) -> ModeloWhisper {
        self.definicoes.atuais().modelo_escolhido().unwrap_or_else(|| self.sugerido())
    }

    pub fn sugerido(&self) -> ModeloWhisper {
        *self.sugerido.get_or_init(|| sugerido(self.sistema.memoria_gb(), self.sistema.tem_gpu()))
    }

    /// Com o modelo no disco, fica esse escolhido: uma placa gráfica que aparece ou desaparece não o troca por outro.
    pub fn fixar(&self, modelo: ModeloWhisper) {
        if self.definicoes.atuais().modelo_escolhido().is_none() {
            // Sem se conseguir gravar, sugere-se o mesmo da próxima vez.
            let _ = self.definicoes.alterar(|d| d.modelo_whisper = modelo.ficheiro().to_string());
        }
    }
}

pub struct ServicosDaApp {
    definicoes: Arc<DefinicoesGuardadas>,
    descargas: Arc<Descargas>,
    sistema: Arc<dyn Sistema>,
    credenciais: Arc<dyn Credenciais>,
    escolha: EscolhaDeModelo,
    /// A pasta dos motores: a da app.
    pasta_bin: PathBuf,
    paginas: Box<dyn PaginasPdf + Send + Sync>,
}

impl ServicosDaApp {
    pub fn novos(
        definicoes: Arc<DefinicoesGuardadas>,
        descargas: Arc<Descargas>,
        sistema: Arc<dyn Sistema>,
        credenciais: Arc<dyn Credenciais>,
        pasta_bin: PathBuf,
    ) -> Self {
        let escolha = EscolhaDeModelo::nova(definicoes.clone(), sistema.clone());
        ServicosDaApp { definicoes, descargas, sistema, credenciais, escolha, pasta_bin, paginas: plataforma::paginas_pdf() }
    }
}

impl Servicos for ServicosDaApp {
    fn biblioteca(&self) -> Biblioteca {
        Biblioteca::abrir(self.definicoes.raiz())
    }

    fn abrir_audio(&self, video: &Path) -> Result<Box<dyn FonteAudio>, ErroAudio> {
        plataforma::abrir_audio(video)
    }

    fn modelo(&self) -> ModeloWhisper {
        self.escolha.atual()
    }

    fn garantir_modelo(&self, modelo: ModeloWhisper, progresso: &dyn Fn(f32), cancelado: &AtomicBool) -> Result<PathBuf, ErroDescarga> {
        let ficheiro = self.descargas.obter(modelo, Quem::Fila, progresso, cancelado)?;
        self.escolha.fixar(modelo);
        Ok(ficheiro)
    }

    fn abrir_motor(&self, modelo: &Path, so_processador: bool, cancelado: Arc<AtomicBool>) -> Result<Box<dyn Motor>, ErroMotor> {
        let opcoes = OpcoesMotor { so_processador, cancelado: Some(cancelado), ..Default::default() };
        Ok(Box::new(MotorProcesso::abrir_com(&self.pasta_bin, modelo, &opcoes)?))
    }

    fn claude(&self) -> Result<Arc<dyn Claude>, ErroClaude> {
        let d = self.definicoes.atuais();
        if d.pela_api() {
            let chave = self.credenciais.chave_api().ok_or(ErroClaude::SemChave)?;
            return Ok(Arc::new(ClaudeApi::nova(chave)));
        }
        let claude = self.sistema.procurar_claude(&d.caminho_claude).ok_or(ErroClaude::NaoEncontrado)?;
        Ok(Arc::new(ClaudeCode::nova(claude)))
    }

    fn opcoes_geracao(&self) -> OpcoesGeracao {
        let d = self.definicoes.atuais();
        OpcoesGeracao { esforco: d.esforco(), motor: d.nome_do_motor().to_string(), modelo: d.modelo_claude }
    }

    fn paginas_pdf(&self) -> &dyn PaginasPdf {
        self.paginas.as_ref()
    }

    fn manter_acordado(&self) -> Box<dyn Any> {
        plataforma::manter_acordado()
    }
}
