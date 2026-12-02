//! A vigia da pasta das aulas: o que chega da nuvem, ou se muda noutro programa, aparece sem carregar em F5.
//!
//! As mudanças juntam-se durante um momento e saem num só aviso. Não contam os ficheiros temporários, a aula que a fila
//! está a fazer (relê-se quando acaba) nem o que a app acabou de escrever. Se a vigia falhar (uma pasta de rede, um disco
//! que saiu), só se perde isto, e volta-se a tentar sozinha: tudo o resto continua, e o F5 também.

use notify::event::{EventKind, ModifyKind};
use notify::{Event, RecursiveMode, Watcher};
use nucleo::biblioteca::{chave_do_caminho, mesmo_caminho};
use nucleo::disco::{assinatura, caminho_fs, e_pasta, listar};
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// Depois da última mudança, quanto se espera por mais.
const SOSSEGO: Duration = Duration::from_millis(400);
/// Com mudanças sem parar (a nuvem a trazer um curso inteiro), avisa-se pelo menos com este intervalo.
const MAXIMO: Duration = Duration::from_secs(3);
/// Sem conseguir vigiar (a pasta não existe, o disco saiu), tenta-se com este intervalo.
const TENTAR: Duration = Duration::from_secs(2);
const TENTAR_MAXIMO: Duration = Duration::from_secs(60);
/// Uma vigia que se perde antes disto não é para insistir depressa.
const DUROU_POUCO: Duration = Duration::from_secs(30);
/// Quanto se espera por uma pasta a pôr-se sob vigia, antes de a ler na mesma.
const RESPONDER: Duration = Duration::from_millis(500);
/// Escritas próprias que se lembram. Passando disto, esquecem-se: o pior que acontece é reler a pasta uma vez a mais.
const MAXIMO_PROPRIAS: usize = 5000;

/// Um ficheiro que não é de ninguém ver: escondido (os temporários do núcleo começam por ponto) ou de trabalho.
pub fn e_temporario(raiz: &Path, caminho: &Path) -> bool {
    let Ok(dentro) = caminho.strip_prefix(raiz) else { return false };
    dentro.components().any(|c| {
        let nome = c.as_os_str().to_string_lossy().to_lowercase();
        nome.starts_with('.')
            || nome.starts_with('~')
            || [".tmp", ".temp", ".partial", ".crdownload"].iter().any(|f| nome.ends_with(f))
            || nome == "desktop.ini"
            || nome == "thumbs.db"
    })
}

/// O que a app escreveu, com a data e o tamanho com que ficou. Enquanto estiver igual, uma mudança ali é a nossa.
#[derive(Default)]
pub struct Proprias(Mutex<HashMap<String, Option<(SystemTime, u64)>>>);

impl Proprias {
    /// Regista um ficheiro, ou uma pasta e o que lá está (até às pastas de imagens de uma aula).
    pub fn registar(&self, caminho: &Path) {
        let mut novas = Vec::new();
        fn juntar(p: &Path, fundo: u8, novas: &mut Vec<(String, Option<(SystemTime, u64)>)>) {
            if !e_pasta(p) {
                novas.push((chave_do_caminho(p), assinatura(p)));
                return;
            }
            // De uma pasta conta só ser ela: a data muda sempre que se mexe lá dentro.
            novas.push((chave_do_caminho(p), None));
            if fundo > 0 {
                listar(p).unwrap_or_default().iter().for_each(|e| juntar(&e.caminho, fundo - 1, novas));
            }
        }
        juntar(caminho, 2, &mut novas);
        let mut m = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if m.len() + novas.len() > MAXIMO_PROPRIAS {
            m.clear();
        }
        m.extend(novas);
    }

    /// Só a própria pasta, sem o que lá está (uma cadeira acabada de criar).
    pub fn registar_pasta(&self, pasta: &Path) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(chave_do_caminho(pasta), None);
    }

    pub fn e_nossa(&self, caminho: &Path) -> bool {
        let guardada = self.0.lock().unwrap_or_else(PoisonError::into_inner).get(&chave_do_caminho(caminho)).copied();
        match guardada {
            Some(None) => e_pasta(caminho),
            Some(assinada) => assinatura(caminho) == assinada,
            None => false,
        }
    }
}

enum Sinal {
    Mudou(PathBuf),
    /// O sistema perdeu a conta às mudanças: pode ter sido qualquer coisa.
    Tudo,
    /// Esta vigia (o número dela) já não vê nada: deu erro, ou a pasta saiu de onde estava.
    Perdida(u64),
    /// Passar a vigiar esta pasta, e responder se ficou.
    Vigiar(PathBuf, Sender<bool>),
    /// A `Vigia` largou-se: a thread acaba. (O canal não se fecha sozinho: os ouvidos do sistema também têm a ponta dele.)
    Acabar,
    /// Largar a de agora; a próxima vez que se pedir põe-se outra.
    Refazer,
}

/// Quem recebe o que o sistema conta de uma vigia.
#[derive(Clone)]
pub struct Ouvido {
    sinais: Sender<Sinal>,
    raiz: String,
    numero: u64,
}

impl Ouvido {
    pub fn receber(&self, e: notify::Result<Event>) {
        let mandar = |s| drop(self.sinais.send(s));
        match e {
            // Depois de um erro o `notify` deixa de vigiar sem dizer mais nada.
            Err(_) => mandar(Sinal::Perdida(self.numero)),
            Ok(e) if e.need_rescan() => mandar(Sinal::Tudo),
            Ok(e) => {
                let saiu = matches!(e.kind, EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)));
                if saiu && e.paths.iter().any(|p| chave_do_caminho(p) == self.raiz) {
                    return mandar(Sinal::Perdida(self.numero));
                }
                let dentro = |p: &PathBuf| dentro_de(&chave_do_caminho(p), &self.raiz);
                caminhos_que_contam(e).into_iter().filter(dentro).for_each(|p| mandar(Sinal::Mudou(p)));
            }
        }
    }
}

/// O caminho está dentro da pasta (não é a própria). As duas são chaves de `chave_do_caminho`.
pub fn dentro_de(caminho: &str, pasta: &str) -> bool {
    caminho.strip_prefix(pasta).is_some_and(|resto| resto.starts_with('/'))
}

/// Põe uma vigia numa pasta e devolve-a (vigia enquanto existir), ou `None` se não conseguiu.
pub type Armar = Box<dyn Fn(&Path, Ouvido) -> Option<Box<dyn Any>> + Send>;

/// A do sistema.
pub fn vigiar_a_serio() -> Armar {
    Box::new(|raiz, ouvido| {
        if !e_pasta(raiz) {
            return None;
        }
        let mut vigia = notify::recommended_watcher(move |e| ouvido.receber(e)).ok()?;
        vigia.watch(raiz, RecursiveMode::Recursive).ok()?;
        // O Windows não diz que a própria pasta mudou de nome; di-lo a de cima. Sem ela, só se perde isso.
        if let Some(pai) = raiz.parent() {
            let _ = vigia.watch(pai, RecursiveMode::NonRecursive);
        }
        Some(Box::new(vigia))
    })
}

type DaFila = Box<dyn Fn(&Path) -> bool + Send>;

/// Tudo o que toca no disco, ou pode esperar por ele, corre na thread da vigia: quem a usa só lhe manda recados.
pub struct Vigia {
    proprias: Arc<Proprias>,
    sinais: Sender<Sinal>,
}

impl Vigia {
    /// `da_fila` diz se um caminho é da aula que a fila está a fazer. Os dois últimos correm na thread da vigia.
    pub fn nova(armar: Armar, proprias: Arc<Proprias>, da_fila: DaFila, mudou: Box<dyn Fn() + Send>) -> Vigia {
        let (sinais, recebidos) = channel();
        let (para_ouvir, p) = (sinais.clone(), proprias.clone());
        // Sem thread não há avisos; a app continua.
        let _ = std::thread::Builder::new().name("recap-vigia".into()).spawn(move || {
            Vigilante { armar, sinais: para_ouvir, proprias: p, da_fila, mudou, quer: None, vigia: None, numero: 0, posta_em: Instant::now(), espera: TENTAR, proxima: Instant::now() }.trabalhar(recebidos)
        });
        Vigia { proprias, sinais }
    }

    pub fn proprias(&self) -> &Proprias {
        &self.proprias
    }

    /// Passa a vigiar esta pasta (se já a vigia, não faz nada) e diz se ficou. Espera só um instante: se a pasta demorar a
    /// responder, ou ainda não existir, a vigia continua a tentar por trás e avisa quando a conseguir pôr.
    pub fn vigiar(&self, raiz: &Path) -> bool {
        let (resposta, espera) = channel();
        let _ = self.sinais.send(Sinal::Vigiar(raiz.to_path_buf(), resposta));
        espera.recv_timeout(RESPONDER).unwrap_or(false)
    }

    /// Para o F5: a próxima vez que se pedir, põe-se uma vigia nova, sem esperar pela altura de voltar a tentar.
    pub fn refazer(&self) {
        let _ = self.sinais.send(Sinal::Refazer);
    }
}

impl Drop for Vigia {
    fn drop(&mut self) {
        let _ = self.sinais.send(Sinal::Acabar);
    }
}

/// Ler não é mudar, e uma pasta "mudada" é só o eco de outra coisa lá dentro, que traz o seu próprio aviso.
fn caminhos_que_contam(e: Event) -> Vec<PathBuf> {
    match e.kind {
        EventKind::Access(_) => Vec::new(),
        EventKind::Modify(ModifyKind::Any | ModifyKind::Data(_) | ModifyKind::Metadata(_)) => {
            e.paths.into_iter().filter(|p| !caminho_fs(p).is_dir()).collect()
        }
        _ => e.paths,
    }
}

struct Vigilante {
    armar: Armar,
    sinais: Sender<Sinal>,
    proprias: Arc<Proprias>,
    da_fila: DaFila,
    mudou: Box<dyn Fn() + Send>,
    /// A pasta que se quer vigiar.
    quer: Option<PathBuf>,
    /// A vigia dela, se está posta. Quando falta, vai-se tentando.
    vigia: Option<Box<dyn Any>>,
    numero: u64,
    posta_em: Instant,
    /// Entre tentativas. Cresce se a vigia se perder logo a seguir a pôr-se.
    espera: Duration,
    /// Antes disto não se volta a tentar, peça quem pedir: a página relê a cada aviso, e reler pede a vigia outra vez.
    proxima: Instant,
}

impl Vigilante {
    fn trabalhar(mut self, recebidos: Receiver<Sinal>) {
        loop {
            // Sem nada a perder nem a recuperar, dorme.
            let primeiro = if self.quer.is_some() && self.vigia.is_none() {
                match recebidos.recv_timeout(self.proxima.saturating_duration_since(Instant::now())) {
                    Ok(s) => s,
                    Err(RecvTimeoutError::Timeout) => {
                        if self.por() {
                            (self.mudou)();
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                let Ok(s) = recebidos.recv() else { return };
                s
            };
            if matches!(primeiro, Sinal::Acabar) {
                return;
            }
            let inicio = Instant::now();
            let mut mudados = HashSet::new();
            let mut conta = self.tratar(primeiro, &mut mudados);
            // Um recado sem mudanças não tem por que esperar por mais.
            while (conta || !mudados.is_empty()) && inicio.elapsed() < MAXIMO {
                match recebidos.recv_timeout(SOSSEGO) {
                    Ok(Sinal::Acabar) => return,
                    Ok(s) => conta |= self.tratar(s, &mut mudados),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            let raiz = self.quer.clone().unwrap_or_default();
            let interessa = |p: &PathBuf| !e_temporario(&raiz, p) && !self.proprias.e_nossa(p) && !(self.da_fila)(p);
            if conta || mudados.iter().any(interessa) {
                (self.mudou)();
            }
        }
    }

    /// `true` se só por si já é para avisar.
    fn tratar(&mut self, s: Sinal, mudados: &mut HashSet<PathBuf>) -> bool {
        match s {
            Sinal::Mudou(p) => {
                mudados.insert(p);
                false
            }
            Sinal::Tudo => true,
            Sinal::Perdida(n) if n == self.numero && self.vigia.is_some() => {
                self.vigia = None;
                self.espera = if self.posta_em.elapsed() < DUROU_POUCO { (self.espera * 2).min(TENTAR_MAXIMO) } else { TENTAR };
                self.proxima = Instant::now() + self.espera;
                true
            }
            Sinal::Perdida(_) | Sinal::Acabar => false,
            Sinal::Vigiar(raiz, resposta) => {
                let a_mesma = self.quer.as_ref().is_some_and(|q| mesmo_caminho(q, &raiz));
                let ja = a_mesma && self.vigia.is_some();
                if !a_mesma {
                    self.quer = Some(raiz);
                    self.espera = TENTAR;
                    self.proxima = Instant::now();
                }
                let posta = ja || (Instant::now() >= self.proxima && self.por());
                // Quem pediu já se cansou de esperar e leu a pasta sem vigia: o que mudou entretanto, só relendo.
                resposta.send(posta).is_err() && posta && !ja
            }
            Sinal::Refazer => {
                self.vigia = None;
                self.espera = TENTAR;
                self.proxima = Instant::now();
                false
            }
        }
    }

    fn por(&mut self) -> bool {
        // A antiga sai primeiro: no Windows, enquanto ela tiver a pasta aberta, uma apagada não se volta a criar.
        self.vigia = None;
        let Some(raiz) = &self.quer else { return false };
        self.numero += 1;
        let ouvido = Ouvido { sinais: self.sinais.clone(), raiz: chave_do_caminho(raiz), numero: self.numero };
        self.vigia = (self.armar)(raiz, ouvido);
        self.posta_em = Instant::now();
        self.proxima = self.posta_em + self.espera;
        self.vigia.is_some()
    }
}
