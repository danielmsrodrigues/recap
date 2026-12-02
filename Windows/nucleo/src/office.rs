//! O texto de ficheiros do Office (um zip de XML): folhas de cálculo (xlsx), documentos do Word (docx) e
//! apresentações do PowerPoint (pptx). Como `Anexos.texto(folha:)` e companhia do Mac: a API do Claude só lê
//! imagens, PDF e texto.
//!
//! Lê-se aos poucos e pára-se quando o texto chega ao limite de caracteres que o pedido aguenta: um Excel com
//! um milhão de linhas, ou um zip que descomprime em gigabytes, não enchem a memória nem o tempo. O que se lê
//! de cada ficheiro dentro do zip também tem um teto, para o caso de um zip que mente sobre o seu tamanho.

use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use std::collections::HashMap;
use std::io::{BufReader, Cursor, Read};
use zip::ZipArchive;

/// Bytes que se descomprimem, no máximo, de cada ficheiro dentro do zip.
const TETO_POR_ENTRADA: u64 = 256 * 1024 * 1024;
/// Quantos textos partilhados, e quantos caracteres deles no total, se guardam (as folhas só apontam para eles).
const TETO_PARTILHADOS: usize = 16 * 1024 * 1024;
const TETO_NUMERO_PARTILHADOS: usize = 2_000_000;
/// As colunas do Excel vão até XFD (16384): uma referência maior é lixo e pediria memória à toa.
const MAXIMO_COLUNAS: usize = 16_384;

/// Os tetos do texto partilhado de uma folha. O que passar fica de fora, e o resultado diz-se cortado.
#[derive(Debug, Clone, Copy)]
pub struct Teto {
    pub partilhados: usize,
    pub caracteres_partilhados: usize,
}

impl Default for Teto {
    fn default() -> Self {
        Teto { partilhados: TETO_NUMERO_PARTILHADOS, caracteres_partilhados: TETO_PARTILHADOS }
    }
}

/// O texto lido e se ficou mais por ler (o limite chegou antes do fim).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texto {
    pub texto: String,
    pub cortado: bool,
}

/// O texto que se vai juntando, com um limite de caracteres.
struct Saida {
    texto: String,
    caracteres: usize,
    maximo: usize,
    cortado: bool,
}

impl Saida {
    fn nova(maximo: usize) -> Saida {
        Saida { texto: String::new(), caracteres: 0, maximo, cortado: false }
    }

    /// Junta `s`; devolve `false` quando o limite chegou (e o que passava ficou de fora).
    fn juntar(&mut self, s: &str) -> bool {
        if self.cortado {
            return false;
        }
        let n = s.chars().count();
        if self.caracteres + n <= self.maximo {
            self.texto.push_str(s);
            self.caracteres += n;
            return true;
        }
        let cabe = self.maximo - self.caracteres;
        self.texto.extend(s.chars().take(cabe));
        self.caracteres = self.maximo;
        self.cortado = true;
        false
    }

    fn pronta(self) -> Texto {
        Texto { texto: self.texto, cortado: self.cortado }
    }
}

type Zip<'a> = ZipArchive<Cursor<&'a [u8]>>;

fn abrir(dados: &[u8]) -> Result<Zip<'_>, String> {
    ZipArchive::new(Cursor::new(dados)).map_err(|e| format!("não é um ficheiro do Office: {e}"))
}

/// O ficheiro `caminho` dentro do zip, pronto a ler aos poucos; `None` se não existe.
fn entrada<'a, 'z>(zip: &'z mut Zip<'a>, caminho: &str) -> Result<Option<Box<dyn Read + 'z>>, String> {
    match zip.by_name(caminho) {
        Ok(f) => Ok(Some(Box::new(f.take(TETO_POR_ENTRADA)))),
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(format!("{caminho}: {e}")),
    }
}

// ---------------------------------------------------------------------------
// XML
// ---------------------------------------------------------------------------

enum Marca {
    Abre(String, Vec<(String, String)>),
    Fecha(String),
    Texto(String),
}

/// Percorre o XML, pelos nomes locais das etiquetas (sem os prefixos `w:`, `a:`…). `ver` devolve `false` para parar
/// (o que falta nem se lê). Um XML mal formado, ou que acaba a meio, é erro.
fn percorrer(leitura: impl Read, mut ver: impl FnMut(Marca) -> bool) -> Result<(), String> {
    let mut leitor = Reader::from_reader(BufReader::new(leitura));
    leitor.config_mut().expand_empty_elements = true;
    let mut buf = Vec::new();
    let mut fundo: usize = 0;
    loop {
        buf.clear();
        let evento = leitor.read_event_into(&mut buf).map_err(|e| format!("XML: {e}"))?;
        let marca = match evento {
            Event::Start(e) => {
                fundo += 1;
                let nome = e.local_name().as_ref().to_string();
                let mut atributos = Vec::new();
                for a in e.attributes().flatten() {
                    let chave = a.key.local_name().as_ref().to_string();
                    let valor = a.normalized_value(XmlVersion::default()).map(|v| v.into_owned()).unwrap_or_default();
                    // Também com o prefixo (`r:id`), para distinguir de um `id` simples.
                    let completa = a.key.as_ref().to_string();
                    if completa != chave {
                        atributos.push((completa, valor.clone()));
                    }
                    atributos.push((chave, valor));
                }
                Marca::Abre(nome, atributos)
            }
            Event::End(e) => {
                fundo = fundo.saturating_sub(1);
                Marca::Fecha(e.local_name().as_ref().to_string())
            }
            Event::Text(t) => Marca::Texto(t.xml10_content().into_owned()),
            Event::CData(t) => Marca::Texto(t.to_string()),
            Event::GeneralRef(r) => {
                let c = match r.resolve_char_ref().map_err(|e| format!("XML: {e}"))? {
                    Some(c) => Some(c),
                    None => match &*r {
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "amp" => Some('&'),
                        "apos" => Some('\''),
                        "quot" => Some('"'),
                        _ => None,
                    },
                };
                match c {
                    Some(c) => Marca::Texto(c.to_string()),
                    None => continue,
                }
            }
            Event::Eof => {
                return if fundo == 0 { Ok(()) } else { Err("XML: o ficheiro acaba a meio".to_string()) };
            }
            _ => continue,
        };
        if !ver(marca) {
            return Ok(());
        }
    }
}

// ---------------------------------------------------------------------------
// Word e PowerPoint
// ---------------------------------------------------------------------------

/// O texto de cada parágrafo (`<w:p>` no Word, `<a:p>` no PowerPoint), sem os vazios, juntos por quebras de linha.
fn paragrafos(leitura: impl Read, saida: &mut Saida, primeiro: &mut bool) -> Result<(), String> {
    let (mut atual, mut em_texto) = (String::new(), false);
    percorrer(leitura, |m| {
        match m {
            Marca::Abre(nome, _) => match nome.as_str() {
                "p" => atual.clear(),
                "t" => em_texto = true,
                "tab" => atual.push('\t'),
                "br" => atual.push('\n'),
                _ => {}
            },
            Marca::Fecha(nome) => {
                if nome == "t" {
                    em_texto = false;
                }
                if nome == "p" && !atual.trim().is_empty() {
                    if !*primeiro && !saida.juntar("\n") {
                        return false;
                    }
                    *primeiro = false;
                    if !saida.juntar(&atual) {
                        return false;
                    }
                }
            }
            Marca::Texto(t) => {
                if em_texto {
                    atual.push_str(&t);
                }
            }
        }
        true
    })
}

pub fn documento(dados: &[u8], maximo: usize) -> Result<Texto, String> {
    let mut zip = abrir(dados)?;
    let xml = entrada(&mut zip, "word/document.xml")?.ok_or("não encontrei word/document.xml")?;
    let mut saida = Saida::nova(maximo);
    paragrafos(xml, &mut saida, &mut true)?;
    Ok(saida.pronta())
}

/// O caminho de um alvo das relações (relativo à pasta `ppt/`, ou absoluto com `/`) dentro do zip, com os `.` e os
/// `..` resolvidos. Nunca sobe acima da raiz do zip.
fn caminho_do_alvo(alvo: &str) -> String {
    let (base, resto): (&[&str], &str) = match alvo.strip_prefix('/') {
        Some(sem) => (&[], sem),
        None => (&["ppt"], alvo),
    };
    let mut partes: Vec<&str> = base.to_vec();
    for p in resto.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                partes.pop();
            }
            outra => partes.push(outra),
        }
    }
    partes.join("/")
}

/// Os slides pela ordem da apresentação: a lista `sldIdLst` de `ppt/presentation.xml`, com os caminhos de
/// `ppt/_rels/presentation.xml.rels`. `None` se um deles falta ou não se lê, se a lista está vazia ou se algum
/// slide da lista não se resolve (nesse caso vale a ordem dos ficheiros, que não perde nenhum). O que não está na
/// lista (um slide apagado que ficou no zip) não é um slide.
fn slides_pela_apresentacao(zip: &mut Zip<'_>) -> Option<Vec<String>> {
    let mut ids: Vec<String> = Vec::new();
    percorrer(entrada(zip, "ppt/presentation.xml").ok()??, |m| {
        if let Marca::Abre(nome, a) = m {
            if nome == "sldId" {
                if let Some((_, id)) = a.iter().find(|(k, _)| k.ends_with(":id")) {
                    ids.push(id.clone());
                }
            }
        }
        true
    })
    .ok()?;
    let ligacoes = ligacoes(entrada(zip, "ppt/_rels/presentation.xml.rels").ok()??).ok()?;
    let mut caminhos: Vec<String> = Vec::new();
    for id in &ids {
        let caminho = caminho_do_alvo(ligacoes.get(id)?);
        zip.by_name(&caminho).ok()?;
        caminhos.push(caminho);
    }
    (!caminhos.is_empty()).then_some(caminhos)
}

pub fn apresentacao(dados: &[u8], maximo: usize) -> Result<Texto, String> {
    let mut zip = abrir(dados)?;
    let slides: Vec<(u32, String)> = match slides_pela_apresentacao(&mut zip) {
        // Numerados pela posição na apresentação.
        Some(caminhos) => caminhos.into_iter().enumerate().map(|(i, c)| (i as u32 + 1, c)).collect(),
        // Sem a lista, pelo número do ficheiro.
        None => {
            let mut por_ficheiro: Vec<(u32, String)> = zip
                .file_names()
                .filter_map(|caminho| {
                    let caminho = caminho.ok()?;
                    let n = caminho.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?;
                    Some((n.parse::<u32>().ok()?, caminho.to_string()))
                })
                .collect();
            por_ficheiro.sort();
            por_ficheiro
        }
    };
    let mut saida = Saida::nova(maximo);
    for (i, (n, caminho)) in slides.iter().enumerate() {
        if i > 0 && !saida.juntar("\n\n") {
            break;
        }
        if !saida.juntar(&format!("## Slide {n}\n")) {
            break;
        }
        // Só se lê do slide o que ainda cabe: um slide enorme não passa do limite.
        let mut slide = Saida::nova(saida.maximo - saida.caracteres);
        if let Some(xml) = entrada(&mut zip, caminho)? {
            paragrafos(xml, &mut slide, &mut true)?;
        }
        let cortado = slide.cortado;
        let corpo = if slide.texto.is_empty() { "(sem texto)".to_string() } else { slide.texto };
        if !saida.juntar(&corpo) || cortado {
            saida.cortado = true;
            break;
        }
    }
    Ok(saida.pronta())
}

// ---------------------------------------------------------------------------
// Excel
// ---------------------------------------------------------------------------

/// Cada folha em CSV, com o nome por cima. Mostra os valores calculados das fórmulas, não as fórmulas.
pub fn folha(dados: &[u8], maximo: usize) -> Result<Texto, String> {
    folha_com_teto(dados, maximo, Teto::default())
}

pub fn folha_com_teto(dados: &[u8], maximo: usize, teto: Teto) -> Result<Texto, String> {
    let mut zip = abrir(dados)?;
    let (partilhados, partilhados_cortados) = match entrada(&mut zip, "xl/sharedStrings.xml")? {
        Some(xml) => textos_partilhados(xml, teto)?,
        None => (Vec::new(), false),
    };
    let livro = entrada(&mut zip, "xl/workbook.xml")?.ok_or("não encontrei xl/workbook.xml")?;
    let folhas = nomes_das_folhas(livro)?;
    let ligacoes = match entrada(&mut zip, "xl/_rels/workbook.xml.rels")? {
        Some(xml) => ligacoes(xml)?,
        None => HashMap::new(),
    };
    let mut saida = Saida::nova(maximo);
    for (i, (nome, id)) in folhas.iter().enumerate() {
        if i > 0 && !saida.juntar("\n\n") {
            break;
        }
        if !saida.juntar(&format!("## Folha \"{nome}\"\n")) {
            break;
        }
        let alvo = ligacoes.get(id).map(|a| match a.strip_prefix('/') {
            Some(sem) => sem.to_string(),
            None => format!("xl/{a}"),
        });
        let xml = match alvo {
            Some(a) => entrada(&mut zip, &a)?,
            None => None,
        };
        let mut linhas = 0;
        if let Some(xml) = xml {
            linhas = linhas_da_folha(xml, &partilhados, &mut saida)?;
        }
        if linhas == 0 && !saida.juntar("(vazia)") {
            break;
        }
        if saida.cortado {
            break;
        }
    }
    // Textos que ficaram por ler: a folha pode ter células que apontam para eles.
    saida.cortado |= partilhados_cortados;
    Ok(saida.pronta())
}

fn nomes_das_folhas(xml: impl Read) -> Result<Vec<(String, String)>, String> {
    let mut folhas = Vec::new();
    percorrer(xml, |m| {
        if let Marca::Abre(nome, a) = m {
            if nome == "sheet" {
                let valor = |k: &str| a.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone());
                // Com os espaços de nomes tirados, o `r:id` chega só como `id`.
                if let (Some(n), Some(id)) = (valor("name"), valor("id")) {
                    folhas.push((n, id));
                }
            }
        }
        true
    })?;
    Ok(folhas)
}

/// `xl/_rels/workbook.xml.rels`: id → caminho da folha.
fn ligacoes(xml: impl Read) -> Result<HashMap<String, String>, String> {
    let mut mapa = HashMap::new();
    percorrer(xml, |m| {
        if let Marca::Abre(nome, a) = m {
            if nome == "Relationship" {
                let valor = |k: &str| a.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone());
                if let (Some(id), Some(alvo)) = (valor("Id"), valor("Target")) {
                    mapa.insert(id, alvo);
                }
            }
        }
        true
    })?;
    Ok(mapa)
}

/// `xl/sharedStrings.xml`: o texto de cada `<si>`, juntando os pedaços com formatação diferente (e deixando de fora
/// a fonética). Passado o teto de quantos, pára-se; passado o de caracteres, os que faltam ficam vazios. O `bool` diz
/// se alguma coisa ficou de fora.
fn textos_partilhados(xml: impl Read, teto: Teto) -> Result<(Vec<String>, bool), String> {
    let (mut textos, mut atual, mut em_texto, mut fonetica, mut total, mut cortados) =
        (Vec::new(), String::new(), false, false, 0usize, false);
    percorrer(xml, |m| {
        match m {
            Marca::Abre(nome, _) => match nome.as_str() {
                "si" => atual.clear(),
                "t" => em_texto = !fonetica,
                "rPh" => fonetica = true,
                _ => {}
            },
            Marca::Fecha(nome) => match nome.as_str() {
                "si" => {
                    if textos.len() >= teto.partilhados {
                        cortados = true;
                        return false;
                    }
                    total += atual.len();
                    if total > teto.caracteres_partilhados {
                        cortados = true;
                        textos.push(String::new());
                    } else {
                        textos.push(std::mem::take(&mut atual));
                    }
                }
                "t" => em_texto = false,
                "rPh" => fonetica = false,
                _ => {}
            },
            Marca::Texto(t) => {
                if em_texto && atual.len() < teto.caracteres_partilhados {
                    atual.push_str(&t);
                }
            }
        }
        true
    })?;
    Ok((textos, cortados))
}

/// "C4" → 3 (as colunas começam em 1).
fn coluna(referencia: &str) -> usize {
    referencia
        .chars()
        .take_while(|c| c.is_alphabetic())
        .flat_map(|c| c.to_uppercase())
        .fold(0usize, |t, c| t.saturating_mul(26).saturating_add((c as usize).saturating_sub(64)))
}

fn campo_csv(s: &str) -> String {
    let quebra = |c: char| matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}');
    if s.contains(|c: char| c == ',' || c == '"' || quebra(c)) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Escreve a linha em `saida` (com as células vazias pelo meio preenchidas) e esvazia-a. `false` se o limite chegou.
fn emitir_linha(linha: &mut Vec<(usize, String)>, escritas: &mut usize, saida: &mut Saida) -> bool {
    let Some(ultima) = linha.iter().map(|(c, _)| *c).max() else { return true };
    let mut campos = vec![String::new(); ultima];
    for (c, t) in linha.drain(..) {
        campos[c - 1] = campo_csv(&t);
    }
    if *escritas > 0 && !saida.juntar("\n") {
        return false;
    }
    *escritas += 1;
    saida.juntar(&campos.join(","))
}

/// Os primeiros `n` caracteres.
fn primeiros(texto: &str, n: usize) -> String {
    texto.chars().take(n).collect()
}

/// As linhas de uma folha, com as células vazias pelo meio preenchidas; as linhas vazias ficam de fora. Cada linha
/// vai para `saida` assim que se lê, e pára-se quando o limite chega, também a meio de uma linha: uma linha com
/// milhões de células não pode ocupar mais memória do que o que ainda cabe no texto. Devolve quantas linhas se escreveram.
fn linhas_da_folha(xml: impl Read, partilhados: &[String], saida: &mut Saida) -> Result<usize, String> {
    let mut linha: Vec<(usize, String)> = Vec::new();
    let (mut col, mut tipo, mut valor, mut em_valor) = (0usize, None::<String>, String::new(), false);
    let mut escritas = 0usize;
    // Caracteres que a linha em curso já ocupa (e que ainda cabem no texto).
    let (mut ocupa, mut cabe) = (0usize, 0usize);
    percorrer(xml, |m| {
        match m {
            Marca::Abre(nome, a) => match nome.as_str() {
                "row" => {
                    linha.clear();
                    col = 0;
                    ocupa = 0;
                    cabe = saida.maximo - saida.caracteres;
                }
                "c" => {
                    col = a.iter().find(|(k, _)| k == "r").map(|(_, v)| coluna(v)).unwrap_or(col + 1);
                    tipo = a.iter().find(|(k, _)| k == "t").map(|(_, v)| v.clone());
                    valor.clear();
                }
                "v" | "t" => em_valor = true,
                _ => {}
            },
            Marca::Fecha(nome) => match nome.as_str() {
                "v" | "t" => em_valor = false,
                "c" => {
                    // Nunca se guarda mais de uma linha cheia de cada texto.
                    let texto = match tipo.as_deref() {
                        Some("s") => valor.parse::<usize>().ok().and_then(|i| partilhados.get(i)).map(|t| primeiros(t, cabe + 1)).unwrap_or_default(),
                        Some("b") => (if valor == "1" { "TRUE" } else { "FALSE" }).to_string(),
                        _ => primeiros(&valor, cabe + 1),
                    };
                    if !texto.is_empty() && col >= 1 && col <= MAXIMO_COLUNAS {
                        ocupa += texto.chars().count() + 1;
                        linha.push((col, texto));
                        if ocupa > cabe {
                            // A linha já passa do que cabe: escreve-se o que há (o limite corta) e acaba-se aqui.
                            emitir_linha(&mut linha, &mut escritas, saida);
                            saida.cortado = true;
                            return false;
                        }
                    }
                }
                "row" => {
                    if !emitir_linha(&mut linha, &mut escritas, saida) {
                        return false;
                    }
                }
                _ => {}
            },
            Marca::Texto(t) => {
                if em_valor && valor.len() <= cabe.saturating_mul(4).saturating_add(4) {
                    valor.push_str(&t);
                }
            }
        }
        true
    })?;
    Ok(escritas)
}
