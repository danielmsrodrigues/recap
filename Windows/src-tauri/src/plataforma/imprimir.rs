//! Uma página do WebView2 em PDF, numa folha A4 com as margens do Mac (`ExportadorPDF`). O PDF vem para a memória: quem chama é que o
//! grava, de uma vez.

use std::sync::mpsc::{channel, Sender};
use std::time::Duration;
use tauri::webview::PlatformWebview;
use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Environment6, ICoreWebView2_16, COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT};
use webview2_com::PrintToPdfStreamCompletedHandler;
use windows::core::{Interface, Result as Win};
use windows::Win32::System::Com::IStream;

/// Em polegadas, como o WebView2 as pede.
const A4: (f64, f64) = (210.0 / 25.4, 297.0 / 25.4);
/// 40 e 36 pontos.
const MARGENS: (f64, f64) = (40.0 / 72.0, 36.0 / 72.0);

type Feito = Result<Vec<u8>, String>;

pub fn para_pdf(janela: &WebviewWindow, prazo: Duration) -> Feito {
    let (responder, resposta) = channel();
    janela
        .with_webview(move |w| {
            // SAFETY: estamos na thread da janela, a única que pode usar estes objetos.
            if let Err(e) = unsafe { pedir(&w, responder.clone()) } {
                let _ = responder.send(Err(format!("o WebView2 não o fez ({}). Se for antigo, atualiza o Windows", e.message())));
            }
        })
        .map_err(|e| e.to_string())?;
    resposta.recv_timeout(prazo).unwrap_or_else(|_| Err("o WebView2 demorou demasiado. Tenta outra vez".into()))
}

unsafe fn pedir(w: &PlatformWebview, responder: Sender<Feito>) -> Win<()> {
    let folha = w.environment().cast::<ICoreWebView2Environment6>()?.CreatePrintSettings()?;
    folha.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT)?;
    folha.SetPageWidth(A4.0)?;
    folha.SetPageHeight(A4.1)?;
    folha.SetMarginTop(MARGENS.0)?;
    folha.SetMarginBottom(MARGENS.0)?;
    folha.SetMarginLeft(MARGENS.1)?;
    folha.SetMarginRight(MARGENS.1)?;
    folha.SetShouldPrintBackgrounds(true)?;
    folha.SetShouldPrintHeaderAndFooter(false)?;
    let pagina = w.controller().CoreWebView2()?.cast::<ICoreWebView2_16>()?;
    let acabou = PrintToPdfStreamCompletedHandler::create(Box::new(move |r, pdf: Option<IStream>| {
        let feito = r.and_then(|_| pdf.map_or(Ok(Vec::new()), |p| unsafe { ler_tudo(&p) }));
        // Se já ninguém espera, o PDF perde-se e mais nada.
        let _ = responder.send(feito.map_err(|e| e.message()));
        Ok(())
    }));
    pagina.PrintToPdfStream(&folha, &acabou)
}

unsafe fn ler_tudo(pdf: &IStream) -> Win<Vec<u8>> {
    let mut tudo = Vec::new();
    let mut bloco = vec![0u8; 1 << 16];
    loop {
        let mut lidos = 0u32;
        pdf.Read(bloco.as_mut_ptr().cast(), bloco.len() as u32, Some(&mut lidos)).ok()?;
        if lidos == 0 {
            return Ok(tudo);
        }
        tudo.extend_from_slice(&bloco[..lidos as usize]);
    }
}
