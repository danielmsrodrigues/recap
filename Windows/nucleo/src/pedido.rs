//! O que o Claude recebe sobre uma aula: o cabeçalho, a ficha da cadeira, os PDFs do professor, os outros materiais,
//! as capturas dos slides, a transcrição e o pedido final (`NotesGenerator.conteudo` e `.materiais`, e a parte de
//! `ContextoAula` que carrega a aula do disco). O texto do pedido é o do Mac, letra por letra (`pedido_textos`).

use crate::anexos;
use crate::base64::codificar;
use crate::biblioteca::{Aula, Cadeira};
use crate::claude::Bloco;
use crate::disco::{caminho_fs, ler, ler_texto, ErroDisco};
use crate::materiais::{self, TAMANHO_MAXIMO_PDF};
use crate::modelos::{formatar_duracao, formatar_timestamp, IntervaloNaoPercebi, Slide, Transcricao};
use crate::pdfs::{pdfs_professor, PdfProfessor};
use crate::pedido_textos as t;
use crate::slides::{PaginasPdf, PASTA_SLIDES};
use crate::texto::montar;
use crate::transcricao::IdiomaAula;
use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use std::fs;
use std::path::Path;

/// A ficha da cadeira, na pasta da cadeira (`FichaCadeira.fichaMD`).
pub const FICHA_MD: &str = "sobre.md";
const SLIDES_JSON: &str = "slides.json";
/// Com PDFs do professor, as capturas são só para saber que páginas foram dadas: não passam daqui.
const MAXIMO_CAPTURAS_COM_PDFS: usize = 40;

/// Um PDF do professor já lido: em base64 e com as páginas contadas, para o pedido se montar sem trabalho pesado.
#[derive(Debug, Clone)]
pub struct PdfComDados {
    pub pdf: PdfProfessor,
    /// O tamanho do ficheiro (conta para o limite do pedido).
    pub bytes: usize,
    pub base64: String,
    /// `None` se não se conseguiu contar: o pedido não diz quantas páginas tem.
    pub paginas: Option<u32>,
}

impl PdfComDados {
    pub fn novo(pdf: PdfProfessor, dados: &[u8], paginas: Option<u32>) -> PdfComDados {
        PdfComDados { pdf, bytes: dados.len(), base64: codificar(dados), paginas }
    }
}

/// Uma captura de um slide, em JPEG.
#[derive(Debug, Clone)]
pub struct SlideComImagem {
    pub slide: Slide,
    pub bytes: usize,
    pub base64: String,
}

impl SlideComImagem {
    pub fn novo(slide: Slide, jpeg: &[u8]) -> SlideComImagem {
        SlideComImagem { slide, bytes: jpeg.len(), base64: codificar(jpeg) }
    }
}

/// O que o Claude recebe sobre uma aula. Na fase 1 não há guia de estudo.
#[derive(Debug, Clone)]
pub struct ContextoAula {
    pub cadeira: String,
    pub titulo: String,
    pub data: DateTime<Utc>,
    pub glossario: String,
    pub transcricao: Transcricao,
    /// Capturas dos slides (do vídeo ou em direto). Com PDFs do professor, servem para saber que páginas foram dadas.
    pub slides: Vec<SlideComImagem>,
    /// PDFs dos slides publicados pelo professor; quando existem, são a fonte principal dos slides.
    pub pdfs_professor: Vec<PdfComDados>,
    /// A ficha da cadeira (`sobre.md`): situa a aula no programa.
    pub ficha_cadeira: Option<String>,
    /// Ficheiros juntados a uma pergunta no chat, já em blocos; e os das perguntas anteriores.
    pub anexos: Vec<Bloco>,
    pub anexos_anteriores: Vec<Bloco>,
    /// Outros materiais do professor juntados à aula, já em blocos.
    pub materiais_professor: Vec<Bloco>,
    /// Os bocados da aula que o aluno marcou com "Não estou a perceber".
    pub nao_percebi: Vec<IntervaloNaoPercebi>,
    /// O que existe na aula e não se conseguiu ler (PDF, capturas, ficha, material): ficou de fora do pedido e quem
    /// chama deve dizê-lo ao utilizador.
    pub avisos: Vec<String>,
}

impl ContextoAula {
    pub fn nova(cadeira: &str, titulo: &str, data: DateTime<Utc>, glossario: &str, transcricao: Transcricao) -> ContextoAula {
        ContextoAula {
            cadeira: cadeira.to_string(),
            titulo: titulo.to_string(),
            data,
            glossario: glossario.to_string(),
            transcricao,
            slides: Vec::new(),
            pdfs_professor: Vec::new(),
            ficha_cadeira: None,
            anexos: Vec::new(),
            anexos_anteriores: Vec::new(),
            materiais_professor: Vec::new(),
            nao_percebi: Vec::new(),
            avisos: Vec::new(),
        }
    }

    /// Tudo o que se sabe de uma aula, como no pedido dos apontamentos. Com PDFs do professor, as capturas só vão
    /// até onde cabem no pedido, para se saber que páginas foram dadas. Lê PDFs (até 24 MB) e dezenas de JPEG e
    /// passa-os a base64: fora do fio principal.
    ///
    /// O que existe e não se consegue ler não se perde em silêncio: fica de fora e vai para `avisos`.
    pub fn carregar(aula: &Aula, cadeira: &Cadeira, transcricao: Transcricao, paginas: &dyn PaginasPdf) -> ContextoAula {
        Self::carregar_com_anexos(aula, cadeira, transcricao, paginas, &[])
    }

    /// O mesmo para uma pergunta, com os ficheiros que voltam das anteriores (os de `estudo::anexos_anteriores`): as capturas dos
    /// slides encolhem para lhes dar espaço.
    pub fn carregar_com_anexos(aula: &Aula, cadeira: &Cadeira, transcricao: Transcricao, paginas: &dyn PaginasPdf, anteriores: &[String]) -> ContextoAula {
        let mut avisos: Vec<String> = Vec::new();

        let (materiais_professor, mut dos_materiais) = materiais::blocos_com_avisos(&aula.pasta);
        avisos.append(&mut dos_materiais);
        let dos_anexos: u64 = anteriores.iter().map(|n| anexos::tamanho(n, &aula.pasta, anexos::PASTA)).sum();
        let reservado = (materiais::tamanho(&aula.pasta).unwrap_or(0) + dos_anexos) as i64;
        let (anexos_anteriores, mut deles) = anexos::blocos_com_avisos(anteriores, &aula.pasta, anexos::PASTA, anexos::MAXIMO_CARACTERES);
        avisos.append(&mut deles);

        let nomes = aula.meta.nomes_pdfs.clone().unwrap_or_default();
        let mut pdfs: Vec<PdfComDados> = Vec::new();
        match pdfs_professor(&aula.pasta, &nomes) {
            Ok(lista) => {
                for pdf in lista {
                    let caminho = pdf.caminho(&aula.pasta);
                    match fs::read(caminho_fs(&caminho)) {
                        Ok(dados) => {
                            // Sem a contagem o pedido não diz quantas páginas tem, mas o PDF vai; o motivo fica nos avisos.
                            let n = match paginas.paginas(&caminho) {
                                Ok(n) => Some(n),
                                Err(e) => {
                                    avisos.push(format!(
                                        "Não foi possível contar as páginas do PDF dos slides \"{}\" ({}): {e}. O PDF vai para o Claude na mesma, sem o número de páginas (e pode estar protegido ou estragado: as imagens dos slides dele também podem faltar).",
                                        pdf.titulo(),
                                        pdf.ficheiro()
                                    ));
                                    None
                                }
                            };
                            pdfs.push(PdfComDados::novo(pdf, &dados, n));
                        }
                        Err(e) => avisos.push(format!(
                            "Não foi possível ler o PDF dos slides \"{}\" ({}): ficou de fora do pedido. {e}.",
                            pdf.titulo(),
                            pdf.ficheiro()
                        )),
                    }
                }
            }
            Err(e) => avisos.push(format!("Não foi possível ver os PDFs dos slides desta aula: {e}.")),
        }

        let (brutas, mut das_capturas) = ler_capturas(&aula.pasta);
        avisos.append(&mut das_capturas);
        let escolhidas: Vec<usize> = if !pdfs.is_empty() || reservado > 0 {
            let dos_pdfs: i64 = pdfs.iter().map(|p| p.bytes as i64).sum();
            let tamanhos: Vec<usize> = brutas.iter().map(|(_, d)| d.len()).collect();
            indices_que_cabem(&tamanhos, TAMANHO_MAXIMO_PDF as i64 - dos_pdfs - reservado, if pdfs.is_empty() { usize::MAX } else { MAXIMO_CAPTURAS_COM_PDFS })
        } else {
            (0..brutas.len()).collect()
        };
        let slides = escolhidas.into_iter().map(|i| SlideComImagem::novo(brutas[i].0.clone(), &brutas[i].1)).collect();

        let ficha_cadeira = match ler_texto(&cadeira.pasta.join(FICHA_MD)) {
            Ok(texto) => Some(texto),
            Err(ErroDisco::NaoExiste) => None,
            Err(e) => {
                avisos.push(format!("Não foi possível ler a ficha da cadeira ({FICHA_MD}): {e}. A aula vai sem ela."));
                None
            }
        };

        let mut contexto = ContextoAula::nova(&aula.cadeira, &aula.meta.titulo, aula.meta.data, &cadeira.meta.glossario, transcricao);
        contexto.slides = slides;
        contexto.pdfs_professor = pdfs;
        contexto.ficha_cadeira = ficha_cadeira;
        contexto.anexos_anteriores = anexos_anteriores;
        contexto.materiais_professor = materiais_professor;
        contexto.nao_percebi = aula.meta.nao_percebi.clone().unwrap_or_default();
        contexto.avisos = avisos;
        contexto
    }
}

/// As capturas de `slides.json` com os bytes de cada uma; as que existem e não se leem ficam de fora, com aviso.
fn ler_capturas(aula: &Path) -> (Vec<(Slide, Vec<u8>)>, Vec<String>) {
    let mut avisos = Vec::new();
    let lista: Vec<Slide> = match ler::<Vec<Slide>>(&aula.join(SLIDES_JSON)) {
        Ok(d) => d.valor,
        Err(ErroDisco::NaoExiste) => Vec::new(),
        Err(e) => {
            avisos.push(format!("Não foi possível ler a lista das capturas dos slides ({SLIDES_JSON}): {e}. A aula vai sem capturas."));
            Vec::new()
        }
    };
    let mut lidas = Vec::new();
    for slide in lista {
        let caminho = anexos::nome_seguro(&slide.ficheiro).map(|n| aula.join(PASTA_SLIDES).join(n));
        let dados = match caminho {
            Some(c) => fs::read(caminho_fs(&c)).map_err(|e| e.to_string()),
            None => Err("o nome não é o de um ficheiro desta pasta".to_string()),
        };
        match dados {
            Ok(d) => lidas.push((slide, d)),
            Err(e) => avisos.push(format!("Não foi possível ler a captura \"{}\": ficou de fora do pedido. {e}.", slide.ficheiro)),
        }
    }
    (lidas, avisos)
}

/// Os índices de até `maximo` capturas espalhadas pela aula, sem passar de `bytes` (o que sobra do pedido depois dos
/// PDFs): sempre a primeira e a última quando há mais de uma.
fn indices_que_cabem(tamanhos: &[usize], bytes: i64, maximo: usize) -> Vec<usize> {
    let total = tamanhos.len();
    if total == 0 || bytes <= 0 {
        return Vec::new();
    }
    let media = (tamanhos.iter().sum::<usize>() / total).max(1);
    let quantas = maximo.min(total).min(bytes as usize / media);
    if quantas >= total {
        return (0..total).collect();
    }
    if quantas <= 1 {
        return if quantas == 1 { vec![0] } else { Vec::new() };
    }
    (0..quantas).map(|i| (i * (total - 1) + (quantas - 1) / 2) / (quantas - 1)).collect()
}

/// Até `maximo` capturas espalhadas pela aula, sem passar de `bytes` (o que sobra do pedido depois dos PDFs).
pub fn capturas_que_cabem(capturas: &[SlideComImagem], bytes: i64, maximo: usize) -> Vec<SlideComImagem> {
    let tamanhos: Vec<usize> = capturas.iter().map(|c| c.bytes).collect();
    indices_que_cabem(&tamanhos, bytes, maximo).into_iter().map(|i| capturas[i].clone()).collect()
}

// ---------------------------------------------------------------------------
// O pedido
// ---------------------------------------------------------------------------

const MESES: [&str; 12] =
    ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];

/// "24 de outubro de 2026" (a data por extenso, em português de Portugal).
pub fn data_por_extenso(d: NaiveDate) -> String {
    format!("{} de {} de {}", d.day(), MESES[d.month0() as usize], d.year())
}

/// O pedido todo: o que se sabe da aula (`materiais`) e, no fim, o que se pede ao Claude.
pub fn conteudo(c: &ContextoAula) -> Vec<Bloco> {
    let com_pdfs = !c.pdfs_professor.is_empty();
    let mut pedido = t::BASE[0].to_string();
    if c.ficha_cadeira.is_some() {
        pedido.push_str(t::FICHA_NO_PEDIDO[0]);
    }
    if com_pdfs || !c.slides.is_empty() {
        let mut marcas: Vec<String> = Vec::new();
        if com_pdfs {
            marcas.push(t::MARCA_PDF[0].to_string());
        }
        if !c.slides.is_empty() {
            let palavra = if com_pdfs { t::PALAVRA_CAPTURA_MARCA[0] } else { t::PALAVRA_IMAGEM[0] };
            marcas.push(montar(t::MARCA_CAPTURA, &[palavra]));
        }
        pedido.push_str(&montar(t::SLIDES_INTRO, &[&marcas.join(t::SEPARADOR_MARCAS[0])]));
        if com_pdfs && !c.slides.is_empty() {
            pedido.push_str(t::SLIDES_PREFERE_PDF[0]);
        }
        pedido.push_str(t::SLIDES_REGRAS[0]);
        if com_pdfs {
            pedido.push_str(t::SLIDES_PAGINAS_PDF[0]);
        }
    }
    if !c.materiais_professor.is_empty() {
        pedido.push_str(t::MATERIAIS_NO_PEDIDO[0]);
    }
    if !c.nao_percebi.is_empty() {
        let mut ordenados: Vec<&IntervaloNaoPercebi> = c.nao_percebi.iter().collect();
        ordenados.sort_by(|a, b| a.inicio.partial_cmp(&b.inicio).unwrap_or(std::cmp::Ordering::Equal));
        let bocados = ordenados
            .iter()
            .map(|b| match b.fim {
                Some(fim) => montar(t::NAO_PERCEBI_ATE, &[&formatar_timestamp(b.inicio), &formatar_timestamp(fim)]),
                None => montar(t::NAO_PERCEBI_DESDE, &[&formatar_timestamp(b.inicio)]),
            })
            .collect::<Vec<_>>()
            .join(t::NAO_PERCEBI_SEPARADOR[0]);
        pedido.push_str(&montar(t::NAO_PERCEBI, &[&bocados]));
    }
    let mut blocos = materiais(c);
    blocos.push(Bloco::Texto(pedido));
    blocos
}

/// Cabeçalho, glossário, ficha, PDFs do professor, outros materiais, capturas dos slides e transcrição: o que se
/// sabe da aula (as perguntas do chat usam o mesmo).
pub fn materiais(c: &ContextoAula) -> Vec<Bloco> {
    let data = data_por_extenso(c.data.with_timezone(&Local).date_naive());
    let mut cabecalho = montar(t::CABECALHO, &[&c.cadeira, &c.titulo, &data, &formatar_duracao(c.transcricao.duracao)]);
    let glossario = c.glossario.trim();
    if !glossario.is_empty() {
        cabecalho.push_str(&montar(t::GLOSSARIO, &[glossario]));
    }
    let mut blocos = vec![Bloco::Texto(cabecalho)];
    if let Some(ficha) = c.ficha_cadeira.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
        blocos.push(Bloco::Texto(montar(t::FICHA, &[ficha])));
    }
    if !c.pdfs_professor.is_empty() {
        let quantos = if c.pdfs_professor.len() == 1 { t::UM_PDF[0].to_string() } else { montar(t::VARIOS_PDFS, &[&c.pdfs_professor.len().to_string()]) };
        let pelas = if c.slides.is_empty() { t::PELA_TRANSCRICAO[0] } else { t::PELA_TRANSCRICAO_E_CAPTURAS[0] };
        blocos.push(Bloco::Texto(montar(t::PDFS_INTRO, &[&quantos, pelas])));
        for p in &c.pdfs_professor {
            let nome = if p.pdf.nome.is_none() { String::new() } else { montar(t::NOME_DO_PDF, &[&p.pdf.titulo()]) };
            let paginas = p.paginas.map(|n| montar(t::PAGINAS_DO_PDF, &[&n.to_string()])).unwrap_or_default();
            blocos.push(Bloco::Texto(montar(t::PDF_LINHA, &[&p.pdf.numero.to_string(), &nome, &paginas])));
            blocos.push(Bloco::Pdf { base64: p.base64.clone() });
        }
    }
    if !c.materiais_professor.is_empty() {
        blocos.push(Bloco::Texto(t::MATERIAIS_INTRO[0].to_string()));
        blocos.extend(c.materiais_professor.iter().cloned());
    }
    if !c.slides.is_empty() {
        let quantas = c.slides.len().to_string();
        blocos.push(Bloco::Texto(if c.pdfs_professor.is_empty() {
            montar(t::SLIDES_PROJETADOS, &[&quantas])
        } else {
            montar(t::CAPTURAS_DO_ECRA, &[&quantas])
        }));
        let palavra = if c.pdfs_professor.is_empty() { t::PALAVRA_SLIDE[0] } else { t::PALAVRA_CAPTURA[0] };
        for (i, s) in c.slides.iter().enumerate() {
            let mut legenda = montar(t::LEGENDA, &[&formatar_timestamp(s.slide.inicio), palavra, &(i + 1).to_string()]);
            if !s.slide.reaparicoes.is_empty() {
                legenda.push_str(t::REAPARICOES_INICIO[0]);
                legenda.push_str(
                    &s.slide.reaparicoes.iter().map(|&r| montar(t::REAPARICAO, &[&formatar_timestamp(r)])).collect::<Vec<_>>().join(t::REAPARICOES_SEPARADOR[0]),
                );
                legenda.push_str(t::REAPARICOES_FIM[0]);
            }
            blocos.push(Bloco::Texto(legenda));
            blocos.push(Bloco::Imagem { tipo: "image/jpeg".to_string(), base64: s.base64.clone() });
        }
    }
    let vozes = if c.transcricao.segmentos.iter().any(|s| s.orador.is_some()) { t::VOZES_COM[0] } else { t::VOZES_SEM[0] };
    let idioma = IdiomaAula::de_codigo(&c.transcricao.idioma).nome_no_prompt();
    blocos.push(Bloco::Texto(montar(t::TRANSCRICAO, &[&idioma, vozes, &c.transcricao.texto_com_timestamps()])));
    blocos
}
