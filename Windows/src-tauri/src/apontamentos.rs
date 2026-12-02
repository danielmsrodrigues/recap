//! Ler e gravar os apontamentos editados na janela. Nada se perde: se o ficheiro mudou por fora (o Mac, a nuvem, a fila que
//! acabou de gerar) desde que se começou a editar, fica o que se escreveu e a outra versão é guardada ao lado.

use chrono::{DateTime, Local};
use nucleo::disco::{assinatura, gravar_bytes, gravar_bytes_novo, insistir, ler_bytes, ErroDisco};
use nucleo::geracao::{trinco_dos_apontamentos, APONTAMENTOS_MD};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::path::{Path, PathBuf};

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
    let texto = String::from_utf8_lossy(dados.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&dados)).into_owned();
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
}

/// Põe `texto` no lugar dos apontamentos. `desde`: a versão com que se começou a editar (`None`: não havia).
/// Se falhar, os que lá estavam ficam.
pub fn guardar(aula: &Path, texto: &str, desde: Option<&str>) -> Result<Guardados, ErroDisco> {
    let ficheiro = aula.join(APONTAMENTOS_MD);
    // Uma gravação de cada vez, e nunca no meio da fila a trocar os apontamentos.
    let _trinco = trinco_dos_apontamentos();
    let atuais = match insistir(|| ler_bytes(&ficheiro)) {
        Ok(d) => Some(d),
        Err(ErroDisco::NaoExiste) => None,
        Err(e) => return Err(e),
    };
    let nova = versao(texto.as_bytes());
    let mut conflito = None;
    if let Some(atuais) = atuais {
        let no_disco = versao(&atuais);
        if no_disco == nova {
            return Ok(Guardados { versao: nova, conflito });
        }
        if desde != Some(no_disco.as_str()) {
            conflito = Some(guardar_copia(&ficheiro, &atuais)?);
        }
    }
    gravar_bytes(&ficheiro, texto.as_bytes())?;
    Ok(Guardados { versao: nova, conflito })
}

/// `apontamentos.md` → `apontamentos.conflito-2026-10-29-1150.md`, com a data da versão copiada e " (2)"… se já existir
/// (`ConflitosICloud.nomeCopia`). Se uma tentativa anterior já copiou isto mesmo, é essa.
fn guardar_copia(ficheiro: &Path, dados: &[u8]) -> Result<PathBuf, ErroDisco> {
    let data: DateTime<Local> = assinatura(ficheiro).map_or_else(Local::now, |(d, _)| d.into());
    let nome = format!("apontamentos.conflito-{}", data.format("%Y-%m-%d-%H%M"));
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
