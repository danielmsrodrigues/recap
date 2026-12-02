//! Uma passagem de um trabalho pelas etapas, do vídeo aos apontamentos (`PipelineRunner.executar`). Corre na thread da
//! fila e só escreve no trabalho enquanto for a corrida dele: depois de cancelado ou repetido, o que disser já não conta.

use super::guardada::ultima_geracao;
use super::job::{EstadoJob, Etapa, Job, PorGravar, Trabalho};
use super::Interior;
use crate::aula::{self, ErroAula};
use crate::claude::ErroClaude;
use crate::disco::{falta, ErroDisco};
use crate::geracao::{gerar_apontamentos_com, ErroGeracao, Progresso};
use crate::modelos::{formatar_duracao, Segmento, Transcricao};
use crate::modelos_whisper::{ErroDescarga, ModeloWhisper};
use crate::motor::ErroMotor;
use crate::servicos::Motor;
use crate::transcricao::{transcrever, ErroTranscricao, IdiomaAula, ResultadoTranscricao};
use chrono::Utc;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use uuid::Uuid;

/// O motor que fica aberto de uma aula para a outra.
pub(super) struct MotorAberto {
    pub motor: Box<dyn Motor>,
    pub modelo: ModeloWhisper,
    /// Aberto no processador porque o da placa gráfica falhou a meio: serve só para essa aula.
    pub de_recurso: bool,
}

pub(super) enum Fim {
    Feito,
    /// Falta gerar os apontamentos, e o Claude não está disponível.
    Pausado,
}

pub(super) enum Erro {
    Cancelado,
    /// O Claude falhou de uma maneira que os pedidos seguintes também falhavam.
    SemClaude(String),
    Falha(String),
}

impl From<ErroAula> for Erro {
    fn from(e: ErroAula) -> Self {
        Erro::Falha(e.to_string())
    }
}

impl From<ErroClaude> for Erro {
    fn from(e: ErroClaude) -> Self {
        match e {
            ErroClaude::Cancelado => Erro::Cancelado,
            e if e.afeta_os_proximos_pedidos() => Erro::SemClaude(e.to_string()),
            e => Erro::Falha(e.to_string()),
        }
    }
}

impl From<ErroGeracao> for Erro {
    fn from(e: ErroGeracao) -> Self {
        match e {
            ErroGeracao::Cancelado => Erro::Cancelado,
            ErroGeracao::Claude(e) => e.into(),
            e => Erro::Falha(e.to_string()),
        }
    }
}

/// O aviso de um vídeo cujo som acabou muito antes do que ele diz ter (cortado, ou estragado a meio).
pub fn aviso_de_leitura_curta(declarada: f64, lida: f64) -> Option<String> {
    (declarada - lida > 60.0 && lida < declarada * 0.95).then(|| {
        format!(
            "O vídeo diz ter {}, mas só se conseguiu ler {} de som. A transcrição pode estar incompleta.",
            formatar_duracao(declarada),
            formatar_duracao(lida)
        )
    })
}

pub(super) struct Corrida<'a> {
    pub interior: &'a Interior,
    pub id: Uuid,
    pub numero: u64,
    pub job: Job,
    pub cancelado: Arc<AtomicBool>,
}

impl Corrida<'_> {
    /// Muda o trabalho e avisa a interface.
    fn mudar(&self, f: impl FnOnce(&mut Trabalho)) {
        if self.se_ainda_for(f).is_some() {
            self.interior.notificar();
        }
    }

    /// Muda o trabalho; a interface só é avisada se não o foi há pouco (o texto e o progresso chegam aos bocadinhos).
    fn mudar_aos_poucos(&self, f: impl FnOnce(&mut Trabalho) -> bool) {
        if self.se_ainda_for(f) == Some(true) {
            self.interior.notificar_sem_pressa();
        }
    }

    fn se_ainda_for<T>(&self, f: impl FnOnce(&mut Trabalho) -> T) -> Option<T> {
        let mut e = self.interior.estado();
        e.jobs.iter_mut().find(|t| t.id == self.id && t.corrida == self.numero && t.estado == EstadoJob::ACorrer).map(f)
    }

    fn verificar(&self) -> Result<(), Erro> {
        if self.cancelado.load(Ordering::SeqCst) {
            Err(Erro::Cancelado)
        } else {
            Ok(())
        }
    }

    pub fn executar(&self, motor: &mut Option<MotorAberto>) -> Result<Fim, Erro> {
        let pasta = self.job.pasta_aula.as_path();
        self.obter_transcricao(pasta, motor)?;
        self.verificar()?;
        if !self.job.gerar_apontamentos {
            return Ok(Fim::Feito);
        }
        if self.interior.estado().pausa.is_some() {
            return Ok(Fim::Pausado);
        }
        self.gerar(pasta)?;
        Ok(Fim::Feito)
    }

    // MARK: Transcrição

    /// Deixa a aula com transcrição. A que já existe reutiliza-se; só se refaz apagando o `transcricao.json`.
    fn obter_transcricao(&self, pasta: &Path, motor: &mut Option<MotorAberto>) -> Result<(), Erro> {
        if let Some(existente) = aula::ler_transcricao(pasta)? {
            self.mudar(|t| {
                t.saltar(Etapa::Audio, Some("Transcrição já existente"));
                t.saltar(Etapa::Transcricao, Some("Reutilizada de transcricao.json"));
            });
            if let Err(e) = aula::completar_transcricao(pasta, &existente) {
                let aviso = aviso_de_meta(&e);
                self.mudar(|t| {
                    if !t.avisos_transcricao.contains(&aviso) {
                        t.avisos_transcricao.push(aviso);
                    }
                });
            }
            return Ok(());
        }
        if self.job.so_apontamentos {
            return Err(ErroGeracao::SemTranscricao.into());
        }
        let aberta = aula::abrir(&self.interior.servicos.biblioteca(), pasta)?;
        let idioma = aberta.idioma();
        let da_aula = || aberta.aula.meta.video.as_ref().map(|v| PathBuf::from(&v.caminho));
        let video = self.job.video.clone().filter(|v| !falta(v)).or_else(da_aula).filter(|v| !falta(v));

        // Uma transcrição já feita que só não se conseguiu gravar, se ainda for do mesmo vídeo e da mesma língua.
        let guardada = self.se_ainda_for(|t| t.por_gravar.take()).flatten();
        let feita = guardada.filter(|g| g.transcricao.idioma == idioma.codigo() && Some(&g.video) == video.as_ref());

        self.mudar(|t| t.iniciar(Etapa::Audio, None, None));
        let video = video.ok_or_else(|| Erro::Falha("O vídeo desta aula não foi encontrado. Localiza-o na aula e tenta de novo.".to_string()))?;
        let feita = match feita {
            Some(f) => f,
            None => self.transcrever(&video, idioma, &aberta.cadeira.meta.glossario, motor)?,
        };
        self.verificar()?;
        match aula::guardar_transcricao(pasta, &feita.transcricao) {
            Ok(meta) => self.mudar(|t| {
                if let Err(e) = meta {
                    t.avisos_transcricao.push(aviso_de_meta(&e));
                }
                t.concluir(Etapa::Audio, format!("{} de áudio", formatar_duracao(feita.transcricao.duracao)));
                t.concluir(Etapa::Transcricao, feita.detalhe);
                t.quedas = 0;
            }),
            Err(_) if falta(pasta) => return Err(ErroAula::Desapareceu.into()),
            Err(e) => {
                self.se_ainda_for(|t| t.por_gravar = Some(feita));
                return Err(Erro::Falha(format!("Não foi possível guardar a transcrição: {e}. Ela não se perdeu: \"Tentar de novo\" volta só a gravá-la.")));
            }
        }
        self.interior.guardar();
        Ok(())
    }

    fn transcrever(&self, video: &Path, idioma: IdiomaAula, glossario: &str, motor: &mut Option<MotorAberto>) -> Result<PorGravar, Erro> {
        let servicos = &self.interior.servicos;
        self.mudar(|t| t.avisos_transcricao.clear());
        let mut fonte = servicos.abrir_audio(video).map_err(|e| Erro::Falha(e.to_string()))?;
        let declarada = fonte.duracao();
        let detalhe = if declarada > 0.0 { format!("{} de áudio", formatar_duracao(declarada)) } else { "Áudio encontrado".to_string() };
        self.mudar(|t| t.concluir(Etapa::Audio, detalhe));
        self.verificar()?;

        let modelo = servicos.modelo();
        self.mudar(|t| t.iniciar(Etapa::Transcricao, Some(format!("A preparar o modelo {}…", modelo.nome())), None));
        // O antigo sai da memória antes de entrar o novo.
        if motor.as_ref().is_some_and(|m| m.modelo != modelo || !m.motor.utilizavel()) {
            *motor = None;
        }
        let inicio = servicos.agora();
        let mut tentar = |motor: &mut Option<MotorAberto>| -> Result<Result<ResultadoTranscricao, ErroTranscricao>, Erro> {
            let aberto = match motor {
                Some(m) => m,
                None => motor.insert(self.abrir_motor(modelo, false)?),
            };
            if let Some(motivo) = aberto.motor.motivo_sem_gpu().filter(|_| !aberto.de_recurso) {
                let aviso = format!("A transcrição está a usar o processador, que é mais lento. {motivo}");
                self.mudar(|t| t.avisos_transcricao.push(aviso));
            }
            self.mudar(|t| t.detalhar(Etapa::Transcricao, Some(0.0), "A transcrever…".to_string()));
            let progresso = |p: f64| self.mudar_aos_poucos(|t| t.progredir(Etapa::Transcricao, p));
            Ok(transcrever(fonte.as_mut(), aberto.motor.as_mut(), glossario, idioma, &progresso, &self.cancelado))
        };

        let mut resultado = tentar(motor)?;
        if let Err(ErroTranscricao::Motor(e)) = &resultado {
            let com_placa = motor.as_ref().is_some_and(|m| m.motor.motivo_sem_gpu().is_none());
            // Sem sítio para escrever o som, outro motor falhava igual.
            if com_placa && !matches!(e, ErroMotor::Disco(_)) {
                self.verificar()?;
                let aviso = format!("O motor da placa gráfica falhou e a transcrição desta aula recomeçou no processador, que é mais lento. {e}");
                self.mudar(|t| t.avisos_transcricao.push(aviso));
                *motor = None;
                *motor = Some(self.abrir_motor(modelo, true)?);
                resultado = tentar(motor)?;
            }
        }
        let r = resultado.map_err(|e| match e {
            ErroTranscricao::Cancelado => Erro::Cancelado,
            e => Erro::Falha(e.to_string()),
        })?;

        if let Some(aviso) = aviso_de_leitura_curta(declarada, r.duracao_lida) {
            self.mudar(|t| t.avisos_transcricao.push(aviso));
        }
        let demorou = formatar_duracao(servicos.agora().saturating_sub(inicio).as_secs_f64());
        // Só os tempos e o texto: no Windows não se identificam vozes.
        let limpos = r.segmentos.into_iter().map(|s| Segmento { orador: None, extra: Default::default(), ..s });
        let transcricao = Transcricao {
            idioma: idioma.codigo().to_string(),
            modelo: modelo.ficheiro().to_string(),
            duracao: r.duracao_lida,
            criada_em: Utc::now(),
            segmentos: limpos.collect(),
            extra: Default::default(),
        };
        Ok(PorGravar { video: video.to_path_buf(), detalhe: format!("{} segmentos em {demorou}", transcricao.segmentos.len()), transcricao })
    }

    /// Descarrega o modelo, se faltar, e abre o motor com ele.
    fn abrir_motor(&self, modelo: ModeloWhisper, so_processador: bool) -> Result<MotorAberto, Erro> {
        let servicos = &self.interior.servicos;
        let nome = modelo.nome();
        let progresso = |p: f32| {
            if p < 1.0 {
                self.mudar_aos_poucos(|t| {
                    let detalhe = format!("A descarregar o modelo {nome}… {:.0}%", p * 100.0);
                    t.detalhar(Etapa::Transcricao, Some(f64::from(p)), detalhe);
                    true
                });
            }
        };
        let ficheiro = servicos.garantir_modelo(modelo, &progresso, &self.cancelado).map_err(|e| match e {
            ErroDescarga::Cancelado => Erro::Cancelado,
            e => Erro::Falha(e.to_string()),
        })?;
        self.verificar()?;
        self.mudar(|t| t.detalhar(Etapa::Transcricao, None, "A carregar o modelo (na primeira vez pode demorar alguns minutos)…".to_string()));
        let motor = servicos.abrir_motor(&ficheiro, so_processador, self.cancelado.clone()).map_err(|e| match e {
            ErroMotor::Cancelado => Erro::Cancelado,
            e => Erro::Falha(e.to_string()),
        })?;
        Ok(MotorAberto { motor, modelo, de_recurso: so_processador })
    }

    // MARK: Apontamentos

    fn gerar(&self, pasta: &Path) -> Result<(), Erro> {
        let servicos = &self.interior.servicos;
        let ultima = ultima_geracao(pasta);
        self.mudar(|t| {
            t.texto.clear();
            t.avisos_apontamentos.clear();
            t.iniciar(Etapa::Apontamentos, Some("A preparar o pedido…".to_string()), None);
            t.a_gerar_desde = Some(ultima);
        });
        self.interior.guardar();
        let claude = servicos.claude()?;
        let aviso = |p: Progresso| match p {
            Progresso::Texto(novo) => self.mudar_aos_poucos(|t| {
                t.texto.push_str(&novo);
                true
            }),
            Progresso::Recomecar => self.mudar(|t| t.texto.clear()),
            Progresso::Detalhe(d) => self.mudar(|t| t.detalhar(Etapa::Apontamentos, None, d)),
            Progresso::Aviso(a) => self.mudar(|t| t.avisos_apontamentos.push(a)),
        };
        let g = gerar_apontamentos_com(
            pasta,
            &servicos.biblioteca(),
            claude.as_ref(),
            servicos.paginas_pdf(),
            &servicos.opcoes_geracao(),
            &aviso,
            &self.cancelado,
        )?;
        let mut resumo = g.resumo();
        if g.modelo_servido != g.modelo_pedido {
            resumo.push_str(&format!(" · servido por {} (fallback)", g.modelo_servido));
        }
        self.mudar(|t| {
            t.concluir(Etapa::Apontamentos, resumo);
            t.texto.clear();
        });
        Ok(())
    }
}

fn aviso_de_meta(e: &ErroDisco) -> String {
    format!("A transcrição ficou guardada, mas não a duração no aula.json: {e}.")
}
