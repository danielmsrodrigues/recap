//! Outros materiais do professor juntados à aula além dos PDFs dos slides (folhas de Excel, documentos de Word,
//! apresentações de PowerPoint, imagens, texto), em `materiais/`, e os próprios PDFs dos slides. Guardam-se e vão
//! para o Claude como os ficheiros do chat (`anexos`): entram no pedido dos apontamentos e no das perguntas, mas
//! não aparecem como slides. `Materiais.swift` e a parte de `Disco.swift` que junta PDFs.

use crate::anexos::{self, ErroAnexo, Tipo};
use crate::biblioteca::{alterar_aula, trinco_das_aulas};
use crate::claude::Bloco;
use crate::disco::{caminho_fs, falta, gravar, gravar_bytes_novo, ler, listar, Documento, ErroDisco};
use crate::modelos::AulaMeta;
use crate::pdfs::{pdfs_professor, tamanho_pdfs, PdfProfessor};
use crate::slides::apagar_paginas;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

pub const PASTA: &str = "materiais";
/// O texto de todos os materiais junto (Excel, Word, PowerPoint, texto) vai até aqui: muitas folhas de cálculo
/// enchiam o pedido (e a conta), em cada pergunta.
pub const MAXIMO_CARACTERES: usize = 150_000;
/// Acima disto (somando os PDFs do professor e os materiais) o pedido ao Claude fica demasiado grande (o limite
/// é ~32 MB no total).
pub const TAMANHO_MAXIMO_PDF: u64 = 24 * 1_048_576;
const AULA_JSON: &str = "aula.json";
const MB: u64 = 1_048_576;

fn escondido(nome: &str, caminho: &Path) -> bool {
    if nome.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM (o Thumbs.db, o desktop.ini).
        if let Ok(m) = fs::metadata(caminho_fs(caminho)) {
            return m.file_attributes() & 0x6 != 0;
        }
    }
    let _ = caminho;
    false
}

/// Pela ordem em que foram juntados (a data de criação; no empate, o nome). Os escondidos e os temporários não contam.
pub fn nomes(aula: &Path) -> Result<Vec<String>, ErroDisco> {
    let mut ficheiros: Vec<(SystemTime, String)> = Vec::new();
    for e in listar(&aula.join(PASTA))? {
        if e.pasta || escondido(&e.nome, &e.caminho) {
            continue;
        }
        let criado = fs::metadata(caminho_fs(&e.caminho))
            .ok()
            .and_then(|m| m.created().or_else(|_| m.modified()).ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        ficheiros.push((criado, e.nome));
    }
    ficheiros.sort();
    Ok(ficheiros.into_iter().map(|(_, n)| n).collect())
}

/// A parte de `MAXIMO_CARACTERES` de cada material que vai em texto (os que não são imagem nem PDF).
fn caracteres_por_ficheiro(nomes: &[String]) -> usize {
    let em_texto = nomes.iter().filter(|n| !matches!(anexos::tipo(n), Some(Tipo::Imagem | Tipo::Pdf))).count();
    MAXIMO_CARACTERES / em_texto.max(1)
}

/// O que todos ocupam no pedido: contam para o limite, com os PDFs do professor. Uma imagem vai inteira; um Excel,
/// Word, PowerPoint ou texto vai em texto, até à sua parte de `MAXIMO_CARACTERES` (o ficheiro pode ser muito maior,
/// ou, comprimido como um Excel, muito mais pequeno do que o texto que dá).
pub fn tamanho(aula: &Path) -> Result<u64, ErroDisco> {
    let nomes = nomes(aula)?;
    let por_texto = caracteres_por_ficheiro(&nomes) as u64;
    Ok(nomes
        .iter()
        .map(|nome| {
            let bytes = anexos::tamanho(nome, aula, PASTA);
            match anexos::tipo(nome) {
                Some(Tipo::Imagem | Tipo::Pdf) => bytes,
                Some(Tipo::Texto) => bytes.min(por_texto),
                _ => por_texto,
            }
        })
        .sum())
}

/// Copia os ficheiros para a aula e devolve os nomes com que ficaram. Um igual a um já juntado é saltado. Recusa o
/// que não sabe ler, e o que passaria o limite do pedido somado aos PDFs (`TAMANHO_MAXIMO_PDF`): o que passou fica
/// de fora, os anteriores ficam juntados.
pub fn juntar(origens: &[PathBuf], aula: &Path) -> Result<Vec<String>, ErroAnexo> {
    let mut juntados: Vec<String> = Vec::new();
    for origem in origens {
        let Some(nome) = anexos::juntar_se_novo(origem, aula, PASTA)? else { continue };
        let total = tamanho_pdfs(aula)? + tamanho(aula)?;
        if total > TAMANHO_MAXIMO_PDF {
            let _ = fs::remove_file(caminho_fs(&anexos::url(&nome, aula, PASTA)));
            let antes = if juntados.is_empty() { String::new() } else { format!(" Os anteriores ({}) ficaram juntados.", juntados.join(", ")) };
            let nome_origem = origem.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            return Err(ErroAnexo::LimiteDoPedido(format!(
                "Com \"{nome_origem}\", os PDFs e os materiais desta aula ficavam com {} MB; o máximo é {} MB.{antes}",
                total / MB,
                TAMANHO_MAXIMO_PDF / MB
            )));
        }
        juntados.push(nome);
    }
    Ok(juntados)
}

/// Para o pedido ao Claude (Excel, Word e PowerPoint já em texto). Lê do disco: fora do fio principal.
pub fn blocos(aula: &Path) -> Vec<Bloco> {
    blocos_com_avisos(aula).0
}

/// O mesmo, mais uma frase para cada material que não se leu (ou se a pasta não se lista).
pub fn blocos_com_avisos(aula: &Path) -> (Vec<Bloco>, Vec<String>) {
    match nomes(aula) {
        Ok(nomes) => anexos::blocos_com_avisos(&nomes, aula, PASTA, caracteres_por_ficheiro(&nomes)),
        Err(e) => (Vec::new(), vec![format!("Não foi possível ver os materiais do professor desta aula ({e}): ficam de fora do pedido.")]),
    }
}

// ---------------------------------------------------------------------------
// PDFs do professor
// ---------------------------------------------------------------------------

/// Os dois ficheiros têm o mesmo conteúdo.
fn iguais(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (fs::metadata(caminho_fs(a)), fs::metadata(caminho_fs(b))) else { return false };
    if ma.len() != mb.len() {
        return false;
    }
    let (Ok(mut fa), Ok(mut fb)) = (fs::File::open(caminho_fs(a)), fs::File::open(caminho_fs(b))) else { return false };
    let (mut ba, mut bb) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    let mut resta = ma.len() as usize;
    while resta > 0 {
        let n = resta.min(ba.len());
        if fa.read_exact(&mut ba[..n]).is_err() || fb.read_exact(&mut bb[..n]).is_err() || ba[..n] != bb[..n] {
            return false;
        }
        resta -= n;
    }
    true
}

/// Copia um PDF do professor para a aula, com o número a seguir ao maior que já lá está (nunca reaproveita um mais
/// baixo enquanto houver um mais alto: os apontamentos já feitos apontam para as páginas deles), e guarda o nome
/// original em `aula.json` (`nomesPDFs`), sem mexer no resto do ficheiro. Um PDF igual a um já juntado não se junta
/// outra vez: devolve o número desse. O limite conta também com os materiais: vão todos no mesmo pedido.
pub fn juntar_pdf(origem: &Path, aula: &Path) -> Result<u32, ErroAnexo> {
    juntar_pdf_com(origem, aula, &|ficheiro, meta| gravar(ficheiro, &Documento::novo(meta.clone())))
}

/// O mesmo, com a gravação do `aula.json` à vista (para se poder testar que ela falhar não deixa nada para trás).
pub fn juntar_pdf_com(origem: &Path, aula: &Path, gravar_meta: &dyn Fn(&Path, &AulaMeta) -> Result<(), ErroDisco>) -> Result<u32, ErroAnexo> {
    juntar_pdf_entre(origem, aula, gravar_meta, &|_| {})
}

/// O mesmo, com um gancho que corre entre escolher o número e escrever o PDF (para testar a corrida).
pub fn juntar_pdf_entre(
    origem: &Path,
    aula: &Path,
    gravar_meta: &dyn Fn(&Path, &AulaMeta) -> Result<(), ErroDisco>,
    entre: &dyn Fn(&Path),
) -> Result<u32, ErroAnexo> {
    let nome_original = origem.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tamanho_origem = fs::metadata(caminho_fs(origem)).map_err(|_| ErroAnexo::NaoLido(nome_original.clone()))?.len();
    let existentes = pdfs_professor(aula, &BTreeMap::new())?;
    if let Some(igual) = existentes.iter().find(|p| iguais(&p.caminho(aula), origem)) {
        return Ok(igual.numero);
    }

    let materiais = tamanho(aula)?;
    let dos_existentes: u64 = existentes.iter().map(|p| fs::metadata(caminho_fs(&p.caminho(aula))).map(|m| m.len()).unwrap_or(0)).sum();
    let total = dos_existentes + tamanho_origem + materiais;
    if total > TAMANHO_MAXIMO_PDF {
        let (mb, maximo) = (total / MB, TAMANHO_MAXIMO_PDF / MB);
        let qual = if materiais > 0 {
            format!("Os PDFs e os materiais desta aula ficavam com {mb} MB")
        } else if existentes.is_empty() {
            format!("O PDF tem {mb} MB")
        } else {
            format!("Os PDFs desta aula ficavam com {mb} MB")
        };
        return Err(ErroAnexo::LimiteDoPedido(format!(
            "{qual}; o máximo é {maximo} MB. Exporta-os com menos qualidade (por exemplo, ao imprimir para PDF ou numa ferramenta de compressão de PDF) e tenta de novo."
        )));
    }

    // O `aula.json` lê-se antes de copiar: se não se lê (a chegar da nuvem, estragado), não se copia nada. Sem ele
    // (uma pasta que não é uma aula) junta-se na mesma, só não há onde guardar o nome.
    let _trinco = trinco_das_aulas();
    let ficheiro_meta = aula.join(AULA_JSON);
    let meta: Option<AulaMeta> = match ler::<AulaMeta>(&ficheiro_meta) {
        Ok(d) => Some(d.valor),
        Err(ErroDisco::NaoExiste) => None,
        Err(e) => return Err(e.into()),
    };

    let dados = fs::read(caminho_fs(origem)).map_err(|_| ErroAnexo::NaoLido(nome_original.clone()))?;
    let mut numero = existentes.iter().map(|p| p.numero).max().unwrap_or(0) + 1;
    let (pdf, destino) = loop {
        let pdf = PdfProfessor { numero, nome: Some(nome_original.clone()) };
        let destino = pdf.caminho(aula);
        // Outro com este número pode ter chegado da nuvem entretanto: é dele, e as páginas também.
        if falta(&destino) {
            // Primeiro as páginas antigas (de um PDF removido que tinha este número); só depois o PDF. Assim o PDF novo nunca
            // existe ao lado de páginas velhas, nem depois de uma falha a meio. Se não se apagam, nada se escreveu.
            if let Err(e) = apagar_paginas(&pdf, aula) {
                return Err(ErroAnexo::Falhou(format!(
                    "Não foi possível apagar as imagens antigas das páginas do PDF {numero} ({e}); o PDF \"{}\" não foi juntado. Fecha o que as esteja a usar e tenta de novo.",
                    pdf.titulo()
                )));
            }
            entre(&destino);
            // Um ficheiro novo, não uma cópia, e nunca por cima de outro.
            match gravar_bytes_novo(&destino, &dados) {
                Ok(()) => break (pdf, destino),
                Err(ErroDisco::JaExiste) => {}
                Err(e) => return Err(e.into()),
            }
        }
        numero += 1;
    };
    if let Some(mut meta) = meta {
        meta.nomes_pdfs.get_or_insert_with(BTreeMap::new).insert(pdf.ficheiro(), nome_original);
        if let Err(e) = gravar_meta(&ficheiro_meta, &meta) {
            // Sem o nome guardado não fica o PDF (e as páginas antigas já se foram: o próximo desenho é limpo).
            let _ = fs::remove_file(caminho_fs(&destino));
            return Err(e.into());
        }
    }
    Ok(numero)
}

// ---------------------------------------------------------------------------
// Os dois juntos, para a lista da aula
// ---------------------------------------------------------------------------

/// Um PDF do professor ou outro material, como aparece na aula.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Material {
    /// O caminho dentro da pasta da aula, com `/`. Serve para o nomear, não para o abrir (ver `achar`).
    pub id: String,
    /// O nome original, se se sabe.
    pub nome: String,
    pub bytes: u64,
    pub pdf: bool,
    pub caminho: PathBuf,
}

/// Os PDFs, pelo número, e depois os outros, pela ordem em que se juntaram.
pub fn lista(aula: &Path) -> Result<Vec<Material>, ErroDisco> {
    // Sem os nomes originais os PDFs aparecem na mesma.
    let originais = ler::<AulaMeta>(&aula.join(AULA_JSON)).ok().and_then(|d| d.valor.nomes_pdfs).unwrap_or_default();
    let bytes = |c: &Path| crate::disco::tamanho(c);
    let mut lista: Vec<Material> = pdfs_professor(aula, &originais)?
        .into_iter()
        .map(|p| {
            let caminho = p.caminho(aula);
            Material { id: p.ficheiro(), bytes: bytes(&caminho), pdf: true, caminho, nome: p.nome.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| p.titulo()) }
        })
        .collect();
    lista.extend(nomes(aula)?.into_iter().map(|nome| {
        let caminho = anexos::url(&nome, aula, PASTA);
        Material { id: format!("{PASTA}/{nome}"), bytes: bytes(&caminho), pdf: false, caminho, nome }
    }));
    Ok(lista)
}

/// O material com este `id`, se for mesmo um dos da lista.
pub fn achar(aula: &Path, id: &str) -> Result<Option<Material>, ErroDisco> {
    Ok(lista(aula)?.into_iter().find(|m| m.id == id))
}

/// Juntar e tirar, um de cada vez: duas levas ao mesmo tempo davam o mesmo número a dois PDFs.
fn trinco_dos_materiais() -> MutexGuard<'static, ()> {
    static TRINCO: Mutex<()> = Mutex::new(());
    TRINCO.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Default, PartialEq)]
pub struct Juntados {
    pub pdfs: usize,
    pub outros: usize,
    /// Porque é que se parou. O que entrou antes fica.
    pub erro: Option<ErroAnexo>,
}

/// Junta ficheiros à aula: os PDFs são os slides do professor, o resto são materiais. Os que já lá estão iguais não contam.
pub fn juntar_tudo(origens: &[PathBuf], aula: &Path) -> Juntados {
    let _trinco = trinco_dos_materiais();
    let e_pdf = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let (pdfs, outros): (Vec<PathBuf>, Vec<PathBuf>) = origens.iter().cloned().partition(e_pdf);
    let mut feito = Juntados::default();
    for origem in pdfs.iter().chain(&outros) {
        let junto = if e_pdf(origem) {
            pdfs_professor(aula, &BTreeMap::new()).map_err(ErroAnexo::from).and_then(|antes| {
                let numero = juntar_pdf(origem, aula)?;
                feito.pdfs += usize::from(antes.iter().all(|p| p.numero != numero));
                Ok(())
            })
        } else {
            juntar(std::slice::from_ref(origem), aula).map(|nomes| feito.outros += nomes.len())
        };
        if let Err(e) = junto {
            feito.erro = Some(e);
            break;
        }
    }
    feito
}

/// Manda um material para o Lixo do sistema (`lixo`), de onde se pode recuperar. Se não der, nada se apaga. Com um PDF vão também
/// as imagens das páginas dele, como no Mac.
pub fn remover(aula: &Path, id: &str, lixo: &dyn Fn(&Path) -> Result<(), String>) -> Result<(), ErroAnexo> {
    let _trinco = trinco_dos_materiais();
    let m = achar(aula, id)?.ok_or_else(|| ErroAnexo::Falhou("Este ficheiro já não está nesta aula.".to_string()))?;
    let deitado = lixo(&m.caminho).and_then(|_| if falta(&m.caminho) { Ok(()) } else { Err("o ficheiro continua lá".to_string()) });
    if let Err(e) = deitado {
        return Err(ErroAnexo::Falhou(format!("Não foi possível mandar \"{}\" para a Reciclagem: {e}. Não se apagou nada.", m.nome)));
    }
    if let Some(numero) = PdfProfessor::numero_do_ficheiro(&m.id).filter(|_| m.pdf) {
        let paginas = aula.join(PdfProfessor { numero, nome: None }.pasta_paginas());
        // O PDF já saiu: o que falhar daqui para a frente só deixa coisas a mais, que se arrumam quando se juntar outro.
        if !falta(&paginas) {
            let _ = lixo(&paginas);
        }
        let _ = alterar_aula(aula, |meta| {
            meta.nomes_pdfs.as_mut().map(|n| n.remove(&m.id));
        });
    }
    Ok(())
}
