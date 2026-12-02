//! Tudo o que a fila precisa do mundo de fora (o vídeo, o modelo, o motor, o Claude, os PDFs, as horas, o PC acordado),
//! atrás de um só trait: a app implementa-o com o Windows e os testes com fingidos.

use crate::biblioteca::Biblioteca;
use crate::claude::{Claude, ErroClaude};
use crate::geracao::OpcoesGeracao;
use crate::modelos_whisper::{ErroDescarga, ModeloWhisper};
use crate::motor::{ErroMotor, MotorProcesso, Reconhecedor};
use crate::slides::PaginasPdf;
use crate::transcricao::{ErroAudio, FonteAudio};
use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Um motor do Whisper aberto, com o modelo carregado. Largá-lo liberta a memória.
pub trait Motor: Reconhecedor {
    /// `false` depois de cancelar ou de ele morrer: é preciso abrir outro.
    fn utilizavel(&self) -> bool;
    /// Porque é que está a usar o processador; `None` se é o motor da placa gráfica.
    fn motivo_sem_gpu(&self) -> Option<&str>;
}

impl Motor for MotorProcesso {
    fn utilizavel(&self) -> bool {
        MotorProcesso::utilizavel(self)
    }
    fn motivo_sem_gpu(&self) -> Option<&str> {
        MotorProcesso::motivo_sem_gpu(self)
    }
}

/// Os serviços da fila. Nunca se chamam com trincos da fila na mão. Chamam-se da thread da fila, menos alguns, que vêm
/// também de quem usa a `Fila` (a interface): `biblioteca`, ao recuperar, e `agora`, antes de cada aviso. Esses têm de
/// responder logo. As threads do painel Estudo chamam `biblioteca`, `claude`, `opcoes_geracao` e `paginas_pdf`. As definições leem-se de novo em cada chamada, para valerem as de agora.
pub trait Servicos: Send + Sync {
    fn biblioteca(&self) -> Biblioteca;

    /// Abre o som de um vídeo. O que devolve usa-se e larga-se na thread da fila.
    fn abrir_audio(&self, video: &Path) -> Result<Box<dyn FonteAudio>, ErroAudio>;

    /// O modelo escolhido. Depois de o mudar, chama-se `Fila::acordar` para o antigo sair logo da memória.
    fn modelo(&self) -> ModeloWhisper;
    /// O ficheiro do modelo, descarregado se faltar. O `progresso` (0 a 1) só interessa abaixo de 1.
    fn garantir_modelo(&self, modelo: ModeloWhisper, progresso: &dyn Fn(f32), cancelado: &AtomicBool) -> Result<PathBuf, ErroDescarga>;
    /// Abre o motor com este ficheiro de modelo (`MotorProcesso::abrir_com`). Com `cancelado` deixa de tentar.
    fn abrir_motor(&self, modelo: &Path, so_processador: bool, cancelado: Arc<AtomicBool>) -> Result<Box<dyn Motor>, ErroMotor>;

    /// O Claude das Definições, ou o que falta para o usar (não está instalado, não há chave).
    fn claude(&self) -> Result<Arc<dyn Claude>, ErroClaude>;
    fn opcoes_geracao(&self) -> OpcoesGeracao;
    fn paginas_pdf(&self) -> &dyn PaginasPdf;

    /// Pede ao sistema que não adormeça enquanto o que devolve existir. Cria-se e larga-se na mesma thread, a da fila
    /// (o `SetThreadExecutionState` é por thread).
    fn manter_acordado(&self) -> Box<dyn Any>;

    /// Um relógio que só anda para a frente.
    fn agora(&self) -> Duration {
        static INICIO: OnceLock<Instant> = OnceLock::new();
        INICIO.get_or_init(Instant::now).elapsed()
    }
}
