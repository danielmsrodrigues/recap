//! Guardar os apontamentos de uma aula noutro sítio. A interface nunca manda caminhos: o destino escolhe-se na janela do sistema e
//! fica deste lado, com um `id`.

use super::*;
use crate::dto_ajustes::DestinoDto;
use crate::exportar::{escrever_markdown, Markdown};
use nucleo::disco::{gravar_bytes, ler_bytes};
use nucleo::estudo::documento_pdf;
use nucleo::titulo::tema;
use std::sync::TryLockError;

/// O PDF que fica ao lado dos apontamentos: no Mac é dele que se exporta, e é o que o iPhone partilha.
const APONTAMENTOS_PDF: &str = "apontamentos.pdf";

#[derive(Clone)]
struct Destino {
    aula: PathBuf,
    caminho: PathBuf,
    /// O documento de uma resposta pedida em PDF, em vez dos apontamentos.
    resposta: Option<String>,
    /// Já lá está o que se exportou.
    feito: bool,
}

#[derive(Default)]
pub(super) struct Exportacoes {
    destinos: Mutex<HashMap<String, Destino>>,
    /// A aula do PDF que se está a fazer: as imagens dela servem-se mesmo que entretanto se abram outras.
    imagens: AulasMostradas,
    um_de_cada_vez: Mutex<()>,
}

impl Exportacoes {
    pub fn pasta(&self, id: &str) -> Option<PathBuf> {
        self.imagens.pasta(id)
    }

    pub fn a_fazer_um_pdf(&self) -> bool {
        matches!(self.um_de_cada_vez.try_lock(), Err(TryLockError::WouldBlock))
    }
}

fn erro(mensagem: impl Into<String>) -> ErroUi {
    ErroUi::novo("exportar", mensagem)
}

fn extensao(pdf: bool) -> &'static str {
    if pdf {
        "pdf"
    } else {
        "md"
    }
}

fn falhou(e: impl std::fmt::Display) -> ErroUi {
    erro(format!("Não foi possível exportar: {e}."))
}

impl Aplicacao {
    /// O nome que se propõe na janela de guardar.
    pub fn nome_para_exportar(&self, aula: &str, pdf: bool) -> R<String> {
        let b = self.biblioteca()?;
        let p = self.validar_aula(&b, aula)?;
        Ok(format!("{}.{}", nome_de_pasta(&self.ler_aula(&p)?.titulo), extensao(pdf)))
    }

    /// A pessoa escolheu onde guardar.
    pub fn escolhido(&self, aula: &str, pdf: bool, caminho: PathBuf) -> R<DestinoDto> {
        let b = self.biblioteca()?;
        let aula = self.validar_aula(&b, aula)?;
        let mut nome = caminho.file_name().ok_or_else(|| erro("Escolhe um nome para o ficheiro."))?.to_string_lossy().into_owned();
        let certa = Path::new(&nome).extension().is_some_and(|e| e.eq_ignore_ascii_case(extensao(pdf)));
        let mut caminho = caminho;
        if !certa {
            nome = format!("{nome}.{}", extensao(pdf));
            caminho.set_file_name(&nome);
            // Sobre este nome a janela do sistema não perguntou nada.
            if !falta(&caminho) {
                return Err(erro(format!("Já há um ficheiro \"{nome}\" nessa pasta. Escolhe outro nome.")));
            }
        }
        if dentro_de(&chave_do_caminho(&caminho), &chave_do_caminho(b.raiz())) {
            return Err(erro("Escolhe uma pasta fora da pasta das aulas: o que lá está é o próprio Recap que o gere."));
        }
        let id = Uuid::new_v4().simple().to_string();
        trancar(&self.exportacoes.destinos).insert(id.clone(), Destino { aula, caminho, resposta: None, feito: false });
        Ok(DestinoDto { id, nome })
    }

    /// O documento de uma resposta que se pediu em PDF, e o nome que se propõe: o do título dele.
    fn resposta_em_pdf(&self, aula: &str, pergunta: &str) -> R<(String, String)> {
        let p = self.validar_aula(&self.biblioteca()?, aula)?;
        let perguntas = insistir(|| ler_perguntas(&p)).map_err(falhou)?;
        let achada = perguntas.iter().find(|x| x.id.to_string() == pergunta).and_then(|x| documento_pdf(&x.resposta));
        let documento = achada.ok_or_else(|| erro("Esta resposta já não está nesta aula, ou não foi pedida em PDF."))?.to_string();
        let titulo = match tema(&documento) {
            Some(t) => t,
            None => self.ler_aula(&p)?.titulo,
        };
        Ok((documento, format!("{}.pdf", nome_de_pasta(&titulo))))
    }

    pub fn nome_da_resposta(&self, aula: &str, pergunta: &str) -> R<String> {
        self.resposta_em_pdf(aula, pergunta).map(|(_, nome)| nome)
    }

    pub fn escolhido_para_resposta(&self, aula: &str, pergunta: &str, caminho: PathBuf) -> R<DestinoDto> {
        let (documento, _) = self.resposta_em_pdf(aula, pergunta)?;
        let feito = self.escolhido(aula, true, caminho)?;
        if let Some(d) = trancar(&self.exportacoes.destinos).get_mut(&feito.id) {
            d.resposta = Some(documento);
        }
        Ok(feito)
    }

    fn destino(&self, id: &str) -> R<Destino> {
        trancar(&self.exportacoes.destinos).get(id).cloned().ok_or_else(|| erro("Escolhe outra vez onde guardar."))
    }

    fn feito(&self, id: &str) {
        if let Some(d) = trancar(&self.exportacoes.destinos).get_mut(id) {
            d.feito = true;
        }
    }

    pub fn exportar_markdown(&self, id: &str) -> R<()> {
        let d = self.destino(id)?;
        let dados = self.notas_para_exportar(&d.aula)?;
        escrever_markdown(Markdown { aula: &d.aula, dados: &dados, destino: &d.caminho }).map_err(falhou)?;
        self.feito(id);
        Ok(())
    }

    /// `imprimir` faz o PDF a partir do texto e do endereço das imagens, e devolve-o inteiro: só então se toca no destino, e de uma vez.
    pub fn exportar_pdf(&self, id: &str, imprimir: &dyn Fn(&str, &str) -> Result<Vec<u8>, String>) -> R<()> {
        let d = self.destino(id)?;
        let _vez = match self.exportacoes.um_de_cada_vez.try_lock() {
            Ok(vez) => vez,
            // Um pânico num PDF anterior: não guarda nada que possa ter ficado a meio.
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(erro("Já se está a criar um PDF. Espera que acabe.")),
        };
        let dados = match &d.resposta {
            Some(r) => r.clone().into_bytes(),
            None => self.notas_para_exportar(&d.aula)?,
        };
        let texto = String::from_utf8_lossy(dados.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&dados));
        let pdf = imprimir(&texto, &self.exportacoes.imagens.mostrar(&d.aula)).map_err(|e| erro(format!("Não foi possível criar o PDF: {e}.")))?;
        if !pdf.starts_with(b"%PDF") {
            return Err(erro("Não foi possível criar o PDF: o Windows devolveu um ficheiro vazio."));
        }
        gravar_bytes(&d.caminho, &pdf).map_err(falhou)?;
        self.feito(id);
        if d.resposta.is_some() {
            return Ok(());
        }
        // O da aula: se falhar, o que se pediu já está feito. Com os apontamentos mudados entretanto, ficava a passar por atual.
        let notas = d.aula.join(APONTAMENTOS_MD);
        if ler_bytes(&notas).is_ok_and(|agora| agora == dados) {
            let copia = d.aula.join(APONTAMENTOS_PDF);
            if gravar_bytes(&copia, &pdf).is_ok() {
                self.proprias.registar(&copia);
            }
        }
        Ok(())
    }

    fn notas_para_exportar(&self, aula: &Path) -> R<Vec<u8>> {
        insistir(|| ler_bytes(&aula.join(APONTAMENTOS_MD))).map_err(|e| match e {
            ErroDisco::NaoExiste => erro("Esta aula já não tem apontamentos."),
            e => falhou(e),
        })
    }

    /// O que se exportou, na app dele ou escolhido no Explorador.
    pub fn abrir_exportado(&self, id: &str, na_pasta: bool) -> R<()> {
        let d = self.destino(id)?;
        if !d.feito {
            return Err(erro("O ficheiro ainda não está pronto."));
        }
        self.sistema.abrir_ficheiro(&d.caminho, if na_pasta { Abrir::NaPasta } else { Abrir::NaApp }).map_err(|e| erro(format!("Não foi possível abrir: {e}.")))
    }
}
