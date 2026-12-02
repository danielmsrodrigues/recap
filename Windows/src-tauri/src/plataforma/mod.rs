//! O que só existe num sistema: aqui, o Windows. No Mac (onde se desenvolve) estas funções só existem para a app compilar.

#[cfg(windows)]
pub mod audio;
#[cfg(windows)]
pub mod credenciais;
#[cfg(windows)]
pub mod imprimir;
#[cfg(windows)]
pub mod pdf;
#[cfg(windows)]
mod sistema;

#[cfg(windows)]
pub use sistema::{abrir_audio, abrir_ficheiro, abrir_ligacao, cores, manter_acordado, memoria_gb, mostrar_pasta, paginas_pdf, para_o_lixo, tem_gpu};

#[cfg(not(windows))]
pub use outros::*;

#[cfg(not(windows))]
mod outros {
    use crate::sistema::{Abrir, Cores};
    use nucleo::slides::PaginasPdf;
    use nucleo::transcricao::{ErroAudio, FonteAudio};
    use std::any::Any;
    use std::path::Path;

    const SO_NO_WINDOWS: &str = "Só funciona no Windows.";

    struct SemPdf;
    impl PaginasPdf for SemPdf {
        fn paginas(&self, _: &Path) -> Result<u32, String> {
            Err(SO_NO_WINDOWS.into())
        }
        fn imagem(&self, _: &Path, _: u32, _: u32) -> Result<Vec<u8>, String> {
            Err(SO_NO_WINDOWS.into())
        }
    }

    pub fn abrir_audio(_: &Path) -> Result<Box<dyn FonteAudio>, ErroAudio> {
        Err(ErroAudio::NaoLido(SO_NO_WINDOWS.into()))
    }
    pub fn paginas_pdf() -> Box<dyn PaginasPdf + Send + Sync> {
        Box::new(SemPdf)
    }
    pub fn manter_acordado() -> Box<dyn Any> {
        Box::new(())
    }
    pub fn memoria_gb() -> u64 {
        0
    }
    pub fn tem_gpu() -> bool {
        false
    }
    pub fn cores() -> Option<Cores> {
        None
    }
    pub fn mostrar_pasta(_: &Path) -> Result<(), String> {
        Err(SO_NO_WINDOWS.into())
    }
    pub fn abrir_ligacao(_: &str) -> Result<(), String> {
        Err(SO_NO_WINDOWS.into())
    }
    pub fn abrir_ficheiro(_: &Path, _: Abrir) -> Result<(), String> {
        Err(SO_NO_WINDOWS.into())
    }
    pub fn para_o_lixo(_: &Path) -> Result<(), String> {
        Err(SO_NO_WINDOWS.into())
    }
}
