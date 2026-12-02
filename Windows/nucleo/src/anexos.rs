//! Ficheiros juntados a uma aula (os das perguntas do chat, em `anexos-chat/`, e os materiais do professor, em
//! `materiais/`): guardam-se na pasta da aula e vão para o Claude como blocos do pedido. As imagens ficam em JPEG;
//! Excel, Word e PowerPoint vão como texto (a API só lê imagens, PDF e texto). `Anexos.swift` do Mac.

use crate::base64::codificar;
use crate::claude::Bloco;
use crate::disco::{caminho_fs, criar_pastas, e_nome_reservado, evitar_reservado, gravar_bytes_novo, listar, ErroDisco};
use crate::office;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ExtendedColorType, GenericImageView, ImageDecoder, ImageReader, Limits, RgbImage};
use std::fmt;
use std::fs;
use std::io::Cursor;
use std::path::Path;

/// A pasta dos ficheiros das perguntas do chat, dentro da pasta da aula.
pub const PASTA: &str = "anexos-chat";
/// Por ficheiro, e no total dos de uma pergunta: o pedido ao Claude já leva a aula toda.
pub const TAMANHO_MAXIMO: u64 = 10 * 1_048_576;
/// O texto de um ficheiro (ou de uma folha de Excel inteira) é cortado a partir daqui.
pub const MAXIMO_CARACTERES: usize = 100_000;
/// Lado maior das imagens guardadas: legível para o Claude sem pesar no pedido.
pub const LADO_MAXIMO_IMAGEM: u32 = 2000;
/// Uma imagem de origem maior do que isto nem se tenta descodificar.
const IMAGEM_MAXIMA: u64 = 256 * 1_048_576;
/// A imagem descodificada (píxeis × canais) não passa disto: um PNG de poucos bytes pode dizer ser gigante.
const MEMORIA_MAXIMA_IMAGEM: u64 = 768 * 1024 * 1024;
/// A qualidade do JPEG das imagens guardadas.
const QUALIDADE_JPEG: u8 = 85;
/// Nomes mais compridos são encurtados (mantendo a extensão).
const NOME_MAXIMO: usize = 150;

const IMAGENS: [&str; 10] = ["png", "jpg", "jpeg", "heic", "heif", "gif", "webp", "tif", "tiff", "bmp"];
const TEXTOS: [&str; 33] = [
    "txt", "md", "markdown", "csv", "tsv", "json", "xml", "html", "htm", "tex", "bib", "log", "yaml", "yml", "py", "ipynb", "r", "rmd", "m",
    "jl", "sql", "swift", "java", "kt", "c", "h", "cpp", "hpp", "cs", "js", "ts", "go", "rs",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Imagem,
    Pdf,
    Texto,
    Folha,
    Documento,
    Apresentacao,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroAnexo {
    TipoNaoSuportado(String),
    GrandeDemais { nome: String, mb: u64 },
    NaoLido(String),
    /// Uma imagem de um formato que o Mac lê e o Windows (ainda) não: HEIC e HEIF.
    ImagemNaoSuportada(String),
    /// Uma imagem com píxeis a mais para se descodificar sem esgotar a memória.
    ImagemGrandeDemais { nome: String, largura: u32, altura: u32 },
    /// Os PDFs e os materiais passariam do que um pedido aguenta (a mensagem já vem feita).
    LimiteDoPedido(String),
    /// Outra coisa que correu mal, já com a mensagem para mostrar.
    Falhou(String),
    Disco(ErroDisco),
}

impl fmt::Display for ErroAnexo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroAnexo::TipoNaoSuportado(nome) => write!(
                f,
                "\"{nome}\" não é um tipo de ficheiro que o Recap saiba ler. Funciona com imagens, PDF, Excel, Word, PowerPoint e ficheiros de texto (CSV, código…)."
            ),
            ErroAnexo::GrandeDemais { nome, mb } => write!(f, "\"{nome}\" tem {mb} MB; o máximo é {} MB.", TAMANHO_MAXIMO / 1_048_576),
            ErroAnexo::NaoLido(nome) => write!(f, "Não foi possível ler \"{nome}\"."),
            ErroAnexo::ImagemNaoSuportada(nome) => write!(
                f,
                "\"{nome}\" é uma imagem HEIC/HEIF, que o Recap para Windows ainda não sabe ler. Converte-a para JPEG ou PNG (por exemplo, abre-a na aplicação Fotografias e guarda-a de novo) e junta-a outra vez."
            ),
            ErroAnexo::ImagemGrandeDemais { nome, largura, altura } => write!(
                f,
                "\"{nome}\" tem {largura} × {altura} píxeis, mais do que o Recap consegue abrir sem ficar sem memória. Reduz a imagem (por exemplo, abrindo-a na aplicação Fotografias e guardando-a mais pequena) e junta-a outra vez."
            ),
            ErroAnexo::LimiteDoPedido(mensagem) | ErroAnexo::Falhou(mensagem) => write!(f, "{mensagem}"),
            ErroAnexo::Disco(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErroAnexo {}

impl From<ErroDisco> for ErroAnexo {
    fn from(e: ErroDisco) -> Self {
        ErroAnexo::Disco(e)
    }
}

/// A extensão do nome, em minúsculas (como `pathExtension`: um ponto só no início não é extensão).
fn extensao(nome: &str) -> String {
    match nome.rfind('.') {
        Some(i) if i > 0 => nome[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// O nome sem a última extensão e a extensão (com o ponto), como `deletingPathExtension`.
fn partir_extensao(nome: &str) -> (&str, &str) {
    match nome.rfind('.') {
        Some(i) if i > 0 && i + 1 < nome.len() => (&nome[..i], &nome[i..]),
        _ => (nome, ""),
    }
}

pub fn tipo(nome: &str) -> Option<Tipo> {
    let ext = extensao(nome);
    if IMAGENS.contains(&ext.as_str()) {
        return Some(Tipo::Imagem);
    }
    if TEXTOS.contains(&ext.as_str()) {
        return Some(Tipo::Texto);
    }
    match ext.as_str() {
        "pdf" => Some(Tipo::Pdf),
        "xlsx" | "xlsm" => Some(Tipo::Folha),
        "docx" => Some(Tipo::Documento),
        "pptx" => Some(Tipo::Apresentacao),
        _ => None,
    }
}

/// Todas as extensões que se sabem ler, para a janela de escolher ficheiros.
pub fn extensoes() -> Vec<&'static str> {
    [&["pdf", "xlsx", "xlsm", "docx", "pptx"][..], &IMAGENS, &TEXTOS].concat()
}

/// O tipo MIME de uma imagem pela extensão (`UTType.preferredMIMEType`).
fn mime_da_imagem(nome: &str) -> &'static str {
    match extensao(nome).as_str() {
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "tif" | "tiff" => "image/tiff",
        "bmp" => "image/bmp",
        "heic" => "image/heic",
        "heif" => "image/heif",
        _ => "image/jpeg",
    }
}

/// O nome, se for só um nome de ficheiro que o Windows aceita. Os nomes chegam também de fora (do iPhone, do
/// `perguntas.json`): um caminho como `../../x`, `..\x` ou `C:\x` levava ao Claude um ficheiro de fora da aula.
pub fn nome_seguro(nome: &str) -> Option<&str> {
    let proibido = |c: char| c.is_control() || matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*');
    if nome.is_empty() || nome == "." || nome == ".." || nome.contains(proibido) {
        return None;
    }
    // O Windows tira os pontos e os espaços do fim, e reserva alguns nomes: o ficheiro nunca seria o que o nome diz.
    if nome.ends_with('.') || nome.ends_with(' ') || e_nome_reservado(nome) {
        return None;
    }
    Some(nome)
}

pub fn url(nome: &str, aula: &Path, subpasta: &str) -> std::path::PathBuf {
    aula.join(subpasta).join(nome)
}

pub fn tamanho(nome: &str, aula: &Path, subpasta: &str) -> u64 {
    let Some(nome) = nome_seguro(nome) else { return 0 };
    fs::metadata(caminho_fs(&url(nome, aula, subpasta))).map(|m| m.len()).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Juntar
// ---------------------------------------------------------------------------

/// Copia o ficheiro para a pasta da aula e devolve o nome com que ficou (com " 2", " 3"… se já houver um igual).
/// As imagens são convertidas para JPEG com no máximo `LADO_MAXIMO_IMAGEM` píxeis.
pub fn juntar(origem: &Path, aula: &Path, subpasta: &str) -> Result<String, ErroAnexo> {
    // Sem saltar repetidos, há sempre um nome.
    guardar(origem, aula, subpasta, false).map(|n| n.unwrap_or_default())
}

/// Como `juntar`, mas `None` se já lá houver um ficheiro igual (no caso de uma imagem, igual ao JPEG que ficaria).
pub fn juntar_se_novo(origem: &Path, aula: &Path, subpasta: &str) -> Result<Option<String>, ErroAnexo> {
    guardar(origem, aula, subpasta, true)
}

fn guardar(origem: &Path, aula: &Path, subpasta: &str, saltar_repetido: bool) -> Result<Option<String>, ErroAnexo> {
    let nome_original = origem.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tipo = tipo(&nome_original).ok_or_else(|| ErroAnexo::TipoNaoSuportado(nome_original.clone()))?;
    if tipo == Tipo::Imagem && matches!(extensao(&nome_original).as_str(), "heic" | "heif") {
        return Err(ErroAnexo::ImagemNaoSuportada(nome_original));
    }
    let nao_lido = || ErroAnexo::NaoLido(nome_original.clone());
    // O tamanho antes de ler: um ficheiro enorme nem chega à memória. Uma imagem pode ser grande (vai ser reduzida).
    let bytes_origem = fs::metadata(caminho_fs(origem)).map_err(|_| nao_lido())?.len();
    if tipo == Tipo::Imagem {
        if bytes_origem > IMAGEM_MAXIMA {
            return Err(ErroAnexo::GrandeDemais { nome: nome_original, mb: bytes_origem / 1_048_576 });
        }
    } else {
        verificar_tamanho(bytes_origem, &nome_original)?;
    }
    let dados = fs::read(caminho_fs(origem)).map_err(|_| nao_lido())?;
    let destino = aula.join(subpasta);

    let (conteudo, nome_base) = if tipo == Tipo::Imagem {
        let jpeg = jpeg_de(&dados, &nome_original)?;
        (jpeg, format!("{}.jpg", partir_extensao(&nome_original).0))
    } else {
        (dados, nome_original.clone())
    };
    verificar_tamanho(conteudo.len() as u64, &nome_original)?;

    criar_pastas(&destino)?;
    if saltar_repetido && ja_existe(&destino, &conteudo)? {
        return Ok(None);
    }
    let base = nome_guardado(&nome_base);
    // Um ficheiro novo (e não uma cópia): a data de criação é a de agora, que é a que dá a ordem dos materiais. Nunca
    // substitui um que lá esteja: se alguém o criou entretanto, tenta-se o nome seguinte.
    for _ in 0..100 {
        let nome = nome_livre(&base, &destino);
        match gravar_bytes_novo(&destino.join(&nome), &conteudo) {
            Ok(()) => return Ok(Some(nome)),
            Err(ErroDisco::JaExiste) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(ErroAnexo::NaoLido(nome_original))
}

/// Há na pasta um ficheiro com exatamente este conteúdo.
fn ja_existe(pasta: &Path, conteudo: &[u8]) -> Result<bool, ErroDisco> {
    for e in listar(pasta)?.into_iter().filter(|e| !e.pasta) {
        let caminho = caminho_fs(&e.caminho);
        if fs::metadata(&caminho).map(|m| m.len()).ok() == Some(conteudo.len() as u64) && fs::read(&caminho).map(|d| d == conteudo).unwrap_or(false) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn verificar_tamanho(bytes: u64, nome: &str) -> Result<(), ErroAnexo> {
    if bytes > TAMANHO_MAXIMO {
        return Err(ErroAnexo::GrandeDemais { nome: nome.to_string(), mb: (bytes / 1_048_576).max(1) });
    }
    Ok(())
}

/// O nome com que um ficheiro fica guardado: sempre um que `nome_seguro` aceita e que se vê na pasta. No disco, o
/// "Exame 2024/25.xlsx" do Finder chama-se "Exame 2024:25.xlsx"; um ".notas.txt" ficava escondido; e o Windows não
/// aceita `\ / : * ? " < > |`, controlos, pontos nem espaços no fim, nem nomes como CON ou NUL.
pub fn nome_guardado(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .filter_map(|c| match c {
            ':' | '/' | '\\' | '<' | '>' | '"' | '|' | '?' | '*' => Some('-'),
            '\t' | '\n' | '\r' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect();
    let mut limpo = limpo.trim_start_matches('.').trim_matches(|c: char| c == ' ' || c == '\t').to_string();
    limpo = limpo.trim_end_matches(|c: char| c == '.' || c == ' ').to_string();
    if limpo.is_empty() || limpo.starts_with('.') {
        return "ficheiro".to_string();
    }
    if limpo.chars().count() > NOME_MAXIMO {
        let (base, ext) = partir_extensao(&limpo);
        let ext = if ext.chars().count() <= 20 { ext.to_string() } else { String::new() };
        let cabe = NOME_MAXIMO - ext.chars().count();
        let base: String = base.chars().take(cabe).collect();
        limpo = format!("{}{ext}", base.trim_end_matches(|c: char| c == '.' || c == ' '));
        if limpo.is_empty() {
            return "ficheiro".to_string();
        }
    }
    evitar_reservado(&limpo)
}

/// Só um erro de "não existe" quer dizer que o nome está livre: qualquer outro (sem permissão, a chegar da nuvem)
/// deixa o nome por ver, e um ficheiro que talvez lá esteja não se pode arriscar a substituir.
fn esta_livre(caminho: &Path) -> bool {
    matches!(fs::metadata(caminho_fs(caminho)), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// "nome.ext", ou "nome 2.ext", "nome 3.ext"… o primeiro que se sabe que ainda não existe em `pasta`.
pub fn nome_livre(nome: &str, pasta: &Path) -> String {
    if esta_livre(&pasta.join(nome)) {
        return nome.to_string();
    }
    let (base, ext) = partir_extensao(nome);
    for n in 2..10_000 {
        let candidato = format!("{base} {n}{ext}");
        if esta_livre(&pasta.join(&candidato)) {
            return candidato;
        }
    }
    // A pasta não se deixa ver: um nome que ninguém tem (e a gravação recusa-se se já existir).
    let unico = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{base} {unico}{ext}")
}

// ---------------------------------------------------------------------------
// Imagens
// ---------------------------------------------------------------------------

/// Os primeiros bytes de um HEIC/HEIF: `....ftyp` e uma das marcas deles.
fn parece_heic(dados: &[u8]) -> bool {
    dados.len() > 12 && &dados[4..8] == b"ftyp" && [&b"heic"[..], b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1"].contains(&&dados[8..12])
}

/// A imagem em JPEG, reduzida a `LADO_MAXIMO_IMAGEM`, endireitada pela orientação do EXIF e sobre fundo branco (a
/// transparência de uma captura ficava preta).
fn jpeg_de(dados: &[u8], nome: &str) -> Result<Vec<u8>, ErroAnexo> {
    let nao_lido = || ErroAnexo::NaoLido(nome.to_string());
    if parece_heic(dados) {
        return Err(ErroAnexo::ImagemNaoSuportada(nome.to_string()));
    }
    let mut leitor = ImageReader::new(Cursor::new(dados)).with_guessed_format().map_err(|_| nao_lido())?;
    // Uma imagem pequena em bytes pode ser enorme em píxeis: o limite tem de vir antes de a descodificar.
    let mut limites = Limits::default();
    limites.max_image_width = Some(30_000);
    limites.max_image_height = Some(30_000);
    limites.max_alloc = Some(MEMORIA_MAXIMA_IMAGEM);
    leitor.limits(limites);
    let mut descodificador = leitor.into_decoder().map_err(|_| nao_lido())?;
    // O limite de memória do leitor só vale para `ImageReader::decode`: descodificando a partir do descodificador
    // (para ler a orientação) é preciso conferi-lo aqui, antes de reservar a imagem inteira.
    if descodificador.total_bytes() > MEMORIA_MAXIMA_IMAGEM {
        let (largura, altura) = descodificador.dimensions();
        return Err(ErroAnexo::ImagemGrandeDemais { nome: nome.to_string(), largura, altura });
    }
    let orientacao = descodificador.orientation().unwrap_or(Orientation::NoTransforms);
    let mut imagem = DynamicImage::from_decoder(descodificador).map_err(|_| nao_lido())?;
    imagem.apply_orientation(orientacao);

    let (l, a) = imagem.dimensions();
    let maior = l.max(a);
    if maior > LADO_MAXIMO_IMAGEM {
        let escala = f64::from(LADO_MAXIMO_IMAGEM) / f64::from(maior);
        let (nl, na) = (((f64::from(l) * escala).round() as u32).max(1), ((f64::from(a) * escala).round() as u32).max(1));
        imagem = imagem.resize_exact(nl, na, FilterType::Lanczos3);
    }
    codificar_jpeg(&imagem, QUALIDADE_JPEG).map_err(|_| nao_lido())
}

/// A imagem em JPEG com esta qualidade (de 1 a 100), sobre fundo branco: uma transparência ficava preta.
fn codificar_jpeg(imagem: &DynamicImage, qualidade: u8) -> Result<Vec<u8>, image::ImageError> {
    let rgba = imagem.to_rgba8();
    let (l, a) = rgba.dimensions();
    let mut rgb = RgbImage::new(l, a);
    for (x, y, p) in rgba.enumerate_pixels() {
        let alfa = u32::from(p[3]);
        let sobre_branco = |c: u8| ((u32::from(c) * alfa + 255 * (255 - alfa) + 127) / 255) as u8;
        rgb.put_pixel(x, y, image::Rgb([sobre_branco(p[0]), sobre_branco(p[1]), sobre_branco(p[2])]));
    }
    let mut saida = Vec::new();
    JpegEncoder::new_with_quality(&mut saida, qualidade).encode(rgb.as_raw(), l, a, ExtendedColorType::Rgb8)?;
    Ok(saida)
}

/// Uma imagem (PNG, BMP, JPEG…) passada a JPEG com esta qualidade, sem a redimensionar. Serve a quem desenha as
/// páginas dos PDFs: o sistema entrega-as num formato sem perdas e o Mac guarda-as em JPEG a 80 %.
pub fn imagem_para_jpeg(dados: &[u8], qualidade: u8) -> Result<Vec<u8>, String> {
    let imagem = image::load_from_memory(dados).map_err(|e| e.to_string())?;
    codificar_jpeg(&imagem, qualidade).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Para o Claude
// ---------------------------------------------------------------------------

/// Cada ficheiro precedido do nome. Um que não se consegue ler fica só com o aviso, em vez de estragar o pedido.
/// `maximo` é até onde vai o texto de cada ficheiro.
pub fn blocos(nomes: &[String], aula: &Path, subpasta: &str, maximo: usize) -> Vec<Bloco> {
    blocos_com_avisos(nomes, aula, subpasta, maximo).0
}

/// O mesmo, mais uma frase para cada ficheiro que não se leu (para quem chama a mostrar ao utilizador).
pub fn blocos_com_avisos(nomes: &[String], aula: &Path, subpasta: &str, maximo: usize) -> (Vec<Bloco>, Vec<String>) {
    let (mut blocos, mut avisos) = (Vec::new(), Vec::new());
    for nome in nomes {
        match blocos_de(nome, aula, subpasta, maximo) {
            Ok(b) => blocos.extend(b),
            Err(causa) => {
                blocos.push(Bloco::Texto(format!("Ficheiro \"{nome}\": não foi possível lê-lo.")));
                let o_que = if subpasta == "materiais" { "o material" } else { "o ficheiro" };
                avisos.push(format!("Não foi possível ler {o_que} \"{nome}\" ({causa}): vai para o Claude só com o aviso de que não se leu."));
            }
        }
    }
    (blocos, avisos)
}

fn blocos_de(nome: &str, aula: &Path, subpasta: &str, maximo: usize) -> Result<Vec<Bloco>, String> {
    if nome_seguro(nome).is_none() {
        return Err("o nome não é o de um ficheiro desta pasta".to_string());
    }
    let tipo = tipo(nome).ok_or("tipo de ficheiro desconhecido")?;
    let dados = fs::read(caminho_fs(&url(nome, aula, subpasta))).map_err(|e| e.to_string())?;
    let titulo = format!("Ficheiro \"{nome}\":");
    let texto = match tipo {
        Tipo::Imagem => return Ok(vec![Bloco::Texto(titulo), Bloco::Imagem { tipo: mime_da_imagem(nome).to_string(), base64: codificar(&dados) }]),
        Tipo::Pdf => return Ok(vec![Bloco::Texto(titulo), Bloco::Pdf { base64: codificar(&dados) }]),
        Tipo::Texto => cortado(&texto_de(&dados), maximo),
        Tipo::Folha => do_office(office::folha(&dados, maximo))?,
        Tipo::Documento => do_office(office::documento(&dados, maximo))?,
        Tipo::Apresentacao => do_office(office::apresentacao(&dados, maximo))?,
    };
    Ok(vec![Bloco::Texto(format!("{titulo}\n\n<ficheiro>\n{texto}\n</ficheiro>"))])
}

/// UTF-8, ou, se não for, Latin-1 (cada byte é um carácter).
fn texto_de(dados: &[u8]) -> String {
    match std::str::from_utf8(dados) {
        Ok(t) => t.to_string(),
        Err(_) => dados.iter().map(|&b| b as char).collect(),
    }
}

fn cortado(texto: &str, maximo: usize) -> String {
    let total = texto.chars().count();
    if total <= maximo {
        return texto.to_string();
    }
    let inicio: String = texto.chars().take(maximo).collect();
    format!("{inicio}\n… (cortado: o ficheiro tem mais {} caracteres)", total - maximo)
}

/// O texto do Office, já cortado: como só se lê até ao limite, não se sabe quantos caracteres ficaram por ler.
fn do_office(lido: Result<office::Texto, String>) -> Result<String, String> {
    let t = lido?;
    Ok(if t.cortado { format!("{}\n… (cortado: o ficheiro tem mais caracteres)", t.texto) } else { t.texto })
}

/// Dos ficheiros (do mais recente para o mais antigo), os que cabem em `bytes`. Um grande demais fica de fora, mas
/// os seguintes, mais pequenos, ainda podem entrar.
pub fn que_cabem(ficheiros: &[(String, u64)], bytes: u64) -> Vec<String> {
    let mut resta = bytes;
    let mut escolhidos = Vec::new();
    for (nome, tamanho) in ficheiros {
        if *tamanho <= resta {
            resta -= tamanho;
            escolhidos.push(nome.clone());
        }
    }
    escolhidos
}

/// Os ficheiros que vão num pedido: os desta pergunta sempre (até `TAMANHO_MAXIMO`), e dos anteriores os mais
/// recentes que ainda cabem. `espaco` é o que sobra no pedido depois dos PDFs do professor; `None` se nem os desta
/// pergunta cabem.
pub fn para_o_pedido(atuais: &[(String, u64)], anteriores: &[(String, u64)], espaco: u64) -> Option<(Vec<String>, Vec<String>)> {
    let limite = espaco.min(TAMANHO_MAXIMO);
    let usados: u64 = atuais.iter().map(|(_, b)| b).sum();
    if usados > limite {
        return None;
    }
    Some((atuais.iter().map(|(n, _)| n.clone()).collect(), que_cabem(anteriores, limite - usados)))
}
