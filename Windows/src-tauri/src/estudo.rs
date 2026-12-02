//! Os pedidos do painel Estudo ao Claude: uma pergunta e uns exercícios de cada vez por aula, cada um na sua thread (não na fila:
//! responde-se enquanto uma aula se transcreve). Vivem aqui e não na página, para continuarem quando se muda de aula.
//!
//! Uma resposta que chegou está paga: se não se consegue guardar, fica à vista e o Recap continua a tentar gravá-la, sem a voltar
//! a pedir. Só sai se a pessoa o disser. Nunca se fala com o Claude, nem se toca no disco, com o trinco na mão.

use nucleo::aula::{abrir, ler_transcricao};
use nucleo::claude::{ErroClaude, Esforco, Evento, Pedido as PedidoClaude};
use nucleo::disco::{insistir, juntar_pergunta_a, ler_perguntas, ler_texto, ErroDisco, PERGUNTAS_JSON};
use nucleo::estudo::{self, blocos_exercicios, blocos_pergunta, guardar_exercicios, ler_exercicios, nova_pergunta, Citacao};
use nucleo::geracao::{APONTAMENTOS_MD, MAX_TOKENS};
use nucleo::prompts::{aplicar, SISTEMA_EXERCICIOS, SISTEMA_PERGUNTAS};
use nucleo::servicos::Servicos;
use nucleo::{ContextoAula, PerguntaAula};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Entre duas tentativas de guardar uma resposta que o disco não aceitou.
const VOLTAR_A_GUARDAR: Duration = Duration::from_secs(15);
/// O que se espera por um pedido que se mandou parar, ou por todos ao sair. O Claude para em menos.
const ESPERA_AO_PARAR: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Pergunta,
    Exercicios,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fase {
    ACorrer,
    /// O Claude já respondeu, mas o disco não deixou guardar.
    PorGuardar(String),
    Falhou(String),
}

#[derive(Debug, Clone)]
pub struct Pedido {
    id: u64,
    /// A chave do caminho da aula.
    pub aula: String,
    pasta: PathBuf,
    pub tipo: Tipo,
    /// Só nas perguntas.
    pub pergunta: Option<String>,
    pub citacao: Option<Citacao>,
    /// O que já chegou.
    pub texto: String,
    pub fase: Fase,
    cancelado: Arc<AtomicBool>,
    guardado: Arc<AtomicBool>,
    /// "Guardar de novo": não esperar mais.
    guardar_ja: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recusa {
    AFechar,
    Ocupado,
    PorGuardar,
}

#[derive(Default)]
struct Estado {
    pedidos: Vec<Pedido>,
    ultimo: u64,
    /// As threads por acabar.
    threads: usize,
    a_fechar: bool,
}

struct Interior {
    servicos: Arc<dyn Servicos>,
    estado: Mutex<Estado>,
    mudou: Condvar,
    avisar: Box<dyn Fn() + Send + Sync>,
    /// Os ficheiros acabados de escrever, para a vigia não os tomar por mudanças de fora.
    escreveu: Box<dyn Fn(&Path) + Send + Sync>,
}

pub struct Estudo(Arc<Interior>);

/// O que o Claude deu, pronto a guardar.
enum Feito {
    /// Com as perguntas que havia ao começar.
    Resposta(Box<PerguntaAula>, Vec<PerguntaAula>),
    Exercicios(String),
}

enum Erro {
    Cancelado,
    Falha(String),
}

impl From<ErroClaude> for Erro {
    fn from(e: ErroClaude) -> Self {
        match e {
            ErroClaude::Cancelado => Erro::Cancelado,
            e => Erro::Falha(e.to_string()),
        }
    }
}

impl Estudo {
    pub fn novo(servicos: Arc<dyn Servicos>, avisar: Box<dyn Fn() + Send + Sync>, escreveu: Box<dyn Fn(&Path) + Send + Sync>) -> Estudo {
        Estudo(Arc::new(Interior { servicos, estado: Mutex::default(), mudou: Condvar::new(), avisar, escreveu }))
    }

    /// Os pedidos de uma aula que correm, falharam ou estão por guardar.
    pub fn pedidos(&self, aula: &str) -> Vec<Pedido> {
        self.0.estado().pedidos.iter().filter(|p| p.aula == aula).cloned().collect()
    }

    /// Porque é que se deve perguntar antes de fechar, se for caso disso.
    pub fn motivo_para_nao_fechar(&self) -> Option<&'static str> {
        let e = self.0.estado();
        let ha = |f: fn(&Fase) -> bool| e.pedidos.iter().any(|p| f(&p.fase));
        if ha(|f| matches!(f, Fase::PorGuardar(_))) {
            return Some("respostaPorGuardar");
        }
        ha(|f| *f == Fase::ACorrer).then_some("aEstudar")
    }

    /// Começa um pedido. Um falhado do mesmo tipo, na mesma aula, dá-lhe o lugar.
    pub fn comecar(&self, aula: &str, pasta: PathBuf, tipo: Tipo, pergunta: Option<String>, citacao: Option<Citacao>) -> Result<(), Recusa> {
        let pedido = {
            let mut e = self.0.estado();
            if e.a_fechar {
                return Err(Recusa::AFechar);
            }
            match e.pedidos.iter().find(|p| p.aula == aula && p.tipo == tipo).map(|p| &p.fase) {
                Some(Fase::ACorrer) => return Err(Recusa::Ocupado),
                Some(Fase::PorGuardar(_)) => return Err(Recusa::PorGuardar),
                _ => {}
            }
            e.pedidos.retain(|p| !(p.aula == aula && p.tipo == tipo));
            e.ultimo += 1;
            e.threads += 1;
            let pedido = Pedido {
                id: e.ultimo, aula: aula.to_string(), pasta, tipo, pergunta, citacao, texto: String::new(), fase: Fase::ACorrer,
                cancelado: Arc::default(), guardado: Arc::default(), guardar_ja: false,
            };
            e.pedidos.push(pedido.clone());
            pedido
        };
        (self.0.avisar)();
        let (i, id) = (self.0.clone(), pedido.id);
        let arrancou = std::thread::Builder::new().name("recap-estudo".into()).spawn(move || {
            i.correr(&pedido);
            i.estado().threads -= 1;
            i.mudou.notify_all();
        });
        if let Err(e) = arrancou {
            self.0.estado().threads -= 1;
            self.0.mudar(id, |p| p.fase = Fase::Falhou(format!("Não foi possível começar: {e}.")));
        }
        Ok(())
    }

    /// Um falhado recomeça; um por guardar tenta guardar já, sem pedir nada ao Claude.
    pub fn repetir(&self, aula: &str, tipo: Tipo) -> Result<(), Recusa> {
        let falhado = {
            let mut e = self.0.estado();
            let Some(p) = e.pedidos.iter_mut().find(|p| p.aula == aula && p.tipo == tipo) else { return Ok(()) };
            p.guardar_ja = matches!(p.fase, Fase::PorGuardar(_));
            matches!(p.fase, Fase::Falhou(_)).then(|| p.clone())
        };
        self.0.mudou.notify_all();
        match falhado {
            Some(p) => self.comecar(aula, p.pasta, tipo, p.pergunta, p.citacao),
            None => Ok(()),
        }
    }

    /// Para um pedido a correr e espera que ele pare. `false` se não havia nenhum, ou se a resposta já tinha chegado: essa está
    /// paga e guarda-se.
    pub fn cancelar(&self, aula: &str, tipo: Tipo) -> bool {
        let Some(p) = self.pedidos(aula).into_iter().find(|p| p.tipo == tipo && p.fase == Fase::ACorrer) else { return false };
        p.cancelado.store(true, SeqCst);
        let corre = |e: &mut Estado| e.pedidos.iter().any(|x| x.id == p.id && x.fase == Fase::ACorrer);
        let e = self.0.mudou.wait_timeout_while(self.0.estado(), ESPERA_AO_PARAR, corre).unwrap_or_else(PoisonError::into_inner).0;
        !p.guardado.load(SeqCst) && e.pedidos.iter().all(|x| x.id != p.id)
    }

    /// A pessoa já não quer um pedido falhado, ou uma resposta por guardar.
    pub fn esquecer(&self, aula: &str, tipo: Tipo) {
        self.0.estado().pedidos.retain(|p| !(p.aula == aula && p.tipo == tipo && p.fase != Fase::ACorrer));
        self.0.mudou.notify_all();
        (self.0.avisar)();
    }

    /// A pasta das aulas mudou: os falhados eram das da outra.
    pub fn esquecer_todos(&self) {
        self.0.estado().pedidos.retain(|p| p.fase == Fase::ACorrer);
        (self.0.avisar)();
    }

    /// Ao sair: manda parar tudo. Não espera.
    pub fn parar(&self) {
        let mut e = self.0.estado();
        e.a_fechar = true;
        e.pedidos.iter().for_each(|p| p.cancelado.store(true, SeqCst));
        drop(e);
        self.0.mudou.notify_all();
    }

    /// Depois de `parar`: espera que os processos do Claude tenham acabado.
    pub fn esperar(&self) {
        drop(self.0.mudou.wait_timeout_while(self.0.estado(), ESPERA_AO_PARAR, |e| e.threads > 0));
    }
}

impl Interior {
    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `false` se o pedido já lá não está.
    fn mudar(&self, id: u64, f: impl FnOnce(&mut Pedido)) -> bool {
        let ha = self.estado().pedidos.iter_mut().find(|p| p.id == id).map(f).is_some();
        self.mudou.notify_all();
        (self.avisar)();
        ha
    }

    fn tirar(&self, id: u64) {
        self.estado().pedidos.retain(|p| p.id != id);
        self.mudou.notify_all();
        (self.avisar)();
    }

    fn correr(&self, p: &Pedido) {
        let feito = catch_unwind(AssertUnwindSafe(|| self.pedir(p))).unwrap_or_else(|_| Err(Erro::Falha("Erro inesperado no Recap. Tenta de novo.".to_string())));
        match feito {
            Ok(feito) => self.guardar(p, &feito),
            Err(Erro::Cancelado) => self.tirar(p.id),
            Err(Erro::Falha(m)) => drop(self.mudar(p.id, |x| x.fase = Fase::Falhou(m))),
        }
    }

    /// O pedido ao Claude. Não escreve nada.
    fn pedir(&self, p: &Pedido) -> Result<Feito, Erro> {
        let falha = |m: String| Erro::Falha(m);
        let seguir = || if p.cancelado.load(SeqCst) { Err(Erro::Cancelado) } else { Ok(()) };
        let aberta = abrir(&self.servicos.biblioteca(), &p.pasta).map_err(|e| falha(e.to_string()))?;
        let transcricao = ler_transcricao(&p.pasta).map_err(|e| falha(e.to_string()))?;
        let transcricao = transcricao.ok_or_else(|| falha("Esta aula ainda não tem transcrição.".to_string()))?;
        let notas = match insistir(|| ler_texto(&p.pasta.join(APONTAMENTOS_MD))) {
            Ok(t) => Some(t.strip_prefix('\u{feff}').map(String::from).unwrap_or(t)),
            Err(ErroDisco::NaoExiste) => None,
            Err(e) => return Err(falha(format!("Não foi possível ler os apontamentos desta aula: {e}. Tenta outra vez daqui a pouco."))),
        };
        let opcoes = self.servicos.opcoes_geracao();
        let paginas = self.servicos.paginas_pdf();
        let notas = notas.as_deref();
        // O que está na pasta tem de se ler antes de gastar um pedido: depois também não se podia guardar a resposta.
        let mut lidas = Vec::new();
        let (sistema, conteudo, esforco) = match &p.pergunta {
            Some(pergunta) => {
                let anteriores = insistir(|| ler_perguntas(&p.pasta))
                    .map_err(|e| falha(format!("As perguntas anteriores ainda não se conseguem ler (talvez a chegar da nuvem). Tenta outra vez daqui a pouco. ({e})")))?;
                let anexos = estudo::anexos_anteriores(&p.pasta, &anteriores);
                let contexto = ContextoAula::carregar_com_anexos(&aberta.aula, &aberta.cadeira, transcricao, paginas, &anexos);
                let outras = estudo::outras_aulas(&aberta.aula, &aberta.cadeira);
                let blocos = blocos_pergunta(&contexto, pergunta, p.citacao.as_ref(), &anteriores, notas, outras.as_deref());
                lidas = anteriores;
                (SISTEMA_PERGUNTAS, blocos, Esforco::Medium)
            }
            None => {
                ler_exercicios(&p.pasta).map_err(|e| falha(format!("Os exercícios que já há não se conseguem ler: {e}. Tenta outra vez daqui a pouco.")))?;
                let contexto = ContextoAula::carregar(&aberta.aula, &aberta.cadeira, transcricao, paginas);
                (SISTEMA_EXERCICIOS, blocos_exercicios(&contexto, notas), opcoes.esforco)
            }
        };
        seguir()?;
        let sistema = aplicar(sistema, aberta.idioma(), &aberta.preferencias.definicoes.contexto_curso, aberta.lingua());
        let pedido = PedidoClaude { sistema, conteudo, modelo: opcoes.modelo, esforco, max_tokens: MAX_TOKENS };
        let ao_receber = |e: Evento| match e {
            Evento::Texto(t) => drop(self.mudar(p.id, |x| x.texto.push_str(&t))),
            Evento::Recomecar => drop(self.mudar(p.id, |x| x.texto.clear())),
            Evento::Repetir { .. } => {}
        };
        let claude = self.servicos.claude()?;
        let resposta = claude.gerar(&pedido, &ao_receber, &p.cancelado)?;
        let texto = resposta.texto.trim().to_string();
        if texto.is_empty() {
            return Err(ErroClaude::RespostaVazia.into());
        }
        self.mudar(p.id, |x| x.texto.clone_from(&texto));
        Ok(match &p.pergunta {
            Some(pergunta) => Feito::Resposta(Box::new(nova_pergunta(pergunta, &texto, p.citacao.clone())), lidas),
            None => Feito::Exercicios(texto),
        })
    }

    /// Guarda até conseguir, até a pessoa desistir dela ou até a app fechar (que já perguntou).
    fn guardar(&self, p: &Pedido, feito: &Feito) {
        loop {
            let guardado = match feito {
                Feito::Resposta(r, lidas) => juntar_pergunta_a(&p.pasta, (**r).clone(), lidas),
                Feito::Exercicios(t) => guardar_exercicios(&p.pasta, t),
            };
            let e = match guardado {
                Ok(()) => {
                    p.guardado.store(true, SeqCst);
                    [PERGUNTAS_JSON, estudo::EXERCICIOS_MD, estudo::EXERCICIOS_ANTERIOR_MD].iter().for_each(|f| (self.escreveu)(&p.pasta.join(f)));
                    return self.tirar(p.id);
                }
                Err(e) => e,
            };
            let (feita, pedir) = match p.tipo {
                Tipo::Pergunta => ("A resposta está feita, mas não ficou guardada", "a"),
                Tipo::Exercicios => ("Os exercícios estão feitos, mas não ficaram guardados", "os"),
            };
            let fase = Fase::PorGuardar(format!("{feita}: {e}. O Recap continua a tentar, sem {pedir} voltar a pedir ao Claude."));
            if !self.mudar(p.id, |x| (x.fase, x.guardar_ja) = (fase, false)) {
                return;
            }
            let quieto = |e: &mut Estado| !e.a_fechar && e.pedidos.iter().any(|x| x.id == p.id && !x.guardar_ja);
            let e = self.mudou.wait_timeout_while(self.estado(), VOLTAR_A_GUARDAR, quieto).unwrap_or_else(PoisonError::into_inner).0;
            if e.a_fechar || e.pedidos.iter().all(|x| x.id != p.id) {
                return;
            }
        }
    }
}
