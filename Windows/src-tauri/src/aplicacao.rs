//! O que a interface pode pedir, sem nada do Tauri (os comandos, em `comandos.rs`, só passam os pedidos para aqui).
//!
//! - Tudo o que lê o disco ou espera corre em threads de trabalho; a da janela só chama `pedido_de_fecho` e `terminar`.
//! - A interface nunca manda caminhos à vontade: os das aulas e das cadeiras confirmam-se contra a pasta das aulas, e os
//!   dos vídeos ficam do lado de cá (ela só conhece o `id` de um vídeo que o utilizador largou ou escolheu).
//! - A `Fila` tem de se largar mesmo ao sair. Vive atrás de um trinco que se lê durante cada pedido e se esvazia uma vez,
//!   em `terminar`; ninguém guarda outra referência a ela. O que ela avisa passa por uma thread à parte: na dela não se
//!   pode esperar por esse trinco.

mod ajustes;
mod atualizacoes;
mod exportar;

pub use atualizacoes::motivo_para_nao_instalar;

use crate::apontamentos;
use crate::definicoes::DefinicoesGuardadas;
use crate::descargas::{Descargas, Quem};
use crate::dto::*;
use crate::esquema::AulasMostradas;
use crate::estudo::{Estudo, Fase, Recusa, Tipo};
use crate::servicos::{Credenciais, EscolhaDeModelo};
use crate::sistema::{Abrir, Sistema};
use crate::vigia::{dentro_de, Armar, Proprias, Vigia};
use chrono::{DateTime, Local, NaiveDate, TimeZone, Utc};
use nucleo::anexos;
use nucleo::aula::{ler_transcricao, AULA_JSON};
use nucleo::biblioteca::{alterar_aula, chave_do_caminho, mesmo_caminho};
use nucleo::disco::{self, caminho_fs, e_ficheiro, e_pasta, falta, gravar, insistir, ler, ler_perguntas, nome_de_pasta, ErroDisco, PERGUNTAS_JSON};
use nucleo::estudo::{apagar_pergunta, cortar, ler_exercicios, pergunta_a_fazer, Citacao, LIMITE_TRECHO};
use nucleo::fila::{EstadoJob, Fila, Job};
use nucleo::geracao::APONTAMENTOS_MD;
use nucleo::materiais::{self, Material};
use nucleo::modelos::Extra;
use nucleo::servicos::Servicos;
use nucleo::texto::nfc;
use nucleo::transcricao::IdiomaAula;
use nucleo::{pode_gerar, AulaMeta, Biblioteca, Cadeira, CadeiraMeta, PodeGerar, VideoRef};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, Weak};
use std::time::{Duration, Instant, SystemTime};
use tauri::Url;
use uuid::Uuid;

/// Os vídeos que se aceitam (os do Mac; o `.mkv` o Windows também lê).
pub const EXTENSOES: [&str; 4] = ["mp4", "mov", "m4v", "mkv"];
/// Um segundo pedido de fecho, passado isto sem a página dizer que mostra a pergunta, fecha: ela deixou de responder.
const PACIENCIA: Duration = Duration::from_secs(2);
const MAIOR_LIGACAO: usize = 2048;

/// O que se diz à interface: só que deve voltar a perguntar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aviso {
    Fila,
    Modelo,
    PastaMudou,
    Estudo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fecho {
    Fechar,
    /// "aProcessar", "porGuardar", "aEstudar", "respostaPorGuardar" ou "aEditar"; com a fila e o painel Estudo ao mesmo
    /// tempo, os dois com um "+" ("aProcessar+aEstudar").
    Perguntar(&'static str),
}

pub struct Pecas {
    pub definicoes: Arc<DefinicoesGuardadas>,
    pub sistema: Arc<dyn Sistema>,
    pub credenciais: Arc<dyn Credenciais>,
    pub servicos: Arc<dyn Servicos>,
    pub descargas: Arc<Descargas>,
    pub fila_json: PathBuf,
    /// Como se vigia a pasta das aulas.
    pub vigiar: Armar,
    pub avisar: Box<dyn Fn(Aviso) + Send + Sync>,
}

pub struct Aplicacao {
    definicoes: Arc<DefinicoesGuardadas>,
    sistema: Arc<dyn Sistema>,
    servicos: Arc<dyn Servicos>,
    descargas: Arc<Descargas>,
    escolha: EscolhaDeModelo,
    fila: RwLock<Option<Fila>>,
    estudo: Estudo,
    proprias: Arc<Proprias>,
    vigia: Vigia,
    /// Os vídeos oferecidos e ainda não importados, pelo `id`.
    videos: Mutex<HashMap<String, PathBuf>>,
    proximo_video: AtomicU64,
    /// Os últimos ficheiros largados na janela que não eram vídeos, e o `id` deles.
    largados: Mutex<Option<(String, Vec<PathBuf>)>>,
    recuperada: AtomicBool,
    pagina_pronta: AtomicBool,
    /// O primeiro pedido de fecho que a página ainda não disse que mostra.
    fecho_por_ver: Mutex<Option<Instant>>,
    verificado: Mutex<Option<Verificado>>,
    mostradas: AulasMostradas,
    credenciais: Arc<dyn Credenciais>,
    ajustes: ajustes::Ajustes,
    exportacoes: exportar::Exportacoes,
    /// A página está a editar uns apontamentos, e só ela sabe o que falta gravar.
    a_editar: AtomicBool,
}

/// O que deu a última vez que se correu o Claude Code para ver se responde. Vale enquanto o executável for o mesmo.
struct Verificado {
    claude: String,
    assinatura: Option<(SystemTime, u64)>,
    versao: Option<String>,
}

type R<T> = Result<T, ErroUi>;

fn trancar<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn do_disco(o_que: &str, e: ErroDisco) -> ErroUi {
    ErroUi::novo("disco", format!("{o_que}: {e}."))
}

fn caminho_recusado() -> ErroUi {
    ErroUi::novo("caminho", "Esta pasta já não está na pasta das aulas. Carrega em F5 para atualizar a lista.")
}

impl Aplicacao {
    pub fn nova(p: Pecas) -> Arc<Aplicacao> {
        let avisar: Arc<dyn Fn(Aviso) + Send + Sync> = Arc::from(p.avisar);
        let (da_fila, sinais) = channel();
        let fila = Fila::nova(p.fila_json, p.servicos.clone(), Box::new(move || {
            // Sem ninguém do outro lado, a app está a fechar.
            let _ = da_fila.send(());
        }));
        let do_modelo = avisar.clone();
        p.descargas.ao_mudar(Arc::new(move || do_modelo(Aviso::Modelo)));
        let proprias: Arc<Proprias> = Arc::default();
        let (do_estudo, escritas) = (avisar.clone(), proprias.clone());
        let estudo = Estudo::novo(p.servicos.clone(), Box::new(move || do_estudo(Aviso::Estudo)), Box::new(move |f| escritas.registar(f)));
        Arc::new_cyclic(|eu: &Weak<Aplicacao>| {
            let (para_a_vigia, para_avisar) = (eu.clone(), eu.clone());
            let da_pasta = avisar.clone();
            let vigia = Vigia::nova(
                p.vigiar,
                proprias.clone(),
                Box::new(move |caminho| para_a_vigia.upgrade().is_some_and(|a| a.a_fila_esta_em(caminho))),
                Box::new(move || da_pasta(Aviso::PastaMudou)),
            );
            let _ = std::thread::Builder::new().name("recap-avisos".into()).spawn(move || passar_avisos(sinais, para_avisar, &*avisar));
            Aplicacao {
                escolha: EscolhaDeModelo::nova(p.definicoes.clone(), p.sistema.clone()),
                definicoes: p.definicoes,
                sistema: p.sistema,
                servicos: p.servicos,
                descargas: p.descargas,
                fila: RwLock::new(Some(fila)),
                estudo,
                proprias,
                vigia,
                videos: Mutex::default(),
                proximo_video: AtomicU64::new(1),
                largados: Mutex::default(),
                recuperada: AtomicBool::new(false),
                pagina_pronta: AtomicBool::new(false),
                fecho_por_ver: Mutex::default(),
                verificado: Mutex::default(),
                mostradas: AulasMostradas::default(),
                credenciais: p.credenciais,
                ajustes: ajustes::Ajustes::default(),
                exportacoes: exportar::Exportacoes::default(),
                a_editar: AtomicBool::new(false),
            }
        })
    }

    // MARK: Abrir e fechar

    /// Ao abrir, numa thread de trabalho: lê as definições e retoma a fila guardada.
    pub fn arrancar(&self) {
        // Se as definições não se leem agora, quem pedir as aulas vê o erro e volta a tentar.
        let _ = self.biblioteca();
    }

    /// O primeiro pedido da página. Se há atualizações sabe-o o Tauri: quem responde à página preenche-o (ver `comandos::arranque`).
    pub fn arranque(&self) -> ArranqueDto {
        self.pagina_pronta.store(true, SeqCst);
        self.a_editar(false);
        let _ = self.definicoes.carregar();
        ArranqueDto {
            versao: nucleo::VERSAO.to_string(),
            cores: self.sistema.cores(),
            pasta_das_aulas: texto(&self.definicoes.raiz()),
            avisos: self.definicoes.aviso().into_iter().chain(self.aviso_da_atualizacao()).collect(),
            atualizacoes: false,
        }
    }

    /// Alguém quer fechar a janela. Responde logo (corre na thread dela).
    pub fn pedido_de_fecho(&self) -> Fecho {
        if !self.pagina_pronta.load(SeqCst) {
            return Fecho::Fechar;
        }
        let Some(motivo) = self.motivo_para_nao_fechar() else { return Fecho::Fechar };
        let mut pedido = trancar(&self.fecho_por_ver);
        if pedido.is_some_and(|p| p.elapsed() >= PACIENCIA) {
            return Fecho::Fechar;
        }
        pedido.get_or_insert_with(Instant::now);
        Fecho::Perguntar(motivo)
    }

    fn motivo_para_nao_fechar(&self) -> Option<&'static str> {
        let motivo = self.com_fila(|f| f.estado()).ok().and_then(|jobs| motivo_de(jobs.iter().map(|j| (j.estado, j.perde_se_ao_fechar))));
        // Os dois, se forem dois: uma aula continua quando se voltar a abrir, mas a resposta perde-se, e tem de se dizer.
        let motivo = match (motivo, self.estudo.motivo_para_nao_fechar()) {
            (Some("aProcessar"), Some("aEstudar")) => Some("aProcessar+aEstudar"),
            (Some("aProcessar"), Some(_)) => Some("aProcessar+respostaPorGuardar"),
            (Some(_), Some("aEstudar")) => Some("porGuardar+aEstudar"),
            (Some(_), Some(_)) => Some("porGuardar+respostaPorGuardar"),
            (m, e) => m.or(e),
        };
        // A página grava primeiro o que falta e só depois responde, ou pergunta.
        motivo.or(self.a_editar.load(SeqCst).then_some("aEditar"))
    }

    pub fn a_editar(&self, sim: bool) {
        self.a_editar.store(sim, SeqCst);
    }

    /// A página está a mostrar a pergunta: enquanto o disser, é a pessoa que decide.
    pub fn fecho_visto(&self) {
        *trancar(&self.fecho_por_ver) = None;
    }

    /// A pessoa quer fechar, pelos motivos que leu. Se entretanto há outro, pergunta-se esse.
    pub fn fechar(&self, aceites: &[String]) -> Fecho {
        self.fecho_visto();
        match self.motivo_para_nao_fechar() {
            Some(m) if !m.split('+').all(|m| aceite(m, aceites)) => Fecho::Perguntar(m),
            _ => Fecho::Fechar,
        }
    }

    /// Ao sair: larga a fila, que guarda o trabalho a meio e para o motor e o Claude (até 5 s). É a primeira coisa: nada
    /// que possa ficar preso (a vigia numa pasta de rede, um download) se põe à frente dela.
    pub fn terminar(&self) {
        self.estudo.parar();
        let fila = self.fila.write().unwrap_or_else(PoisonError::into_inner).take();
        // Fora do trinco: quem avisa pode estar à espera dele.
        drop(fila);
        self.estudo.esperar();
        self.descargas.cancelar();
    }

    // MARK: A pasta das aulas

    /// Sem definições lidas não se mexe em nada: a pasta podia ser outra.
    fn carregar_definicoes(&self) -> R<()> {
        self.definicoes.carregar().map_err(|e| {
            ErroUi::novo("definicoes", format!("As definições do Recap não se conseguem ler agora ({e}). Tenta daqui a pouco, com F5."))
        })
    }

    /// A pasta das aulas, para ler ou escrever. Se ela falta e não é a primeira vez, é um erro: tomá-la por vazia escondia as
    /// aulas todas, e importar para lá criava outra no lugar dela.
    fn biblioteca(&self) -> R<Biblioteca> {
        self.carregar_definicoes()?;
        let raiz = self.definicoes.raiz();
        if !e_pasta(&raiz) {
            let primeira_vez = falta(&raiz) && self.definicoes.usa_a_por_defeito() && !self.definicoes.ja_teve_aulas(&raiz);
            if !primeira_vez {
                return Err(ErroUi::novo(
                    "semPasta",
                    format!("Não se encontra {}. Se está num disco externo ou numa pasta de rede, liga-o: as aulas voltam a aparecer sozinhas.", raiz.display()),
                ));
            }
        }
        // Só com a pasta à vista: sem ela, os trabalhos guardados falhavam todos por não encontrarem as aulas.
        if !self.recuperada.swap(true, SeqCst) {
            self.com_fila(|f| drop(f.recuperar()))?;
        }
        Ok(Biblioteca::abrir(raiz))
    }

    pub fn cursos(&self) -> R<Vec<CursoDto>> {
        self.carregar_definicoes()?;
        // Antes de ler, para não escapar o que mude entretanto; e mesmo sem a pasta, para se saber quando ela voltar.
        self.vigia.vigiar(&self.definicoes.raiz());
        let b = self.biblioteca()?;
        let cursos = b.cursos().map_err(|e| do_disco("Não foi possível ler a pasta das aulas", e))?;
        Ok(cursos.into_iter().map(CursoDto::de).collect())
    }

    pub fn cadeiras(&self, curso: &str) -> R<CadeirasDto> {
        let b = self.biblioteca()?;
        let cadeiras = b.cadeiras(curso).map_err(|e| do_disco("Não foi possível ler as cadeiras", e))?;
        if !cadeiras.is_empty() {
            self.definicoes.lembrar_que_tem_aulas(b.raiz());
        }
        Ok(CadeirasDto::de(curso, cadeiras, &b.preferencias(curso)))
    }

    /// O F5: volta a pôr a vigia, que pode ter-se perdido.
    pub fn atualizar(&self) {
        self.vigia.refazer();
    }

    /// A pasta de uma aula desta biblioteca, ou erro. Só serve `<curso>/<cadeira>/<aula>`, sem desvios pelo caminho.
    fn validar_aula(&self, b: &Biblioteca, caminho: &str) -> R<PathBuf> {
        let p = limpar_caminho(caminho).ok_or_else(caminho_recusado)?;
        let dentro = p.parent().is_some_and(|c| !e_do_sistema(c)) && b.curso_da_aula(&p).is_some();
        if dentro && e_pasta(&p) {
            Ok(p)
        } else {
            Err(caminho_recusado())
        }
    }

    fn validar_cadeira(&self, b: &Biblioteca, caminho: &str) -> R<PathBuf> {
        let p = limpar_caminho(caminho).ok_or_else(caminho_recusado)?;
        let dentro = !e_do_sistema(&p) && b.curso_da_aula(&p.join("aula")).is_some();
        if dentro && e_pasta(&p) {
            Ok(p)
        } else {
            Err(caminho_recusado())
        }
    }

    pub fn aula(&self, pasta: &str) -> R<AulaAbertaDto> {
        let b = self.biblioteca()?;
        let p = self.validar_aula(&b, pasta)?;
        let meta = self.ler_aula(&p)?;
        let (transcricao, por_ler) = match ler_transcricao(&p) {
            Ok(t) => (t.map(TranscricaoDto::de), None),
            Err(e) => (None, Some(e.to_string())),
        };
        let (notas, notas_por_ler) = match apontamentos::ler(&p) {
            Ok(n) => (n.map(|n| ApontamentosDto { texto: n.texto, versao: n.versao, editado_em: meta.editado_em.map(iso) }), None),
            Err(e) => (None, Some(e.to_string())),
        };
        let gerar = pode_gerar(&p, p.parent().unwrap_or(&p));
        let ultima = meta.geracoes.last();
        Ok(AulaAbertaDto {
            pasta: pasta.to_string(),
            video: meta.video.as_ref().map(|v| VideoDto { nome: nome_do_video(&v.caminho), existe: e_ficheiro(Path::new(&v.caminho)), caminho: v.caminho.clone() }),
            transcricao,
            transcricao_por_ler: por_ler,
            apontamentos: notas,
            apontamentos_por_ler: notas_por_ler,
            imagens: self.mostradas.mostrar(&p),
            gerar: GerarDto { pode: gerar != PodeGerar::NaoTemGuiaDoMac, aviso: gerar.mensagem().map(String::from) },
            ultima_geracao: ultima.map(|g| g.resumo()),
            gerada_em: ultima.map(|g| iso(g.data)),
            edicoes_manuais: meta.editado_em.is_some_and(|e| ultima.is_none_or(|g| e > g.data)),
        })
    }

    fn ler_aula(&self, pasta: &Path) -> R<AulaMeta> {
        let lida = insistir(|| ler::<AulaMeta>(&pasta.join(AULA_JSON)));
        Ok(lida.map_err(|e| do_disco("Não foi possível ler esta aula", e))?.valor)
    }

    /// A pasta de uma das últimas aulas pedidas, se este é o `id` dela no endereço das imagens.
    pub fn pasta_mostrada(&self, id: &str) -> Option<PathBuf> {
        self.mostradas.pasta(id).or_else(|| self.exportacoes.pasta(id))
    }

    /// O que se está a editar. Ver `apontamentos.rs`.
    pub fn guardar_apontamentos(&self, p: PedidoGuardar) -> R<GuardadosDto> {
        let b = self.biblioteca()?;
        let aula = self.validar_aula(&b, &p.aula)?;
        let nao_guarda = |e| do_disco("Não foi possível guardar os apontamentos", e);
        let guardados = apontamentos::guardar(&aula, &p.texto, p.versao.as_deref(), p.copiar).map_err(nao_guarda)?;
        self.proprias.registar(&aula.join(APONTAMENTOS_MD));
        guardados.conflito.iter().chain(&guardados.copia).for_each(|c| self.proprias.registar(c));
        // Com o texto no disco, não registar a edição é só um aviso (é o que avisa antes de gerar de novo por cima dela).
        let editado_em = if p.repor { p.editado_em.and_then(|d| d.parse().ok()) } else { Some(Utc::now()) };
        let registada = insistir(|| alterar_aula(&aula, |m| m.editado_em = editado_em));
        self.proprias.registar(&aula.join(AULA_JSON));
        let nome = |c: Option<PathBuf>| c.and_then(|c| Some(c.file_name()?.to_string_lossy().into_owned()));
        Ok(GuardadosDto {
            versao: guardados.versao,
            conflito: nome(guardados.conflito),
            copia: nome(guardados.copia),
            aviso: registada.err().map(|e| format!("O texto ficou guardado, mas não o registo de que o mudaste à mão, em aula.json: {e}.")),
        })
    }

    /// Um link dos apontamentos, no browser. Só da web: o resto (ficheiros, programas) não se abre a pedido de um texto.
    pub fn abrir_ligacao(&self, url: &str) -> R<()> {
        let da_web = |u: &Url| matches!(u.scheme(), "http" | "https") && u.host_str().is_some() && u.username().is_empty() && u.password().is_none();
        let url = Url::parse(url).ok().filter(|u| da_web(u) && u.as_str().len() <= MAIOR_LIGACAO);
        let url = url.ok_or_else(|| ErroUi::novo("ligacao", "Só se abrem links de páginas da web."))?;
        self.sistema.abrir_ligacao(url.as_str()).map_err(|e| ErroUi::novo("ligacao", format!("Não foi possível abrir o link: {e}.")))
    }

    pub fn marcar_revista(&self, aula: &str, revista: bool) -> R<()> {
        let b = self.biblioteca()?;
        let p = self.validar_aula(&b, aula)?;
        b.marcar_revista(&p, revista).map_err(|e| do_disco("Não foi possível guardar", e))?;
        self.proprias.registar(&p.join(AULA_JSON));
        Ok(())
    }

    /// Uma aula ou uma cadeira, no Explorador.
    pub fn mostrar_pasta(&self, caminho: &str) -> R<()> {
        let b = self.biblioteca()?;
        let p = self.validar_aula(&b, caminho).or_else(|_| self.validar_cadeira(&b, caminho))?;
        self.sistema.mostrar_pasta(&p).map_err(|e| ErroUi::novo("pasta", format!("Não foi possível abrir a pasta: {e}.")))
    }

    pub fn procurar(&self, curso: &str, termo: &str) -> R<Vec<ResultadoDto>> {
        let b = self.biblioteca()?;
        let cadeiras = b.cadeiras(curso).map_err(|e| do_disco("Não foi possível ler as cadeiras", e))?;
        let aulas: Vec<_> = cadeiras.into_iter().flat_map(|c| c.aulas).collect();
        let por_pasta: HashMap<&Path, _> = aulas.iter().map(|a| (a.pasta.as_path(), a)).collect();
        let resultados = nucleo::procurar(&aulas, termo);
        Ok(resultados
            .into_iter()
            .filter_map(|r| {
                let a = por_pasta.get(r.aula.as_path())?;
                Some(ResultadoDto {
                    pasta: texto(&r.aula),
                    chave: chave_do_caminho(&r.aula),
                    titulo: a.meta.titulo.clone(),
                    cadeira: a.cadeira.clone(),
                    origem: origem(r.origem).to_string(),
                    trecho: r.trecho,
                    inicio: r.inicio,
                })
            })
            .collect())
    }

    // MARK: Importar

    /// Guarda os vídeos que o utilizador largou ou escolheu e dá-lhes um `id`.
    pub fn oferecer_videos(&self, caminhos: Vec<PathBuf>) -> VideosDto {
        let total = caminhos.len();
        let aceites: Vec<PathBuf> = caminhos.into_iter().filter(|c| e_video(c)).collect();
        let ignorados = (total - aceites.len()) as u32;
        let mut guardados = trancar(&self.videos);
        let videos = aceites.into_iter().map(|c| {
            let id = format!("v{}", self.proximo_video.fetch_add(1, SeqCst));
            let nome = c.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let data = data_do_ficheiro(&c).unwrap_or_else(Local::now).format("%Y-%m-%d").to_string();
            guardados.insert(id.clone(), c);
            VideoOferecidoDto { id, nome, data }
        });
        VideosDto { videos: videos.collect(), ignorados, materiais: None }
    }

    /// O que se largou na janela: os vídeos são para importar, e o resto pode juntar-se à aula aberta.
    pub fn largar_ficheiros(&self, caminhos: Vec<PathBuf>) -> VideosDto {
        let resto: Vec<PathBuf> = caminhos.iter().filter(|c| !e_video(c)).cloned().collect();
        let id = (!resto.is_empty()).then(|| format!("l{}", self.proximo_video.fetch_add(1, SeqCst)));
        *trancar(&self.largados) = id.clone().map(|id| (id, resto));
        VideosDto { materiais: id, ..self.oferecer_videos(caminhos) }
    }

    pub fn importar_video(&self, p: PedidoImportar) -> R<ImportadaDto> {
        let b = self.biblioteca()?;
        // Sai já da lista: carregar duas vezes no botão não cria duas aulas. Se algo falhar, volta.
        let video = trancar(&self.videos)
            .remove(&p.video)
            .ok_or_else(|| ErroUi::novo("video", "Este vídeo já não está à espera. Escolhe-o outra vez."))?;
        let feita = self.importar(&b, &p, &video);
        if feita.is_err() {
            trancar(&self.videos).insert(p.video, video);
        }
        feita
    }

    fn importar(&self, b: &Biblioteca, p: &PedidoImportar, video: &Path) -> R<ImportadaDto> {
        let titulo = titulo_valido(&p.titulo)?;
        let data = data_da_aula(&p.data, data_do_ficheiro(video))?;
        let idioma = idioma_da_cadeira(p.nova, p.idioma.as_deref())?;
        self.confirmar_video(video)?;
        let (cadeira, pasta) = self.criar(b, &p.curso, &p.cadeira, idioma, &titulo, data, Some(video))?;
        self.juntar(b, Job::novo(pasta.clone(), &titulo, Some(video.to_path_buf()), p.gerar))?;
        Ok(ImportadaDto { pasta: texto(&pasta), chave: chave_do_caminho(&pasta), cadeira })
    }

    /// Uma aula sem vídeo.
    pub fn criar_aula(&self, p: PedidoAula) -> R<String> {
        let b = self.biblioteca()?;
        let titulo = titulo_valido(&p.titulo)?;
        let data = data_da_aula(&p.data, None)?;
        let idioma = idioma_da_cadeira(p.nova, p.idioma.as_deref())?;
        let (_, pasta) = self.criar(&b, &p.curso, &p.cadeira, idioma, &titulo, data, None)?;
        Ok(texto(&pasta))
    }

    /// Antes de criar seja o que for, confirma-se que o Windows consegue ler o som do vídeo.
    fn confirmar_video(&self, video: &Path) -> R<()> {
        self.servicos.abrir_audio(video).map(drop).map_err(|e| ErroUi::novo("video", e.to_string()))
    }

    /// O nome da cadeira onde pôr a aula: uma que exista ou, com um `idioma`, uma acabada de criar (e a pasta dela).
    fn cadeira_para(&self, b: &Biblioteca, curso: &str, nome: &str, idioma: Option<IdiomaAula>) -> R<(String, Option<PathBuf>)> {
        let nao_le = |e| do_disco("Não foi possível ler as cadeiras", e);
        let nome = nome.trim();
        if nome.is_empty() {
            return Err(ErroUi::novo("cadeira", "Falta o nome da cadeira."));
        }
        let cadeiras = b.cadeiras(curso).map_err(nao_le)?;
        let Some(idioma) = idioma else {
            let igual = |c: &Cadeira| nfc(&c.nome) == nfc(nome);
            return cadeiras.into_iter().find(igual).map(|c| (c.nome, None)).ok_or_else(|| ErroUi::novo("cadeira", format!("A cadeira \"{nome}\" já não existe. Escolhe outra.")));
        };
        let procurado = nfc(&nome_de_pasta(nome)).to_lowercase();
        if let Some(c) = cadeiras.iter().find(|c| nfc(&c.nome).to_lowercase() == procurado) {
            return Err(ErroUi::novo("cadeiraExiste", format!("Já tens a cadeira \"{}\". Escolhe-a na lista.", c.nome)));
        }
        let pasta = b.criar_cadeira(curso, nome).map_err(|e| do_disco("Não foi possível criar a cadeira", e))?;
        // A língua entra antes de haver aulas. Sem ela a cadeira não fica: transcrevia-se na do curso.
        let ficheiro = pasta.join("cadeira.json");
        let posta = ler::<CadeiraMeta>(&ficheiro).and_then(|mut d| {
            d.valor.idioma = Some(idioma.codigo().to_string());
            gravar(&ficheiro, &d)
        });
        if let Err(e) = posta {
            desfazer_cadeira(&pasta);
            return Err(do_disco("Não foi possível criar a cadeira", e));
        }
        Ok((nfc(&pasta.file_name().unwrap_or_default().to_string_lossy()), Some(pasta)))
    }

    /// Cria a aula, e a cadeira se for nova. Devolve o nome da cadeira e a pasta da aula; se a aula não se cria, a cadeira
    /// nova também não fica, para se poder tentar outra vez.
    #[allow(clippy::too_many_arguments)]
    fn criar(&self, b: &Biblioteca, curso: &str, cadeira: &str, idioma: Option<IdiomaAula>, titulo: &str, data: DateTime<Local>, video: Option<&Path>) -> R<(String, PathBuf)> {
        let (cadeira, nova) = self.cadeira_para(b, curso, cadeira, idioma)?;
        let pasta = b.criar_aula(curso, &cadeira, titulo, data, video).map_err(|e| {
            nova.iter().for_each(|p| desfazer_cadeira(p));
            do_disco("Não foi possível criar a aula", e)
        })?;
        self.definicoes.lembrar_que_tem_aulas(b.raiz());
        self.proprias.registar(&pasta);
        if let Some(da_cadeira) = pasta.parent() {
            self.proprias.registar_pasta(da_cadeira);
            self.proprias.registar(&da_cadeira.join("cadeira.json"));
        }
        Ok((cadeira, pasta))
    }

    // MARK: A aula na fila

    pub fn gerar_apontamentos(&self, aula: &str) -> R<()> {
        let b = self.biblioteca()?;
        let p = self.validar_aula(&b, aula)?;
        if let m @ PodeGerar::NaoTemGuiaDoMac = pode_gerar(&p, p.parent().unwrap_or(&p)) {
            return Err(ErroUi::novo("guiaDoMac", m.mensagem().unwrap_or_default()));
        }
        let titulo = self.ler_aula(&p)?.titulo;
        self.juntar(&b, Job::so_apontamentos(p, &titulo))
    }

    /// Uma aula com vídeo e sem transcrição volta à fila.
    pub fn transcrever(&self, aula: &str, gerar: bool) -> R<()> {
        let b = self.biblioteca()?;
        let p = self.validar_aula(&b, aula)?;
        let titulo = self.ler_aula(&p)?.titulo;
        self.juntar(&b, Job::novo(p, &titulo, None, gerar))
    }

    /// O vídeo da aula mudou de sítio, ou é outro. Se ela estava na fila por acabar, recomeça.
    pub fn religar_video(&self, aula: &str, video: PathBuf) -> R<()> {
        let b = self.biblioteca()?;
        let p = self.validar_aula(&b, aula)?;
        if !e_video(&video) {
            return Err(ErroUi::novo("video", so_videos()));
        }
        self.confirmar_video(&video)?;
        let caminho = texto(&video);
        alterar_aula(&p, |m| m.video = Some(VideoRef { caminho, bookmark: None, extra: Extra::new() }))
            .map_err(|e| do_disco("Não foi possível guardar o novo caminho do vídeo", e))?;
        self.proprias.registar(&p.join(AULA_JSON));
        let _parada = self.ajustes.sem_trocar();
        self.com_fila(|f| {
            let parado = |e| matches!(e, EstadoJob::Falhou);
            if let Some(j) = f.estado().into_iter().find(|j| mesmo_caminho(&j.pasta_aula, &p) && parado(j.estado)) {
                f.repetir(j.id);
            }
        })
    }

    // MARK: A fila

    fn com_fila<T>(&self, f: impl FnOnce(&Fila) -> T) -> R<T> {
        match &*self.fila.read().unwrap_or_else(PoisonError::into_inner) {
            Some(fila) => Ok(f(fila)),
            None => Err(ErroUi::novo("fechar", "O Recap está a fechar.")),
        }
    }

    /// Como vai a fila. O texto dos apontamentos a chegar só vem para a aula pedida: são dezenas de KB, várias vezes por
    /// segundo.
    pub fn fila_estado(&self, aula: Option<&str>) -> R<EstadoFilaDto> {
        let b = Biblioteca::abrir(self.definicoes.raiz());
        let (jobs, pausa, avisos) = self.com_fila(|f| (f.estado(), f.pausa(), f.avisos()))?;
        let aula = aula.map(Path::new);
        let jobs = jobs.into_iter().map(|j| {
            let (curso, com_texto) = (b.curso_da_aula(&j.pasta_aula), aula.is_some_and(|a| mesmo_caminho(a, &j.pasta_aula)));
            JobDto::de(j, curso, com_texto)
        });
        Ok(EstadoFilaDto { jobs: jobs.collect(), pausa, avisos })
    }

    fn com_job(&self, id: &str, f: impl FnOnce(&Fila, Uuid)) -> R<()> {
        let id = Uuid::parse_str(id).map_err(|_| ErroUi::novo("fila", "Este trabalho já não está na fila."))?;
        self.com_fila(|fila| f(fila, id))
    }

    pub fn fila_cancelar(&self, id: &str) -> R<()> {
        self.com_job(id, |f, id| f.cancelar(id))
    }
    pub fn fila_repetir(&self, id: &str) -> R<()> {
        let _parada = self.ajustes.sem_trocar();
        self.com_job(id, |f, id| f.repetir(id))
    }
    pub fn fila_remover(&self, id: &str) -> R<()> {
        self.com_job(id, |f, id| f.remover(id))
    }
    pub fn fila_retomar(&self) -> R<()> {
        self.com_fila(|f| f.retomar())
    }
    pub fn fila_esquecer_avisos(&self) -> R<()> {
        self.com_fila(|f| f.esquecer_avisos())
    }

    fn a_correr(&self) -> Vec<PathBuf> {
        self.com_fila(|f| f.estado()).unwrap_or_default().into_iter().filter(|j| j.estado == EstadoJob::ACorrer).map(|j| j.pasta_aula).collect()
    }

    /// O caminho é da aula que a fila está a fazer agora.
    pub fn a_fila_esta_em(&self, caminho: &Path) -> bool {
        let caminho = chave_do_caminho(caminho);
        let da_aula = |p: &PathBuf| {
            let aula = chave_do_caminho(p);
            caminho == aula || dentro_de(&caminho, &aula)
        };
        self.a_correr().iter().any(da_aula)
    }

    // MARK: O painel Estudo e os materiais

    pub fn estudo(&self, aula: &str) -> R<EstudoDto> {
        let p = self.validar_aula(&self.biblioteca()?, aula)?;
        fn partir<T: Default>(r: Result<T, ErroDisco>) -> (T, Option<String>) {
            match r {
                Ok(v) => (v, None),
                Err(e) => (T::default(), Some(e.to_string())),
            }
        }
        let (perguntas, perguntas_por_ler) = partir(insistir(|| ler_perguntas(&p)));
        let (exercicios, exercicios_por_ler) = partir(ler_exercicios(&p));
        let (lista, materiais_por_ler) = partir(materiais::lista(&p));
        Ok(EstudoDto {
            perguntas: perguntas.into_iter().map(PerguntaDto::de).collect(),
            perguntas_por_ler,
            exercicios,
            exercicios_por_ler,
            materiais: lista.into_iter().map(MaterialDto::de).collect(),
            materiais_por_ler,
        })
    }

    pub fn estudo_pedidos(&self, aula: &str) -> Vec<PedidoEstudoDto> {
        self.estudo.pedidos(&chave_do_caminho(Path::new(aula))).into_iter().map(PedidoEstudoDto::de).collect()
    }

    /// Sem o Claude Code (ou sem chave, com a API), ou com o Claude em pausa, o pedido só ia falhar: diz-se antes de o mandar. Não se
    /// ver a sessão é só um aviso, na página: podemos procurá-la no sítio errado, e a fila também pede sem a ver.
    fn confirmar_claude(&self) -> R<()> {
        self.carregar_definicoes()?;
        let d = self.definicoes.atuais();
        let c = self.preparar_claude(&d.caminho_claude, d.pela_api(), false);
        if !c.instalado || (c.pela_api && !c.pronto) {
            return Err(ErroUi::novo("semClaude", c.erro.unwrap_or_else(|| "Falta instalar o Claude Code. Vê como em \"Preparar o Recap\".".to_string())));
        }
        self.com_fila(|f| f.pausa())?.map_or(Ok(()), |m| Err(ErroUi::novo("pausa", m)))
    }

    fn comecar_estudo(&self, aula: &str, tipo: Tipo, pergunta: Option<String>, citacao: Option<Citacao>) -> R<()> {
        let _parada = self.ajustes.sem_trocar();
        let p = self.validar_aula(&self.biblioteca()?, aula)?;
        self.confirmar_claude()?;
        self.estudo.comecar(&chave_do_caminho(&p), p, tipo, pergunta, citacao).map_err(|r| recusado(r, tipo))
    }

    pub fn perguntar(&self, p: PedidoPergunta) -> R<()> {
        let citacao = p.citacao.map(|c| cortar(&c.para_o_nucleo(), LIMITE_TRECHO));
        let pergunta = pergunta_a_fazer(&p.pergunta, citacao.as_ref()).ok_or_else(|| ErroUi::novo("pergunta", "Falta a pergunta."))?;
        self.comecar_estudo(&p.aula, Tipo::Pergunta, Some(pergunta), citacao)
    }

    pub fn gerar_exercicios(&self, aula: &str) -> R<()> {
        self.comecar_estudo(aula, Tipo::Exercicios, None, None)
    }

    pub fn repetir_estudo(&self, aula: &str, tipo: &str) -> R<()> {
        let _parada = self.ajustes.sem_trocar();
        let (chave, tipo) = (chave_do_caminho(Path::new(aula)), tipo_de_pedido(tipo)?);
        // Guardar o que já está feito não precisa do Claude.
        if self.estudo.pedidos(&chave).iter().any(|p| p.tipo == tipo && matches!(p.fase, Fase::Falhou(_))) {
            self.confirmar_claude()?;
        }
        self.estudo.repetir(&chave, tipo).map_err(|r| recusado(r, tipo))
    }

    pub fn cancelar_estudo(&self, aula: &str, tipo: &str) -> R<bool> {
        Ok(self.estudo.cancelar(&chave_do_caminho(Path::new(aula)), tipo_de_pedido(tipo)?))
    }

    pub fn esquecer_estudo(&self, aula: &str, tipo: &str) -> R<()> {
        self.estudo.esquecer(&chave_do_caminho(Path::new(aula)), tipo_de_pedido(tipo)?);
        Ok(())
    }

    pub fn apagar_pergunta(&self, aula: &str, id: &str) -> R<()> {
        let p = self.validar_aula(&self.biblioteca()?, aula)?;
        let id = Uuid::parse_str(id).map_err(|_| ErroUi::novo("pergunta", "Esta pergunta já não está nesta aula."))?;
        apagar_pergunta(&p, id).map_err(|e| do_disco("Não foi possível apagar a pergunta", e))?;
        self.proprias.registar(&p.join(PERGUNTAS_JSON));
        Ok(())
    }

    pub fn juntar_materiais(&self, aula: &str, caminhos: Vec<PathBuf>) -> R<JuntadosDto> {
        let p = self.validar_aula(&self.biblioteca()?, aula)?;
        let r = materiais::juntar_tudo(&caminhos, &p);
        self.proprias.registar(&p);
        Ok(JuntadosDto { pdfs: r.pdfs as u32, outros: r.outros as u32, total: caminhos.len() as u32, erro: r.erro.map(|e| e.to_string()) })
    }

    pub fn juntar_largados(&self, aula: &str, id: &str) -> R<JuntadosDto> {
        let caminhos = trancar(&self.largados).take_if(|(l, _)| l == id).map(|(_, c)| c);
        self.juntar_materiais(aula, caminhos.ok_or_else(|| ErroUi::novo("material", "Estes ficheiros já não estão à espera. Larga-os outra vez."))?)
    }

    fn material(&self, aula: &str, id: &str) -> R<(PathBuf, Material)> {
        let p = self.validar_aula(&self.biblioteca()?, aula)?;
        let m = materiais::achar(&p, id).map_err(|e| do_disco("Não foi possível ver os materiais desta aula", e))?;
        Ok((p, m.ok_or_else(|| ErroUi::novo("material", "Este ficheiro já não está nesta aula."))?))
    }

    /// No programa do sistema, só o que não se corre: numa pasta partilhada, um "material" pode ser um programa.
    pub fn abrir_material(&self, aula: &str, id: &str) -> R<()> {
        let (_, m) = self.material(aula, id)?;
        let extensao = m.caminho.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let como = match anexos::tipo(&m.id) {
            None => return Err(ErroUi::novo("material", format!("O Recap não abre ficheiros deste tipo (\"{}\"). Abre a pasta da aula para o veres.", m.nome))),
            Some(anexos::Tipo::Texto) if !["txt", "csv", "tsv"].contains(&extensao.as_str()) => Abrir::ComoTexto,
            Some(_) => Abrir::NaApp,
        };
        self.sistema.abrir_ficheiro(&m.caminho, como).map_err(|e| ErroUi::novo("material", format!("Não foi possível abrir \"{}\": {e}.", m.nome)))
    }

    pub fn remover_material(&self, aula: &str, id: &str) -> R<()> {
        let (p, _) = self.material(aula, id)?;
        materiais::remover(&p, id, &|c| self.sistema.para_o_lixo(c)).map_err(|e| ErroUi::novo("material", e.to_string()))?;
        self.proprias.registar(&p);
        Ok(())
    }

    // MARK: Preparar o Recap

    /// O que falta para transcrever e gerar. Com `verificar`, corre também o `claude --version` (até 10 s) e, se estiver
    /// tudo bem com ele, retomam-se os apontamentos que o esperavam.
    pub fn preparacao(&self, verificar: bool) -> R<PreparacaoDto> {
        self.carregar_definicoes()?;
        let d = self.definicoes.atuais();
        let claude = self.preparar_claude(&d.caminho_claude, d.pela_api(), verificar);
        if verificar && claude.pronto && self.com_fila(|f| f.pausa())?.is_some() {
            self.com_fila(|f| f.retomar())?;
        }
        let escolhido = d.modelo_escolhido();
        let modelo = self.escolha.atual();
        let em_curso = self.descargas.em_curso().filter(|c| c.modelo == modelo);
        let descarregado = self.descargas.esta_descarregado(modelo);
        let modelo = PrepararModeloDto {
            nome: modelo.nome().to_string(),
            bytes: modelo.bytes() as f64,
            descarregado,
            progresso: em_curso.map(|c| f64::from(c.progresso)).or(self.descargas.pedido(modelo).then_some(0.0)),
            ja_transferidos: self.descargas.ja_transferido(modelo) as f64,
            pela_fila: em_curso.is_some_and(|c| c.quem == Quem::Fila),
            erro: self.descargas.erro(modelo),
            sugerido: escolhido.is_none(),
        };
        Ok(PreparacaoDto { completa: claude.pronto && descarregado, claude, modelo })
    }

    fn preparar_claude(&self, caminho: &str, pela_api: bool, verificar: bool) -> PrepararClaudeDto {
        if pela_api {
            // Com uma chave não há nada a instalar: se falta a chave, é o próprio Claude que o diz.
            let erro = self.servicos.claude().err().map(|e| e.to_string());
            return PrepararClaudeDto { pela_api, instalado: true, sessao: erro.is_none(), versao: None, pronto: erro.is_none(), erro };
        }
        let claude = self.sistema.procurar_claude(caminho);
        let instalado = claude.is_some();
        let sessao = instalado && self.sistema.sessao_do_claude();
        let (mut versao, mut erro) = (None, None);
        match claude {
            Some(claude) => {
                let (chave, assinatura) = (chave_do_caminho(&claude), disco::assinatura(&claude));
                // Correr o Claude leva segundos: nunca com o trinco na mão.
                let nova = verificar.then(|| Verificado { claude: chave.clone(), assinatura, versao: self.sistema.versao_do_claude(&claude) });
                let mut guardado = trancar(&self.verificado);
                if nova.is_some() {
                    *guardado = nova;
                }
                // Sem se pedir para verificar, vale o que se viu da última vez, se a instalação ainda é a mesma.
                guardado.take_if(|v| v.claude != chave || v.assinatura != assinatura);
                if let Some(v) = &*guardado {
                    versao = v.versao.clone();
                    if versao.is_none() {
                        erro = Some(format!("O Claude Code está em {} mas não respondeu. Volta a instalá-lo.", claude.display()));
                    }
                }
            }
            None => *trancar(&self.verificado) = None,
        }
        PrepararClaudeDto { pela_api, instalado, sessao, versao, pronto: instalado && sessao && erro.is_none(), erro }
    }

    pub fn modelo_descarregar(self: &Arc<Self>) -> R<()> {
        self.carregar_definicoes()?;
        let eu = Arc::downgrade(self);
        self.descargas.comecar(self.escolha.atual(), move |modelo| {
            if let Some(eu) = eu.upgrade() {
                eu.escolha.fixar(modelo);
            }
        });
        Ok(())
    }

    pub fn modelo_cancelar(&self) {
        self.descargas.cancelar();
    }
}

fn tipo_de_pedido(tipo: &str) -> R<Tipo> {
    match tipo {
        "pergunta" => Ok(Tipo::Pergunta),
        "exercicios" => Ok(Tipo::Exercicios),
        _ => Err(ErroUi::novo("inesperado", "Pedido desconhecido.")),
    }
}

fn recusado(r: Recusa, tipo: Tipo) -> ErroUi {
    match (r, tipo) {
        (Recusa::AFechar, _) => ErroUi::novo("fechar", "O Recap está a fechar."),
        (Recusa::Ocupado, Tipo::Pergunta) => ErroUi::novo("ocupado", "O Claude ainda está a responder à pergunta anterior."),
        (Recusa::Ocupado, Tipo::Exercicios) => ErroUi::novo("ocupado", "Os exercícios desta aula já estão a ser feitos."),
        (Recusa::PorGuardar, Tipo::Pergunta) => ErroUi::novo("porGuardar", "A resposta anterior ainda não ficou guardada. Guarda-a, ou deita-a fora, antes de perguntares outra coisa."),
        (Recusa::PorGuardar, Tipo::Exercicios) => ErroUi::novo("porGuardar", "Os exercícios anteriores ainda não ficaram guardados. Guarda-os, ou deita-os fora, antes de pedires outros."),
    }
}

/// A thread entre a fila e a interface: junta os avisos que se acumularam e, quando um trabalho deixa de correr, regista o
/// que ele escreveu, para a vigia não o tomar por uma mudança de fora.
fn passar_avisos(sinais: Receiver<()>, app: Weak<Aplicacao>, avisar: &(dyn Fn(Aviso) + Send + Sync)) {
    let mut antes: HashSet<PathBuf> = HashSet::new();
    while sinais.recv().is_ok() {
        while sinais.try_recv().is_ok() {}
        let Some(app) = app.upgrade() else { return };
        let agora: HashSet<PathBuf> = app.a_correr().into_iter().collect();
        antes.difference(&agora).for_each(|p| app.proprias.registar(p));
        antes = agora;
        drop(app);
        avisar(Aviso::Fila);
    }
}

/// A pessoa já disse que sim a este motivo. Quem leu que a aula a ser processada continua depois sabe o mesmo das que esperam.
fn aceite(motivo: &str, aceites: &[String]) -> bool {
    aceites.iter().any(|a| a == motivo || (a == "aProcessar" && motivo == "emEspera"))
}

/// Porque é que se deve perguntar antes de fechar, se for caso disso, pelo estado de cada trabalho e se fechar perde o que ele fez.
pub fn motivo_de(jobs: impl Iterator<Item = (EstadoJob, bool)>) -> Option<&'static str> {
    let mut motivo = None;
    for (estado, por_guardar) in jobs {
        if por_guardar {
            return Some("porGuardar");
        }
        if estado == EstadoJob::ACorrer {
            motivo = Some("aProcessar");
        }
    }
    motivo
}

/// O caminho sem nada que o desvie: absoluto, sem `..`, e sem escondidos nem `:` (fluxos do NTFS) nos dois últimos nomes.
fn limpar_caminho(caminho: &str) -> Option<PathBuf> {
    let p = Path::new(caminho);
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) || caminho.contains('\0') {
        return None;
    }
    let p: PathBuf = p.components().collect();
    let nomes: Vec<String> = p.components().rev().take(2).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    (nomes.len() == 2 && nomes.iter().all(|n| !n.starts_with('.') && !n.contains(':'))).then_some(p)
}

/// Tira uma cadeira que acabámos de criar e que ainda só tem o `cadeira.json`. Com mais alguma coisa lá dentro, fica.
fn desfazer_cadeira(pasta: &Path) {
    if disco::listar(pasta).is_ok_and(|l| l.iter().all(|e| e.nome == "cadeira.json")) {
        let _ = disco::remover_ficheiro(&pasta.join("cadeira.json"));
        disco::remover_pasta_vazia(pasta);
    }
}

/// A pasta `_recap`, que não é uma cadeira.
fn e_do_sistema(p: &Path) -> bool {
    p.file_name().is_none_or(|n| n.to_string_lossy().to_lowercase() == "_recap")
}

fn so_videos() -> String {
    "Só são aceites vídeos .mp4, .mov, .m4v ou .mkv.".to_string()
}

fn e_video(p: &Path) -> bool {
    let extensao = p.extension().map(|e| e.to_string_lossy().to_lowercase());
    extensao.is_some_and(|e| EXTENSOES.contains(&e.as_str())) && e_ficheiro(p)
}

/// O nome do ficheiro, venha o caminho do Mac ou do Windows.
fn nome_do_video(caminho: &str) -> String {
    caminho.rsplit(['/', '\\']).next().unwrap_or(caminho).to_string()
}

/// O dia da gravação: o mais antigo entre a criação e a última alteração (copiar um vídeo dá-lhe uma criação nova).
fn data_do_ficheiro(p: &Path) -> Option<DateTime<Local>> {
    let m = std::fs::metadata(caminho_fs(p)).ok()?;
    [m.created(), m.modified()].into_iter().flatten().min().map(DateTime::from)
}

fn titulo_valido(t: &str) -> R<String> {
    let t = t.trim();
    if t.is_empty() {
        Err(ErroUi::novo("titulo", "Falta o título da aula."))
    } else {
        Ok(t.to_string())
    }
}

/// Se o dia é o do ficheiro, vale também a hora dele (é ela que ordena as aulas do mesmo dia); senão, o meio-dia.
fn data_da_aula(dia: &str, do_ficheiro: Option<DateTime<Local>>) -> R<DateTime<Local>> {
    let erro = || ErroUi::novo("data", "A data da aula não é válida.");
    let dia = NaiveDate::parse_from_str(dia, "%Y-%m-%d").map_err(|_| erro())?;
    match do_ficheiro {
        Some(d) if d.date_naive() == dia => Ok(d),
        _ => dia.and_hms_opt(12, 0, 0).and_then(|d| Local.from_local_datetime(&d).earliest()).ok_or_else(erro),
    }
}

/// A língua de uma cadeira nova, que é obrigatória; `None` para uma que já existe.
fn idioma_da_cadeira(nova: bool, idioma: Option<&str>) -> R<Option<IdiomaAula>> {
    if !nova {
        return Ok(None);
    }
    let i = idioma.and_then(|c| IdiomaAula::TODOS.into_iter().find(|i| i.codigo() == c));
    i.map(Some).ok_or_else(|| ErroUi::novo("idioma", "Diz em que língua são dadas as aulas desta cadeira."))
}
