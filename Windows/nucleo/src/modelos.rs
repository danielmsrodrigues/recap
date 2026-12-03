//! Os ficheiros JSON do Recap, com os mesmos campos, nomes e valores por omissão dos `.swift`
//! (`AulaMeta`, `Cadeira`, `Curso`, `Slide`, `Transcricao`, `Estudo`, `Definicoes`).
//!
//! Regras comuns:
//! - O que o Swift lê com `decodeIfPresent` é opcional ou tem valor por omissão; o resto é obrigatório
//!   (o descodificador sintetizado do Swift também o exige, mesmo com valor inicial na declaração).
//! - Os opcionais a `None` não se escrevem (o Swift omite os `nil`).
//! - Cada estrutura guarda em `extra` os campos que não conhece, para um ficheiro de uma versão mais nova
//!   passar por aqui sem perder nada.
//! - Línguas, organização, estado e afins ficam como texto: um valor desconhecido não se perde.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Campos desconhecidos de um objeto.
pub type Extra = Map<String, Value>;

// ---------------------------------------------------------------------------
// Datas e identificadores, como o Swift os escreve
// ---------------------------------------------------------------------------

/// Datas em UTC, ISO 8601 sem frações (`2026-10-24T14:07:00Z`), que é o que o `.iso8601` do Swift lê.
/// Na leitura aceita também desvios e frações, vindos de outras ferramentas.
pub(crate) mod data_iso {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn texto(d: &DateTime<Utc>) -> String {
        d.format("%Y-%m-%dT%H:%M:%SZ").to_string()
    }

    pub fn ler(t: &str) -> Result<DateTime<Utc>, chrono::ParseError> {
        DateTime::parse_from_rfc3339(t).map(|d| d.with_timezone(&Utc))
    }

    pub fn serialize<S: Serializer>(d: &DateTime<Utc>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&texto(d))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<DateTime<Utc>, D::Error> {
        let t = String::deserialize(de)?;
        ler(&t).map_err(serde::de::Error::custom)
    }
}

mod data_iso_opt {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(d: &Option<DateTime<Utc>>, s: S) -> Result<S::Ok, S::Error> {
        match d {
            Some(d) => s.serialize_str(&super::data_iso::texto(d)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Option<DateTime<Utc>>, D::Error> {
        Option::<String>::deserialize(de)?
            .map(|t| super::data_iso::ler(&t).map_err(serde::de::Error::custom))
            .transpose()
    }
}

/// O `UUID.uuidString` do Swift escreve em maiúsculas; lê-se com qualquer caixa.
mod uuid_maiusculas {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(id: &Uuid, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&id.hyphenated().to_string().to_uppercase())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Uuid, D::Error> {
        let t = String::deserialize(de)?;
        Uuid::parse_str(&t).map_err(serde::de::Error::custom)
    }
}

/// Um `Double` inteiro escreve-se sem `.0` (`3600`), como o Swift; qualquer das formas se lê.
mod numero {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    fn valor(n: f64) -> serde_json::Number {
        if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 {
            serde_json::Number::from(n as i64)
        } else {
            serde_json::Number::from_f64(n).unwrap_or_else(|| serde_json::Number::from(0))
        }
    }

    pub fn serialize<S: Serializer>(n: &f64, s: S) -> Result<S::Ok, S::Error> {
        valor(*n).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<f64, D::Error> {
        f64::deserialize(de)
    }

    pub mod opcional {
        use super::*;

        pub fn serialize<S: Serializer>(n: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
            n.map(valor).serialize(s)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Option<f64>, D::Error> {
            Option::<f64>::deserialize(de)
        }
    }

    pub mod lista {
        use super::*;

        pub fn serialize<S: Serializer>(v: &[f64], s: S) -> Result<S::Ok, S::Error> {
            v.iter().copied().map(valor).collect::<Vec<_>>().serialize(s)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Vec<f64>, D::Error> {
            Vec::<f64>::deserialize(de)
        }
    }
}

/// Como o `decodeIfPresent(...) ?? valor` do Swift: campo em falta ou `null` vale o que `por_defeito` der.
mod ou_defeito {
    use serde::{Deserialize, Deserializer};

    pub fn de<'de, D, T>(de: D, por_defeito: impl FnOnce() -> T) -> Result<T, D::Error>
    where
        D: Deserializer<'de>,
        T: Deserialize<'de>,
    {
        Ok(Option::<T>::deserialize(de)?.unwrap_or_else(por_defeito))
    }
}

fn nulo_vazio<'de, D: serde::Deserializer<'de>, T: Deserialize<'de> + Default>(de: D) -> Result<T, D::Error> {
    ou_defeito::de(de, T::default)
}

fn nulo_regiao<'de, D: serde::Deserializer<'de>>(de: D) -> Result<String, D::Error> {
    ou_defeito::de(de, regiao_por_omissao)
}

// ---------------------------------------------------------------------------
// aula.json
// ---------------------------------------------------------------------------

/// Referência ao vídeo original, que não é copiado para a pasta da aula.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoRef {
    pub caminho: String,
    /// Base64, como o Swift escreve um `Data`. Fica como texto: só o Mac a sabe usar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bookmark: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Uma chamada ao Claude que gerou apontamentos.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Geracao {
    #[serde(with = "uuid_maiusculas")]
    pub id: Uuid,
    #[serde(with = "data_iso")]
    pub data: DateTime<Utc>,
    #[serde(rename = "modeloPedido")]
    pub modelo_pedido: String,
    #[serde(rename = "modeloServido")]
    pub modelo_servido: String,
    #[serde(rename = "inputTokens")]
    pub input_tokens: i64,
    #[serde(rename = "outputTokens")]
    pub output_tokens: i64,
    #[serde(rename = "cacheReadTokens")]
    pub cache_read_tokens: i64,
    #[serde(rename = "cacheWriteTokens")]
    pub cache_write_tokens: i64,
    #[serde(rename = "custoUSD", with = "numero")]
    pub custo_usd: f64,
    pub truncada: bool,
    /// "claude-code" ou ausente (API, gerações antigas).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motor: Option<String>,
    #[serde(default, rename = "custoEquivalenteAPI", with = "numero::opcional", skip_serializing_if = "Option::is_none")]
    pub custo_equivalente_api: Option<f64>,
    #[serde(default, rename = "usoSubscricao5h", with = "numero::opcional", skip_serializing_if = "Option::is_none")]
    pub uso_subscricao_5h: Option<f64>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Geracao {
    pub fn via_claude_code(&self) -> bool {
        self.motor.as_deref() == Some("claude-code")
    }

    /// Junta a esta geração um pedido feito a seguir sobre os mesmos apontamentos (as explicações 💡).
    pub fn somar(&mut self, outra: &Geracao) {
        self.input_tokens += outra.input_tokens;
        self.output_tokens += outra.output_tokens;
        self.cache_read_tokens += outra.cache_read_tokens;
        self.cache_write_tokens += outra.cache_write_tokens;
        self.custo_usd += outra.custo_usd;
        if let Some(c) = outra.custo_equivalente_api {
            self.custo_equivalente_api = Some(self.custo_equivalente_api.unwrap_or(0.0) + c);
        }
        self.uso_subscricao_5h = outra.uso_subscricao_5h.or(self.uso_subscricao_5h);
        self.data = outra.data;
    }

    /// "subscrição · 12 400 + 6100 tokens · 5 h: 23%" ou "0,31 US$ (12 400 + 6100 tokens)".
    pub fn resumo(&self) -> String {
        let tokens = format!("{} + {} tokens", formatar_inteiro(self.input_tokens), formatar_inteiro(self.output_tokens));
        if !self.via_claude_code() {
            return format!("{} ({tokens})", crate::precos::TabelaPrecos::formatar(self.custo_usd));
        }
        match self.uso_subscricao_5h {
            Some(u) if u > 0.0 => format!("subscrição · {tokens} · 5 h: {:.0}%", u * 100.0),
            _ => format!("subscrição · {tokens}"),
        }
    }
}

/// Um bocado da aula marcado com "Não estou a perceber".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntervaloNaoPercebi {
    #[serde(with = "numero")]
    pub inicio: f64,
    /// Ausente enquanto o aluno não carregou em "Já percebi".
    #[serde(default, with = "numero::opcional", skip_serializing_if = "Option::is_none")]
    pub fim: Option<f64>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Conteúdo de `aula.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "AulaMetaLida")]
pub struct AulaMeta {
    pub titulo: String,
    #[serde(with = "data_iso")]
    pub data: DateTime<Utc>,
    #[serde(rename = "criadaEm", with = "data_iso")]
    pub criada_em: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoRef>,
    #[serde(with = "numero::opcional", skip_serializing_if = "Option::is_none")]
    pub duracao: Option<f64>,
    #[serde(rename = "modeloWhisper", skip_serializing_if = "Option::is_none")]
    pub modelo_whisper: Option<String>,
    pub geracoes: Vec<Geracao>,
    pub revista: bool,
    #[serde(rename = "editadoEm", with = "data_iso_opt", skip_serializing_if = "Option::is_none")]
    pub editado_em: Option<DateTime<Utc>>,
    /// "direto" quando o áudio foi captado enquanto a aula tocava.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origem: Option<String>,
    #[serde(rename = "tituloManual", skip_serializing_if = "Option::is_none")]
    pub titulo_manual: Option<bool>,
    /// Nome original de cada PDF do professor, pelo ficheiro na pasta da aula.
    #[serde(rename = "nomesPDFs", skip_serializing_if = "Option::is_none")]
    pub nomes_pdfs: Option<BTreeMap<String, String>>,
    #[serde(rename = "naoPercebi", skip_serializing_if = "Option::is_none")]
    pub nao_percebi: Option<Vec<IntervaloNaoPercebi>>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Como o `aula.json` se lê: `criadaEm`, `geracoes` e `revista` podem faltar nas aulas antigas.
#[derive(Deserialize)]
struct AulaMetaLida {
    titulo: String,
    #[serde(with = "data_iso")]
    data: DateTime<Utc>,
    #[serde(default, rename = "criadaEm", with = "data_iso_opt")]
    criada_em: Option<DateTime<Utc>>,
    #[serde(default)]
    video: Option<VideoRef>,
    #[serde(default)]
    duracao: Option<f64>,
    #[serde(default, rename = "modeloWhisper")]
    modelo_whisper: Option<String>,
    #[serde(default, deserialize_with = "nulo_vazio")]
    geracoes: Vec<Geracao>,
    #[serde(default, deserialize_with = "nulo_vazio")]
    revista: bool,
    #[serde(default, rename = "editadoEm", with = "data_iso_opt")]
    editado_em: Option<DateTime<Utc>>,
    #[serde(default)]
    origem: Option<String>,
    #[serde(default, rename = "tituloManual")]
    titulo_manual: Option<bool>,
    #[serde(default, rename = "nomesPDFs")]
    nomes_pdfs: Option<BTreeMap<String, String>>,
    #[serde(default, rename = "naoPercebi")]
    nao_percebi: Option<Vec<IntervaloNaoPercebi>>,
    #[serde(flatten)]
    extra: Extra,
}

impl From<AulaMetaLida> for AulaMeta {
    fn from(l: AulaMetaLida) -> Self {
        AulaMeta {
            criada_em: l.criada_em.unwrap_or(l.data),
            titulo: l.titulo,
            data: l.data,
            video: l.video,
            duracao: l.duracao,
            modelo_whisper: l.modelo_whisper,
            geracoes: l.geracoes,
            revista: l.revista,
            editado_em: l.editado_em,
            origem: l.origem,
            titulo_manual: l.titulo_manual,
            nomes_pdfs: l.nomes_pdfs,
            nao_percebi: l.nao_percebi,
            extra: l.extra,
        }
    }
}

impl AulaMeta {
    /// Uma aula nova, como o `init` do Swift: sem gerações, não revista, criada agora.
    pub fn nova(titulo: &str, data: DateTime<Utc>, video: Option<VideoRef>) -> Self {
        AulaMeta {
            titulo: titulo.to_string(),
            data,
            criada_em: Utc::now(),
            video,
            duracao: None,
            modelo_whisper: None,
            geracoes: Vec::new(),
            revista: false,
            editado_em: None,
            origem: None,
            titulo_manual: None,
            nomes_pdfs: None,
            nao_percebi: None,
            extra: Extra::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// cadeira.json e _recap/curso.json
// ---------------------------------------------------------------------------

/// Ano do curso e período dentro dele (`numero` 0 é o ano inteiro; `ano` 0 é o curso todo).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Semestre {
    pub ano: i64,
    pub numero: i64,
    #[serde(flatten)]
    pub extra: Extra,
}

fn regiao_por_omissao() -> String {
    "automatica".to_string()
}

/// Conteúdo de `cadeira.json`. Tudo pode faltar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CadeiraMeta {
    /// Um termo por linha. Pode levar tradução: `autovalor = valor próprio`.
    #[serde(default, deserialize_with = "nulo_vazio")]
    pub glossario: String,
    /// Texto do `RegiaoIgnorar` ("automatica", "nenhuma", "superiorDireito"…).
    #[serde(default = "regiao_por_omissao", deserialize_with = "nulo_regiao", rename = "regiaoIgnorar")]
    pub regiao_ignorar: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semestre: Option<Semestre>,
    /// Código do `IdiomaAula` ("es", "pt"…); ausente = a língua das aulas das Definições.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idioma: Option<String>,
    /// Índice da cor escolhida à mão; ausente = automática.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cor: Option<i64>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for CadeiraMeta {
    fn default() -> Self {
        CadeiraMeta {
            glossario: String::new(),
            regiao_ignorar: regiao_por_omissao(),
            semestre: None,
            idioma: None,
            cor: None,
            extra: Extra::new(),
        }
    }
}

/// Conteúdo de `_recap/curso.json`. Tudo opcional.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CursoMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nome: Option<String>,
    /// "a_decorrer" ou "concluido"; um estado desconhecido lê-se como a decorrer, mas não se perde.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estado: Option<String>,
    #[serde(
        default,
        rename = "concluidoEm",
        with = "data_iso_opt",
        skip_serializing_if = "Option::is_none"
    )]
    pub concluido_em: Option<DateTime<Utc>>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Conteúdo de `_recap/definicoes.json`. Como o `init(from:)` do Swift, que lê cada campo com
/// `decodeIfPresent ?? porDefeito`: um campo em falta (ou `null`) não invalida o ficheiro, vale o por defeito.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefinicoesPartilhadas {
    #[serde(rename = "contextoCurso", default, deserialize_with = "def_contexto")]
    pub contexto_curso: String,
    /// Texto do `LinguaApontamentos` ("pt-PT", "pt-BR", "es", "en").
    #[serde(rename = "linguaApontamentos", default = "def_lingua_valor", deserialize_with = "def_lingua")]
    pub lingua_apontamentos: String,
    /// Texto do `IdiomaAula` ("es", "pt", "en", "fr", "it", "de").
    #[serde(rename = "idiomaAulas", default = "def_idioma_valor", deserialize_with = "def_idioma")]
    pub idioma_aulas: String,
    /// Texto do `OrganizacaoCurso` ("anoESemestre", "ano", "nenhuma").
    #[serde(default = "def_organizacao_valor", deserialize_with = "def_organizacao")]
    pub organizacao: String,
    #[serde(rename = "iniciosPeriodos", default = "def_inicios_valor", deserialize_with = "def_inicios")]
    pub inicios_periodos: Vec<i64>,
    #[serde(rename = "duracaoCurso", default = "def_duracao_valor", deserialize_with = "def_duracao")]
    pub duracao_curso: i64,
    #[serde(flatten)]
    pub extra: Extra,
}

fn def_contexto<'de, D: serde::Deserializer<'de>>(de: D) -> Result<String, D::Error> {
    ou_defeito::de(de, || DefinicoesPartilhadas::por_defeito().contexto_curso)
}
fn def_lingua_valor() -> String {
    DefinicoesPartilhadas::por_defeito().lingua_apontamentos
}
fn def_lingua<'de, D: serde::Deserializer<'de>>(de: D) -> Result<String, D::Error> {
    ou_defeito::de(de, def_lingua_valor)
}
fn def_idioma_valor() -> String {
    DefinicoesPartilhadas::por_defeito().idioma_aulas
}
fn def_idioma<'de, D: serde::Deserializer<'de>>(de: D) -> Result<String, D::Error> {
    ou_defeito::de(de, def_idioma_valor)
}
fn def_organizacao_valor() -> String {
    DefinicoesPartilhadas::por_defeito().organizacao
}
fn def_organizacao<'de, D: serde::Deserializer<'de>>(de: D) -> Result<String, D::Error> {
    ou_defeito::de(de, def_organizacao_valor)
}
fn def_inicios_valor() -> Vec<i64> {
    DefinicoesPartilhadas::por_defeito().inicios_periodos
}
fn def_inicios<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<i64>, D::Error> {
    ou_defeito::de(de, def_inicios_valor)
}
fn def_duracao_valor() -> i64 {
    DefinicoesPartilhadas::por_defeito().duracao_curso
}
fn def_duracao<'de, D: serde::Deserializer<'de>>(de: D) -> Result<i64, D::Error> {
    ou_defeito::de(de, def_duracao_valor)
}

impl DefinicoesPartilhadas {
    /// Como numa instalação nova do Mac: espanhol, apontamentos em pt-PT, 4 anos.
    pub fn por_defeito() -> Self {
        DefinicoesPartilhadas {
            contexto_curso: String::new(),
            lingua_apontamentos: "pt-PT".to_string(),
            idioma_aulas: "es".to_string(),
            organizacao: "anoESemestre".to_string(),
            inicios_periodos: vec![9, 2],
            duracao_curso: 4,
            extra: Extra::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// slides.json e transcricao.json
// ---------------------------------------------------------------------------

/// Um slide guardado em `slides/`. O conjunto vai para `slides.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slide {
    pub ficheiro: String,
    /// Quando apareceu pela primeira vez (segundos).
    #[serde(with = "numero")]
    pub inicio: f64,
    #[serde(with = "numero")]
    pub fim: f64,
    /// Outras vezes em que voltou a aparecer.
    #[serde(with = "numero::lista")]
    pub reaparicoes: Vec<f64>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segmento {
    #[serde(with = "numero")]
    pub inicio: f64,
    #[serde(with = "numero")]
    pub fim: f64,
    pub texto: String,
    /// "professor" ou "aluno"; ausente = sem identificação de voz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orador: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Conteúdo de `transcricao.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcricao {
    pub idioma: String,
    pub modelo: String,
    #[serde(with = "numero")]
    pub duracao: f64,
    #[serde(rename = "criadaEm", with = "data_iso")]
    pub criada_em: DateTime<Utc>,
    pub segmentos: Vec<Segmento>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Transcricao {
    /// Uma linha por segmento: `[mm:ss] texto`, com `(aluno)` antes do texto quando a voz é de um aluno.
    pub fn texto_com_timestamps(&self) -> String {
        self.segmentos
            .iter()
            .map(|s| {
                let aluno = if s.orador.as_deref() == Some("aluno") { "(aluno) " } else { "" };
                format!("[{}] {}{}", formatar_timestamp(s.inicio), aluno, s.texto)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

// ---------------------------------------------------------------------------
// perguntas.json
// ---------------------------------------------------------------------------

/// Um trecho selecionado nos apontamentos ou na transcrição, para perguntar sobre ele.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CitacaoPergunta {
    pub texto: String,
    /// "apontamentos" ou "transcricao".
    pub origem: String,
    /// Onde começa na aula, em segundos (só na transcrição).
    #[serde(default, with = "numero::opcional", skip_serializing_if = "Option::is_none")]
    pub inicio: Option<f64>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Uma pergunta feita sobre uma aula e a resposta do Claude.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerguntaAula {
    #[serde(with = "uuid_maiusculas")]
    pub id: Uuid,
    pub pergunta: String,
    pub resposta: String,
    #[serde(with = "data_iso")]
    pub data: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub citacao: Option<CitacaoPergunta>,
    /// Ficheiros juntados à pergunta, em `anexos-chat/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anexos: Option<Vec<String>>,
    #[serde(flatten)]
    pub extra: Extra,
}

// ---------------------------------------------------------------------------
// Timestamp.swift
// ---------------------------------------------------------------------------

/// `mm:ss`, com os minutos a crescer para lá de 59 (89:59 numa aula de 90 min).
pub fn formatar_timestamp(segundos: f64) -> String {
    let total = (segundos.floor() as i64).max(0);
    format!("{:02}:{:02}", total / 60, total % 60)
}

/// "64 000", "6100": como o Swift em português, com espaços (que não partem a linha) só a partir dos cinco algarismos.
pub fn formatar_inteiro(n: i64) -> String {
    let algarismos = n.unsigned_abs().to_string();
    if algarismos.len() < 5 {
        return n.to_string();
    }
    let mut texto = if n < 0 { "-".to_string() } else { String::new() };
    for (i, c) in algarismos.chars().enumerate() {
        if i > 0 && (algarismos.len() - i) % 3 == 0 {
            texto.push('\u{a0}');
        }
        texto.push(c);
    }
    texto
}

/// "1 h 32 min", "45 min", "40 s".
pub fn formatar_duracao(segundos: f64) -> String {
    let total = segundos.round() as i64;
    let (h, m) = (total / 3600, (total % 3600) / 60);
    if h > 0 {
        format!("{h} h {m} min")
    } else if m > 0 {
        format!("{m} min")
    } else {
        format!("{total} s")
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn formata_minutos_para_la_de_uma_hora() {
        assert_eq!(formatar_timestamp(0.0), "00:00");
        assert_eq!(formatar_timestamp(65.9), "01:05");
        assert_eq!(formatar_timestamp(5_399.0), "89:59");
        assert_eq!(formatar_timestamp(-3.0), "00:00");
    }

    #[test]
    fn duracao_legivel() {
        assert_eq!(formatar_duracao(40.0), "40 s");
        assert_eq!(formatar_duracao(45.0 * 60.0), "45 min");
        assert_eq!(formatar_duracao(92.0 * 60.0), "1 h 32 min");
    }

    #[test]
    fn transcricao_com_timestamps() {
        let seg = |inicio, fim, texto: &str, orador: Option<&str>| Segmento {
            inicio,
            fim,
            texto: texto.to_string(),
            orador: orador.map(String::from),
            extra: Extra::new(),
        };
        let t = Transcricao {
            idioma: "es".into(),
            modelo: "m".into(),
            duracao: 70.0,
            criada_em: Utc::now(),
            segmentos: vec![
                seg(0.0, 4.0, "Buenos días.", None),
                seg(30.0, 33.0, "¿Por qué?", Some("aluno")),
                seg(65.0, 70.0, "La matriz A.", Some("professor")),
            ],
            extra: Extra::new(),
        };
        assert_eq!(
            t.texto_com_timestamps(),
            "[00:00] Buenos días.\n[00:30] (aluno) ¿Por qué?\n[01:05] La matriz A."
        );
    }
}
