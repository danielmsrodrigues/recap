//! Preços da API e custo de uma resposta (`Precos.swift`).

use std::collections::BTreeMap;

/// Preço em USD por milhão de tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Preco {
    pub entrada: f64,
    pub saida: f64,
    pub escrita_cache: f64,
    pub leitura_cache: f64,
}

const fn preco(entrada: f64, saida: f64, escrita_cache: f64, leitura_cache: f64) -> Preco {
    Preco { entrada, saida, escrita_cache, leitura_cache }
}

/// Preços da página oficial (platform.claude.com/docs/en/about-claude/pricing, consultada a 2026-10-08),
/// os mesmos do `Precos.swift`. O modelo configurado pode ter preços próprios nas Definições.
pub const OFICIAL: [(&str, Preco); 7] = [
    ("claude-sonnet-5-5", preco(2.0, 10.0, 2.5, 0.10)),
    ("claude-sonnet-5", preco(2.0, 10.0, 2.5, 0.20)),
    ("claude-opus-5-5", preco(4.0, 20.0, 5.0, 0.20)),
    ("claude-opus-5", preco(5.0, 25.0, 6.25, 0.50)),
    ("claude-opus-4-8", preco(5.0, 25.0, 6.25, 0.50)),
    ("claude-fable-5-1", preco(10.0, 50.0, 12.5, 0.25)),
    ("claude-haiku-4-5", preco(1.0, 5.0, 1.25, 0.10)),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ContagemTokens {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write: i64,
}

/// Uma tentativa de uma resposta com fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Iteracao {
    pub tipo: String,
    pub modelo: Option<String>,
    pub contagem: ContagemTokens,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UsoTokens {
    /// Modelo que serviu a resposta (pode ser um fallback).
    pub modelo: Option<String>,
    pub contagem: ContagemTokens,
    pub iteracoes: Vec<Iteracao>,
}

#[derive(Debug, Clone, Default)]
pub struct TabelaPrecos {
    pub personalizados: BTreeMap<String, Preco>,
}

impl TabelaPrecos {
    /// Procura pelo prefixo mais longo, para aceitar IDs com sufixo de data.
    pub fn preco(&self, modelo: &str) -> Option<Preco> {
        if let Some(p) = self.personalizados.get(modelo) {
            return Some(*p);
        }
        OFICIAL
            .iter()
            .filter(|(chave, _)| modelo == *chave || modelo.strip_prefix(chave).is_some_and(|r| r.starts_with('-')))
            .max_by_key(|(chave, _)| chave.chars().count())
            .map(|(_, p)| *p)
    }

    /// Custo de uma resposta. Com fallback, `iteracoes` traz cada tentativa e o seu modelo.
    pub fn custo(&self, uso: &UsoTokens, modelo_pedido: &str) -> f64 {
        let partes: Vec<(&str, ContagemTokens)> = if uso.iteracoes.is_empty() {
            vec![(uso.modelo.as_deref().unwrap_or(modelo_pedido), uso.contagem)]
        } else {
            uso.iteracoes.iter().map(|i| (i.modelo.as_deref().unwrap_or(modelo_pedido), i.contagem)).collect()
        };
        partes
            .into_iter()
            .map(|(modelo, c)| match self.preco(modelo).or_else(|| self.preco(modelo_pedido)) {
                Some(p) => Self::custo_de(&c, &p),
                None => 0.0,
            })
            .sum()
    }

    pub fn custo_de(c: &ContagemTokens, p: &Preco) -> f64 {
        (c.input as f64 * p.entrada + c.output as f64 * p.saida + c.cache_write as f64 * p.escrita_cache + c.cache_read as f64 * p.leitura_cache)
            / 1_000_000.0
    }

    /// `0,010 US$` (três casas abaixo de 0,1 USD, duas acima), como o formato pt_PT do Swift.
    pub fn formatar(usd: f64) -> String {
        let casas = if usd < 0.1 { 3 } else { 2 };
        format!("{usd:.casas$} US$").replacen('.', ",", 1)
    }
}
