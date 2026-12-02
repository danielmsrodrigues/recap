//! O que se pergunta e pede ao Windows sem ser som nem PDFs: não adormecer, a memória, a placa gráfica, as cores e o
//! Explorador.

use super::audio::{sem_prefixo_longo, FonteMediaFoundation};
use super::pdf::PaginasWindows;
use crate::sistema::Cores;
use nucleo::slides::PaginasPdf;
use nucleo::transcricao::{ErroAudio, FonteAudio};
use std::any::Any;
use std::marker::PhantomData;
use std::path::Path;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
use windows::Win32::System::SystemInformation::{GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::UI::ViewManagement::{UIColorType, UISettings};

/// Com menos memória própria que isto é a gráfica do processador, que usa a RAM do PC: não conta como placa.
const MEMORIA_DE_UMA_PLACA: usize = 1 << 30;

pub fn abrir_audio(video: &Path) -> Result<Box<dyn FonteAudio>, ErroAudio> {
    Ok(Box::new(FonteMediaFoundation::abrir(video)?))
}

pub fn paginas_pdf() -> Box<dyn PaginasPdf + Send + Sync> {
    Box::new(PaginasWindows::nova())
}

/// O pedido é da thread: cria-se e larga-se na mesma (o ponteiro torna-o `!Send`).
struct Acordado(PhantomData<*const ()>);

impl Drop for Acordado {
    fn drop(&mut self) {
        // SAFETY: só muda o estado desta thread.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

/// O PC não adormece enquanto isto existir (o ecrã pode apagar-se).
pub fn manter_acordado() -> Box<dyn Any> {
    // SAFETY: só muda o estado desta thread.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
    Box::new(Acordado(PhantomData))
}

/// A memória instalada, em GB.
pub fn memoria_gb() -> u64 {
    let mut kb = 0u64;
    // SAFETY: escreve só no inteiro dado.
    if unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) }.is_ok() && kb > 0 {
        return kb >> 20;
    }
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: a estrutura diz o seu tamanho, como se pede.
    match unsafe { GlobalMemoryStatusEx(&mut m) } {
        // Falta-lhe o que o firmware reserva: arredonda-se para cima.
        Ok(()) => m.ullTotalPhys.div_ceil(1 << 30),
        Err(_) => 0,
    }
}

/// Há uma placa gráfica com memória sua.
pub fn tem_gpu() -> bool {
    // SAFETY: chamadas COM com ponteiros que o crate `windows` gere.
    unsafe {
        let Ok(fabrica) = CreateDXGIFactory1::<IDXGIFactory1>() else { return false };
        (0..)
            .map_while(|i| fabrica.EnumAdapters1(i).ok())
            .filter_map(|a| a.GetDesc1().ok())
            .any(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 && d.DedicatedVideoMemory >= MEMORIA_DE_UMA_PLACA)
    }
}

/// Os tons que o próprio Windows 11 usa nos botões de cada tema.
pub fn cores() -> Option<Cores> {
    let definicoes = UISettings::new().ok()?;
    let cor = |tipo| definicoes.GetColorValue(tipo).ok().map(|c| format!("#{:02x}{:02x}{:02x}", c.R, c.G, c.B));
    Some(Cores { claro: cor(UIColorType::AccentDark1)?, escuro: cor(UIColorType::AccentLight2)? })
}

pub fn mostrar_pasta(pasta: &Path) -> Result<(), String> {
    abrir(w!("explore"), &sem_prefixo_longo(&pasta.to_string_lossy())).map_err(|c| format!("o Explorador não a abriu (código {c})"))
}

/// Só para endereços http(s) já confirmados: o ShellExecute também corre programas.
pub fn abrir_ligacao(url: &str) -> Result<(), String> {
    abrir(w!("open"), url).map_err(|c| format!("o Windows não abriu o browser (código {c})"))
}

/// Abre um ficheiro com a app dele, ou mostra-o escolhido no Explorador.
pub fn abrir_ficheiro(ficheiro: &Path, na_pasta: bool) -> Result<(), String> {
    let caminho = sem_prefixo_longo(&ficheiro.to_string_lossy()).to_string();
    if !na_pasta {
        return abrir(w!("open"), &caminho).map_err(|c| if c == SEM_APP { "não há nenhuma app para este tipo de ficheiro".into() } else { format!("o Windows não o abriu (código {c})") });
    }
    let caminho = HSTRING::from(caminho);
    // SAFETY: a lista liberta-se aqui, e o COM inicia-se e termina nesta thread, só se fomos nós a iniciá-lo.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let lista = ILCreateFromPathW(&caminho);
        let r = if lista.is_null() { Err("o ficheiro já não está lá".to_string()) } else { SHOpenFolderAndSelectItems(lista, None, 0).map_err(|e| e.message()) };
        ILFree(Some(lista));
        if com {
            CoUninitialize();
        }
        r
    }
}

/// O código do ShellExecute quando nenhuma app abre aquele tipo (SE_ERR_NOASSOC).
const SEM_APP: isize = 31;

/// O ShellExecute. O erro é o código que ele devolve.
fn abrir(verbo: PCWSTR, o_que: &str) -> Result<(), isize> {
    let o_que = HSTRING::from(o_que);
    // SAFETY: os textos vivem até ao fim da chamada; o COM inicia-se e termina nesta thread, só se fomos nós a iniciá-lo.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let r = ShellExecuteW(None, verbo, &o_que, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        if com {
            CoUninitialize();
        }
        // O ShellExecute devolve mais de 32 quando corre bem.
        if r.0 as isize > 32 {
            Ok(())
        } else {
            Err(r.0 as isize)
        }
    }
}
