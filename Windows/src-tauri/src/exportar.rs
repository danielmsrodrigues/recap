//! O trabalho de exportar: escrever o Markdown com as imagens ao lado, e fazer o PDF com a mesma página dos apontamentos que se vê na
//! janela, numa janela escondida.

use crate::esquema::{procurar, tipo_da_imagem, ORIGEM_DAS_NOTAS};
use nucleo::disco::{criar_pastas, e_ficheiro, falta, gravar_bytes, ler_bytes, remover_ficheiro, remover_pasta_vazia, ErroDisco};
use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

// ---------------------------------------------------------------------------
// Markdown
// ---------------------------------------------------------------------------

pub struct Markdown<'a> {
    pub aula: &'a Path,
    pub dados: &'a [u8],
    pub destino: &'a Path,
}

/// Sem imagens, uma cópia byte por byte. Com elas, vão para `<nome> - imagens`, ao lado, e o texto aponta para lá (no resto é igual):
/// assim duas aulas exportadas para a mesma pasta não trocam as imagens uma da outra. O texto escreve-se no fim.
pub fn escrever_markdown(m: Markdown) -> Result<(), ErroDisco> {
    let texto = String::from_utf8_lossy(m.dados);
    let usadas: Vec<(Range<usize>, PathBuf)> = imagens_usadas(&texto)
        .into_iter()
        .filter_map(|r| {
            let caminho = texto[r.clone()].trim_start_matches('<').trim_end_matches('>');
            let ficheiro = tipo_da_imagem(caminho).and_then(|_| procurar(m.aula, caminho)).filter(|f| e_ficheiro(f))?;
            Some((r, ficheiro.strip_prefix(m.aula).ok()?.to_path_buf()))
        })
        .collect();
    if usadas.is_empty() {
        return gravar_bytes(m.destino, m.dados);
    }
    let radical = m.destino.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    // Com o ficheiro já lá, a pessoa disse que sim a substituí-lo, e a pasta é a dele. Senão é de outra coisa.
    let por_cima = !falta(m.destino);
    let nome = (1..1000)
        .map(|n| if n == 1 { format!("{radical} - imagens") } else { format!("{radical} - imagens ({n})") })
        .find(|n| por_cima || falta(&m.destino.with_file_name(n)))
        .ok_or_else(|| ErroDisco::Escrita("não se encontrou um nome livre para a pasta das imagens".into()))?;
    let pasta = m.destino.with_file_name(&nome);
    let nova = falta(&pasta);

    let copiar = || -> Result<(), ErroDisco> {
        for relativo in usadas.iter().map(|(_, r)| r).collect::<BTreeSet<_>>() {
            let para = pasta.join(relativo);
            criar_pastas(para.parent().unwrap_or(&pasta))?;
            gravar_bytes(&para, &ler_bytes(&m.aula.join(relativo))?)?;
        }
        let mut novo = String::with_capacity(texto.len() + usadas.len() * nome.len());
        let mut aqui = 0;
        for (r, relativo) in &usadas {
            novo.push_str(&texto[aqui..r.start]);
            let caminho = format!("{nome}/{}", relativo.to_string_lossy().replace('\\', "/"));
            // Num `src` de HTML já há aspas à volta; em Markdown, os espaços pedem `<…>`.
            let em_html = texto[..r.start].ends_with(['"', '\'']);
            novo.push_str(&if em_html { caminho.replace('"', "&quot;") } else { format!("<{caminho}>") });
            aqui = r.end;
        }
        novo.push_str(&texto[aqui..]);
        gravar_bytes(m.destino, novo.as_bytes())
    };
    copiar().inspect_err(|_| {
        // Uma pasta que acabámos de criar não fica a meio.
        if nova {
            for (_, relativo) in &usadas {
                let f = pasta.join(relativo);
                let _ = remover_ficheiro(&f);
                f.parent().iter().for_each(|p| remover_pasta_vazia(p));
            }
            remover_pasta_vazia(&pasta);
        }
    })
}

/// Onde está escrito o caminho de cada imagem: `![…](caminho "título")`, com ou sem `<…>`, e `<img src="caminho">`. O que está num
/// bloco de código não é uma imagem.
pub fn imagens_usadas(md: &str) -> Vec<Range<usize>> {
    let mut achadas = Vec::new();
    let mut cerca: Option<&str> = None;
    let mut inicio = 0;
    for linha in md.split_inclusive('\n') {
        let sem_espaco = linha.trim_start();
        let marca = ["```", "~~~"].into_iter().find(|m| sem_espaco.starts_with(m));
        match (cerca, marca) {
            (None, Some(m)) => cerca = Some(m),
            (Some(c), Some(m)) if c == m => cerca = None,
            (None, None) => na_linha(linha, inicio, &mut achadas),
            _ => {}
        }
        inicio += linha.len();
    }
    achadas
}

fn na_linha(linha: &str, inicio: usize, achadas: &mut Vec<Range<usize>>) {
    let b = linha.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let r = if b[i..].starts_with(b"![") {
            destino_do_markdown(b, i + 2)
        } else if b[i..].len() > 4 && b[i..i + 4].eq_ignore_ascii_case(b"<img") {
            src_do_html(b, i + 4)
        } else {
            None
        };
        match r {
            Some(r) if !r.is_empty() => {
                i = r.end;
                achadas.push(inicio + r.start..inicio + r.end);
            }
            _ => i += 1,
        }
    }
}

/// Depois de `![`: salta a legenda (com parênteses retos equilibrados) e dá o destino. Só se param em bytes ASCII, por isso os limites
/// são sempre de carateres.
fn destino_do_markdown(b: &[u8], mut i: usize) -> Option<Range<usize>> {
    let mut fundo = 1;
    while fundo > 0 {
        match b.get(i)? {
            b'\\' => i += 1,
            b'[' => fundo += 1,
            b']' => fundo -= 1,
            _ => {}
        }
        i += 1;
    }
    if b.get(i) != Some(&b'(') {
        return None;
    }
    i += 1;
    while b.get(i) == Some(&b' ') {
        i += 1;
    }
    let de = i;
    if b.get(i) == Some(&b'<') {
        let fim = b[i..].iter().position(|c| *c == b'>')?;
        return Some(de..i + fim + 1);
    }
    let mut fundo = 0;
    loop {
        match b.get(i)? {
            b'\\' => i += 1,
            b'(' => fundo += 1,
            b')' if fundo == 0 => break,
            b')' => fundo -= 1,
            c if c.is_ascii_whitespace() => break,
            _ => {}
        }
        i += 1;
    }
    Some(de..i)
}

fn src_do_html(b: &[u8], de: usize) -> Option<Range<usize>> {
    let fim = de + b[de..].iter().position(|c| *c == b'>')?;
    let src = (de..fim).find(|&i| b[i - 1].is_ascii_whitespace() && b[i..fim].len() > 5 && b[i..i + 4].eq_ignore_ascii_case(b"src="))? + 4;
    let aspas = *b.get(src).filter(|c| matches!(c, b'"' | b'\''))?;
    let ate = b[src + 1..fim].iter().position(|c| *c == aspas)?;
    Some(src + 1..src + 1 + ate)
}

// ---------------------------------------------------------------------------
// PDF
// ---------------------------------------------------------------------------

/// O princípio do nome das janelas escondidas. Nenhuma `capability` as nomeia.
const JANELA: &str = "pdf-";
/// Quanto se espera pela página (as letras, as fórmulas, os esquemas e as imagens), e outro tanto pelo PDF.
const PRAZO: Duration = Duration::from_secs(60);
const UMA_RESPOSTA: Duration = Duration::from_secs(10);
const ENTRE_PERGUNTAS: Duration = Duration::from_millis(50);

/// É uma das janelas escondidas do PDF, que não contam para nada do que se faz à janela da app.
pub fn e_do_pdf(janela: &str) -> bool {
    janela.starts_with(JANELA)
}

/// O único endereço que uma dessas janelas abre.
pub fn endereco() -> Url {
    Url::parse(&format!("{ORIGEM_DAS_NOTAS}/notas.html")).expect("o endereço é fixo")
}

/// Fecha-se sem passar pela pergunta de fechar.
struct Escondida(WebviewWindow);

impl Drop for Escondida {
    fn drop(&mut self) {
        let _ = self.0.destroy();
    }
}

impl Escondida {
    /// O valor de uma expressão na página, em JSON. Vazio se não respondeu: uma pergunta feita enquanto a página abre perde-se com a
    /// que lá estava, e não é um erro.
    fn perguntar(&self, js: &str) -> Result<String, String> {
        let (responder, resposta) = channel();
        self.0.eval_with_callback(js, move |r| drop(responder.send(r))).map_err(|e| e.to_string())?;
        Ok(resposta.recv_timeout(UMA_RESPOSTA).unwrap_or_default())
    }

    fn esperar(&self, js: &str, limite: Instant, pronto: impl Fn(&str) -> Result<bool, String>) -> Result<(), String> {
        // Desenhar uns apontamentos grandes ocupa a página uns segundos: a resposta vem depois.
        while !pronto(&self.perguntar(js)?)? {
            if Instant::now() >= limite {
                return Err(demorou());
            }
            std::thread::sleep(ENTRE_PERGUNTAS);
        }
        Ok(())
    }
}

fn demorou() -> String {
    "os apontamentos demoraram demasiado a preparar-se. Tenta outra vez".into()
}

/// O PDF destes apontamentos. Bloqueia (até dois minutos): nunca na thread da janela. `base`: de onde vêm as imagens
/// (`AulasMostradas::mostrar`).
pub fn imprimir(app: &AppHandle, md: &str, base: &str) -> Result<Vec<u8>, String> {
    if cfg!(not(windows)) {
        return Err("só está disponível no Windows".into());
    }
    static N: AtomicU32 = AtomicU32::new(0);
    let nome = format!("{JANELA}{}", N.fetch_add(1, SeqCst));
    // A largura de uma folha A4 sem as margens, para os esquemas saírem do tamanho com que se imprimem.
    let janela = WebviewWindowBuilder::new(app, nome, WebviewUrl::External(endereco()))
        .title("Recap")
        .inner_size(698.0, 1000.0)
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        .build()
        .map_err(|e| e.to_string())?;
    let janela = Escondida(janela);
    let limite = Instant::now() + PRAZO;
    // O que a página sabe fazer está em `src/notas/pagina.js`. O que corre aqui entra pela mão da app: a CSP da página não o vê.
    janela.esperar("document.readyState === 'complete' && typeof window.prepararPDF === 'function'", limite, |r| Ok(r == "true"))?;
    let texto = |t: &str| serde_json::to_string(t).map_err(|e| e.to_string());
    janela.perguntar(&format!("prepararPDF({}, {})", texto(md)?, texto(base)?))?;
    janela.esperar("window.estadoDoPDF", limite, |r| match serde_json::from_str::<String>(r).unwrap_or_default().as_str() {
        "pronto" => Ok(true),
        e => e.strip_prefix("erro: ").map_or(Ok(false), |e| Err(e.to_string())),
    })?;
    para_pdf(&janela.0)
}

#[cfg(windows)]
fn para_pdf(janela: &WebviewWindow) -> Result<Vec<u8>, String> {
    crate::plataforma::imprimir::para_pdf(janela, PRAZO)
}

#[cfg(not(windows))]
fn para_pdf(_: &WebviewWindow) -> Result<Vec<u8>, String> {
    Err("só está disponível no Windows".into())
}

