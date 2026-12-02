//! O `fila.json`: os trabalhos por acabar (à espera, a correr, falhados), para voltarem quando a app se abrir.

use super::job::{EstadoJob, Etapa, Fase, Job, Trabalho};
use crate::disco::{caminho_fs, criar_pastas, existe, falta, gravar, ler, Documento, ErroDisco};
use crate::geracao::APONTAMENTOS_MD;
use crate::modelos::AulaMeta;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;

/// Com tantas mortes seguidas da app a meio dele, um trabalho já não corre sozinho.
const QUEDAS_MAXIMAS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Estado {
    EmEspera,
    ACorrer,
    Falhou,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JobGuardado {
    id: Uuid,
    pasta_aula: PathBuf,
    titulo: String,
    video: Option<PathBuf>,
    gerar_apontamentos: bool,
    so_apontamentos: bool,
    estado: Estado,
    erro: Option<String>,
    etapa_falhada: Option<Etapa>,
    #[serde(default)]
    quedas: u32,
    #[serde(default)]
    avisos_transcricao: Vec<String>,
    /// Os apontamentos estavam a ser gerados (ver `Trabalho::a_gerar_desde`).
    #[serde(default)]
    a_gerar: bool,
    ultima_geracao: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub(super) struct Guardada {
    jobs: Vec<JobGuardado>,
}

impl Guardada {
    /// Os acabados e os cancelados não entram. Ao fechar a app, o que está a correr fica só à espera: não foi uma queda.
    pub fn de(trabalhos: &[Trabalho], a_fechar: bool) -> Guardada {
        let jobs = trabalhos.iter().filter_map(|t| {
            let estado = match t.estado {
                EstadoJob::EmEspera | EstadoJob::Pausado => Estado::EmEspera,
                EstadoJob::ACorrer if a_fechar => Estado::EmEspera,
                EstadoJob::ACorrer => Estado::ACorrer,
                EstadoJob::Falhou => Estado::Falhou,
                EstadoJob::Concluido | EstadoJob::Cancelado => return None,
            };
            Some(JobGuardado {
                id: t.id,
                pasta_aula: t.job.pasta_aula.clone(),
                titulo: t.job.titulo.clone(),
                video: t.job.video.clone(),
                gerar_apontamentos: t.job.gerar_apontamentos,
                so_apontamentos: t.job.so_apontamentos,
                estado,
                erro: t.erro.clone(),
                etapa_falhada: Etapa::TODAS.into_iter().find(|&e| t.fase(e) == Fase::Falhou),
                quedas: t.quedas,
                avisos_transcricao: t.avisos_transcricao.clone(),
                a_gerar: t.a_gerar_desde.is_some(),
                ultima_geracao: t.a_gerar_desde.flatten(),
            })
        });
        Guardada { jobs: jobs.collect() }
    }

    /// Sem ficheiro, a fila está vazia. Um que está em uso (um antivírus) tenta-se mais umas vezes antes de desistir dele.
    pub fn ler(ficheiro: &Path) -> Result<Guardada, ErroDisco> {
        let mut tentativa = 1;
        loop {
            match ler::<Guardada>(ficheiro) {
                Ok(d) => return Ok(d.valor),
                Err(ErroDisco::NaoExiste) => return Ok(Guardada::default()),
                Err(ErroDisco::PorLer(_)) if tentativa < 5 => {
                    tentativa += 1;
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(e),
            }
        }
    }

    pub fn gravar(&self, ficheiro: &Path) -> Result<(), ErroDisco> {
        if let Some(pasta) = ficheiro.parent() {
            criar_pastas(pasta)?;
        }
        gravar(ficheiro, &Documento::novo(self.clone()))
    }

    /// Os trabalhos a repor, pela mesma ordem, e o que dizer ao utilizador dos que saíram.
    pub fn repor(self, raiz: &Path) -> (Vec<Trabalho>, Vec<String>) {
        let (mut trabalhos, mut avisos) = (Vec::new(), Vec::new());
        for j in self.jobs {
            // Se falta a própria pasta das aulas (um disco por ligar), não se sabe nada da aula: fica na fila.
            if falta(&j.pasta_aula) && !falta(raiz) {
                avisos.push(format!("A aula \"{}\" já não está na pasta das aulas e saiu da fila.", j.titulo));
            } else if !j.ja_gerou() {
                trabalhos.push(j.repor());
            }
        }
        (trabalhos, avisos)
    }
}

impl JobGuardado {
    /// A app morreu depois de guardar os apontamentos e antes de a fila o saber. Voltar a gerá-los pagava-se outra vez e
    /// punha os novos por cima da cópia dos antigos.
    fn ja_gerou(&self) -> bool {
        if !self.a_gerar || !existe(&self.pasta_aula.join(APONTAMENTOS_MD)) {
            return false;
        }
        ultima_geracao(&self.pasta_aula).is_some_and(|g| Some(g) != self.ultima_geracao)
    }

    fn repor(self) -> Trabalho {
        let job = Job {
            pasta_aula: self.pasta_aula,
            titulo: self.titulo,
            video: self.video,
            gerar_apontamentos: self.gerar_apontamentos,
            so_apontamentos: self.so_apontamentos,
        };
        let mut t = Trabalho::novo(self.id, job);
        t.avisos_transcricao = self.avisos_transcricao;
        t.quedas = self.quedas + u32::from(self.estado == Estado::ACorrer);
        if self.estado == Estado::Falhou {
            t.estado = EstadoJob::Falhou;
            t.erro = self.erro;
            if let Some(e) = self.etapa_falhada {
                t.marcar_falhada(e);
            }
        } else if t.quedas >= QUEDAS_MAXIMAS {
            t.falhar("O Recap fechou-se duas vezes seguidas a meio deste trabalho, por isso ele não recomeçou sozinho. Carrega em \"Tentar de novo\" para insistir.".to_string());
        }
        t
    }
}

/// O identificador da última geração registada no `aula.json`.
pub(super) fn ultima_geracao(aula: &Path) -> Option<Uuid> {
    ler::<AulaMeta>(&aula.join(crate::aula::AULA_JSON)).ok()?.valor.geracoes.last().map(|g| g.id)
}

/// Põe de lado um `fila.json` que não se lê, sem substituir outro que já lá esteja. Devolve o nome com que ficou.
pub(super) fn por_de_lado(ficheiro: &Path) -> Result<String, ErroDisco> {
    let radical = ficheiro.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let nome = (1..1000)
        .map(|n| if n == 1 { format!("{radical}.por-ler.json") } else { format!("{radical}.por-ler-{n}.json") })
        .find(|nome| falta(&ficheiro.with_file_name(nome)))
        .ok_or_else(|| ErroDisco::Escrita("não há um nome livre para o guardar ao lado".to_string()))?;
    std::fs::rename(caminho_fs(ficheiro), caminho_fs(&ficheiro.with_file_name(&nome))).map_err(|e| ErroDisco::Escrita(e.to_string()))?;
    Ok(nome)
}
