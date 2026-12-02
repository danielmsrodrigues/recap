//! Ler e gravar os apontamentos editados na janela. Nada se perde: se o ficheiro mudou por fora (o Mac, a nuvem, a fila que
//! acabou de gerar) desde que se começou a editar, fica o que se escreveu e a outra versão é guardada ao lado.

use chrono::{DateTime, Local};
use nucleo::disco::{assinatura, gravar_bytes, gravar_bytes_novo, insistir, ler_bytes, ErroDisco};
use nucleo::geracao::{trinco_dos_apontamentos, APONTAMENTOS_MD};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// O que o Bloco de Notas põe no início de um ficheiro UTF-8.
const MARCA: &[u8] = b"\xEF\xBB\xBF";

/// Uns apontamentos como estão no disco e o que os identifica.
pub struct Lidos {
    pub texto: String,
    pub versao: String,
}

/// `None` sem ficheiro.
pub fn ler(aula: &Path) -> Result<Option<Lidos>, ErroDisco> {
    let dados = match insistir(|| ler_bytes(&aula.join(APONTAMENTOS_MD))) {
        Ok(d) => d,
        Err(ErroDisco::NaoExiste) => return Ok(None),
        Err(e) => return Err(e),
    };
    // A marca que o Bloco de Notas põe no início não é texto: escondia o primeiro título.
    let texto = String::from_utf8_lossy(dados.strip_prefix(MARCA).unwrap_or(&dados)).into_owned();
    Ok(Some(Lidos { texto, versao: versao(&dados) }))
}

fn versao(dados: &[u8]) -> String {
    Sha256::digest(dados).iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

pub struct Guardados {
    pub versao: String,
    /// A cópia da outra versão, se o ficheiro tinha mudado por fora.
    pub conflito: Option<PathBuf>,
    /// A cópia do que lá estava, se se pediu ou se não se conseguia devolver igual.
    pub copia: Option<PathBuf>,
}

/// Põe `texto` no lugar dos apontamentos. `desde`: a versão com que se começou a editar (`None`: não havia). `copiar`: guardar
/// antes, ao lado, o que lá está. Se falhar, os que lá estavam ficam.
pub fn guardar(aula: &Path, texto: &str, desde: Option<&str>, copiar: bool) -> Result<Guardados, ErroDisco> {
    let ficheiro = aula.join(APONTAMENTOS_MD);
    // Uma gravação de cada vez, e nunca no meio da fila a trocar os apontamentos.
    let _trinco = trinco_dos_apontamentos();
    let atuais = match insistir(|| ler_bytes(&ficheiro)) {
        Ok(d) => Some(d),
        Err(ErroDisco::NaoExiste) => None,
        Err(e) => return Err(e),
    };
    // A marca do Bloco de Notas, que não foi para a página, volta.
    let marca: &[u8] = if atuais.as_ref().is_some_and(|d| d.starts_with(MARCA)) { MARCA } else { b"" };
    let novos = [marca, texto.as_bytes()].concat();
    let mut feito = Guardados { versao: versao(&novos), conflito: None, copia: None };
    if let Some(atuais) = atuais {
        let no_disco = versao(&atuais);
        if no_disco == feito.versao {
            return Ok(feito);
        }
        if desde != Some(no_disco.as_str()) {
            feito.conflito = Some(guardar_copia(&ficheiro, &nome_do_conflito(&ficheiro), &atuais)?);
        } else if copiar || std::str::from_utf8(&atuais).is_err() {
            // Com bytes que não são UTF-8, o que foi para a página já não era o que lá estava.
            feito.copia = Some(guardar_copia(&ficheiro, "apontamentos.antes-de-editar", &atuais)?);
        }
    }
    gravar_bytes(&ficheiro, &novos)?;
    Ok(feito)
}

/// `apontamentos.conflito-2026-10-29-1150`, com a data da versão que se copia (`ConflitosICloud.nomeCopia`).
fn nome_do_conflito(ficheiro: &Path) -> String {
    let data: DateTime<Local> = assinatura(ficheiro).map_or_else(Local::now, |(d, _)| d.into());
    format!("apontamentos.conflito-{}", data.format("%Y-%m-%d-%H%M"))
}

/// Guarda os dados em `<nome>.md`, com " (2)"… se já existir. Se uma cópia anterior é isto mesmo, é essa.
fn guardar_copia(ficheiro: &Path, nome: &str, dados: &[u8]) -> Result<PathBuf, ErroDisco> {
    for n in 1..1000 {
        let copia = ficheiro.with_file_name(if n == 1 { format!("{nome}.md") } else { format!("{nome} ({n}).md") });
        match gravar_bytes_novo(&copia, dados) {
            Ok(()) => return Ok(copia),
            Err(ErroDisco::JaExiste) if ler_bytes(&copia).is_ok_and(|d| d == dados) => return Ok(copia),
            Err(ErroDisco::JaExiste) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(ErroDisco::Escrita(format!("não se encontrou um nome livre para {nome}.md")))
}
