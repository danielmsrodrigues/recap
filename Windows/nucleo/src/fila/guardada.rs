//! O `fila.json`: os trabalhos por acabar (à espera, a correr, falhados), para voltarem quando a app se abrir.

use super::job::{EstadoJob, Etapa, Fase, Inicio, Job, PorGuardar, Trabalho};
use crate::aula::AULA_JSON;
use crate::disco::{caminho_fs, criar_pastas, falta, gravar, insistir, ler, ler_bytes, Documento, ErroDisco};
use crate::geracao::APONTAMENTOS_MD;
use crate::modelos::AulaMeta;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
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
    /// Os apontamentos estavam a ser gerados (ver `Inicio`), e como estava a aula quando começaram.
    #[serde(default)]
    a_gerar: bool,
    ultima_geracao: Option<Uuid>,
    apontamentos_antes: Option<String>,
    #[serde(default)]
    por_guardar: Option<PorGuardar>,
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
                ultima_geracao: t.a_gerar_desde.as_ref().and_then(|i| i.ultima_geracao),
                apontamentos_antes: t.a_gerar_desde.as_ref().and_then(|i| i.apontamentos.clone()),
                por_guardar: t.por_guardar.clone(),
            })
        });
        Guardada { jobs: jobs.collect() }
    }

    /// Sem ficheiro, a fila está vazia.
    pub fn ler(ficheiro: &Path) -> Result<Guardada, ErroDisco> {
        match insistir(|| ler::<Guardada>(ficheiro)) {
            Ok(d) => Ok(d.valor),
            Err(ErroDisco::NaoExiste) => Ok(Guardada::default()),
            Err(e) => Err(e),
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
                if j.por_guardar.is_some() {
                    let mut t = j.repor();
                    t.reiniciar();
                    t.falhar(PorGuardar::sem_a_aula(&t.job.pasta_aula));
                    trabalhos.push(t);
                    continue;
                }
                avisos.push(format!("A aula \"{}\" já não está na pasta das aulas e saiu da fila.", j.titulo));
            } else {
                trabalhos.push(j.repor());
            }
        }
        (trabalhos, avisos)
    }
}

impl JobGuardado {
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
        t.a_gerar_desde = self.a_gerar.then_some(Inicio { ultima_geracao: self.ultima_geracao, apontamentos: self.apontamentos_antes });
        t.por_guardar = self.por_guardar;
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

/// Se os apontamentos se trocaram desde o `Inicio` de uma geração interrompida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum JaGerou {
    Nao,
    /// Trocaram-se e a geração ficou no `aula.json`: não falta nada.
    Sim,
    /// Só se sabe que são outros (a app morreu antes do `aula.json`, ou alguém os mudou).
    Mudaram,
}

pub(super) fn sha256(dados: &[u8]) -> String {
    Sha256::digest(dados).iter().map(|b| format!("{b:02x}")).collect()
}

impl Inicio {
    pub fn de(aula: &Path) -> Result<Inicio, ErroDisco> {
        let apontamentos = match insistir(|| ler_bytes(&aula.join(APONTAMENTOS_MD))) {
            Ok(dados) => Some(sha256(&dados)),
            Err(ErroDisco::NaoExiste) => None,
            Err(e) => return Err(e),
        };
        let meta = insistir(|| ler::<AulaMeta>(&aula.join(AULA_JSON)))?.valor;
        Ok(Inicio { ultima_geracao: meta.geracoes.last().map(|g| g.id), apontamentos })
    }

    /// Gerar outra vez depois de trocados pagava-se de novo e punha os novos por cima da cópia dos antigos.
    pub fn ja_gerou(&self, agora: &Inicio) -> JaGerou {
        if agora.apontamentos.is_none() {
            JaGerou::Nao
        } else if agora.ultima_geracao.is_some() && agora.ultima_geracao != self.ultima_geracao {
            JaGerou::Sim
        } else if agora.apontamentos != self.apontamentos {
            JaGerou::Mudaram
        } else {
            JaGerou::Nao
        }
    }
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
