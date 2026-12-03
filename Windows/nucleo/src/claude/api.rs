//! A API REST da Anthropic (`AnthropicClient.swift`): um pedido em streaming (SSE), bloqueante, com repetição
//! dos erros transitórios. Não há SDK da Anthropic para este uso; o pedido, os cabeçalhos e a versão são os do Swift.
//!
//! O pedido faz-se numa thread à parte e quem chama só espera por mensagens dela, de 50 em 50 ms: assim cancela-se
//! tanto à espera da resposta como a meio do stream. A thread larga-se (acaba sozinha na próxima linha ou no
//! tempo limite de leitura).

use super::stream::{AcumuladorStream, LoteDeTexto};
use super::{nova_geracao, Claude, ErroClaude, Evento, Mensagem, Pedido, Resposta};
use crate::motor::ler_linha;
use crate::precos::TabelaPrecos;
use serde::Serialize;
use serde_json::Value;
use std::fmt;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub const BASE_PREDEFINIDA: &str = "https://api.anthropic.com/v1/";
/// O cabeçalho `anthropic-beta` do fallback no servidor (o pedido leva sempre `fallbacks: "default"`).
pub const BETA_FALLBACK: &str = "server-side-fallback-2026-07-01";
const VERSAO_API: &str = "2023-06-01";
const INTERVALO: Duration = Duration::from_millis(50);
const LIMITE_LINHA: usize = 64 * 1024 * 1024;
/// Do corpo de uma resposta de erro só se lê o princípio.
const LIMITE_CORPO_ERRO: u64 = 64_000;

#[derive(Clone)]
pub struct ClaudeApi {
    chave: String,
    base: String,
    precos: TabelaPrecos,
    tentativas: u32,
    /// Multiplica as esperas entre tentativas (1 = as verdadeiras); os testes põem 0.
    escala_espera: f64,
    leitura: Duration,
}

// A chave nunca sai por aqui.
impl fmt::Debug for ClaudeApi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClaudeApi").field("chave", &"***").field("base", &self.base).field("tentativas", &self.tentativas).finish()
    }
}

#[derive(Serialize)]
struct Esforco<'a> {
    effort: &'a str,
}

/// O corpo do pedido, com os campos pela ordem do Swift.
#[derive(Serialize)]
struct Corpo<'a> {
    model: &'a str,
    system: &'a str,
    messages: [Mensagem<'a>; 1],
    max_tokens: u32,
    output_config: Esforco<'a>,
    fallbacks: &'static str,
    stream: bool,
}

enum Msg {
    Linha(String),
    Fim,
    Erro(ErroClaude),
}

impl ClaudeApi {
    pub fn nova(chave: String) -> ClaudeApi {
        ClaudeApi { chave, base: BASE_PREDEFINIDA.to_string(), precos: TabelaPrecos::default(), tentativas: 4, escala_espera: 1.0, leitura: Duration::from_secs(600) }
    }

    /// Outro endereço base (os testes apontam-no a um servidor local).
    pub fn com_base(mut self, base: &str) -> ClaudeApi {
        self.base = base.to_string();
        self
    }

    pub fn com_precos(mut self, precos: TabelaPrecos) -> ClaudeApi {
        self.precos = precos;
        self
    }

    /// Quantas vezes se tenta, contando a primeira (4 por omissão).
    pub fn com_tentativas(mut self, n: u32) -> ClaudeApi {
        self.tentativas = n.max(1);
        self
    }

    pub fn com_escala_de_espera(mut self, escala: f64) -> ClaudeApi {
        self.escala_espera = escala.max(0.0);
        self
    }

    /// Quanto tempo a ligação pode estar parada (sem um byte) antes de se dar por perdida; 600 s, como o
    /// `timeoutInterval` do Swift. No ureq 3 isto vale também para a espera pelos cabeçalhos.
    pub fn com_tempo_de_leitura(mut self, t: Duration) -> ClaudeApi {
        self.leitura = t;
        self
    }

    pub fn tempo_de_leitura(&self) -> Duration {
        self.leitura
    }

    fn url(&self) -> String {
        format!("{}/messages", self.base.trim_end_matches('/'))
    }

    /// Tira a chave de qualquer texto de um erro (um servidor pode devolvê-la na mensagem).
    fn sem_chave(&self, e: ErroClaude) -> ErroClaude {
        let k = self.chave.trim();
        if k.is_empty() {
            return e;
        }
        let o = |t: String| t.replace(k, "***");
        let oo = |t: Option<String>| t.map(o);
        match e {
            ErroClaude::SemSessao(t) => ErroClaude::SemSessao(o(t)),
            ErroClaude::Modelo(t) => ErroClaude::Modelo(o(t)),
            ErroClaude::Falhou(t) => ErroClaude::Falhou(o(t)),
            ErroClaude::Http { status, tipo, mensagem, retry_after } => {
                ErroClaude::Http { status, tipo: oo(tipo), mensagem: oo(mensagem), retry_after }
            }
            ErroClaude::Rede(t) => ErroClaude::Rede(o(t)),
            ErroClaude::Recusa { categoria, explicacao } => ErroClaude::Recusa { categoria: oo(categoria), explicacao: oo(explicacao) },
            ErroClaude::StreamInterrompido { tipo, mensagem } => ErroClaude::StreamInterrompido { tipo: oo(tipo), mensagem: oo(mensagem) },
            outro => outro,
        }
    }

    fn corpo(p: &Pedido) -> Result<Vec<u8>, ErroClaude> {
        let corpo = Corpo {
            model: &p.modelo,
            system: &p.sistema,
            messages: [Mensagem { role: "user", content: &p.conteudo }],
            max_tokens: p.max_tokens,
            output_config: Esforco { effort: p.esforco.como_texto() },
            fallbacks: "default",
            stream: true,
        };
        serde_json::to_vec(&corpo).map_err(|e| ErroClaude::Falhou(format!("não consegui montar o pedido: {e}")))
    }

    /// Espera `segundos` (já multiplicados pela escala), vendo de 50 em 50 ms se se cancelou.
    fn dormir(&self, segundos: f64, cancelado: &AtomicBool) -> Result<(), ErroClaude> {
        let fim = std::time::Instant::now() + Duration::from_secs_f64((segundos * self.escala_espera).max(0.0));
        loop {
            if cancelado.load(Ordering::SeqCst) {
                return Err(ErroClaude::Cancelado);
            }
            let agora = std::time::Instant::now();
            if agora >= fim {
                return Ok(());
            }
            thread::sleep((fim - agora).min(INTERVALO));
        }
    }

    /// Um pedido: devolve o que o stream trouxe.
    fn uma_tentativa(
        &self,
        corpo: &Arc<Vec<u8>>,
        ao_receber: &dyn Fn(Evento),
        cancelado: &AtomicBool,
    ) -> Result<super::stream::RespostaFinal, ErroClaude> {
        let parar = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        {
            let (url, chave, corpo, parar, leitura) = (self.url(), self.chave.clone(), corpo.clone(), parar.clone(), self.leitura);
            thread::Builder::new()
                .name("recap-claude-api".into())
                .spawn(move || trabalhar(&url, &chave, &corpo, &parar, leitura, &tx))
                .map_err(|e| ErroClaude::Falhou(e.to_string()))?;
        }
        let mut acumulador = AcumuladorStream::default();
        let mut lote = LoteDeTexto::novo();
        let resultado = loop {
            if cancelado.load(Ordering::SeqCst) {
                // Se a mensagem já acabou e só falta a ligação fechar, está completa e paga: devolve-se, e quem cancelou decide.
                break acumulador.resultado().map_err(|_| ErroClaude::Cancelado);
            }
            match rx.recv_timeout(INTERVALO) {
                Ok(Msg::Linha(json)) => match acumulador.processar_json(&json) {
                    Ok(Some(novo)) => {
                        if let Some(pronto) = lote.juntar(&novo) {
                            ao_receber(Evento::Texto(pronto));
                        }
                    }
                    Ok(None) => {}
                    Err(e) => break Err(e),
                },
                Ok(Msg::Fim) => {
                    if let Some(resto) = lote.esvaziar() {
                        ao_receber(Evento::Texto(resto));
                    }
                    break acumulador.resultado();
                }
                Ok(Msg::Erro(e)) => break Err(e),
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(pronto) = lote.vencido() {
                        ao_receber(Evento::Texto(pronto));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    break Err(ErroClaude::Rede("a ligação à API fechou sem resposta".into()));
                }
            }
        };
        // Largar a thread: vê isto na linha seguinte.
        parar.store(true, Ordering::SeqCst);
        resultado
    }
}

/// A thread do pedido: liga-se, envia, e passa as linhas `data:` do stream.
fn trabalhar(url: &str, chave: &str, corpo: &Arc<Vec<u8>>, parar: &AtomicBool, leitura: Duration, tx: &Sender<Msg>) {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        // Os códigos 4xx e 5xx tratam-se aqui, com o corpo e os cabeçalhos.
        .http_status_as_error(false)
        // A chave não segue para outro sítio.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_connect(Some(Duration::from_secs(30)))
        // No ureq 3 o `timeout_per_read` também cobre a espera pelos cabeçalhos: é ele o limite de "ligação parada"
        // (a API manda `ping` a meio do stream). Não se põe menos que no Swift, senão cada expiração era um
        // pedido novo (e pago) repetido até 4 vezes.
        .timeout_recv_response(Some(leitura))
        .timeout_per_read(Some(leitura))
        .build()
        .into();
    let resposta = agente
        .post(url)
        .header("x-api-key", chave)
        .header("anthropic-version", VERSAO_API)
        .header("content-type", "application/json")
        .header("anthropic-beta", BETA_FALLBACK)
        .send(&corpo[..]);
    let resposta = match resposta {
        Ok(r) => r,
        Err(e) => {
            let _ = tx.send(Msg::Erro(erro_de_rede_ureq(&e)));
            return;
        }
    };
    let estado = resposta.status().as_u16();
    if estado != 200 {
        let retry_after = resposta.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<f64>().ok());
        let mut texto = Vec::new();
        let _ = resposta.into_body().into_reader().take(LIMITE_CORPO_ERRO).read_to_end(&mut texto);
        let e = serde_json::from_slice::<Value>(&texto).ok().and_then(|v| v.get("error").cloned());
        let campo = |c: &str| e.as_ref().and_then(|e| e.get(c)).and_then(Value::as_str).map(str::to_string);
        let _ = tx.send(Msg::Erro(ErroClaude::Http { status: estado, tipo: campo("type"), mensagem: campo("message"), retry_after }));
        return;
    }
    let mut leitor = std::io::BufReader::new(resposta.into_body().into_reader());
    loop {
        if parar.load(Ordering::SeqCst) {
            return;
        }
        // Cada evento da Anthropic tem uma única linha `data:`; as outras (`event:`, vazias) saltam-se.
        match ler_linha(&mut leitor, LIMITE_LINHA) {
            Ok(Some(linha)) => {
                if let Some(json) = linha.strip_prefix("data:") {
                    if tx.send(Msg::Linha(json.trim().to_string())).is_err() {
                        return;
                    }
                }
            }
            Ok(None) => {
                let _ = tx.send(Msg::Fim);
                return;
            }
            Err(e) => {
                let texto = if e.kind() == std::io::ErrorKind::TimedOut { "a ligação ficou parada".to_string() } else { e.to_string() };
                let _ = tx.send(Msg::Erro(ErroClaude::Rede(texto)));
                return;
            }
        }
    }
}

fn erro_de_rede_ureq(e: &ureq::Error) -> ErroClaude {
    ErroClaude::Rede(match e {
        ureq::Error::HostNotFound => "não encontrei o servidor".to_string(),
        ureq::Error::Timeout(_) => "o servidor demorou demasiado a responder".to_string(),
        ureq::Error::Io(e) => e.to_string(),
        outro => outro.to_string(),
    })
}

impl Claude for ClaudeApi {
    fn gerar(&self, p: &Pedido, ao_receber: &dyn Fn(Evento), cancelado: &AtomicBool) -> Result<Resposta, ErroClaude> {
        if self.chave.trim().is_empty() {
            return Err(ErroClaude::SemChave);
        }
        if cancelado.load(Ordering::SeqCst) {
            return Err(ErroClaude::Cancelado);
        }
        let corpo = Arc::new(Self::corpo(p)?);
        // Repete os erros transitórios com espera exponencial (2, 4, 8 s) ou a de `retry-after`, até 60 s.
        let mut tentativa = 1;
        let final_ = loop {
            if tentativa > 1 {
                ao_receber(Evento::Recomecar);
            }
            match self.uma_tentativa(&corpo, ao_receber, cancelado) {
                Ok(r) => break r,
                Err(e) if e.repetivel() && tentativa < self.tentativas => {
                    let espera = e.espera_sugerida().filter(|s| s.is_finite()).unwrap_or_else(|| 2f64.powi(tentativa as i32)).clamp(0.0, 60.0);
                    ao_receber(Evento::Repetir { tentativa, espera_s: espera.ceil() as u64 });
                    self.dormir(espera, cancelado)?;
                    tentativa += 1;
                }
                Err(e) => return Err(self.sem_chave(e)),
            }
        };
        let uso = &final_.uso;
        let soma = |f: fn(&crate::precos::ContagemTokens) -> i64| uso.iteracoes.iter().map(|i| f(&i.contagem)).sum::<i64>();
        let mut geracao = nova_geracao(&p.modelo, uso);
        geracao.input_tokens = if uso.iteracoes.is_empty() { uso.contagem.input } else { soma(|c| c.input) };
        geracao.output_tokens = if uso.iteracoes.is_empty() { uso.contagem.output } else { soma(|c| c.output) };
        geracao.custo_usd = self.precos.custo(uso, &p.modelo);
        geracao.truncada = final_.stop_reason.as_deref() == Some("max_tokens");
        Ok(Resposta { texto: final_.texto, geracao })
    }
}
