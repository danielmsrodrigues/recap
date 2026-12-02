//! As páginas dos PDFs através do Windows (`Windows.Data.Pdf`), sem programas à parte: conta as páginas e desenha
//! cada uma em JPEG (1600 píxeis de largura, qualidade 80, como o Mac). É o que o `nucleo` pede pelo `PaginasPdf`.
//!
//! As chamadas do WinRT são assíncronas e espera-se por elas (`join`): isso nunca se faz na thread da interface.
//! Por isso há uma thread própria, com o COM inicializado, que recebe os pedidos por um canal e guarda o último PDF
//! aberto (desenhar as páginas de um PDF abre-o uma só vez, não uma por página). Um PDF com palavra-passe ou
//! estragado dá um erro em texto; nunca rebenta.

use nucleo::anexos::imagem_para_jpeg;
use nucleo::disco::caminho_fs;
use nucleo::slides::PaginasPdf;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::SystemTime;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
use windows::UI::Color;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// A qualidade do JPEG das páginas (a do Mac).
const QUALIDADE_JPEG: u8 = 80;
/// ERROR_WRONG_PASSWORD: o PDF está cifrado e não se abre sem palavra-passe.
const ERRO_PALAVRA_PASSE: u32 = 0x8007_052B;

enum Pedido {
    Paginas(PathBuf, Sender<Result<u32, String>>),
    Imagem(PathBuf, u32, u32, Sender<Result<Vec<u8>, String>>),
}

/// Quem desenha as páginas dos PDFs no Windows. Barato de criar; a thread acaba quando ele se larga.
pub struct PaginasWindows {
    pedidos: Sender<Pedido>,
}

impl PaginasWindows {
    pub fn nova() -> PaginasWindows {
        let (pedidos, recebidos) = channel();
        // Se a thread não arrancar, os pedidos falham com um erro (o canal fecha), não rebentam.
        let _ = thread::Builder::new().name("pdf".into()).spawn(move || trabalhar(recebidos));
        PaginasWindows { pedidos }
    }

    fn perguntar<T>(&self, pedido: impl FnOnce(Sender<Result<T, String>>) -> Pedido) -> Result<T, String> {
        let (resposta, espera) = channel();
        self.pedidos.send(pedido(resposta)).map_err(|_| "O leitor de PDF do Windows não arrancou.".to_string())?;
        espera.recv().map_err(|_| "O leitor de PDF do Windows parou a meio.".to_string())?
    }
}

impl Default for PaginasWindows {
    fn default() -> Self {
        Self::nova()
    }
}

impl PaginasPdf for PaginasWindows {
    fn paginas(&self, pdf: &Path) -> Result<u32, String> {
        self.perguntar(|r| Pedido::Paginas(pdf.to_path_buf(), r))
    }

    fn imagem(&self, pdf: &Path, pagina: u32, largura: u32) -> Result<Vec<u8>, String> {
        self.perguntar(|r| Pedido::Imagem(pdf.to_path_buf(), pagina, largura, r))
    }
}

/// O PDF aberto, e como estava o ficheiro quando se abriu (se mudar, abre-se outra vez).
struct Aberto {
    caminho: PathBuf,
    assinatura: Option<(u64, SystemTime)>,
    documento: PdfDocument,
}

fn trabalhar(recebidos: Receiver<Pedido>) {
    // Esta thread é só dos PDFs: o COM é dela (multithread, para as esperas não precisarem de mensagens do Windows).
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let mut aberto: Option<Aberto> = None;
    while let Ok(pedido) = recebidos.recv() {
        match pedido {
            Pedido::Paginas(pdf, resposta) => {
                let r = documento(&mut aberto, &pdf).and_then(|d| d.PageCount().map_err(erro));
                let _ = resposta.send(r);
            }
            Pedido::Imagem(pdf, pagina, largura, resposta) => {
                let r = documento(&mut aberto, &pdf).and_then(|d| desenhar(d, pagina, largura));
                let _ = resposta.send(r);
            }
        }
    }
    drop(aberto);
    if com {
        unsafe { CoUninitialize() };
    }
}

fn erro(e: windows::core::Error) -> String {
    let mensagem = e.message();
    if mensagem.trim().is_empty() {
        format!("erro do Windows {:#010X}", e.code().0 as u32)
    } else {
        mensagem.trim().to_string()
    }
}

fn assinatura(pdf: &Path) -> Option<(u64, SystemTime)> {
    let m = std::fs::metadata(caminho_fs(pdf)).ok()?;
    Some((m.len(), m.modified().ok()?))
}

/// O PDF aberto, o que já estava ou o que se abre agora.
fn documento<'a>(aberto: &'a mut Option<Aberto>, pdf: &Path) -> Result<&'a PdfDocument, String> {
    let atual = assinatura(pdf);
    let serve = matches!(aberto, Some(a) if a.caminho == pdf && atual.is_some() && a.assinatura == atual);
    if !serve {
        *aberto = None;
        let documento = abrir(pdf)?;
        *aberto = Some(Aberto { caminho: pdf.to_path_buf(), assinatura: atual, documento });
    }
    match aberto {
        Some(a) => Ok(&a.documento),
        None => Err("O PDF não ficou aberto.".to_string()),
    }
}

/// Abre o PDF: lê o ficheiro e entrega-o ao Windows num fluxo em memória.
fn abrir(pdf: &Path) -> Result<PdfDocument, String> {
    let dados = std::fs::read(caminho_fs(pdf)).map_err(|e| format!("Não se consegue ler o ficheiro: {e}."))?;
    let fluxo = InMemoryRandomAccessStream::new().map_err(erro)?;
    let escritor = DataWriter::CreateDataWriter(&fluxo).map_err(erro)?;
    escritor.WriteBytes(&dados).map_err(erro)?;
    escritor.StoreAsync().map_err(erro)?.join().map_err(erro)?;
    escritor.FlushAsync().map_err(erro)?.join().map_err(erro)?;
    escritor.DetachStream().map_err(erro)?;
    fluxo.Seek(0).map_err(erro)?;
    PdfDocument::LoadFromStreamAsync(&fluxo).map_err(erro)?.join().map_err(|e| {
        if e.code().0 as u32 == ERRO_PALAVRA_PASSE {
            "O PDF está protegido por palavra-passe: o Recap não o consegue abrir.".to_string()
        } else {
            format!("O Windows não conseguiu abrir o PDF (pode estar estragado ou protegido): {}", erro(e))
        }
    })
}

/// A página `pagina` (a primeira é 1) em JPEG, com `largura` píxeis de largura e a altura proporcional.
fn desenhar(documento: &PdfDocument, pagina: u32, largura: u32) -> Result<Vec<u8>, String> {
    let total = documento.PageCount().map_err(erro)?;
    if pagina == 0 || pagina > total {
        return Err(format!("O PDF tem {total} páginas e pediu-se a {pagina}."));
    }
    let pagina_pdf = documento.GetPage(pagina - 1).map_err(erro)?;
    let opcoes = PdfPageRenderOptions::new().map_err(erro)?;
    opcoes.SetDestinationWidth(largura).map_err(erro)?;
    // Sem isto o fundo é transparente: ficava preto no JPEG.
    opcoes.SetBackgroundColor(Color { A: 255, R: 255, G: 255, B: 255 }).map_err(erro)?;
    let fluxo = InMemoryRandomAccessStream::new().map_err(erro)?;
    pagina_pdf.RenderWithOptionsToStreamAsync(&fluxo, &opcoes).map_err(erro)?.join().map_err(erro)?;
    let tamanho = u32::try_from(fluxo.Size().map_err(erro)?).map_err(|_| "A página desenhada é grande demais.".to_string())?;
    let leitor = DataReader::CreateDataReader(&fluxo.GetInputStreamAt(0).map_err(erro)?).map_err(erro)?;
    leitor.LoadAsync(tamanho).map_err(erro)?.join().map_err(erro)?;
    let mut bytes = vec![0u8; tamanho as usize];
    leitor.ReadBytes(&mut bytes).map_err(erro)?;
    // O Windows entrega a página sem perdas (PNG): passa-se a JPEG, como no Mac.
    imagem_para_jpeg(&bytes, QUALIDADE_JPEG).map_err(|e| format!("Não foi possível guardar a página em JPEG: {e}"))
}
