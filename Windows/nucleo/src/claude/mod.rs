//! A ligação ao Claude: o Claude Code do utilizador (`claude -p`, com a subscrição dele) ou a API REST com uma
//! chave. Os dois falam o mesmo pedido (os blocos de conteúdo da API) e devolvem a mesma resposta; o que muda é
//! o transporte (`processo` e `api`) e o `stream`, que junta os eventos da API em texto e uso de tokens.
//!
//! Tudo bloqueia: quem chama corre isto numa thread e cancela pondo `cancelado` a `true`.

pub mod api;
pub mod processo;
pub mod stream;

use crate::modelos::Geracao;
use crate::precos::UsoTokens;
use chrono::{DateTime, Local, Utc};
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use std::fmt;
use std::sync::atomic::AtomicBool;

pub use api::ClaudeApi;
pub use processo::ClaudeCode;

// ---------------------------------------------------------------------------
// O pedido
// ---------------------------------------------------------------------------

/// Quanto o modelo pensa (`Esforco` das Definições do Swift).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Esforco {
    Low,
    Medium,
    #[default]
    High,
    Xhigh,
    Max,
}

impl Esforco {
    pub const TODOS: [Esforco; 5] = [Esforco::Low, Esforco::Medium, Esforco::High, Esforco::Xhigh, Esforco::Max];

    /// O valor que o Claude Code e a API aceitam (`rawValue` no Swift).
    pub fn como_texto(self) -> &'static str {
        match self {
            Esforco::Low => "low",
            Esforco::Medium => "medium",
            Esforco::High => "high",
            Esforco::Xhigh => "xhigh",
            Esforco::Max => "max",
        }
    }

    pub fn de_texto(t: &str) -> Option<Esforco> {
        Self::TODOS.into_iter().find(|e| e.como_texto() == t)
    }

    pub fn nome(self) -> &'static str {
        match self {
            Esforco::Low => "Baixo",
            Esforco::Medium => "Médio",
            Esforco::High => "Alto",
            Esforco::Xhigh => "Muito alto",
            Esforco::Max => "Máximo",
        }
    }
}

/// Um bloco de conteúdo da mensagem do utilizador, com a forma que a API lhe dá.
#[derive(Clone, PartialEq, Eq)]
pub enum Bloco {
    Texto(String),
    Imagem { tipo: String, base64: String },
    Pdf { base64: String },
}

// Sem `Debug` derivado: um bloco pode ter dezenas de MB de base64.
impl fmt::Debug for Bloco {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Bloco::Texto(t) => write!(f, "Texto({} caracteres)", t.chars().count()),
            Bloco::Imagem { tipo, base64 } => write!(f, "Imagem({tipo}, {} bytes)", base64.len()),
            Bloco::Pdf { base64 } => write!(f, "Pdf({} bytes)", base64.len()),
        }
    }
}

#[derive(Serialize)]
struct Fonte<'a> {
    #[serde(rename = "type")]
    tipo: &'static str,
    media_type: &'a str,
    data: &'a str,
}

impl Serialize for Bloco {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(2))?;
        match self {
            Bloco::Texto(t) => {
                m.serialize_entry("type", "text")?;
                m.serialize_entry("text", t)?;
            }
            Bloco::Imagem { tipo, base64 } => {
                m.serialize_entry("type", "image")?;
                m.serialize_entry("source", &Fonte { tipo: "base64", media_type: tipo, data: base64 })?;
            }
            Bloco::Pdf { base64 } => {
                m.serialize_entry("type", "document")?;
                m.serialize_entry("source", &Fonte { tipo: "base64", media_type: "application/pdf", data: base64 })?;
            }
        }
        m.end()
    }
}

#[derive(Clone)]
pub struct Pedido {
    pub sistema: String,
    pub conteudo: Vec<Bloco>,
    pub modelo: String,
    pub esforco: Esforco,
    /// Só a API o usa; o Claude Code tem o limite em `CLAUDE_CODE_MAX_OUTPUT_TOKENS`.
    pub max_tokens: u32,
}

impl fmt::Debug for Pedido {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pedido")
            .field("sistema", &format_args!("{} caracteres", self.sistema.chars().count()))
            .field("conteudo", &self.conteudo)
            .field("modelo", &self.modelo)
            .field("esforco", &self.esforco)
            .field("max_tokens", &self.max_tokens)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct Resposta {
    pub texto: String,
    pub geracao: Geracao,
}

/// O que acontece durante um pedido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evento {
    /// Texto novo, em lotes (no máximo ~12 vezes por segundo), não token a token.
    Texto(String),
    /// O que chegou até agora não vale: o pedido recomeçou (o Claude Code repetiu a mensagem, ou a API vai
    /// repetir depois de um erro). Quem mostra o texto esvazia-o.
    Recomecar,
    /// A API deu um erro transitório e vai repetir daqui a `espera_s` segundos.
    Repetir { tentativa: u32, espera_s: u64 },
}

pub trait Claude: Send + Sync {
    /// Gera a resposta. `ao_receber` corre nesta thread. Com `cancelado` a `true` pára o mais depressa possível
    /// (mata o processo ou larga a ligação) e devolve `ErroClaude::Cancelado`, a não ser que a resposta já tenha chegado toda.
    fn gerar(&self, p: &Pedido, ao_receber: &dyn Fn(Evento), cancelado: &AtomicBool) -> Result<Resposta, ErroClaude>;
}

// ---------------------------------------------------------------------------
// Erros
// ---------------------------------------------------------------------------

/// Os erros dos dois motores (`ErroClaudeCode` e `ErroClaude` do Swift, juntos).
#[derive(Debug, Clone, PartialEq)]
pub enum ErroClaude {
    // Claude Code
    NaoEncontrado,
    /// O Claude Code não tem sessão (ou a sessão expirou). Leva o que ele disse.
    SemSessao(String),
    /// Limite da subscrição, com a hora a que a janela reinicia, se o Claude Code a deu.
    Limite { reinicia_em: Option<DateTime<Utc>> },
    Modelo(String),
    /// Qualquer outra falha, com o que o processo disse (o stderr é o que explica um Git Bash em falta, por exemplo).
    Falhou(String),
    // API
    SemChave,
    Http { status: u16, tipo: Option<String>, mensagem: Option<String>, retry_after: Option<f64> },
    Rede(String),
    Recusa { categoria: Option<String>, explicacao: Option<String> },
    StreamInterrompido { tipo: Option<String>, mensagem: Option<String> },
    RespostaVazia,
    // Comum
    Cancelado,
}

impl fmt::Display for ErroClaude {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroClaude::NaoEncontrado => {
                write!(f, "Não encontrei o Claude Code (comando claude). Instala-o ou indica o caminho em Definições → Claude.")
            }
            ErroClaude::SemSessao(detalhe) => write!(
                f,
                "O Claude Code não tem sessão iniciada. Abre um terminal (o PowerShell, por exemplo), corre claude e faz login com a tua conta. ({detalhe})"
            ),
            ErroClaude::Limite { reinicia_em: Some(data) } => write!(
                f,
                "Atingiste o limite de utilização da tua subscrição. Volta a tentar depois das {}.",
                data.with_timezone(&Local).format("%H:%M")
            ),
            ErroClaude::Limite { reinicia_em: None } => {
                write!(f, "Atingiste o limite de utilização da tua subscrição. Volta a tentar mais tarde.")
            }
            ErroClaude::Modelo(detalhe) => {
                write!(f, "O Claude Code não aceitou o modelo. Verifica-o em Definições → Claude. ({detalhe})")
            }
            ErroClaude::Falhou(detalhe) => write!(f, "O Claude Code falhou: {detalhe}"),
            ErroClaude::SemChave => write!(f, "Falta a chave API da Anthropic. Adiciona-a em Definições → Claude."),
            ErroClaude::Http { status, tipo, mensagem, .. } => {
                let detalhe = mensagem.as_ref().map(|m| format!(" ({m})")).unwrap_or_default();
                match *status {
                    401 => write!(f, "A chave API foi rejeitada. Verifica-a em Definições → Claude."),
                    403 => write!(f, "A chave API não tem permissão para este pedido{detalhe}."),
                    404 => write!(f, "Modelo não encontrado. Verifica o nome do modelo em Definições → Claude{detalhe}."),
                    413 => write!(f, "O pedido é demasiado grande para a API{detalhe}."),
                    429 => write!(f, "Limite de pedidos da API atingido{detalhe}."),
                    529 => write!(f, "Os servidores da Anthropic estão sobrecarregados. Tenta de novo daqui a pouco."),
                    500.. => write!(f, "Erro no servidor da Anthropic ({status}){detalhe}."),
                    _ => match mensagem {
                        Some(m) if tipo.as_deref() == Some("invalid_request_error") && m.to_lowercase().contains("credit") => {
                            write!(f, "Sem créditos na conta da Anthropic: {m}")
                        }
                        _ => write!(f, "Pedido recusado pela API ({status}){detalhe}."),
                    },
                }
            }
            ErroClaude::Rede(detalhe) => write!(f, "Falha de rede: {detalhe}"),
            ErroClaude::Recusa { categoria, explicacao } => {
                let c = categoria.as_ref().map(|c| format!(" [{c}]")).unwrap_or_default();
                write!(f, "O modelo recusou o pedido{c}. {}", explicacao.as_deref().unwrap_or(""))
            }
            ErroClaude::StreamInterrompido { tipo, mensagem } => write!(
                f,
                "A resposta foi interrompida ({}): {}",
                tipo.as_deref().unwrap_or("erro"),
                mensagem.as_deref().unwrap_or("sem detalhe")
            ),
            ErroClaude::RespostaVazia => write!(f, "A API devolveu uma resposta vazia."),
            ErroClaude::Cancelado => write!(f, "Cancelado."),
        }
    }
}

impl std::error::Error for ErroClaude {}

impl ErroClaude {
    /// Erros transitórios que vale a pena repetir.
    pub fn repetivel(&self) -> bool {
        match self {
            ErroClaude::Http { status, .. } => matches!(*status, 408 | 409 | 429) || *status >= 500,
            ErroClaude::Rede(_) => true,
            ErroClaude::StreamInterrompido { tipo, .. } => {
                matches!(tipo.as_deref(), None | Some("overloaded_error") | Some("api_error"))
            }
            _ => false,
        }
    }

    /// A espera que o servidor pediu (`retry-after`), em segundos.
    pub fn espera_sugerida(&self) -> Option<f64> {
        match self {
            ErroClaude::Http { retry_after, .. } => *retry_after,
            _ => None,
        }
    }

    /// O erro não tem a ver com este pedido (sem sessão, sem chave, sem créditos, no limite...): os seguintes
    /// falhariam igual. Numa procura por várias aulas, para logo e mostra-o em vez de gastar pedidos.
    pub fn afeta_os_proximos_pedidos(&self) -> bool {
        match self {
            ErroClaude::NaoEncontrado | ErroClaude::SemSessao(_) | ErroClaude::Limite { .. } | ErroClaude::Modelo(_) | ErroClaude::SemChave => true,
            ErroClaude::Http { status, tipo, mensagem, .. } => {
                [401, 403, 404, 429].contains(status)
                    || (tipo.as_deref() == Some("invalid_request_error")
                        && mensagem.as_ref().is_some_and(|m| m.to_lowercase().contains("credit")))
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Apoio dos dois motores
// ---------------------------------------------------------------------------

/// O JSON de uma mensagem de utilizador com estes blocos, escrito direto num `Write` (sem juntar tudo em
/// memória: um PDF em base64 tem dezenas de MB).
#[derive(Serialize)]
pub(crate) struct Mensagem<'a> {
    pub role: &'static str,
    pub content: &'a [Bloco],
}

pub(crate) fn nova_geracao(modelo_pedido: &str, uso: &UsoTokens) -> Geracao {
    Geracao {
        id: uuid::Uuid::new_v4(),
        data: Utc::now(),
        modelo_pedido: modelo_pedido.to_string(),
        modelo_servido: uso.modelo.clone().unwrap_or_else(|| modelo_pedido.to_string()),
        input_tokens: 0,
        output_tokens: 0,
        cache_read_tokens: uso.contagem.cache_read,
        cache_write_tokens: uso.contagem.cache_write,
        custo_usd: 0.0,
        truncada: false,
        motor: None,
        custo_equivalente_api: None,
        uso_subscricao_5h: None,
        extra: Default::default(),
    }
}
