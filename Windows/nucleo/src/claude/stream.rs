//! Os eventos de um stream da API (SSE) juntos numa resposta. Serve os dois motores: a API recebe-os tal e qual
//! e o Claude Code embrulha-os em `stream_event`. Separado da rede para se testar sem ela.

use super::ErroClaude;
use crate::precos::{ContagemTokens, Iteracao, UsoTokens};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct RespostaFinal {
    pub texto: String,
    pub stop_reason: Option<String>,
    pub uso: UsoTokens,
    /// Houve fallback para outro modelo durante a resposta.
    pub houve_fallback: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AcumuladorStream {
    texto: String,
    stop_reason: Option<String>,
    stop_details: Option<(Option<String>, Option<String>)>,
    uso: UsoTokens,
    houve_fallback: bool,
    erro: Option<ErroClaude>,
}

fn texto_de(v: &Value, chave: &str) -> Option<String> {
    v.get(chave).and_then(Value::as_str).map(str::to_string)
}

fn inteiro(v: &Value, chave: &str) -> Option<i64> {
    v.get(chave).and_then(|n| n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)))
}

impl AcumuladorStream {
    /// O texto acumulado até agora.
    pub fn texto(&self) -> &str {
        &self.texto
    }

    /// Processa o JSON da linha `data:` de um evento. Devolve o texto novo, se houver. JSON estragado é um
    /// stream interrompido (`tipo` "json", que não se repete).
    pub fn processar_json(&mut self, json: &str) -> Result<Option<String>, ErroClaude> {
        let evento: Value = serde_json::from_str(json)
            .map_err(|e| ErroClaude::StreamInterrompido { tipo: Some("json".into()), mensagem: Some(e.to_string()) })?;
        Ok(self.processar(&evento))
    }

    pub fn processar(&mut self, ev: &Value) -> Option<String> {
        match ev.get("type").and_then(Value::as_str) {
            Some("message_start") => {
                let mensagem = ev.get("message");
                self.uso.modelo = mensagem.and_then(|m| texto_de(m, "model"));
                if let Some(u) = mensagem.and_then(|m| m.get("usage")) {
                    self.aplicar(u);
                }
            }
            Some("content_block_start") => {
                if let Some(bloco) = ev.get("content_block") {
                    match bloco.get("type").and_then(Value::as_str) {
                        Some("fallback") => {
                            self.houve_fallback = true;
                            if let Some(para) = bloco.get("to").and_then(|t| texto_de(t, "model")) {
                                self.uso.modelo = Some(para);
                            }
                        }
                        Some("text") => {
                            if let Some(t) = texto_de(bloco, "text").filter(|t| !t.is_empty()) {
                                self.texto.push_str(&t);
                                return Some(t);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("content_block_delta") => {
                if let Some(delta) = ev.get("delta") {
                    if delta.get("type").and_then(Value::as_str) == Some("text_delta") {
                        if let Some(t) = texto_de(delta, "text") {
                            self.texto.push_str(&t);
                            return Some(t);
                        }
                    }
                }
            }
            Some("message_delta") => {
                if let Some(delta) = ev.get("delta") {
                    if let Some(r) = texto_de(delta, "stop_reason") {
                        self.stop_reason = Some(r);
                    }
                    if let Some(d) = delta.get("stop_details").filter(|d| d.is_object()) {
                        self.stop_details = Some((texto_de(d, "category"), texto_de(d, "explanation")));
                    }
                }
                if let Some(u) = ev.get("usage") {
                    self.aplicar(u);
                }
            }
            Some("error") => {
                let e = ev.get("error");
                self.erro = Some(ErroClaude::StreamInterrompido {
                    tipo: e.and_then(|e| texto_de(e, "type")),
                    mensagem: e.and_then(|e| texto_de(e, "message")),
                });
            }
            _ => {} // ping, content_block_stop, message_stop
        }
        None
    }

    pub fn resultado(&self) -> Result<RespostaFinal, ErroClaude> {
        if let Some(e) = &self.erro {
            return Err(e.clone());
        }
        if self.stop_reason.as_deref() == Some("refusal") {
            let (categoria, explicacao) = self.stop_details.clone().unwrap_or((None, None));
            return Err(ErroClaude::Recusa { categoria, explicacao });
        }
        if self.stop_reason.is_none() {
            return Err(ErroClaude::StreamInterrompido { tipo: None, mensagem: Some("o stream terminou sem message_delta".into()) });
        }
        if self.texto.is_empty() {
            return Err(ErroClaude::RespostaVazia);
        }
        Ok(RespostaFinal {
            texto: self.texto.clone(),
            stop_reason: self.stop_reason.clone(),
            uso: self.uso.clone(),
            houve_fallback: self.houve_fallback,
        })
    }

    fn aplicar(&mut self, u: &Value) {
        let c = &mut self.uso.contagem;
        if let Some(v) = inteiro(u, "input_tokens") {
            c.input = v;
        }
        if let Some(v) = inteiro(u, "output_tokens") {
            c.output = v;
        }
        if let Some(v) = inteiro(u, "cache_read_input_tokens") {
            c.cache_read = v;
        }
        if let Some(v) = inteiro(u, "cache_creation_input_tokens") {
            c.cache_write = v;
        }
        if let Some(its) = u.get("iterations").and_then(Value::as_array).filter(|i| !i.is_empty()) {
            self.uso.iteracoes = its
                .iter()
                .map(|i| Iteracao {
                    tipo: texto_de(i, "type").unwrap_or_default(),
                    modelo: texto_de(i, "model"),
                    contagem: ContagemTokens {
                        input: inteiro(i, "input_tokens").unwrap_or(0),
                        output: inteiro(i, "output_tokens").unwrap_or(0),
                        cache_read: inteiro(i, "cache_read_input_tokens").unwrap_or(0),
                        cache_write: inteiro(i, "cache_creation_input_tokens").unwrap_or(0),
                    },
                })
                .collect();
            if let Some(servido) = self.uso.iteracoes.iter().rev().find(|i| i.tipo == "fallback_message").and_then(|i| i.modelo.clone()) {
                self.houve_fallback = true;
                self.uso.modelo = Some(servido);
            }
        }
    }
}

/// Junta os pedaços do stream e entrega-os à interface no máximo ~12 vezes por segundo: cada entrega redesenha
/// a vista, e token a token eram dezenas por segundo.
#[derive(Debug, Clone)]
pub struct LoteDeTexto {
    texto: String,
    ultima_entrega: Instant,
}

impl LoteDeTexto {
    pub const INTERVALO: Duration = Duration::from_millis(80);

    pub fn novo() -> LoteDeTexto {
        Self::desde(Instant::now())
    }

    /// Com a "última entrega" num instante à escolha (para os testes).
    pub fn desde(instante: Instant) -> LoteDeTexto {
        LoteDeTexto { texto: String::new(), ultima_entrega: instante }
    }

    /// O que há para entregar, se já passou tempo suficiente desde a última entrega.
    pub fn juntar(&mut self, pedaco: &str) -> Option<String> {
        self.juntar_em(pedaco, Instant::now())
    }

    pub fn juntar_em(&mut self, pedaco: &str, agora: Instant) -> Option<String> {
        self.texto.push_str(pedaco);
        if agora.saturating_duration_since(self.ultima_entrega) >= Self::INTERVALO {
            return self.esvaziar_em(agora);
        }
        None
    }

    /// Há texto à espera e já passou o intervalo: serve para entregar numa pausa do stream, sem esperar pelo
    /// pedaço seguinte.
    pub fn vencido(&mut self) -> Option<String> {
        let agora = Instant::now();
        if !self.texto.is_empty() && agora.saturating_duration_since(self.ultima_entrega) >= Self::INTERVALO {
            return self.esvaziar_em(agora);
        }
        None
    }

    pub fn esvaziar(&mut self) -> Option<String> {
        self.esvaziar_em(Instant::now())
    }

    fn esvaziar_em(&mut self, agora: Instant) -> Option<String> {
        if self.texto.is_empty() {
            return None;
        }
        self.ultima_entrega = agora;
        Some(std::mem::take(&mut self.texto))
    }
}
