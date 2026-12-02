//! A vigia da pasta das aulas: o que chega da nuvem, ou se muda noutro programa, aparece sem carregar em F5.
//!
//! As mudanças juntam-se durante um momento e saem num só aviso. Não contam os ficheiros temporários, a aula que a fila
//! está a fazer (relê-se quando acaba) nem o que a app acabou de escrever. Se a vigia falhar (uma pasta de rede, um disco
//! que saiu), só se perde isto: tudo o resto continua, e o F5 também.

use notify::event::{EventKind, ModifyKind};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use nucleo::disco::{assinatura, caminho_fs, e_pasta, listar};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// Depois da última mudança, quanto se espera por mais.
const SOSSEGO: Duration = Duration::from_millis(400);
/// Com mudanças sem parar (a nuvem a trazer um curso inteiro), avisa-se pelo menos com este intervalo.
const MAXIMO: Duration = Duration::from_secs(3);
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
pub struct Proprias(Mutex<HashMap<PathBuf, Option<(SystemTime, u64)>>>);

impl Proprias {
    /// Regista um ficheiro, ou uma pasta e o que lá está (até às pastas de imagens de uma aula).
    pub fn registar(&self, caminho: &Path) {
        let mut novas = Vec::new();
        fn juntar(p: &Path, fundo: u8, novas: &mut Vec<(PathBuf, Option<(SystemTime, u64)>)>) {
            if !e_pasta(p) {
                novas.push((p.to_path_buf(), assinatura(p)));
                return;
            }
            // De uma pasta conta só ser ela: a data muda sempre que se mexe lá dentro.
            novas.push((p.to_path_buf(), None));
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
        self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(pasta.to_path_buf(), None);
    }

    pub fn e_nossa(&self, caminho: &Path) -> bool {
        let guardada = self.0.lock().unwrap_or_else(PoisonError::into_inner).get(caminho).copied();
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
}

pub struct Vigia {
    proprias: Arc<Proprias>,
    sinais: Sender<Sinal>,
    atual: Mutex<Option<(PathBuf, RecommendedWatcher)>>,
    raiz: Arc<Mutex<PathBuf>>,
}

type DaFila = Box<dyn Fn(&Path) -> bool + Send>;

impl Vigia {
    /// `da_fila` diz se um caminho é da aula que a fila está a fazer. `mudou` corre na thread da vigia.
    pub fn nova(proprias: Arc<Proprias>, da_fila: DaFila, mudou: Box<dyn Fn() + Send>) -> Vigia {
        let (sinais, recebidos) = channel();
        let raiz: Arc<Mutex<PathBuf>> = Arc::default();
        let (r, p) = (raiz.clone(), proprias.clone());
        // Sem thread não há avisos; a app continua.
        let _ = std::thread::Builder::new().name("recap-vigia".into()).spawn(move || juntar_e_avisar(recebidos, &r, &p, &da_fila, &mudou));
        Vigia { proprias, sinais, atual: Mutex::default(), raiz }
    }

    pub fn proprias(&self) -> &Proprias {
        &self.proprias
    }

    /// Passa a vigiar esta pasta (se já a vigia, não faz nada). `false` se não conseguiu; volta-se a tentar na próxima
    /// leitura da pasta.
    pub fn vigiar(&self, raiz: &Path) -> bool {
        let mut atual = self.atual.lock().unwrap_or_else(PoisonError::into_inner);
        if !e_pasta(raiz) {
            *atual = None;
            return false;
        }
        if atual.as_ref().is_some_and(|(r, _)| r == raiz) {
            return true;
        }
        *atual = None;
        let sinais = self.sinais.clone();
        let vigia = notify::recommended_watcher(move |e: notify::Result<Event>| {
            match e {
                Ok(e) if e.need_rescan() => drop(sinais.send(Sinal::Tudo)),
                Ok(e) => caminhos_que_contam(e).into_iter().for_each(|p| drop(sinais.send(Sinal::Mudou(p)))),
                Err(_) => drop(sinais.send(Sinal::Tudo)),
            };
        });
        let Ok(mut vigia) = vigia else { return false };
        *self.raiz.lock().unwrap_or_else(PoisonError::into_inner) = raiz.to_path_buf();
        if vigia.watch(raiz, RecursiveMode::Recursive).is_err() {
            return false;
        }
        *atual = Some((raiz.to_path_buf(), vigia));
        true
    }

    /// Larga a vigia, para a próxima leitura a voltar a pôr (o F5, depois de um disco sair e voltar).
    pub fn largar(&self) {
        *self.atual.lock().unwrap_or_else(PoisonError::into_inner) = None;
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

fn juntar_e_avisar(recebidos: Receiver<Sinal>, raiz: &Mutex<PathBuf>, proprias: &Proprias, da_fila: &DaFila, mudou: &dyn Fn()) {
    while let Ok(primeiro) = recebidos.recv() {
        let inicio = Instant::now();
        let mut juntos = vec![primeiro];
        loop {
            match recebidos.recv_timeout(SOSSEGO) {
                // O que importa é se algum conta: muitos repetidos não se guardam todos.
                Ok(s) => juntos.push(s),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if inicio.elapsed() > MAXIMO {
                break;
            }
        }
        let raiz = raiz.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let mut vistos = std::collections::HashSet::new();
        let conta = juntos.into_iter().any(|s| match s {
            Sinal::Tudo => true,
            Sinal::Mudou(p) => {
                let nova = vistos.insert(p.clone());
                nova && p != raiz && !e_temporario(&raiz, &p) && !proprias.e_nossa(&p) && !da_fila(&p)
            }
        });
        if conta {
            mudou();
        }
    }
}
