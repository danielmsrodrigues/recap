//! Descarregar o modelo de transcrição, um de cada vez: "Preparar o Recap" e a fila podem querer o mesmo ao mesmo tempo
//! e escreviam os dois no mesmo ficheiro a meio. Quem chega depois espera pelo primeiro, a ver o progresso dele.

use nucleo::modelos_whisper::{apagar, descarregar, esta_descarregado, ja_transferido, ErroDescarga, ModeloWhisper};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;

const ESPERA: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quem {
    /// O botão de "Preparar o Recap".
    Utilizador,
    /// Um trabalho da fila que precisa do modelo.
    Fila,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmCurso {
    pub modelo: ModeloWhisper,
    pub quem: Quem,
    /// De 0 a 1.
    pub progresso: f32,
}

type Transferir = dyn Fn(ModeloWhisper, &Path, &dyn Fn(f32), &AtomicBool) -> Result<PathBuf, ErroDescarga> + Send + Sync;

#[derive(Default)]
struct Estado {
    em_curso: Option<EmCurso>,
    erro: Option<(ModeloWhisper, String)>,
    /// O pedido do utilizador, enquanto durar (a correr ou à espera da fila).
    pedido: Option<(ModeloWhisper, Arc<AtomicBool>)>,
}

pub struct Descargas {
    pasta: PathBuf,
    transferir: Box<Transferir>,
    a_vez: Mutex<()>,
    estado: Mutex<Estado>,
    ao_mudar: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Descargas {
    pub fn nova(pasta: PathBuf) -> Self {
        Self::com(pasta, Box::new(|m, p, progresso, cancelado| descarregar(m, p, progresso, cancelado)))
    }

    /// Com outra maneira de transferir (os testes não vão à rede).
    pub fn com(pasta: PathBuf, transferir: Box<Transferir>) -> Self {
        Descargas { pasta, transferir, a_vez: Mutex::new(()), estado: Mutex::default(), ao_mudar: Mutex::default() }
    }

    /// Chamado (na thread do download) quando o progresso ou o estado mudam.
    pub fn ao_mudar(&self, f: Arc<dyn Fn() + Send + Sync>) {
        *self.ao_mudar.lock().unwrap_or_else(PoisonError::into_inner) = Some(f);
    }

    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn mudou(&self) {
        let f = self.ao_mudar.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(f) = f {
            f();
        }
    }

    pub fn em_curso(&self) -> Option<EmCurso> {
        self.estado().em_curso
    }

    /// Porque é que falhou o último download pedido pelo utilizador, se foi o deste modelo.
    pub fn erro(&self, modelo: ModeloWhisper) -> Option<String> {
        self.estado().erro.as_ref().filter(|(m, _)| *m == modelo).map(|(_, e)| e.clone())
    }

    /// Há um pedido do utilizador por acabar, deste modelo.
    pub fn pedido(&self, modelo: ModeloWhisper) -> bool {
        self.estado().pedido.as_ref().is_some_and(|(m, _)| *m == modelo)
    }

    /// Apaga o modelo do disco. Falha se se está a descarregar algum.
    pub fn apagar(&self, modelo: ModeloWhisper) -> Result<(), String> {
        let _a_vez = match self.a_vez.try_lock() {
            Ok(g) => g,
            Err(TryLockError::Poisoned(g)) => g.into_inner(),
            Err(TryLockError::WouldBlock) => return Err("há um modelo a ser descarregado".into()),
        };
        apagar(modelo, &self.pasta).map_err(|e| e.to_string())?;
        self.estado().erro = None;
        Ok(())
    }

    pub fn pasta(&self) -> &Path {
        &self.pasta
    }

    pub fn esta_descarregado(&self, modelo: ModeloWhisper) -> bool {
        esta_descarregado(modelo, &self.pasta)
    }

    /// Os bytes que já vieram numa transferência que ficou a meio.
    pub fn ja_transferido(&self, modelo: ModeloWhisper) -> u64 {
        ja_transferido(modelo, &self.pasta)
    }

    /// O ficheiro do modelo, descarregado se faltar. Bloqueia; com `cancelado` desiste, mesmo à espera de outro.
    pub fn obter(&self, modelo: ModeloWhisper, quem: Quem, progresso: &dyn Fn(f32), cancelado: &AtomicBool) -> Result<PathBuf, ErroDescarga> {
        let _a_vez = loop {
            match self.a_vez.try_lock() {
                Ok(g) => break g,
                Err(TryLockError::Poisoned(g)) => break g.into_inner(),
                Err(TryLockError::WouldBlock) => {
                    if cancelado.load(SeqCst) {
                        return Err(ErroDescarga::Cancelado);
                    }
                    if let Some(c) = self.em_curso().filter(|c| c.modelo == modelo) {
                        progresso(c.progresso);
                    }
                    std::thread::sleep(ESPERA);
                }
            }
        };
        if self.esta_descarregado(modelo) {
            return Ok(nucleo::modelos_whisper::caminho(modelo, &self.pasta));
        }
        // Larga-se aconteça o que acontecer, para não ficar "a descarregar" para sempre.
        struct Fim<'a>(&'a Descargas);
        impl Drop for Fim<'_> {
            fn drop(&mut self) {
                self.0.estado().em_curso = None;
                self.0.mudou();
            }
        }
        self.estado().em_curso = Some(EmCurso { modelo, quem, progresso: 0.0 });
        let _fim = Fim(self);
        self.mudou();
        (self.transferir)(
            modelo,
            &self.pasta,
            &|p| {
                // Meio ponto de cada vez: é o que se vê na barra.
                let avancou = {
                    let mut e = self.estado();
                    e.em_curso.as_mut().is_some_and(|c| {
                        let sim = (p - c.progresso).abs() >= 0.005;
                        if sim {
                            c.progresso = p;
                        }
                        sim
                    })
                };
                if avancou {
                    self.mudou();
                }
                progresso(p);
            },
            cancelado,
        )
    }

    /// Começa a descarregar numa thread e volta logo. Com um pedido já a decorrer, não faz nada.
    pub fn comecar(self: &Arc<Self>, modelo: ModeloWhisper, ao_acabar: impl FnOnce(ModeloWhisper) + Send + 'static) {
        let cancelado = Arc::new(AtomicBool::new(false));
        {
            let mut e = self.estado();
            if e.pedido.is_some() {
                return;
            }
            e.pedido = Some((modelo, cancelado.clone()));
            e.erro = None;
        }
        self.mudou();
        let eu = self.clone();
        let acabar = move |eu: &Descargas, r: Result<PathBuf, ErroDescarga>| {
            let feito = r.is_ok();
            {
                let mut e = eu.estado();
                e.pedido = None;
                e.erro = r.err().filter(|e| *e != ErroDescarga::Cancelado).map(|e| (modelo, e.to_string()));
            }
            if feito {
                ao_acabar(modelo);
            }
            eu.mudou();
        };
        let criada = std::thread::Builder::new().name("recap-modelo".into()).spawn(move || {
            let r = eu.obter(modelo, Quem::Utilizador, &|_| {}, &cancelado);
            acabar(&eu, r);
        });
        if let Err(e) = criada {
            let mut estado = self.estado();
            estado.pedido = None;
            estado.erro = Some((modelo, format!("Não foi possível começar a transferência: {e}")));
        }
    }

    /// Para o pedido do utilizador; o que já veio fica guardado e retoma-se. O da fila cancela-se na fila.
    pub fn cancelar(&self) {
        if let Some((_, c)) = &self.estado().pedido {
            c.store(true, SeqCst);
        }
    }
}
