//! Um Claude que responde com o que o teste lhe disser, sem processos nem rede.

use nucleo::claude::{Claude, ErroClaude, Evento, Pedido, Resposta};
use nucleo::prompts::SISTEMA_EXPLICACOES;
use nucleo::Geracao;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

type Gancho = Box<dyn Fn(&Pedido, &AtomicBool) + Send + Sync>;

/// Cada pedido de apontamentos gasta uma resposta de `notas`; cada revisão 💡, uma de `explicacoes` (sem mais: `[]`).
#[derive(Default)]
pub struct ClaudeFingido {
    pub notas: Mutex<VecDeque<Result<Resposta, ErroClaude>>>,
    pub explicacoes: Mutex<VecDeque<Result<Resposta, ErroClaude>>>,
    pub pedidos: Mutex<Vec<Pedido>>,
    /// Eventos a dar antes da resposta dos apontamentos.
    pub eventos: Mutex<Vec<Evento>>,
    /// Corre a meio de cada pedido (para mudar ficheiros, cancelar, esperar).
    pub a_meio: Mutex<Option<Gancho>>,
}

pub fn geracao(entrada: i64, saida: i64) -> Geracao {
    Geracao {
        id: uuid::Uuid::new_v4(),
        data: chrono::Utc::now(),
        modelo_pedido: "claude-sonnet-5-5".into(),
        modelo_servido: "claude-sonnet-5-5".into(),
        input_tokens: entrada,
        output_tokens: saida,
        cache_read_tokens: 0,
        cache_write_tokens: 0,
        custo_usd: 0.0,
        truncada: false,
        motor: Some("claude-code".into()),
        custo_equivalente_api: Some(0.25),
        uso_subscricao_5h: None,
        extra: Default::default(),
    }
}

pub fn resposta(texto: &str) -> Result<Resposta, ErroClaude> {
    Ok(Resposta { texto: texto.to_string(), geracao: geracao(12_400, 6_100) })
}

impl ClaudeFingido {
    pub fn com(notas: &str) -> ClaudeFingido {
        let c = ClaudeFingido::default();
        c.responder(resposta(notas));
        c
    }
    pub fn responder(&self, r: Result<Resposta, ErroClaude>) {
        self.notas.lock().unwrap().push_back(r);
    }
    pub fn explicar(&self, r: Result<Resposta, ErroClaude>) {
        self.explicacoes.lock().unwrap().push_back(r);
    }
    pub fn a_meio(&self, g: impl Fn(&Pedido, &AtomicBool) + Send + Sync + 'static) {
        *self.a_meio.lock().unwrap() = Some(Box::new(g));
    }
    /// Quantos pedidos de apontamentos (sem as revisões 💡).
    pub fn pedidos_de_notas(&self) -> usize {
        self.pedidos.lock().unwrap().iter().filter(|p| !e_revisao(p)).count()
    }
}

pub fn e_revisao(p: &Pedido) -> bool {
    p.sistema == SISTEMA_EXPLICACOES
}

impl Claude for ClaudeFingido {
    fn gerar(&self, p: &Pedido, ao_receber: &dyn Fn(Evento), cancelado: &AtomicBool) -> Result<Resposta, ErroClaude> {
        self.pedidos.lock().unwrap().push(p.clone());
        if !e_revisao(p) {
            for e in self.eventos.lock().unwrap().iter() {
                ao_receber(e.clone());
            }
        }
        if let Some(g) = self.a_meio.lock().unwrap().as_ref() {
            g(p, cancelado);
        }
        if cancelado.load(Ordering::SeqCst) {
            return Err(ErroClaude::Cancelado);
        }
        if e_revisao(p) {
            self.explicacoes.lock().unwrap().pop_front().unwrap_or_else(|| resposta("[]"))
        } else {
            self.notas.lock().unwrap().pop_front().expect("o teste não deu resposta para este pedido")
        }
    }
}
