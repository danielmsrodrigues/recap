//! Os serviços da fila, sem vídeos, motores, rede nem tempo a passar: o teste diz o que cada um faz e vê o que lhes
//! pediram. Espera-se sempre por condições, nunca por tempo.

use super::claude_fingido::ClaudeFingido;
use nucleo::claude::{Claude, ErroClaude};
use nucleo::geracao::OpcoesGeracao;
use nucleo::modelos::Segmento;
use nucleo::modelos_whisper::{ErroDescarga, ModeloWhisper};
use nucleo::motor::{ErroMotor, Reconhecedor};
use nucleo::servicos::{Motor, Servicos};
use nucleo::slides::PaginasPdf;
use nucleo::transcricao::{ErroAudio, FonteAudio, TAXA};
use nucleo::Biblioteca;
use std::any::Any;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Espera que a condição se cumpra, com um limite muito acima do que alguma vez demora.
pub fn ate(o_que: &str, condicao: impl Fn() -> bool) {
    let limite = Instant::now() + Duration::from_secs(60);
    while !condicao() {
        assert!(Instant::now() < limite, "nunca aconteceu: {o_que}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Prende quem lá passa até o teste o abrir (ou o trabalho ser cancelado).
#[derive(Default)]
pub struct Portao {
    aberto: Mutex<bool>,
    sinal: Condvar,
    chegadas: AtomicUsize,
}

impl Portao {
    pub fn abrir(&self) {
        *self.aberto.lock().unwrap() = true;
        self.sinal.notify_all();
    }
    /// `false` se foi cancelado enquanto esperava.
    pub fn passar(&self, cancelado: &AtomicBool) -> bool {
        self.chegadas.fetch_add(1, SeqCst);
        let mut aberto = self.aberto.lock().unwrap();
        while !*aberto {
            if cancelado.load(SeqCst) {
                return false;
            }
            aberto = self.sinal.wait_timeout(aberto, Duration::from_millis(5)).unwrap().0;
        }
        true
    }
    pub fn esperar_chegada(&self) {
        ate("alguém chegar ao portão", || self.chegadas.load(SeqCst) > 0);
    }
}

pub type Passo = Box<dyn Fn(&AtomicBool, &dyn Fn(f32)) -> Result<Vec<Segmento>, ErroMotor> + Send>;

pub fn seg(inicio: f64, fim: f64, texto: &str) -> Segmento {
    // Um orador que o motor não devia dar: a fila não o guarda.
    Segmento { inicio, fim, texto: texto.into(), orador: Some("professor".into()), extra: Default::default() }
}

#[derive(Default)]
pub struct Contas {
    /// Cada motor aberto: (ficheiro do modelo, só processador).
    pub abertos: Mutex<Vec<(String, bool)>>,
    pub vivos: AtomicUsize,
    /// Cada pedido ao motor: (língua, prompt).
    pub pedidos: Mutex<Vec<(String, String)>>,
    pub passos: Mutex<VecDeque<Passo>>,
    pub acordado: AtomicUsize,
    pub a_correr: AtomicUsize,
    pub mais_de_um: AtomicBool,
}

pub struct ServicosFingidos {
    pub raiz: Mutex<PathBuf>,
    pub contas: Arc<Contas>,
    pub claude: Arc<ClaudeFingido>,
    pub sem_claude: Mutex<Option<ErroClaude>>,
    /// Por nome do vídeo: a duração declarada e os segundos que há de facto, ou o erro ao abrir. Negativos =
    /// erro ao ler. Os outros têm 1 s.
    pub audios: Mutex<HashMap<String, Result<(f64, f64), ErroAudio>>>,
    pub audios_abertos: Mutex<Vec<String>>,
    pub modelo: Mutex<ModeloWhisper>,
    pub opcoes: Mutex<OpcoesGeracao>,
    pub descarga: Mutex<Option<ErroDescarga>>,
    /// Porque é que o motor abre no processador (`None` = há placa gráfica).
    pub sem_gpu: Mutex<Option<String>>,
    pub relogio: AtomicU64,
    /// Corre a meio de cada página de PDF que se desenha.
    pub a_desenhar: Mutex<Option<Box<dyn Fn() + Send>>>,
    /// Quantas vezes a fila viu as horas.
    pub horas_vistas: AtomicUsize,
}

impl ServicosFingidos {
    pub fn novos(raiz: &Path) -> Arc<ServicosFingidos> {
        Arc::new(ServicosFingidos {
            raiz: Mutex::new(raiz.to_path_buf()),
            contas: Arc::default(),
            claude: Arc::default(),
            sem_claude: Mutex::default(),
            audios: Mutex::default(),
            audios_abertos: Mutex::default(),
            modelo: Mutex::new(ModeloWhisper::TurboQ5),
            opcoes: Mutex::default(),
            descarga: Mutex::default(),
            sem_gpu: Mutex::default(),
            relogio: AtomicU64::new(0),
            a_desenhar: Mutex::default(),
            horas_vistas: AtomicUsize::new(0),
        })
    }
    pub fn passo(&self, p: impl Fn(&AtomicBool, &dyn Fn(f32)) -> Result<Vec<Segmento>, ErroMotor> + Send + 'static) {
        self.contas.passos.lock().unwrap().push_back(Box::new(p));
    }
    /// O próximo pedido ao motor fica preso até se abrir o portão.
    pub fn prender_o_motor(&self) -> Arc<Portao> {
        let portao = Arc::new(Portao::default());
        let p = portao.clone();
        self.passo(move |cancelado, _| if p.passar(cancelado) { Ok(vec![seg(0.0, 1.0, "Preso.")]) } else { Err(ErroMotor::Cancelado) });
        portao
    }
    pub fn avancar(&self, segundos: u64) {
        self.relogio.fetch_add(segundos * 1000, SeqCst);
    }
    pub fn motores_abertos(&self) -> Vec<(String, bool)> {
        self.contas.abertos.lock().unwrap().clone()
    }
    pub fn vivos(&self) -> usize {
        self.contas.vivos.load(SeqCst)
    }
    pub fn acordado(&self) -> usize {
        self.contas.acordado.load(SeqCst)
    }
}

struct Audio {
    declarada: f64,
    real: f64,
}

impl FonteAudio for Audio {
    fn duracao(&self) -> f64 {
        self.declarada
    }
    fn ler(&mut self, inicio: f64, duracao: f64) -> Result<Vec<f32>, ErroAudio> {
        if self.real < 0.0 {
            return Err(ErroAudio::NaoLido("estragado a meio".into()));
        }
        Ok(vec![0.1; ((self.real - inicio).clamp(0.0, duracao) * TAXA) as usize])
    }
}

struct MotorFingido {
    contas: Arc<Contas>,
    motivo_sem_gpu: Option<String>,
    morto: bool,
}

impl Drop for MotorFingido {
    fn drop(&mut self) {
        self.contas.vivos.fetch_sub(1, SeqCst);
    }
}

impl Reconhecedor for MotorFingido {
    fn transcrever(&mut self, _: &[f32], idioma: &str, prompt: &str, progresso: &dyn Fn(f32), cancelado: &AtomicBool) -> Result<Vec<Segmento>, ErroMotor> {
        if self.contas.a_correr.fetch_add(1, SeqCst) > 0 {
            self.contas.mais_de_um.store(true, SeqCst);
        }
        self.contas.pedidos.lock().unwrap().push((idioma.into(), prompt.into()));
        let passo = self.contas.passos.lock().unwrap().pop_front();
        let r = match passo {
            Some(p) => p(cancelado, progresso),
            None => Ok(vec![seg(0.0, 1.0, "La derivada.")]),
        };
        self.contas.a_correr.fetch_sub(1, SeqCst);
        self.morto = matches!(r, Err(ErroMotor::Cancelado | ErroMotor::Morreu { .. }));
        r
    }
}

impl Motor for MotorFingido {
    fn utilizavel(&self) -> bool {
        !self.morto
    }
    fn motivo_sem_gpu(&self) -> Option<&str> {
        self.motivo_sem_gpu.as_deref()
    }
}

struct Acordado(Arc<Contas>);

impl Drop for Acordado {
    fn drop(&mut self) {
        self.0.acordado.fetch_sub(1, SeqCst);
    }
}

impl PaginasPdf for ServicosFingidos {
    fn paginas(&self, _: &Path) -> Result<u32, String> {
        Ok(1)
    }
    fn imagem(&self, _: &Path, _: u32, _: u32) -> Result<Vec<u8>, String> {
        if let Some(f) = self.a_desenhar.lock().unwrap().as_ref() {
            f();
        }
        Ok(vec![1])
    }
}

impl Servicos for ServicosFingidos {
    fn biblioteca(&self) -> Biblioteca {
        Biblioteca::abrir(self.raiz.lock().unwrap().clone())
    }
    fn abrir_audio(&self, video: &Path) -> Result<Box<dyn FonteAudio>, ErroAudio> {
        let nome = video.file_name().unwrap().to_string_lossy().into_owned();
        self.audios_abertos.lock().unwrap().push(nome.clone());
        let (declarada, real) = self.audios.lock().unwrap().get(&nome).cloned().unwrap_or(Ok((1.0, 1.0)))?;
        Ok(Box::new(Audio { declarada, real }))
    }
    fn modelo(&self) -> ModeloWhisper {
        *self.modelo.lock().unwrap()
    }
    fn garantir_modelo(&self, modelo: ModeloWhisper, progresso: &dyn Fn(f32), _: &AtomicBool) -> Result<PathBuf, ErroDescarga> {
        if let Some(e) = self.descarga.lock().unwrap().take() {
            progresso(0.5);
            return Err(e);
        }
        Ok(PathBuf::from("modelos").join(modelo.ficheiro()))
    }
    fn abrir_motor(&self, modelo: &Path, so_processador: bool, _: Arc<AtomicBool>) -> Result<Box<dyn Motor>, ErroMotor> {
        self.contas.abertos.lock().unwrap().push((modelo.file_name().unwrap().to_string_lossy().into_owned(), so_processador));
        self.contas.vivos.fetch_add(1, SeqCst);
        let motivo_sem_gpu = if so_processador { Some("Foi pedido só o motor de processador.".into()) } else { self.sem_gpu.lock().unwrap().clone() };
        Ok(Box::new(MotorFingido { contas: self.contas.clone(), motivo_sem_gpu, morto: false }))
    }
    fn claude(&self) -> Result<Arc<dyn Claude>, ErroClaude> {
        match self.sem_claude.lock().unwrap().clone() {
            Some(e) => Err(e),
            None => Ok(self.claude.clone()),
        }
    }
    fn opcoes_geracao(&self) -> OpcoesGeracao {
        self.opcoes.lock().unwrap().clone()
    }
    fn paginas_pdf(&self) -> &dyn PaginasPdf {
        self
    }
    fn manter_acordado(&self) -> Box<dyn Any> {
        self.contas.acordado.fetch_add(1, SeqCst);
        Box::new(Acordado(self.contas.clone()))
    }
    fn agora(&self) -> Duration {
        // Primeiro as horas, depois a conta: quem vê a conta subir já pode mudar as horas.
        let agora = Duration::from_millis(self.relogio.load(SeqCst));
        self.horas_vistas.fetch_add(1, SeqCst);
        agora
    }
}
