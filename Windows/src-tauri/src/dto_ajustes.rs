//! O que passa para a interface das definições, da cadeira e de exportar (as regras são as de `dto.rs`).

use serde::{Deserialize, Serialize};

/// Nunca leva a chave da API: só se há uma.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefinicoesDto {
    pub pasta: String,
    pub pasta_por_defeito: String,
    pub usa_a_por_defeito: bool,
    /// "claudeCode" ou "api".
    pub motor: String,
    /// Vazio = procurar nos sítios habituais.
    pub caminho_claude: String,
    /// Onde está o Claude Code com esse caminho, se está.
    pub claude_encontrado: Option<String>,
    pub modelo_claude: String,
    pub modelos_claude: Vec<OpcaoDto>,
    pub esforco: String,
    pub esforcos: Vec<OpcaoDto>,
    pub tem_chave: bool,
    /// Não se conseguiu saber se há uma chave guardada.
    pub chave_por_ler: Option<String>,
    pub modelos: Vec<ModeloDto>,
    pub pasta_dos_modelos: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpcaoDto {
    pub valor: String,
    pub nome: String,
}

/// Um modelo de transcrição.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeloDto {
    pub id: String,
    pub nome: String,
    pub descricao: String,
    pub bytes: f64,
    pub escolhido: bool,
    pub sugerido: bool,
    pub descarregado: bool,
    /// De 0 a 1, enquanto se descarrega.
    pub progresso: Option<f64>,
    pub ja_transferidos: f64,
    pub pela_fila: bool,
    pub erro: Option<String>,
}

/// Só o que se muda; `null` é para ficar como está.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PedidoDefinicoes {
    pub motor: Option<String>,
    pub caminho_claude: Option<String>,
    pub modelo_claude: Option<String>,
    pub esforco: Option<String>,
    pub modelo_whisper: Option<String>,
}

/// A pasta que se acabou de escolher, antes de se mudar para ela.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastaPropostaDto {
    pub pasta: String,
    pub cadeiras: u32,
    pub aulas: u32,
    /// Não tem nada do Recap nem pastas.
    pub vazia: bool,
}

/// As preferências de um curso, com os valores que esta versão conhece.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferenciasDto {
    pub contexto: String,
    pub idioma: String,
    pub lingua: String,
    pub organizacao: String,
    pub inicios: Vec<i32>,
    pub duracao: i32,
    /// O ficheiro existe e não se lê: não se mudam.
    pub por_ler: Option<String>,
}

/// Só o que se muda; `null` é para ficar como está.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PedidoPreferencias {
    pub contexto: Option<String>,
    pub idioma: Option<String>,
    pub lingua: Option<String>,
    pub organizacao: Option<String>,
    pub inicios: Option<Vec<i32>>,
    pub duracao: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CadeiraEditavelDto {
    pub glossario: String,
    /// "" = a do curso.
    pub idioma: String,
    pub cor: Option<i32>,
    pub idioma_do_curso: String,
}

/// Só o que se muda; `null` é para ficar como está.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoCadeira {
    pub pasta: String,
    pub glossario: Option<String>,
    /// "" = a do curso.
    pub idioma: Option<String>,
    /// -1 = automática.
    pub cor: Option<i32>,
}

/// Onde a pessoa escolheu guardar. A interface só conhece o `id`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinoDto {
    pub id: String,
    pub nome: String,
}

/// Uma versão nova do Recap.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AtualizacaoDto {
    pub versao: String,
    /// O que mudou, em texto simples.
    pub notas: String,
}
