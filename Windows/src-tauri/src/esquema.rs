//! O que a app serve à iframe dos apontamentos: a página deles e as imagens das últimas aulas abertas.
//!
//! Os apontamentos são Markdown que pode trazer HTML de outra pessoa (uma pasta partilhada) ou do Claude, por isso a página
//! vive numa origem só dela, com uma CSP que só deixa correr os seus próprios ficheiros, e fala com a app por `postMessage`.
//!
//! **Porque é que os comandos do Tauri não lhe chegam.** No WebView2 os scripts de arranque do Tauri entram em todas as
//! iframes, com a chave que os comandos pedem: não chega não haver uma `capability` para ela. O que conta é a origem do pedido
//! (o cabeçalho `Origin` no `fetch`, o `Source` da mensagem no `postMessage`; nenhum dos dois a página escolhe). Para uma
//! origem de fora, o Tauri recusa tudo o que uma `capability` com `remote` não permita, e não temos nenhuma. Mas
//! `Webview::is_local_url` toma por da casa `http://<esquema>.localhost` de **qualquer** esquema registado, e a esses deixa usar
//! os comandos da app. Por isso a página está em `http://recap-notas.pagina.localhost`, que chega ao mesmo sítio (o wry apanha
//! tudo o que comece por `http://recap-notas.`) e o Tauri toma por de fora. `tests/ipc.rs` confirma as duas coisas. Além disto,
//! a CSP dela não a deixa fazer pedidos (`connect-src 'none'`) e a ponte tira o `chrome.webview` antes de tudo o resto.

use crate::aplicacao::Aplicacao;
use nucleo::biblioteca::{chave_do_caminho, mesmo_caminho};
use nucleo::disco::{assinatura, caminho_fs, e_ficheiro, e_nome_reservado, filha_equivalente, ler_bytes, listar, tamanho};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::http::{header, Method, Request, Response, StatusCode};
use tauri::{async_runtime, Builder, Manager, Runtime};

/// O esquema da página e o das imagens. No Windows aparecem como `http://<esquema>.…`.
pub const NOTAS: &str = "recap-notas";
pub const AULA: &str = "recap-aula";
/// A origem da página no Windows (ver acima; a mesma que `src/notas/ponte.ts` abre e a `frame-src` da janela deixa).
pub const ORIGEM_DAS_NOTAS: &str = "http://recap-notas.pagina.localhost";
/// A mesma que vai escrita na página (`scripts/partilhados.mjs`; `tests/contrato.test.ts` compara-as).
pub const CSP_DAS_NOTAS: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data: http://recap-aula.localhost recap-aula:; connect-src 'none'; frame-src 'none'; worker-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";
/// Quem a pode ter numa iframe: a janela da app (e o Vite, a desenvolver).
const QUEM_A_MOSTRA: &str = if cfg!(debug_assertions) { "http://tauri.localhost tauri: http://localhost:1440" } else { "http://tauri.localhost" };

/// Tudo o que a página tem. O resto da app (a própria janela) também está nos mesmos ficheiros embutidos e não é para aqui.
const FICHEIROS: [&str; 14] = [
    "notas.html", "ponte.js", "html.js", "blocos.js", "conversa.js", "notas.css", "notes.js", "notes.css", "marked.umd.js", "katex/katex.min.js", "katex/katex.min.css", "mermaid/mermaid.min.js",
    "turndown/turndown.js", "turndown/turndown-plugin-gfm.js",
];

/// As imagens que se servem. Sem SVG: aberto sozinho, um SVG é uma página com scripts.
const IMAGENS: [(&str, &str); 6] =
    [("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("png", "image/png"), ("gif", "image/gif"), ("webp", "image/webp"), ("bmp", "image/bmp")];
/// Uma imagem maior do que isto não é um slide.
const MAXIMO: u64 = 64 << 20;

/// Regista os dois esquemas. O disco lê-se numa thread de trabalho.
pub fn registar<R: Runtime>(app: Builder<R>) -> Builder<R> {
    app.register_asynchronous_uri_scheme_protocol(NOTAS, |contexto, pedido, quem_pediu| {
        let recursos = contexto.app_handle().asset_resolver();
        async_runtime::spawn_blocking(move || quem_pediu.respond(pagina(&pedido, |nome| recursos.get(format!("web/{nome}")).map(|a| a.bytes))));
    })
    .register_asynchronous_uri_scheme_protocol(AULA, |contexto, pedido, quem_pediu| {
        let app = contexto.app_handle().try_state::<Arc<Aplicacao>>().map(|a| a.inner().clone());
        async_runtime::spawn_blocking(move || quem_pediu.respond(imagem(&pedido, |id| app.as_ref()?.pasta_mostrada(id))));
    })
}

/// Sem dizer porquê: quem pergunta não tem de saber o que existe.
fn nada() -> Response<Vec<u8>> {
    let mut r = Response::new(Vec::new());
    *r.status_mut() = StatusCode::NOT_FOUND;
    r
}

fn resposta(tipo: &str, csp: &str, dados: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .header(header::CONTENT_TYPE, tipo)
        // As páginas de um PDF trocado ficam com os mesmos nomes, e a página é de cada versão da app.
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, csp)
        .header(header::REFERRER_POLICY, "no-referrer")
        .body(dados)
        .unwrap_or_else(|_| nada())
}

/// Um ficheiro da página. `ler` dá-o pelo nome (dentro de `web/`).
pub fn pagina(pedido: &Request<Vec<u8>>, ler: impl Fn(&str) -> Option<Vec<u8>>) -> Response<Vec<u8>> {
    let uri = pedido.uri();
    let da_pagina = matches!(uri.host(), Some("pagina.localhost" | "pagina"));
    let nome = uri.path().strip_prefix('/').unwrap_or_default();
    let letra = nome.strip_prefix("katex/fonts/KaTeX_").and_then(|n| n.strip_suffix(".woff2"));
    let conhecido = FICHEIROS.contains(&nome) || letra.is_some_and(|l| l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    if pedido.method() != Method::GET || !da_pagina || !conhecido {
        return nada();
    }
    let tipo = match nome.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        _ => "font/woff2",
    };
    match ler(nome) {
        Some(dados) => resposta(tipo, &format!("{CSP_DAS_NOTAS}; frame-ancestors {QUEM_A_MOSTRA}"), dados),
        None => nada(),
    }
}

/// Uma imagem da aula aberta: `recap-aula://<id>/slides-pdf/pagina-07.jpg` ou, vinda do WebView2, `recap-aula://localhost/<id>/…`.
/// `pasta_de` dá a pasta dessa aula, se for uma das últimas que a página pediu.
pub fn imagem(pedido: &Request<Vec<u8>>, pasta_de: impl Fn(&str) -> Option<PathBuf>) -> Response<Vec<u8>> {
    let uri = pedido.uri();
    let caminho = uri.path().strip_prefix('/').unwrap_or_default();
    let (id, dentro) = match uri.host() {
        Some("localhost") => caminho.split_once('/').unwrap_or_default(),
        Some(id) => (id, caminho),
        None => return nada(),
    };
    let servir = || {
        let tipo = tipo_da_imagem(dentro)?;
        let ficheiro = procurar(&pasta_de(id)?, dentro)?;
        let cabe = e_ficheiro(&ficheiro) && tamanho(&ficheiro) <= MAXIMO;
        Some(resposta(tipo, "default-src 'none'; sandbox", cabe.then(|| ler_bytes(&ficheiro).ok())??))
    };
    if pedido.method() != Method::GET {
        return nada();
    }
    servir().unwrap_or_else(nada)
}

pub(crate) fn tipo_da_imagem(caminho: &str) -> Option<&'static str> {
    let extensao = caminho.rsplit_once('.')?.1.to_ascii_lowercase();
    IMAGENS.iter().find(|(e, _)| *e == extensao).map(|(_, tipo)| *tipo)
}

/// O ficheiro que o caminho do endereço nomeia, nome a nome a partir da pasta da aula: assim não há `..` a desfazer, e os
/// acentos tanto podem vir compostos como decompostos. Uma ligação (ou uma junção) pelo caminho não se segue.
pub(crate) fn procurar(pasta: &Path, caminho: &str) -> Option<PathBuf> {
    caminho.split('/').try_fold(pasta.to_path_buf(), |pai, parte| {
        let nome = descodificar(parte)?;
        if !nome_simples(&nome) {
            return None;
        }
        let achado = filha_equivalente(&pai, &nome).ok()??;
        // As junções do Windows também respondem que sim; os ficheiros por descarregar do OneDrive, que são quase isso, não.
        let ligacao = std::fs::symlink_metadata(caminho_fs(&achado)).ok()?.file_type().is_symlink();
        (!ligacao).then_some(achado)
    })
}

/// O nome de um ficheiro normal, sem nada que o Windows leia de outra maneira.
fn nome_simples(nome: &str) -> bool {
    !nome.is_empty()
        && !nome.starts_with('.')
        && !nome.ends_with(['.', ' '])
        && !nome.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !nome.chars().any(char::is_control)
        && !e_nome_reservado(nome)
}

/// `%C3%A1` → `á`. `None` se estiver mal escrito.
fn descodificar(texto: &str) -> Option<String> {
    let mut saida = Vec::with_capacity(texto.len());
    let mut bytes = texto.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            saida.push(b);
            continue;
        }
        let mut digito = || char::from(bytes.next()?).to_digit(16);
        saida.push((digito()? * 16 + digito()?) as u8);
    }
    String::from_utf8(saida).ok()
}

/// Quantas aulas se servem. A página pede a que abre enquanto ainda chega a resposta da que fechou, por qualquer ordem: só com
/// a última, as imagens da que está à vista podiam ser recusadas.
const MOSTRADAS: usize = 4;

/// As últimas aulas que a página pediu: só delas é que saem imagens.
#[derive(Default)]
pub struct AulasMostradas(Mutex<Vec<Mostrada>>);

struct Mostrada {
    id: String,
    pasta: PathBuf,
    imagens: u64,
}

impl AulasMostradas {
    /// Passa a servir esta. Devolve o início do endereço das imagens dela, que muda se elas mudarem: enquanto a página não
    /// fecha, o WebView2 mostra o que já tem de um endereço, e as páginas de um PDF trocado têm os mesmos nomes.
    pub fn mostrar(&self, pasta: &Path) -> String {
        let imagens = assinatura_das_imagens(pasta);
        let mut aulas = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let a_mesma = aulas.iter().position(|m| m.imagens == imagens && mesmo_caminho(&m.pasta, pasta)).map(|i| aulas.remove(i));
        let m = a_mesma.unwrap_or_else(|| Mostrada { id: uuid::Uuid::new_v4().simple().to_string(), pasta: pasta.to_path_buf(), imagens });
        let base = format!("{AULA}://{}/", m.id);
        aulas.push(m);
        if aulas.len() > MOSTRADAS {
            aulas.remove(0);
        }
        base
    }

    pub fn pasta(&self, id: &str) -> Option<PathBuf> {
        let aulas = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        aulas.iter().find(|m| m.id == id).map(|m| m.pasta.clone())
    }
}

/// Os nomes, tamanhos e datas das imagens da aula, resumidos num número.
fn assinatura_das_imagens(pasta: &Path) -> u64 {
    let mut vistas = Vec::new();
    let mut juntar = |p: &Path| {
        let itens = listar(p).unwrap_or_default();
        vistas.extend(itens.iter().filter(|e| !e.pasta && tipo_da_imagem(&e.nome).is_some()).map(|e| (chave_do_caminho(&e.caminho), assinatura(&e.caminho))));
        itens
    };
    for e in juntar(pasta) {
        if e.pasta && !e.nome.starts_with('.') {
            juntar(&e.caminho);
        }
    }
    vistas.sort();
    let mut h = DefaultHasher::new();
    vistas.hash(&mut h);
    h.finish()
}
