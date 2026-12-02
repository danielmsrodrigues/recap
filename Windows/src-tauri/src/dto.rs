//! O que passa para a interface e o que ela manda: estruturas planas, só com textos, números, listas e opcionais.
//!
//! Nunca as do núcleo. Elas guardam os campos desconhecidos com `flatten`, e com o `arbitrary_precision` do `serde_json`
//! (que o núcleo liga para a app toda) um número dentro de um `flatten`, ou de um enum com etiqueta, deixa de se ler: aqui
//! não há nem um nem outro. `tests/ipc.rs` vê os números a passar.

use crate::estudo::{Fase as FaseDoPedido, Pedido, Tipo as TipoDePedido};
use crate::sistema::Cores;
use chrono::{DateTime, SecondsFormat, Utc};
use nucleo::anexos::{self, Tipo};
use nucleo::biblioteca::{chave_do_caminho, Aula, Cadeira, Curso, OrganizacaoCurso, Preferencias};
use nucleo::estudo::Citacao;
use nucleo::fila::{EstadoJob, Etapa, Fase, JobVista};
use nucleo::materiais::Material;
use nucleo::pesquisa::Origem;
use nucleo::titulo;
use nucleo::transcricao::IdiomaAula;
use nucleo::{PerguntaAula, Transcricao};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Um erro que o utilizador pode ler. O `codigo` é para a interface saber o que fazer com ele.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErroUi {
    pub codigo: String,
    pub mensagem: String,
}

impl ErroUi {
    pub fn novo(codigo: &str, mensagem: impl Into<String>) -> ErroUi {
        ErroUi { codigo: codigo.to_string(), mensagem: mensagem.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArranqueDto {
    pub versao: String,
    /// A cor de destaque do Windows, se se conseguiu saber.
    pub cores: Option<Cores>,
    pub pasta_das_aulas: String,
    pub avisos: Vec<String>,
    /// Esta app sabe procurar versões novas (ver `atualizacoes.rs`).
    pub atualizacoes: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CursoDto {
    /// "" para o da raiz.
    pub id: String,
    pub nome: String,
    pub concluido: bool,
    pub por_ler: Option<String>,
}

impl CursoDto {
    pub fn de(c: Curso) -> CursoDto {
        CursoDto { id: c.id, nome: c.nome, concluido: c.concluido, por_ler: c.meta_por_ler.map(|e| e.to_string()) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CadeirasDto {
    pub curso: String,
    pub cadeiras: Vec<CadeiraDto>,
    /// "anoESemestre", "ano" ou "nenhuma".
    pub organizacao: String,
    /// "semestre", "trimestre" ou "período".
    pub periodo: String,
    pub preferencias_por_ler: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemestreDto {
    pub ano: i32,
    pub numero: i32,
    pub nome: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CadeiraDto {
    pub nome: String,
    pub pasta: String,
    pub chave: String,
    /// O código da língua em que é dada ("es", "pt"…): a dela ou a do curso.
    pub idioma: String,
    /// O índice da cor escolhida à mão.
    pub cor: Option<i32>,
    pub semestre: SemestreDto,
    pub tem_guia: bool,
    /// O `cadeira.json` ou a própria pasta não se leem.
    pub por_ler: Option<String>,
    /// Da mais recente para a mais antiga.
    pub aulas: Vec<AulaDto>,
    pub aulas_por_ler: Vec<AulaPorLerDto>,
    /// "Aula 4": o que se propõe para a próxima.
    pub proximo_titulo: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AulaPorLerDto {
    pub pasta: String,
    pub nome: String,
    pub erro: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AulaDto {
    /// O caminho da pasta: é por ele que se pede o resto.
    pub pasta: String,
    /// O mesmo, na forma em que se compara (`chave_do_caminho`): é por ela que a interface reconhece a aula.
    pub chave: String,
    pub cadeira: String,
    pub titulo: String,
    /// O título sem o "Aula N · " à frente.
    pub tema: String,
    /// A ordem dela na cadeira, pelas datas.
    pub numero: u32,
    /// ISO 8601, em UTC.
    pub data: String,
    pub criada_em: String,
    pub duracao: Option<f64>,
    pub revista: bool,
    pub tem_transcricao: bool,
    pub tem_apontamentos: bool,
    pub tem_pdfs: bool,
}

pub fn texto(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

pub fn iso(d: DateTime<Utc>) -> String {
    d.to_rfc3339_opts(SecondsFormat::Secs, true)
}

impl AulaDto {
    fn de(a: &Aula, cadeira: &Cadeira) -> AulaDto {
        let chave = |x: &Aula| (x.meta.data, x.meta.criada_em);
        AulaDto {
            pasta: texto(&a.pasta),
            chave: chave_do_caminho(&a.pasta),
            cadeira: a.cadeira.clone(),
            titulo: a.meta.titulo.clone(),
            tema: titulo::separar(&a.meta.titulo).map_or_else(|| a.meta.titulo.clone(), |(_, tema)| tema),
            numero: 1 + cadeira.aulas.iter().filter(|o| chave(o) < chave(a)).count() as u32,
            data: iso(a.meta.data),
            criada_em: iso(a.meta.criada_em),
            duracao: a.meta.duracao,
            revista: a.meta.revista,
            tem_transcricao: a.tem_transcricao,
            tem_apontamentos: a.tem_apontamentos,
            tem_pdfs: a.tem_pdfs,
        }
    }
}

pub fn nome_da_organizacao(p: &Preferencias) -> &'static str {
    match p.organizacao() {
        OrganizacaoCurso::AnoESemestre => "anoESemestre",
        OrganizacaoCurso::Ano => "ano",
        OrganizacaoCurso::Nenhuma => "nenhuma",
    }
}

/// "2.º ano · 1.º semestre" (`Semestre.nome` do Mac).
fn nome_do_semestre(ano: i64, numero: i64, periodo: &str) -> String {
    match (ano, numero) {
        (0, _) => "Todas as cadeiras".to_string(),
        (_, 0) => format!("{ano}.º ano"),
        _ => format!("{ano}.º ano · {numero}.º {periodo}"),
    }
}

impl CadeirasDto {
    pub fn de(curso: &str, cadeiras: Vec<Cadeira>, p: &Preferencias) -> CadeirasDto {
        let periodo = match p.inicios().len() {
            2 => "semestre",
            3 => "trimestre",
            _ => "período",
        };
        let de = |c: Cadeira| {
            let titulos: Vec<&str> = c.aulas.iter().map(|a| a.meta.titulo.as_str()).collect();
            let conhecido = |t: &str| IdiomaAula::TODOS.into_iter().find(|i| i.codigo() == t);
            let idioma = c.meta.idioma.as_deref().and_then(conhecido).unwrap_or_else(|| IdiomaAula::de_codigo(&p.definicoes.idioma_aulas));
            CadeiraDto {
                pasta: texto(&c.pasta),
                chave: chave_do_caminho(&c.pasta),
                idioma: idioma.codigo().to_string(),
                cor: c.meta.cor.and_then(|n| i32::try_from(n).ok()),
                semestre: SemestreDto {
                    ano: c.semestre.ano as i32,
                    numero: c.semestre.numero as i32,
                    nome: nome_do_semestre(c.semestre.ano, c.semestre.numero, periodo),
                },
                tem_guia: c.tem_guia,
                por_ler: c.por_listar.as_ref().or(c.meta_por_ler.as_ref()).map(|e| e.to_string()),
                proximo_titulo: titulo::proximo(&titulos),
                aulas: c.aulas.iter().map(|a| AulaDto::de(a, &c)).collect(),
                aulas_por_ler: c
                    .aulas_por_ler
                    .iter()
                    .map(|a| AulaPorLerDto {
                        pasta: texto(&a.pasta),
                        nome: a.pasta.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                        erro: a.erro.to_string(),
                    })
                    .collect(),
                nome: c.nome,
            }
        };
        CadeirasDto {
            curso: curso.to_string(),
            cadeiras: cadeiras.into_iter().map(de).collect(),
            organizacao: nome_da_organizacao(p).to_string(),
            periodo: periodo.to_string(),
            preferencias_por_ler: p.por_ler.as_ref().map(|e| e.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// A aula aberta
// ---------------------------------------------------------------------------

/// O que a lista não traz.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AulaAbertaDto {
    pub pasta: String,
    pub video: Option<VideoDto>,
    pub transcricao: Option<TranscricaoDto>,
    /// Há uma transcrição, mas não se lê: não é o mesmo que não haver.
    pub transcricao_por_ler: Option<String>,
    pub apontamentos: Option<ApontamentosDto>,
    /// Há apontamentos, mas não se leem.
    pub apontamentos_por_ler: Option<String>,
    /// O início do endereço das imagens da aula, para a página dos apontamentos (ver `esquema.rs`).
    pub imagens: String,
    pub gerar: GerarDto,
    /// "subscrição · 12 400 + 6100 tokens".
    pub ultima_geracao: Option<String>,
    pub gerada_em: Option<String>,
    /// Os apontamentos foram mudados à mão depois de gerados.
    pub edicoes_manuais: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApontamentosDto {
    pub texto: String,
    /// Devolve-se ao gravar: diz se o ficheiro mudou entretanto.
    pub versao: String,
    /// Quando se editaram à mão pela última vez, para o repor se se descartar uma edição.
    pub editado_em: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoGuardar {
    pub aula: String,
    pub texto: String,
    /// A versão em que se estava a escrever; `null` se não havia apontamentos.
    pub versao: Option<String>,
    /// Descartar a edição: `texto` é o original, e a data da última edição volta a ser `editado_em`.
    pub repor: bool,
    pub editado_em: Option<String>,
    /// Guardar antes, ao lado, o que está no ficheiro.
    pub copiar: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuardadosDto {
    pub versao: String,
    /// O ficheiro tinha mudado por fora: a outra versão está na pasta da aula, com este nome.
    pub conflito: Option<String>,
    /// O que estava no ficheiro antes de se gravar ficou na pasta da aula, com este nome.
    pub copia: Option<String>,
    /// O texto ficou guardado, mas houve algo que não.
    pub aviso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoDto {
    pub nome: String,
    pub caminho: String,
    pub existe: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GerarDto {
    pub pode: bool,
    /// O que dizer antes de gerar ou, sem `pode`, porque é que não se pode.
    pub aviso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscricaoDto {
    pub idioma: String,
    pub modelo: String,
    pub duracao: f64,
    pub segmentos: Vec<SegmentoDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentoDto {
    pub inicio: f64,
    pub fim: f64,
    pub texto: String,
    pub aluno: bool,
}

impl TranscricaoDto {
    pub fn de(t: Transcricao) -> TranscricaoDto {
        let segmentos = t.segmentos.into_iter().map(|s| SegmentoDto { inicio: s.inicio, fim: s.fim, aluno: s.orador.as_deref() == Some("aluno"), texto: s.texto });
        TranscricaoDto { segmentos: segmentos.collect(), idioma: t.idioma, modelo: t.modelo, duracao: t.duracao }
    }
}

// ---------------------------------------------------------------------------
// O painel Estudo e os materiais
// ---------------------------------------------------------------------------

/// O que há na pasta da aula.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstudoDto {
    pub perguntas: Vec<PerguntaDto>,
    /// Há perguntas, mas não se leem: não é o mesmo que não haver.
    pub perguntas_por_ler: Option<String>,
    pub exercicios: Option<String>,
    pub exercicios_por_ler: Option<String>,
    pub materiais: Vec<MaterialDto>,
    pub materiais_por_ler: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PerguntaDto {
    pub id: String,
    pub pergunta: String,
    pub resposta: String,
    pub citacao: Option<CitacaoDto>,
    /// Os nomes dos ficheiros que se lhe juntaram no Mac.
    pub anexos: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CitacaoDto {
    pub texto: String,
    /// "apontamentos" ou "transcricao".
    pub origem: String,
    /// Segundos (só na transcrição).
    pub inicio: Option<f64>,
}

impl CitacaoDto {
    fn de(c: Citacao) -> CitacaoDto {
        CitacaoDto { texto: c.texto, origem: c.origem, inicio: c.inicio }
    }

    pub fn para_o_nucleo(self) -> Citacao {
        Citacao { texto: self.texto, origem: self.origem, inicio: self.inicio, extra: Default::default() }
    }
}

impl PerguntaDto {
    pub fn de(p: PerguntaAula) -> PerguntaDto {
        PerguntaDto { id: p.id.to_string(), pergunta: p.pergunta, resposta: p.resposta, citacao: p.citacao.map(CitacaoDto::de), anexos: p.anexos.unwrap_or_default() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialDto {
    pub id: String,
    pub nome: String,
    pub bytes: f64,
    /// "pdf" (os slides do professor), "imagem", "folha", "documento", "apresentacao", "texto" ou "outro" (não se lê nem se abre).
    pub tipo: String,
}

impl MaterialDto {
    pub fn de(m: Material) -> MaterialDto {
        let tipo = match anexos::tipo(&m.id) {
            Some(Tipo::Pdf) => "pdf",
            Some(Tipo::Imagem) => "imagem",
            Some(Tipo::Folha) => "folha",
            Some(Tipo::Documento) => "documento",
            Some(Tipo::Apresentacao) => "apresentacao",
            Some(Tipo::Texto) => "texto",
            None => "outro",
        };
        MaterialDto { id: m.id, nome: m.nome, bytes: m.bytes as f64, tipo: tipo.to_string() }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoPergunta {
    pub aula: String,
    /// O que se escreveu; vazio, com um trecho, é pedir que o explique.
    pub pergunta: String,
    pub citacao: Option<CitacaoDto>,
}

/// Um pedido ao Claude que corre, falhou ou está por guardar.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoEstudoDto {
    /// "pergunta" ou "exercicios".
    pub tipo: String,
    /// "aCorrer", "porGuardar" ou "falhou".
    pub estado: String,
    pub pergunta: Option<String>,
    pub citacao: Option<CitacaoDto>,
    /// O que já chegou.
    pub texto: String,
    pub erro: Option<String>,
}

impl PedidoEstudoDto {
    pub fn de(p: Pedido) -> PedidoEstudoDto {
        let (estado, erro) = match p.fase {
            FaseDoPedido::ACorrer => ("aCorrer", None),
            FaseDoPedido::PorGuardar(e) => ("porGuardar", Some(e)),
            FaseDoPedido::Falhou(e) => ("falhou", Some(e)),
        };
        let tipo = if p.tipo == TipoDePedido::Pergunta { "pergunta" } else { "exercicios" };
        PedidoEstudoDto { tipo: tipo.to_string(), estado: estado.to_string(), pergunta: p.pergunta, citacao: p.citacao.map(CitacaoDto::de), texto: p.texto, erro }
    }
}

/// O que se juntou a uma aula. Os ficheiros que já lá estavam iguais não contam.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JuntadosDto {
    pub pdfs: u32,
    pub outros: u32,
    /// Quantos se quiseram juntar.
    pub total: u32,
    /// Porque é que se parou; o que entrou antes fica.
    pub erro: Option<String>,
}

// ---------------------------------------------------------------------------
// Importar e procurar
// ---------------------------------------------------------------------------

/// Vídeos que o utilizador largou na janela ou escolheu. A interface só conhece o `id`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideosDto {
    pub videos: Vec<VideoOferecidoDto>,
    /// Quantos ficheiros não eram vídeos que se aceitem.
    pub ignorados: u32,
    /// Os que não eram vídeos, largados na janela, para se poderem juntar à aula aberta (`juntar_largados`).
    pub materiais: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoOferecidoDto {
    pub id: String,
    pub nome: String,
    /// O dia do ficheiro, `aaaa-mm-dd`.
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoImportar {
    pub video: String,
    pub curso: String,
    pub cadeira: String,
    /// A cadeira é para criar; o `idioma` é obrigatório.
    pub nova: bool,
    pub idioma: Option<String>,
    pub titulo: String,
    /// `aaaa-mm-dd`.
    pub data: String,
    /// Gerar os apontamentos depois de transcrever.
    pub gerar: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoAula {
    pub curso: String,
    pub cadeira: String,
    pub nova: bool,
    pub idioma: Option<String>,
    pub titulo: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportadaDto {
    pub pasta: String,
    pub chave: String,
    pub cadeira: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoDto {
    pub pasta: String,
    pub chave: String,
    pub titulo: String,
    pub cadeira: String,
    /// "titulo", "apontamentos" ou "transcricao".
    pub origem: String,
    pub trecho: String,
    pub inicio: Option<f64>,
}

pub fn origem(o: Origem) -> &'static str {
    match o {
        Origem::Titulo => "titulo",
        Origem::Apontamentos => "apontamentos",
        Origem::Transcricao => "transcricao",
    }
}

// ---------------------------------------------------------------------------
// Fila
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstadoFilaDto {
    pub jobs: Vec<JobDto>,
    /// Porque é que há apontamentos à espera do Claude.
    pub pausa: Option<String>,
    pub avisos: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobDto {
    pub id: String,
    /// A pasta da aula.
    pub pasta: String,
    pub chave: String,
    /// O curso da aula ("" o da raiz); `null` se já não está na pasta das aulas.
    pub curso: Option<String>,
    pub titulo: String,
    /// "emEspera", "aCorrer", "pausado", "concluido", "cancelado" ou "falhou".
    pub estado: String,
    pub erro: Option<String>,
    pub avisos: Vec<String>,
    /// Sempre as três: "audio", "transcricao" e "apontamentos".
    pub etapas: Vec<EtapaDto>,
    /// Os apontamentos a chegar; só vem o da aula que se pediu.
    pub texto: String,
    pub gerar_apontamentos: bool,
    pub so_apontamentos: bool,
    /// Há trabalho feito que o disco não deixou gravar: só existe enquanto este trabalho estiver na fila.
    pub por_guardar: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtapaDto {
    pub etapa: String,
    pub nome: String,
    /// "pendente", "emCurso", "concluida", "saltada" ou "falhou".
    pub fase: String,
    /// De 0 a 1; `null` = não se sabe quanto falta.
    pub progresso: Option<f64>,
    pub detalhe: Option<String>,
}

impl JobDto {
    pub fn de(j: JobVista, curso: Option<String>, com_texto: bool) -> JobDto {
        JobDto {
            id: j.id.to_string(),
            pasta: texto(&j.pasta_aula),
            chave: chave_do_caminho(&j.pasta_aula),
            por_guardar: j.por_guardar,
            curso,
            titulo: j.titulo,
            estado: match j.estado {
                EstadoJob::EmEspera => "emEspera",
                EstadoJob::ACorrer => "aCorrer",
                EstadoJob::Pausado => "pausado",
                EstadoJob::Concluido => "concluido",
                EstadoJob::Cancelado => "cancelado",
                EstadoJob::Falhou => "falhou",
            }
            .to_string(),
            erro: j.erro,
            avisos: agrupar_avisos(j.avisos),
            etapas: j
                .etapas
                .into_iter()
                .map(|e| EtapaDto {
                    etapa: match e.etapa {
                        Etapa::Audio => "audio",
                        Etapa::Transcricao => "transcricao",
                        Etapa::Apontamentos => "apontamentos",
                    }
                    .to_string(),
                    nome: e.nome.to_string(),
                    fase: match e.fase {
                        Fase::Pendente => "pendente",
                        Fase::EmCurso => "emCurso",
                        Fase::Concluida => "concluida",
                        Fase::Saltada => "saltada",
                        Fase::Falhou => "falhou",
                    }
                    .to_string(),
                    progresso: e.progresso.filter(|p| p.is_finite()),
                    detalhe: e.detalhe,
                })
                .collect(),
            texto: if com_texto { j.texto } else { String::new() },
            gerar_apontamentos: j.gerar_apontamentos,
            so_apontamentos: j.so_apontamentos,
        }
    }
}

/// Cada página de um PDF que não se desenhou traz o seu aviso: os iguais, tirando o número, viram um só, e os repetidos
/// também.
pub fn agrupar_avisos(avisos: Vec<String>) -> Vec<String> {
    const ANTES: &str = "Não foi possível desenhar a página ";
    enum Grupo {
        Um(String),
        Paginas(Vec<String>, String),
    }
    let mut grupos: Vec<Grupo> = Vec::new();
    for a in avisos {
        let pagina = a.strip_prefix(ANTES).and_then(|r| {
            let (n, resto) = r.split_once(' ')?;
            n.bytes().all(|b| b.is_ascii_digit()).then(|| (n.to_string(), resto.to_string()))
        });
        match pagina {
            Some((n, resto)) => match grupos.iter_mut().find_map(|g| match g {
                Grupo::Paginas(ns, r) if *r == resto => Some(ns),
                _ => None,
            }) {
                Some(ns) if ns.contains(&n) => {}
                Some(ns) => ns.push(n),
                None => grupos.push(Grupo::Paginas(vec![n], resto)),
            },
            None if grupos.iter().any(|g| matches!(g, Grupo::Um(t) if *t == a)) => {}
            None => grupos.push(Grupo::Um(a)),
        }
    }
    let juntar = |g| match g {
        Grupo::Um(t) => t,
        Grupo::Paginas(ns, resto) => match &ns[..] {
            [n] => format!("{ANTES}{n} {resto}"),
            [antes @ .., ultima] => format!("Não foi possível desenhar as páginas {} e {ultima} {resto}", antes.join(", ")),
            [] => resto,
        },
    };
    grupos.into_iter().map(juntar).collect()
}

// ---------------------------------------------------------------------------
// Preparar o Recap
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparacaoDto {
    pub claude: PrepararClaudeDto,
    pub modelo: PrepararModeloDto,
    /// Não falta nada.
    pub completa: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepararClaudeDto {
    /// As definições mandam usar uma chave da API em vez do Claude Code.
    pub pela_api: bool,
    pub instalado: bool,
    pub sessao: bool,
    /// Só vem quando se pediu para verificar.
    pub versao: Option<String>,
    pub erro: Option<String>,
    pub pronto: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepararModeloDto {
    pub nome: String,
    pub bytes: f64,
    pub descarregado: bool,
    /// De 0 a 1, enquanto se descarrega; `null` parado.
    pub progresso: Option<f64>,
    /// O que já veio de uma transferência que ficou a meio: retoma-se daí.
    pub ja_transferidos: f64,
    /// É a fila que o está a descarregar: cancela-se lá.
    pub pela_fila: bool,
    pub erro: Option<String>,
    /// Foi o Recap que o sugeriu, pela memória e pela placa gráfica deste PC.
    pub sugerido: bool,
}
