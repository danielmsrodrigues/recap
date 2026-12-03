//! Um trabalho da fila (`Job.swift`): o que se pediu, em que etapa vai e o que a interface mostra dele.

use crate::geracao::ApontamentosFeitos;
use crate::modelos::Transcricao;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Etapa {
    Audio,
    Transcricao,
    Apontamentos,
}

impl Etapa {
    pub const TODAS: [Etapa; 3] = [Etapa::Audio, Etapa::Transcricao, Etapa::Apontamentos];

    pub fn nome(self) -> &'static str {
        match self {
            Etapa::Audio => "Extrair áudio",
            Etapa::Transcricao => "Transcrever",
            Etapa::Apontamentos => "Gerar apontamentos",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fase {
    #[default]
    Pendente,
    EmCurso,
    Concluida,
    Saltada,
    Falhou,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EstadoJob {
    EmEspera,
    ACorrer,
    /// Já transcrito; os apontamentos esperam que o Claude volte a estar disponível (ver `Fila::pausa`).
    Pausado,
    Concluido,
    Cancelado,
    /// A mensagem está em `JobVista::erro`.
    Falhou,
}

/// O que se pede à fila: transcrever um vídeo, gerar os apontamentos, ou as duas coisas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub pasta_aula: PathBuf,
    pub titulo: String,
    /// Sem ele, o vídeo é o do `aula.json`.
    pub video: Option<PathBuf>,
    /// Gerar os apontamentos no fim (desligado = só transcrever).
    pub gerar_apontamentos: bool,
    /// (Re)gerar: a transcrição tem de existir.
    pub so_apontamentos: bool,
}

impl Job {
    pub fn novo(pasta_aula: PathBuf, titulo: &str, video: Option<PathBuf>, gerar_apontamentos: bool) -> Job {
        Job { pasta_aula, titulo: titulo.to_string(), video, gerar_apontamentos, so_apontamentos: false }
    }

    pub fn so_apontamentos(pasta_aula: PathBuf, titulo: &str) -> Job {
        Job { pasta_aula, titulo: titulo.to_string(), video: None, gerar_apontamentos: true, so_apontamentos: true }
    }
}

// ---------------------------------------------------------------------------
// O que a interface vê
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtapaVista {
    pub etapa: Etapa,
    pub nome: &'static str,
    pub fase: Fase,
    /// De 0 a 1; `None` = indeterminado.
    pub progresso: Option<f64>,
    pub detalhe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobVista {
    pub id: Uuid,
    pub pasta_aula: PathBuf,
    pub titulo: String,
    pub estado: EstadoJob,
    pub erro: Option<String>,
    pub avisos: Vec<String>,
    pub etapas: Vec<EtapaVista>,
    /// Os apontamentos a chegar do Claude.
    pub texto: String,
    pub gerar_apontamentos: bool,
    pub so_apontamentos: bool,
    /// Há trabalho feito que ainda não está na pasta da aula: tirar este trabalho da fila perde-o.
    pub por_guardar: bool,
    /// O mesmo, e nem no `fila.json` está: fechar a app também o perde.
    #[serde(skip)]
    pub perde_se_ao_fechar: bool,
}

// ---------------------------------------------------------------------------
// Por dentro
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct EstadoEtapa {
    fase: Fase,
    progresso: Option<f64>,
    detalhe: Option<String>,
}

/// Uma transcrição feita que o disco não deixou gravar, e o vídeo de que saiu: repetir só a volta a gravar.
#[derive(Debug, Clone)]
pub(super) struct PorGravar {
    pub video: PathBuf,
    /// Os bytes do vídeo, para o reconhecer se o mudarem de sítio.
    pub tamanho: u64,
    pub transcricao: Transcricao,
    pub detalhe: String,
}

/// Uns apontamentos feitos pelo Claude que ainda não se guardaram, com o que se avisou ao fazê-los. Vão para o `fila.json`: fechar
/// a app, ou ela morrer, não os perde.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PorGuardar {
    pub feitos: ApontamentosFeitos,
    pub avisos: Vec<String>,
    /// O SHA-256 do `apontamentos.md` que se ia escrever: se for esse que lá está, são estes.
    pub escritos: Option<String>,
    /// Alguém pediu outra vez os apontamentos desta aula (não é o "Tentar de novo"): estes só servem se forem os que se fariam agora.
    pub repetido: bool,
}

impl PorGuardar {
    /// O `fila.json` é a única cópia deles: com a aula fora do sítio, o trabalho espera por ela em vez de sair da fila.
    pub fn sem_a_aula(aula: &Path) -> String {
        format!("A pasta desta aula já não está onde estava ({}). Os apontamentos que o Claude escreveu não se perderam: quando ela voltar, \"Tentar de novo\" guarda-os lá, sem os voltar a pedir.", aula.display())
    }
}

/// Como estava a aula quando se começou a gerar os apontamentos: se a app morrer a meio, vê-se por aqui se já se trocaram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Inicio {
    pub ultima_geracao: Option<Uuid>,
    /// O SHA-256 do `apontamentos.md`; `None` se não havia.
    pub apontamentos: Option<String>,
}

#[derive(Debug)]
pub(super) struct Trabalho {
    pub id: Uuid,
    pub job: Job,
    pub estado: EstadoJob,
    pub erro: Option<String>,
    etapas: [EstadoEtapa; 3],
    pub texto: String,
    /// Separados porque a transcrição se reutiliza: o que se avisou dela continua a valer ao repetir os apontamentos.
    pub avisos_transcricao: Vec<String>,
    pub avisos_apontamentos: Vec<String>,
    /// Sobe de cada vez que se começa, cancela ou repete: o que chegar de uma corrida antiga já não conta.
    pub corrida: u64,
    pub cancelado: Arc<AtomicBool>,
    /// Vezes seguidas em que a app morreu com este trabalho a correr.
    pub quedas: u32,
    /// Há uma geração começada que não se sabe como acabou. Só se limpa quando se souber (ou ao cancelar).
    pub a_gerar_desde: Option<Inicio>,
    /// Trabalho feito que falta pôr no disco. Fica aqui até lá estar, falhe o que falhar.
    pub por_gravar: Option<PorGravar>,
    pub por_guardar: Option<PorGuardar>,
}

impl Trabalho {
    pub fn novo(id: Uuid, job: Job) -> Trabalho {
        let mut t = Trabalho {
            id,
            job,
            estado: EstadoJob::EmEspera,
            erro: None,
            etapas: Default::default(),
            texto: String::new(),
            avisos_transcricao: Vec::new(),
            avisos_apontamentos: Vec::new(),
            corrida: 0,
            cancelado: Arc::default(),
            quedas: 0,
            a_gerar_desde: None,
            por_gravar: None,
            por_guardar: None,
        };
        t.reiniciar();
        t
    }

    pub fn ativo(&self) -> bool {
        matches!(self.estado, EstadoJob::EmEspera | EstadoJob::ACorrer | EstadoJob::Pausado)
    }

    pub fn reiniciar(&mut self) {
        self.estado = EstadoJob::EmEspera;
        self.erro = None;
        self.texto.clear();
        self.avisos_apontamentos.clear();
        self.etapas = Default::default();
        self.corrida += 1;
        self.cancelado = Arc::default();
        if self.job.so_apontamentos {
            self.saltar(Etapa::Audio, None);
            self.saltar(Etapa::Transcricao, None);
        }
        if !self.job.gerar_apontamentos {
            self.saltar(Etapa::Apontamentos, None);
        }
    }

    pub fn fase(&self, e: Etapa) -> Fase {
        self.etapas[e as usize].fase
    }

    pub fn iniciar(&mut self, e: Etapa, detalhe: Option<String>, progresso: Option<f64>) {
        self.etapas[e as usize] = EstadoEtapa { fase: Fase::EmCurso, progresso, detalhe };
    }

    /// Só o progresso, abaixo de meio ponto, não se vê na barra: devolve `false` se não mudou nada.
    pub fn progredir(&mut self, e: Etapa, progresso: f64) -> bool {
        let etapa = &mut self.etapas[e as usize];
        let quase_igual = etapa.progresso.is_some_and(|atual| progresso < 1.0 && (progresso - atual).abs() < 0.005);
        if etapa.fase != Fase::EmCurso || quase_igual || etapa.progresso == Some(progresso) {
            return false;
        }
        etapa.progresso = Some(progresso);
        true
    }

    pub fn detalhar(&mut self, e: Etapa, progresso: Option<f64>, detalhe: String) {
        let etapa = &mut self.etapas[e as usize];
        if etapa.fase == Fase::EmCurso {
            etapa.progresso = progresso;
            etapa.detalhe = Some(detalhe);
        }
    }

    pub fn concluir(&mut self, e: Etapa, detalhe: String) {
        self.etapas[e as usize] = EstadoEtapa { fase: Fase::Concluida, progresso: Some(1.0), detalhe: Some(detalhe) };
    }

    pub fn saltar(&mut self, e: Etapa, detalhe: Option<&str>) {
        self.etapas[e as usize] = EstadoEtapa { fase: Fase::Saltada, progresso: None, detalhe: detalhe.map(String::from) };
    }

    /// Os apontamentos ficam por fazer até o Claude voltar.
    pub fn pausar(&mut self) {
        self.estado = EstadoJob::Pausado;
        self.etapas[Etapa::Apontamentos as usize] =
            EstadoEtapa { detalhe: Some("À espera de que o Claude volte a estar disponível".to_string()), ..Default::default() };
    }

    /// Marca como falhada a etapa em curso (ou, se nenhuma tinha começado, a próxima).
    pub fn falhar(&mut self, mensagem: String) {
        let na_fase = |f: Fase| Etapa::TODAS.into_iter().find(|&e| self.fase(e) == f);
        if let Some(e) = na_fase(Fase::EmCurso).or_else(|| na_fase(Fase::Pendente)) {
            self.marcar_falhada(e);
        }
        self.estado = EstadoJob::Falhou;
        self.erro = Some(mensagem);
    }

    pub fn marcar_falhada(&mut self, e: Etapa) {
        self.etapas[e as usize].fase = Fase::Falhou;
    }

    pub fn cancelar(&mut self) {
        self.estado = EstadoJob::Cancelado;
        self.a_gerar_desde = None;
        self.texto.clear();
        self.parar_etapas();
    }

    /// O que estava a meio volta a pendente.
    pub fn parar_etapas(&mut self) {
        for e in self.etapas.iter_mut().filter(|e| e.fase == Fase::EmCurso) {
            *e = EstadoEtapa::default();
        }
    }

    /// `gravada`: o `fila.json` tem tudo o que a fila tem de ter.
    pub fn vista(&self, gravada: bool) -> JobVista {
        let etapa = |e: Etapa| {
            let s = &self.etapas[e as usize];
            EtapaVista { etapa: e, nome: e.nome(), fase: s.fase, progresso: s.progresso, detalhe: s.detalhe.clone() }
        };
        JobVista {
            id: self.id,
            pasta_aula: self.job.pasta_aula.clone(),
            titulo: self.job.titulo.clone(),
            estado: self.estado,
            erro: self.erro.clone(),
            avisos: self.avisos_transcricao.iter().chain(&self.avisos_apontamentos).cloned().collect(),
            etapas: Etapa::TODAS.into_iter().map(etapa).collect(),
            texto: self.texto.clone(),
            gerar_apontamentos: self.job.gerar_apontamentos,
            so_apontamentos: self.job.so_apontamentos,
            por_guardar: self.por_gravar.is_some() || self.por_guardar.is_some(),
            perde_se_ao_fechar: self.por_gravar.is_some() || (self.por_guardar.is_some() && !gravada),
        }
    }
}
