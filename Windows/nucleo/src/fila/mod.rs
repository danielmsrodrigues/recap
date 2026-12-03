//! A fila (`ProcessingQueue` e `PipelineRunner`): um trabalho de cada vez, pela ordem em que entraram, numa thread só
//! dela. O que falta fazer vive no `fila.json`, para a app se poder fechar a meio.
//!
//! - Falhar é de cada trabalho; a exceção é o Claude deixar de estar disponível (sem sessão, no limite), que põe os
//!   apontamentos dos seguintes à espera com uma só mensagem (`pausa`) enquanto as transcrições continuam.
//! - O motor do Whisper fica aberto entre trabalhos e fecha `ESPERA_ATE_LIBERTAR` depois de a fila esvaziar.
//! - Trincos: `estado` nunca se segura durante trabalho nem acesso ao disco, por isso ver a fila não espera por nada;
//!   `gravador` põe as gravações do `fila.json` por ordem e tranca-se sempre antes do `estado`.

mod corrida;
mod guardada;
mod job;

pub use corrida::aviso_de_leitura_curta;
pub use job::{EstadoJob, Etapa, EtapaVista, Fase, Job, JobVista};

use crate::biblioteca::mesmo_caminho;
use crate::disco::falta;
use crate::servicos::Servicos;
use corrida::{Corrida, Erro, Fim, MotorAberto};
use guardada::Guardada;
use job::{PorGuardar, Trabalho};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use uuid::Uuid;

/// Quanto tempo o modelo fica em memória depois do último trabalho: voltar a carregá-lo custa 5–20 s.
pub const ESPERA_ATE_LIBERTAR: Duration = Duration::from_secs(300);
/// Entre dois avisos à interface por causa do texto a chegar ou do progresso.
const ENTRE_AVISOS: Duration = Duration::from_millis(100);
/// Quanto se espera, ao fechar, que o trabalho em curso pare.
const ESPERA_AO_FECHAR: Duration = Duration::from_secs(5);

type AoMudar = Box<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Estado {
    jobs: Vec<Trabalho>,
    /// Porque é que os apontamentos estão à espera.
    pausa: Option<String>,
    avisos: Vec<String>,
    /// O `fila.json` já foi lido: antes disso não se grava, para não apagar o que lá está.
    recuperada: bool,
    /// O `fila.json` tem tudo o que devia ter (ver `guardar`).
    gravada: bool,
    a_fechar: bool,
    /// Sobe a cada pedido para a thread da fila voltar a ver o que há para fazer.
    sinais: u64,
    ultimo_aviso: Option<Duration>,
}

#[derive(Default)]
struct Gravador {
    /// O que está no ficheiro, para não o gravar igual.
    ultima: Option<Guardada>,
    /// Há um `fila.json` que não se leu nem se conseguiu pôr de lado: enquanto lá estiver, não se grava.
    por_afastar: bool,
}

struct Interior {
    servicos: Arc<dyn Servicos>,
    ficheiro: PathBuf,
    ao_mudar: AoMudar,
    estado: Mutex<Estado>,
    sinal: Condvar,
    gravador: Mutex<Gravador>,
}

impl Interior {
    fn estado(&self) -> MutexGuard<'_, Estado> {
        // Um pânico com o trinco na mão não estraga a lista: as mudanças são pequenas e inteiras.
        self.estado.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn gravador(&self) -> MutexGuard<'_, Gravador> {
        self.gravador.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Avisa a interface. Corre sem trincos: quem recebe pode pedir logo o estado.
    fn notificar(&self) {
        let agora = self.servicos.agora();
        self.estado().ultimo_aviso = Some(agora);
        // Um pânico da interface não pode levar a thread da fila com ele.
        let _ = catch_unwind(AssertUnwindSafe(|| (self.ao_mudar)()));
    }

    fn notificar_sem_pressa(&self) {
        let agora = self.servicos.agora();
        if self.estado().ultimo_aviso.is_none_or(|u| agora.saturating_sub(u) >= ENTRE_AVISOS) {
            self.notificar();
        }
    }

    fn acordar(&self) {
        self.estado().sinais += 1;
        self.sinal.notify_all();
    }

    // MARK: fila.json

    /// Grava os trabalhos por acabar. Se não conseguir, a fila continua em memória e fica um aviso.
    fn guardar(&self) {
        let mut g = self.gravador();
        let gravada = self.gravar_com(&mut g);
        self.estado().gravada = gravada;
    }

    fn gravar_com(&self, g: &mut Gravador) -> bool {
        let guardada = {
            let e = self.estado();
            if !e.recuperada {
                return false;
            }
            Guardada::de(&e.jobs, e.a_fechar)
        };
        if g.ultima.as_ref() == Some(&guardada) {
            return true;
        }
        if g.por_afastar {
            // Se entretanto alguém o apagou ou o tirou dali, já não há nada a proteger.
            if !falta(&self.ficheiro) && guardada::por_de_lado(&self.ficheiro).is_err() {
                return false;
            }
            g.por_afastar = false;
        }
        match guardada.gravar(&self.ficheiro) {
            Ok(()) => {
                g.ultima = Some(guardada);
                true
            }
            Err(e) => {
                self.avisar(format!("Não foi possível guardar a fila: se o Recap se fechar, os trabalhos por acabar perdem-se. ({e})"));
                false
            }
        }
    }

    fn avisar(&self, aviso: String) {
        let mut e = self.estado();
        if !e.avisos.contains(&aviso) {
            e.avisos.push(aviso);
        }
    }

    fn recuperar(&self) -> Vec<String> {
        if self.estado().recuperada {
            return Vec::new();
        }
        // Antes de trancar: os serviços nunca se chamam com trincos na mão.
        let raiz = self.servicos.biblioteca().raiz().to_path_buf();
        let mut g = self.gravador();
        if self.estado().recuperada {
            return Vec::new();
        }
        let (repostos, avisos) = match Guardada::ler(&self.ficheiro) {
            Ok(guardada) => {
                g.ultima = Some(guardada.clone());
                guardada.repor(&raiz)
            }
            Err(e) => {
                let aviso = match guardada::por_de_lado(&self.ficheiro) {
                    Ok(nome) => format!("Não se conseguiu ler a fila guardada ({e}). O ficheiro ficou em {nome} e a fila começou vazia."),
                    Err(_) => {
                        g.por_afastar = true;
                        format!("Não se conseguiu ler a fila guardada ({e}). A fila começou vazia e não se guarda enquanto esse ficheiro lá estiver: {}", self.ficheiro.display())
                    }
                };
                (Vec::new(), vec![aviso])
            }
        };
        let mut e = self.estado();
        e.recuperada = true;
        e.jobs = repostos;
        e.avisos.extend(avisos.iter().cloned());
        avisos
    }

    // MARK: A thread da fila

    /// Tira o próximo da espera e põe-no a correr.
    fn comecar_proximo(&self) -> Option<Corrida<'_>> {
        let mut e = self.estado();
        if e.a_fechar {
            return None;
        }
        let t = e.jobs.iter_mut().find(|t| t.estado == EstadoJob::EmEspera)?;
        t.reiniciar();
        t.estado = EstadoJob::ACorrer;
        Some(Corrida { interior: self, id: t.id, numero: t.corrida, job: t.job.clone(), cancelado: t.cancelado.clone() })
    }

    /// Corre trabalhos enquanto os houver e dorme quando não há. O motor vive aqui: só esta thread lhe toca.
    fn trabalhar(&self) {
        let mut motor: Option<MotorAberto> = None;
        let mut libertar_em: Option<Duration> = None;
        loop {
            let vistos = {
                let e = self.estado();
                if e.a_fechar {
                    return;
                }
                e.sinais
            };
            if let Some(corrida) = self.comecar_proximo() {
                libertar_em = None;
                self.correr(&corrida, &mut motor);
                continue;
            }
            let mut espera = None;
            if let Some(aberto) = &motor {
                let agora = self.servicos.agora();
                let limite = *libertar_em.get_or_insert(agora + ESPERA_ATE_LIBERTAR);
                if agora >= limite || self.servicos.modelo() != aberto.modelo {
                    motor = None;
                } else {
                    espera = Some(limite - agora);
                }
            }
            let e = self.estado();
            // Um sinal dado enquanto se decidia não se perde.
            if e.sinais == vistos && !e.a_fechar {
                match espera {
                    Some(d) => drop(self.sinal.wait_timeout(e, d)),
                    None => drop(self.sinal.wait(e)),
                }
            }
        }
    }

    fn correr(&self, corrida: &Corrida, motor: &mut Option<MotorAberto>) {
        // Antes de começar, no disco: se a app morrer a meio, sabe-se com qual foi.
        self.guardar();
        self.notificar();
        let resultado = catch_unwind(AssertUnwindSafe(|| {
            let _acordado = self.servicos.manter_acordado();
            corrida.executar(motor)
        }));
        let resultado = resultado.unwrap_or_else(|_| {
            *motor = None;
            Err(Erro::Falha("Erro inesperado no Recap ao tratar desta aula. Tenta de novo.".to_string()))
        });
        if motor.as_ref().is_some_and(|m| m.de_recurso || !m.motor.utilizavel()) {
            *motor = None;
        }
        self.terminar(corrida, resultado);
        self.guardar();
        self.notificar();
    }

    fn terminar(&self, corrida: &Corrida, resultado: Result<Fim, Erro>) {
        let mut guarda = self.estado();
        let e = &mut *guarda;
        // Repetido entretanto: o resultado desta corrida já não é dele. Cancelado, só conta se chegou a fazer tudo (o
        // cancelamento veio tarde, e os ficheiros já lá estão).
        let feito = matches!(resultado, Ok(Fim::Feito));
        let conta = |t: &Trabalho| t.estado == EstadoJob::ACorrer || (feito && t.estado == EstadoJob::Cancelado);
        let Some(t) = e.jobs.iter_mut().find(|t| t.id == corrida.id && t.corrida == corrida.numero && conta(t)) else {
            return;
        };
        t.quedas = 0;
        match resultado {
            Ok(Fim::Feito) => t.estado = EstadoJob::Concluido,
            Ok(Fim::Pausado) if e.pausa.is_some() => t.pausar(),
            Ok(Fim::Pausado) => t.estado = EstadoJob::EmEspera,
            // A app está a fechar: parou por isso, e volta à fila quando ela se abrir.
            Err(_) if e.a_fechar => {
                t.estado = EstadoJob::EmEspera;
                t.parar_etapas();
            }
            Err(Erro::Cancelado) => t.falhar("O trabalho parou a meio. Tenta de novo.".to_string()),
            Err(Erro::Falha(m) | Erro::FicaramOsDoMac(m)) => t.falhar(m),
            Err(Erro::MudaramEntretanto) => {
                // Já se disse: "Tentar de novo" é querer trocá-los.
                t.a_gerar_desde = None;
                t.falhar("Os apontamentos desta aula mudaram entretanto, e ficaram esses. Os que o Claude escreveu não se perderam: \"Tentar de novo\" põe-nos no lugar, sem os voltar a pedir, e os atuais ficam em apontamentos.anterior.md.".to_string());
            }
            Err(Erro::SemClaude(m)) => {
                e.pausa = Some(format!("{m} Os apontamentos das outras aulas esperam até tentares de novo; as transcrições continuam."));
                t.falhar(m);
            }
        }
    }
}

/// A fila de trabalhos. Largá-la para o trabalho em curso, que volta a correr da próxima vez.
pub struct Fila {
    interior: Arc<Interior>,
    /// Fecha-se quando a thread da fila acaba. (O `Mutex` é só para a `Fila` se poder partilhar entre threads.)
    acabou: Mutex<Receiver<()>>,
}

impl Fila {
    /// `ficheiro` é o `fila.json` (na app, `%LOCALAPPDATA%\Recap\fila.json`). `ao_mudar` corre em qualquer thread, muitas
    /// vezes por segundo, e deve só mandar a interface ver o `estado` outra vez. Pode usar a fila (nada está trancado),
    /// mas o que a muda volta a avisar. A seguir chama-se `recuperar`.
    pub fn nova(ficheiro: PathBuf, servicos: Arc<dyn Servicos>, ao_mudar: Box<dyn Fn() + Send + Sync>) -> Fila {
        let interior =
            Arc::new(Interior { servicos, ficheiro, ao_mudar, estado: Mutex::default(), sinal: Condvar::new(), gravador: Mutex::default() });
        let (vivo, acabou): (Sender<()>, _) = mpsc::channel();
        let dela = interior.clone();
        thread::Builder::new()
            .name("recap-fila".into())
            .spawn(move || {
                let _vivo = vivo;
                dela.trabalhar();
            })
            .expect("o sistema não deixou criar a thread da fila");
        Fila { interior, acabou: Mutex::new(acabou) }
    }

    /// Repõe os trabalhos que ficaram por acabar e põe-nos a andar: os que esperavam e os interrompidos, pela ordem em que
    /// estavam; os falhados só se mostram. Devolve o que se deve dizer ao utilizador (fica também em `avisos`).
    pub fn recuperar(&self) -> Vec<String> {
        let avisos = self.interior.recuperar();
        self.mudou();
        avisos
    }

    /// Junta um trabalho à fila. Uma aula só tem um ativo de cada vez: se já o tem, devolve-se esse; um acabado, falhado
    /// ou cancelado dá o lugar ao novo.
    pub fn juntar(&self, job: Job) -> Uuid {
        self.interior.recuperar();
        let id = {
            let mut e = self.interior.estado();
            let da_aula = |t: &Trabalho| mesmo_caminho(&t.job.pasta_aula, &job.pasta_aula);
            if let Some(t) = e.jobs.iter().find(|t| t.ativo() && da_aula(t)) {
                return t.id;
            }
            let mut novo = Trabalho::novo(Uuid::new_v4(), job.clone());
            // O trabalho feito que o anterior não conseguiu pôr no disco passa para este.
            for antigo in e.jobs.iter_mut().filter(|t| da_aula(t)) {
                if let Some(p) = antigo.por_gravar.take() {
                    novo.por_gravar = Some(p);
                    novo.avisos_transcricao = std::mem::take(&mut antigo.avisos_transcricao);
                }
                // Os apontamentos de um cancelado não: quem pede outra vez quer uns novos.
                if antigo.estado != EstadoJob::Cancelado {
                    novo.por_guardar = antigo.por_guardar.take().map(|p| PorGuardar { repetido: true, ..p }).or(novo.por_guardar);
                }
            }
            e.jobs.retain(|t| !da_aula(t));
            // Com a fila parada, é alguém a pedir agora: volta-se a tentar o Claude em vez de esperar por uma falha antiga.
            if !e.jobs.iter().any(Trabalho::ativo) {
                e.pausa = None;
            }
            let id = novo.id;
            e.jobs.push(novo);
            id
        };
        self.mudou();
        id
    }

    /// Cancela um trabalho à espera ou a correr. Volta logo: o motor ou o Claude acabam de parar por trás, e só depois
    /// começa o seguinte.
    pub fn cancelar(&self, id: Uuid) {
        self.com(id, |t| {
            if t.ativo() {
                t.cancelado.store(true, Ordering::SeqCst);
                t.cancelar();
            }
        });
    }

    /// Volta a pôr à espera um trabalho parado, no lugar onde estava. Se os apontamentos estavam à espera do Claude,
    /// retomam-se todos.
    pub fn repetir(&self, id: Uuid) {
        self.com(id, |t| {
            if !t.ativo() {
                let cancelado = t.estado == EstadoJob::Cancelado;
                t.reiniciar();
                t.quedas = 0;
                // Só quem cancelou e volta atrás está a pedir outros; nos restantes, é guardar os que já se pagaram.
                if cancelado {
                    t.por_guardar.iter_mut().for_each(|p| p.repetido = true);
                }
            }
        });
        if self.interior.estado().jobs.iter().any(|t| t.id == id && t.job.gerar_apontamentos) {
            self.retomar();
        }
    }

    /// O Claude voltou a estar disponível (iniciou-se a sessão, mudou-se a chave): os apontamentos à espera seguem.
    pub fn retomar(&self) {
        {
            let mut e = self.interior.estado();
            e.pausa = None;
            e.jobs.iter_mut().filter(|t| t.estado == EstadoJob::Pausado).for_each(|t| t.estado = EstadoJob::EmEspera);
        }
        self.mudou();
    }

    /// Tira da fila um trabalho parado (acabado, falhado ou cancelado).
    pub fn remover(&self, id: Uuid) {
        self.interior.estado().jobs.retain(|t| t.id != id || t.ativo());
        self.mudou();
    }

    /// Como está cada trabalho, pela ordem da fila. Nunca espera pelo que está a correr.
    pub fn estado(&self) -> Vec<JobVista> {
        let e = self.interior.estado();
        e.jobs.iter().map(|t| t.vista(e.gravada)).collect()
    }

    /// Porque é que há apontamentos à espera do Claude, se os há.
    pub fn pausa(&self) -> Option<String> {
        self.interior.estado().pausa.clone()
    }

    /// O que aconteceu à própria fila e o utilizador deve saber.
    pub fn avisos(&self) -> Vec<String> {
        self.interior.estado().avisos.clone()
    }

    pub fn esquecer_avisos(&self) {
        self.interior.estado().avisos.clear();
        self.interior.notificar();
    }

    /// Faz a fila parada ver outra vez o modelo escolhido e as horas (depois de mudar o modelo nas Definições, ou de o PC
    /// acordar).
    pub fn acordar(&self) {
        self.interior.acordar();
    }

    fn com(&self, id: Uuid, f: impl FnOnce(&mut Trabalho)) {
        if let Some(t) = self.interior.estado().jobs.iter_mut().find(|t| t.id == id) {
            f(t);
        }
        self.mudou();
    }

    fn mudou(&self) {
        self.interior.guardar();
        self.interior.acordar();
        self.interior.notificar();
    }
}

impl Drop for Fila {
    fn drop(&mut self) {
        {
            let mut e = self.interior.estado();
            e.a_fechar = true;
            e.jobs.iter().filter(|t| t.estado == EstadoJob::ACorrer).for_each(|t| t.cancelado.store(true, Ordering::SeqCst));
        }
        // Já: se o Windows matar a app enquanto se espera pela thread, não conta como uma queda.
        self.interior.guardar();
        self.interior.acordar();
        // O motor e o Claude param em menos disto; se algo ficar preso, a app fecha-se na mesma.
        let _ = self.acabou.get_mut().unwrap_or_else(PoisonError::into_inner).recv_timeout(ESPERA_AO_FECHAR);
    }
}
