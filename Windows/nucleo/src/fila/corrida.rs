//! Uma passagem de um trabalho pelas etapas, do vídeo aos apontamentos (`PipelineRunner.executar`). Corre na thread da
//! fila e só escreve no trabalho enquanto for a corrida dele: depois de cancelado ou repetido, o que disser já não conta.

use super::guardada::{sha256, JaGerou};
use super::job::{EstadoJob, Etapa, Inicio, Job, PorGravar, PorGuardar, Trabalho};
use super::Interior;
use crate::aula::{self, ErroAula};
use crate::claude::ErroClaude;
use crate::disco::{falta, tamanho, ErroDisco};
use crate::biblioteca::mesmo_caminho;
use crate::geracao::{fazer_apontamentos, guardar_apontamentos, ApontamentosFeitos, ErroGeracao, Progresso};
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
    /// Não se trocaram os apontamentos do Mac: repetir dava no mesmo, e não se promete outra coisa.
    FicaramOsDoMac(String),
    /// Há apontamentos por guardar de quando a app se fechou, e os da aula já não são os que lá estavam.
    MudaramEntretanto,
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
            e @ ErroGeracao::GuiaDoMacEntretanto => Erro::FicaramOsDoMac(e.to_string()),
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

    /// O que ficou feito nesta corrida regista-se mesmo que a tenham cancelado entretanto.
    fn registar(&self, f: impl FnOnce(&mut Trabalho)) {
        {
            let mut e = self.interior.estado();
            let esta = |t: &&mut Trabalho| {
                t.id == self.id && t.corrida == self.numero && matches!(t.estado, EstadoJob::ACorrer | EstadoJob::Cancelado)
            };
            if let Some(t) = e.jobs.iter_mut().find(esta) {
                f(t);
            }
        }
        self.interior.notificar();
    }

    /// O trabalho esteja como estiver, ou o que tomou o lugar dele na mesma aula: para o que já se fez e falta pôr no disco.
    /// (Os apontamentos por guardar são só do próprio trabalho: ver `do_proprio`.)
    fn no_trabalho<T: Default>(&self, f: impl FnOnce(&mut Trabalho) -> T) -> T {
        let mut e = self.interior.estado();
        let i = e.jobs.iter().position(|t| t.id == self.id);
        let i = i.or_else(|| e.jobs.iter().position(|t| mesmo_caminho(&t.job.pasta_aula, &self.job.pasta_aula)));
        i.map(|i| f(&mut e.jobs[i])).unwrap_or_default()
    }

    /// O mesmo, mas nunca o trabalho que lhe tomou o lugar.
    fn do_proprio<T: Default>(&self, f: impl FnOnce(&mut Trabalho) -> T) -> T {
        self.interior.estado().jobs.iter_mut().find(|t| t.id == self.id).map(f).unwrap_or_default()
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
        if falta(pasta) && self.do_proprio(|t| t.por_guardar.is_some()) {
            return Err(Erro::Falha(PorGuardar::sem_a_aula(pasta)));
        }
        self.obter_transcricao(pasta, motor).map_err(|e| match e {
            Erro::Falha(m) if self.no_trabalho(|t| t.por_gravar.is_some()) => Erro::Falha(format!(
                "{m} A transcrição não se perdeu: enquanto este trabalho estiver na fila e o Recap aberto, \"Tentar de novo\" só a volta a gravar."
            )),
            e => e,
        })?;
        if !self.job.gerar_apontamentos {
            return Ok(Fim::Feito);
        }
        self.verificar()?;
        self.gerar(pasta).map_err(|e| match e {
            Erro::Falha(m) if self.do_proprio(|t| t.por_guardar.is_some()) => {
                let aberto = if self.interior.estado().gravada { "" } else { " e o Recap aberto" };
                Erro::Falha(format!("{m} Os apontamentos novos não se perderam: enquanto este trabalho estiver na fila{aberto}, \"Tentar de novo\" só os volta a guardar."))
            }
            e => e,
        })
    }

    // MARK: Transcrição

    /// Deixa a aula com transcrição. A que já existe reutiliza-se; só se refaz apagando o `transcricao.json`.
    fn obter_transcricao(&self, pasta: &Path, motor: &mut Option<MotorAberto>) -> Result<(), Erro> {
        if falta(pasta) {
            return Err(ErroAula::Desapareceu.into());
        }
        if let Some(existente) = aula::ler_transcricao(pasta)? {
            self.reutilizar(pasta, &existente);
            return Ok(());
        }
        let por_gravar = self.no_trabalho(|t| t.por_gravar.clone());
        if self.job.so_apontamentos && por_gravar.is_none() {
            return Err(ErroGeracao::SemTranscricao.into());
        }
        let aberta = aula::abrir(&self.interior.servicos.biblioteca(), pasta)?;
        let idioma = aberta.idioma();
        let da_aula = aberta.aula.meta.video.as_ref().map(|v| PathBuf::from(&v.caminho));
        let candidatos: Vec<PathBuf> = self.job.video.iter().cloned().chain(da_aula).collect();
        let video = candidatos.iter().find(|v| !falta(v)).cloned();

        // Uma transcrição já feita que só falta gravar serve se a língua é a mesma e não se escolheu outro vídeo. O dela
        // pode já lá não estar (não faz falta), ou ter mudado de sítio: com o disco cheio, é o que se faz.
        let serve = |p: &PorGravar| {
            let mesmo_video = match &video {
                None => candidatos.iter().any(|v| mesmo_caminho(v, &p.video)),
                Some(v) => mesmo_caminho(v, &p.video) || (falta(&p.video) && p.tamanho > 0 && tamanho(v) == p.tamanho),
            };
            p.transcricao.idioma == idioma.codigo() && (mesmo_video || self.job.so_apontamentos)
        };
        self.mudar(|t| t.iniciar(Etapa::Audio, None, None));
        let feita = match por_gravar {
            Some(p) if serve(&p) => p,
            _ => {
                self.no_trabalho(|t| t.por_gravar = None);
                let video = video.ok_or_else(|| Erro::Falha("O vídeo desta aula não foi encontrado. Localiza-o na aula e tenta de novo.".to_string()))?;
                let feita = self.transcrever(&video, idioma, &aberta.cadeira.meta.glossario, motor)?;
                // Fica no trabalho até estar no disco: são horas do computador.
                self.no_trabalho(|t| t.por_gravar = Some(feita.clone()));
                feita
            }
        };
        self.verificar()?;
        // Enquanto se transcrevia pode ter chegado outra (do Mac, pela nuvem): fica essa.
        if let Some(chegou) = aula::ler_transcricao(pasta)? {
            self.reutilizar(pasta, &chegou);
            return Ok(());
        }
        match aula::guardar_transcricao(pasta, &feita.transcricao) {
            Ok(meta) => {
                self.no_trabalho(|t| t.por_gravar = None);
                self.registar(|t| {
                    if let Err(e) = meta {
                        t.avisos_transcricao.push(aviso_de_meta(&e));
                    }
                    t.concluir(Etapa::Audio, format!("{} de áudio", formatar_duracao(feita.transcricao.duracao)));
                    t.concluir(Etapa::Transcricao, feita.detalhe);
                    t.quedas = 0;
                });
            }
            Err(_) if falta(pasta) => return Err(ErroAula::Desapareceu.into()),
            Err(e) => return Err(Erro::Falha(format!("Não foi possível guardar a transcrição: {e}."))),
        }
        self.interior.guardar();
        Ok(())
    }

    /// A transcrição que está na pasta serve: só se completa o que lhe falte à volta. Uma nossa por gravar já não faz
    /// falta (nem o que se avisou dela).
    fn reutilizar(&self, pasta: &Path, existente: &Transcricao) {
        self.no_trabalho(|t| {
            if t.por_gravar.take().is_some() {
                t.avisos_transcricao.clear();
            }
        });
        let completa = aula::completar_transcricao(pasta, existente);
        self.registar(|t| {
            t.saltar(Etapa::Audio, Some("Transcrição já existente"));
            t.saltar(Etapa::Transcricao, Some("Reutilizada de transcricao.json"));
            t.avisos_transcricao.retain(|a| !a.starts_with(AVISO_DE_META));
            if let Err(e) = completa {
                t.avisos_transcricao.push(aviso_de_meta(&e));
            }
        });
    }

    fn transcrever(&self, video: &Path, idioma: IdiomaAula, glossario: &str, motor: &mut Option<MotorAberto>) -> Result<PorGravar, Erro> {
        let servicos = &self.interior.servicos;
        self.mudar(|t| t.avisos_transcricao.clear());
        let tamanho = tamanho(video);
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
        Ok(PorGravar { video: video.to_path_buf(), tamanho, detalhe: format!("{} segmentos em {demorou}", transcricao.segmentos.len()), transcricao })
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

    fn gerar(&self, pasta: &Path) -> Result<Fim, Erro> {
        self.mudar(|t| {
            t.texto.clear();
            t.avisos_apontamentos.clear();
            t.iniciar(Etapa::Apontamentos, Some("A preparar o pedido…".to_string()), None);
        });
        let inicio = Inicio::de(pasta).map_err(|e| Erro::Falha(format!("Não foi possível ler os apontamentos atuais desta aula: {e}.")))?;
        // Uma geração que a app deixou a meio pode já ter trocado os apontamentos.
        let interrompida = self.no_trabalho(|t| t.a_gerar_desde.clone());
        let mut por_guardar = self.do_proprio(|t| t.por_guardar.clone());
        match interrompida.map_or(JaGerou::Nao, |antes| antes.ja_gerou(&inicio)) {
            // O que interrompeu não chegou a trocar nada. Esquece-se já: se isto ficar à espera do Claude, o que o
            // utilizador editar entretanto não é uma geração.
            JaGerou::Nao => self.registar(|t| t.a_gerar_desde = None),
            // Com uns à espera de se guardarem, só estão feitos se forem esses os que lá estão.
            _ if por_guardar.as_ref().is_some_and(|p| !p.sao(&inicio)) => return Err(Erro::MudaramEntretanto),
            ja => {
                self.registar(|t| {
                    t.a_gerar_desde = None;
                    t.por_guardar = None;
                    t.concluir(Etapa::Apontamentos, "Já estavam gerados".to_string());
                    if ja == JaGerou::Mudaram {
                        t.avisos_apontamentos.push("Os apontamentos já tinham mudado; não se geraram outra vez.".to_string());
                    }
                });
                return Ok(Fim::Feito);
            }
        }
        let transcricao = aula::ler_transcricao(pasta)?.ok_or(ErroGeracao::SemTranscricao)?;
        // Quem pediu outra vez só quer os já feitos se forem os que se fariam agora.
        if let Some(p) = por_guardar.as_ref().filter(|p| p.repetido) {
            let servicos = &self.interior.servicos;
            let lingua = aula::abrir(&servicos.biblioteca(), pasta)?.lingua();
            if !p.feitos.servem(&transcricao, &servicos.opcoes_geracao(), lingua) {
                self.do_proprio(|t| t.por_guardar = None);
                por_guardar = None;
            }
            // Servem: se agora não se conseguirem guardar, "Tentar de novo" já não volta a perguntar.
            self.do_proprio(|t| t.por_guardar.iter_mut().for_each(|p| p.repetido = false));
        }
        // Guardar o que já está feito não precisa do Claude.
        if por_guardar.is_none() && self.interior.estado().pausa.is_some() {
            return Ok(Fim::Pausado);
        }
        self.mudar(|t| t.a_gerar_desde = Some(inicio));
        self.interior.guardar();
        let resultado = self.fazer_e_guardar(pasta, por_guardar);
        // Sabe-se como acabou: os apontamentos trocaram-se, ou estão como estavam. Se a app está a fechar e ficaram uns por guardar,
        // ao abrir é preciso saber se os da aula mudaram.
        let a_fechar = self.interior.estado().a_fechar;
        self.registar(|t| {
            if resultado.is_ok() || !a_fechar || t.por_guardar.is_none() {
                t.a_gerar_desde = None;
            }
            if let Ok(resumo) = &resultado {
                t.concluir(Etapa::Apontamentos, resumo.clone());
                t.texto.clear();
            }
        });
        resultado.map(|_| Fim::Feito)
    }

    /// O Claude acabou de escrever: vai já para o `fila.json`, para não se voltar a pagar se a app se fechar antes de os guardar.
    fn chegaram(&self, pasta: &Path, feitos: &ApontamentosFeitos) {
        let agora = Inicio::de(pasta).ok();
        self.se_ainda_for(|t| {
            let mut avisos = t.avisos_apontamentos.clone();
            avisos.push("Estes apontamentos ficaram sem as explicações 💡: o Recap fechou-se antes de elas chegarem.".to_string());
            t.por_guardar = Some(PorGuardar { feitos: feitos.clone(), avisos, escritos: None, repetido: false });
            // Para se saber, ao abrir, se os da aula mudaram desde aqui.
            t.a_gerar_desde = agora.or(t.a_gerar_desde.take());
        });
        self.interior.guardar();
    }

    /// Devolve o resumo da geração. O que o Claude escreveu fica no trabalho até estar no disco: já se pagou.
    fn fazer_e_guardar(&self, pasta: &Path, por_guardar: Option<PorGuardar>) -> Result<String, Erro> {
        let servicos = &self.interior.servicos;
        let aviso = |p: Progresso| match p {
            Progresso::Texto(novo) => self.mudar_aos_poucos(|t| {
                t.texto.push_str(&novo);
                true
            }),
            Progresso::Recomecar => self.mudar(|t| t.texto.clear()),
            Progresso::Detalhe(d) => self.mudar(|t| t.detalhar(Etapa::Apontamentos, None, d)),
            Progresso::Aviso(a) => self.mudar(|t| t.avisos_apontamentos.push(a)),
        };
        let biblioteca = servicos.biblioteca();
        let ja_estavam_feitos = por_guardar.is_some();
        let feitos = match por_guardar {
            Some(p) => {
                self.mudar(|t| t.avisos_apontamentos = p.avisos);
                p.feitos
            }
            None => {
                let claude = servicos.claude()?;
                let opcoes = servicos.opcoes_geracao();
                let ao_chegar = |feitos: &ApontamentosFeitos| self.chegaram(pasta, feitos);
                let feitos = fazer_apontamentos(pasta, &biblioteca, claude.as_ref(), servicos.paginas_pdf(), &opcoes, &aviso, &ao_chegar, &self.cancelado);
                let cancelaram = self.se_ainda_for(|_| ()).is_none();
                let feitos = feitos.inspect_err(|_| {
                    // A app a fechar fica com o que chegou; quem cancelou não o quer.
                    if cancelaram {
                        self.do_proprio(|t| t.por_guardar = None);
                    }
                })?;
                self.do_proprio(|t| {
                    t.por_guardar = Some(PorGuardar { feitos: feitos.clone(), avisos: t.avisos_apontamentos.clone(), escritos: None, repetido: cancelaram })
                });
                self.interior.guardar();
                feitos
            }
        };
        // Se a app morrer a meio da troca, reconhecem-se por isto.
        let ao_escrever = |texto: &str| {
            self.do_proprio(|t| t.por_guardar.iter_mut().for_each(|p| p.escritos = Some(sha256(texto.as_bytes()))));
            self.interior.guardar();
        };
        let g = guardar_apontamentos(pasta, &biblioteca, servicos.paginas_pdf(), &feitos, &aviso, &ao_escrever, &self.cancelado)?;
        self.do_proprio(|t| t.por_guardar = None);
        if ja_estavam_feitos {
            self.registar(|t| t.avisos_apontamentos.push("Guardaram-se os apontamentos que já estavam feitos.".to_string()));
        }
        let mut resumo = g.resumo();
        if g.modelo_servido != g.modelo_pedido {
            resumo.push_str(&format!(" · servido por {} (fallback)", g.modelo_servido));
        }
        Ok(resumo)
    }
}

impl PorGuardar {
    /// Os apontamentos que estão na aula são estes: a app morreu depois de os escrever.
    fn sao(&self, agora: &Inicio) -> bool {
        agora.ultima_geracao == Some(self.feitos.geracao()) || (self.escritos.is_some() && self.escritos == agora.apontamentos)
    }
}

const AVISO_DE_META: &str = "A transcrição ficou guardada, mas não a duração no aula.json";

fn aviso_de_meta(e: &ErroDisco) -> String {
    format!("{AVISO_DE_META}: {e}.")
}
