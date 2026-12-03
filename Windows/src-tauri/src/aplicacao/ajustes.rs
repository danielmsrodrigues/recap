//! As definições do PC, as do curso e as da cadeira.
//!
//! - A chave da API entra por `guardar_chave` e só sai para o pedido ao Claude: nada do que se devolve, grava ou escreve num erro a leva.
//! - Mudar de pasta nunca move nem apaga nada. Só se muda com a fila parada, e enquanto se muda ninguém junta trabalhos.

use super::*;
use crate::dto_ajustes::*;
use nucleo::biblioteca::{alterar_cadeira, periodos_validos};
use nucleo::{Esforco, LinguaApontamentos, ModeloWhisper, Preferencias};
use std::sync::RwLockReadGuard;

/// `Definicoes.modelosClaude` do Mac.
const MODELOS_CLAUDE: [(&str, &str); 4] = [
    ("claude-sonnet-5-5", "Sonnet 5.5 (recomendado)"),
    ("claude-opus-5-5", "Opus 5.5 (mais cuidado, ~2× o preço)"),
    ("claude-fable-5-1", "Fable 5.1 (o mais capaz, ~5× o preço)"),
    ("claude-haiku-5-5", "Haiku 5.5 (rápido e barato)"),
];
const ESFORCOS: [(&str, &str); 5] = [("low", "Baixo"), ("medium", "Médio"), ("high", "Alto"), ("xhigh", "Muito alto"), ("max", "Máximo")];
/// As cores que se escolhem (`Revisao.paleta`).
const CORES: i32 = 8;
/// Os anos que um curso pode ter (o `Stepper` do Mac).
const ANOS: std::ops::RangeInclusive<i32> = 1..=8;
/// O que cabe numa credencial do Windows.
const MAIOR_CHAVE: usize = 2560;

#[derive(Default)]
pub(super) struct Ajustes {
    /// A pasta escolhida na janela do sistema, à espera de um "sim".
    proposta: Mutex<Option<PathBuf>>,
    /// Quem junta trabalhos à fila, ou pede algo no painel Estudo, lê; quem muda de pasta escreve.
    troca: RwLock<()>,
}

impl Ajustes {
    /// Enquanto isto existir, a pasta das aulas não muda.
    pub fn sem_trocar(&self) -> RwLockReadGuard<'_, ()> {
        self.troca.read().unwrap_or_else(PoisonError::into_inner)
    }
}

fn opcoes(lista: &[(&str, &str)]) -> Vec<OpcaoDto> {
    lista.iter().map(|(v, n)| OpcaoDto { valor: v.to_string(), nome: n.to_string() }).collect()
}

fn descricao(m: ModeloWhisper) -> &'static str {
    match m {
        ModeloWhisper::TurboQ5 => "O mais preciso. Pede uma placa gráfica ou 8 GB de memória.",
        ModeloWhisper::SmallQ5 => "Mais leve e com mais erros. Para PCs com pouca memória e sem placa gráfica.",
    }
}

fn modelo_de(id: &str) -> R<ModeloWhisper> {
    ModeloWhisper::TODOS.into_iter().find(|m| m.ficheiro() == id).ok_or_else(desconhecido)
}

fn desconhecido() -> ErroUi {
    ErroUi::novo("definicoes", "Esta escolha não existe nesta versão do Recap.")
}

fn nao_grava(e: ErroDisco) -> ErroUi {
    do_disco("Não foi possível guardar as definições", e)
}

/// Um ficheiro que existe e não se lê não se substitui.
fn por_ler(o_que: &str, ficheiro: &str, e: ErroDisco) -> ErroUi {
    match e {
        ErroDisco::PorLer(_) | ErroDisco::Json(_) => ErroUi::novo(
            "porLer",
            format!("{o_que} ainda não se leram: estão a chegar da nuvem, ou não se consegue ler o ficheiro {ficheiro}. Tenta daqui a pouco. ({e})"),
        ),
        e => do_disco("Não foi possível guardar", e),
    }
}

impl Aplicacao {
    /// Põe um trabalho na fila, se a pasta das aulas ainda é a da biblioteca onde se viu a aula.
    pub(super) fn juntar(&self, b: &Biblioteca, job: Job) -> R<()> {
        let _parada = self.ajustes.sem_trocar();
        if !mesmo_caminho(&self.definicoes.raiz(), b.raiz()) {
            return Err(caminho_recusado());
        }
        self.com_fila(|f| f.juntar(job)).map(|_| ())
    }

    // MARK: As definições deste PC

    pub fn definicoes(&self) -> R<DefinicoesDto> {
        self.carregar_definicoes()?;
        let d = self.definicoes.atuais();
        let (escolhido, sugerido) = (self.escolha.atual(), self.escolha.sugerido());
        let mut modelos_claude = opcoes(&MODELOS_CLAUDE);
        // Um modelo de outra versão continua escolhido até se mudar no menu.
        if !modelos_claude.iter().any(|m| m.valor == d.modelo_claude) {
            modelos_claude.push(OpcaoDto { valor: d.modelo_claude.clone(), nome: d.modelo_claude.clone() });
        }
        let (tem_chave, chave_por_ler) = match self.credenciais.tem_chave() {
            Ok(sim) => (sim, None),
            Err(e) => (false, Some(e)),
        };
        let em_curso = self.descargas.em_curso();
        let modelo = |m: ModeloWhisper| {
            let deste = em_curso.filter(|c| c.modelo == m);
            ModeloDto {
                id: m.ficheiro().into(),
                nome: m.nome().into(),
                descricao: descricao(m).into(),
                bytes: m.bytes() as f64,
                escolhido: m == escolhido,
                sugerido: m == sugerido,
                descarregado: self.descargas.esta_descarregado(m),
                progresso: deste.map(|c| f64::from(c.progresso)).or(self.descargas.pedido(m).then_some(0.0)),
                ja_transferidos: self.descargas.ja_transferido(m) as f64,
                pela_fila: deste.is_some_and(|c| c.quem == Quem::Fila),
                erro: self.descargas.erro(m),
            }
        };
        Ok(DefinicoesDto {
            pasta: texto(&self.definicoes.raiz()),
            pasta_por_defeito: texto(self.definicoes.raiz_por_defeito()),
            usa_a_por_defeito: self.definicoes.usa_a_por_defeito(),
            motor: if d.pela_api() { "api" } else { "claudeCode" }.into(),
            claude_encontrado: self.sistema.procurar_claude(&d.caminho_claude).map(|p| texto(&p)),
            caminho_claude: d.caminho_claude.clone(),
            esforco: d.esforco().como_texto().into(),
            modelo_claude: d.modelo_claude,
            modelos_claude,
            esforcos: opcoes(&ESFORCOS),
            tem_chave,
            chave_por_ler,
            modelos: ModeloWhisper::TODOS.into_iter().map(modelo).collect(),
            pasta_dos_modelos: texto(self.descargas.pasta()),
        })
    }

    /// Muda só o que vier no pedido.
    pub fn mudar_definicoes(&self, p: PedidoDefinicoes) -> R<DefinicoesDto> {
        self.carregar_definicoes()?;
        let atual = self.definicoes.atuais().modelo_claude;
        let conhecido = p.motor.as_deref().is_none_or(|m| matches!(m, "claudeCode" | "api"))
            && p.modelo_claude.as_deref().is_none_or(|m| m == atual || MODELOS_CLAUDE.iter().any(|(id, _)| *id == m))
            && p.esforco.as_deref().is_none_or(|e| Esforco::de_texto(e).is_some());
        if !conhecido {
            return Err(desconhecido());
        }
        let whisper = p.modelo_whisper.as_deref().map(modelo_de).transpose()?;
        let do_claude = p.motor.is_some() || p.caminho_claude.is_some();
        self.definicoes
            .alterar(|d| {
                let por = |campo: &mut String, novo: Option<String>| {
                    if let Some(novo) = novo {
                        *campo = novo;
                    }
                };
                por(&mut d.motor, p.motor);
                por(&mut d.caminho_claude, p.caminho_claude.map(|c| c.trim().trim_matches('"').to_string()));
                por(&mut d.modelo_claude, p.modelo_claude);
                por(&mut d.esforco, p.esforco);
                por(&mut d.modelo_whisper, whisper.map(|m| m.ficheiro().to_string()));
            })
            .map_err(nao_grava)?;
        if whisper.is_some() {
            // O modelo antigo sai já da memória.
            self.com_fila(|f| f.acordar())?;
        }
        if do_claude {
            self.o_claude_mudou()?;
        }
        self.definicoes()
    }

    /// Os apontamentos que esperavam pelo Claude seguem, se agora há com que os fazer.
    fn o_claude_mudou(&self) -> R<()> {
        if self.com_fila(|f| f.pausa())?.is_some() && self.servicos.claude().is_ok() {
            self.com_fila(|f| f.retomar())?;
        }
        Ok(())
    }

    pub fn guardar_chave(&self, chave: String) -> R<()> {
        let chave = chave.trim();
        // Uma chave é só letras, números e traços; o resto (um espaço a meio, um acento) estragava o cabeçalho do pedido.
        if chave.is_empty() || chave.len() > MAIOR_CHAVE || !chave.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(ErroUi::novo("chave", "Isto não é uma chave da API. Copia-a inteira de platform.claude.com, sem espaços."));
        }
        self.credenciais.guardar(chave).map_err(|e| ErroUi::novo("chave", format!("Não foi possível guardar a chave: {e}.")))?;
        self.o_claude_mudou()
    }

    pub fn apagar_chave(&self) -> R<()> {
        self.credenciais.apagar().map_err(|e| ErroUi::novo("chave", format!("Não foi possível remover a chave: {e}.")))
    }

    // MARK: O modelo de transcrição

    /// Descarregar um não é escolhê-lo.
    pub fn modelo_descarregar_este(self: &Arc<Self>, id: &str) -> R<()> {
        self.carregar_definicoes()?;
        let modelo = modelo_de(id)?;
        if modelo == self.escolha.atual() {
            return self.modelo_descarregar();
        }
        self.descargas.comecar(modelo, |_| {});
        Ok(())
    }

    pub fn modelo_apagar(&self, id: &str) -> R<()> {
        let modelo = modelo_de(id)?;
        if self.com_fila(|f| f.estado())?.iter().any(|j| j.estado == EstadoJob::ACorrer) {
            return Err(ErroUi::novo("ocupada", "Há uma aula a ser processada. Espera que acabe para apagar o modelo."));
        }
        self.descargas.apagar(modelo).map_err(|e| ErroUi::novo("modelo", format!("Não foi possível apagar o modelo: {e}.")))
    }

    // MARK: A pasta das aulas

    /// O que há na pasta que se escolheu. Só se muda para ela com `mudar_pasta`. `None` se é a de agora.
    pub fn propor_pasta(&self, pasta: PathBuf) -> R<Option<PastaPropostaDto>> {
        self.carregar_definicoes()?;
        let raiz = self.definicoes.raiz();
        if mesmo_caminho(&pasta, &raiz) {
            return Ok(None);
        }
        if !e_pasta(&pasta) {
            return Err(ErroUi::novo("pasta", "Esta pasta não se consegue abrir. Escolhe outra."));
        }
        if dentro_de(&chave_do_caminho(&pasta), &chave_do_caminho(&raiz)) {
            return Err(ErroUi::novo("pasta", "Esta pasta está dentro da pasta das aulas. Escolhe uma de fora."));
        }
        let nao_le = |e| do_disco("Não foi possível ler esta pasta", e);
        let b = Biblioteca::abrir(pasta.clone());
        let (mut cadeiras, mut aulas) = (0, 0);
        for curso in b.cursos().map_err(nao_le)? {
            for c in b.cadeiras(&curso.id).map_err(nao_le)? {
                cadeiras += 1;
                aulas += (c.aulas.len() + c.aulas_por_ler.len()) as u32;
            }
        }
        let feita = PastaPropostaDto { pasta: texto(&pasta), cadeiras, aulas, vazia: cadeiras == 0 };
        *trancar(&self.ajustes.proposta) = Some(pasta);
        Ok(Some(feita))
    }

    /// Só se mostra: não fica proposta, para não tomar o lugar da que se esteja a escolher.
    pub fn pasta_do_icloud(&self) -> R<Option<String>> {
        Ok(self.procurar_no_icloud()?.map(|p| texto(&p)))
    }

    pub fn propor_pasta_do_icloud(&self) -> R<Option<PastaPropostaDto>> {
        match self.procurar_no_icloud()? {
            Some(pasta) => self.propor_pasta(pasta),
            None => Err(ErroUi::novo("pasta", "A pasta do Recap já não está no iCloud Drive deste PC. Vê se o iCloud para Windows está ligado.")),
        }
    }

    fn procurar_no_icloud(&self) -> R<Option<PathBuf>> {
        self.carregar_definicoes()?;
        // As aulas por defeito estão na pasta do utilizador, que é onde o iCloud põe a dele.
        let achada = self.definicoes.raiz_por_defeito().parent().and_then(crate::icloud::procurar);
        Ok(achada.filter(|p| !mesmo_caminho(p, &self.definicoes.raiz())))
    }

    /// Passa a ler a pasta que se propôs, ou a de origem. As aulas ficam onde estão.
    pub fn mudar_pasta(&self, por_defeito: bool) -> R<()> {
        self.carregar_definicoes()?;
        let nova = if por_defeito {
            self.definicoes.raiz_por_defeito().to_path_buf()
        } else {
            trancar(&self.ajustes.proposta).clone().ok_or_else(|| ErroUi::novo("pasta", "Escolhe primeiro a pasta."))?
        };
        let _troca = self.ajustes.troca.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(porque) = self.porque_nao_muda()? {
            return Err(ErroUi::novo("ocupada", porque));
        }
        let guardar = if mesmo_caminho(&nova, self.definicoes.raiz_por_defeito()) { String::new() } else { texto(&nova) };
        self.definicoes.alterar(|d| d.pasta_aulas = guardar).map_err(nao_grava)?;
        *trancar(&self.ajustes.proposta) = None;
        // Os trabalhos parados eram das aulas da outra pasta.
        self.com_fila(|f| f.estado().into_iter().for_each(|j| f.remover(j.id)))?;
        self.estudo.esquecer_todos();
        self.vigia.vigiar(&self.definicoes.raiz());
        Ok(())
    }

    fn porque_nao_muda(&self) -> R<Option<&'static str>> {
        let jobs = self.com_fila(|f| f.estado())?;
        let ativo = |e| matches!(e, EstadoJob::EmEspera | EstadoJob::ACorrer | EstadoJob::Pausado);
        Ok(if jobs.iter().any(|j| ativo(j.estado)) {
            Some("Espera que a aula em curso acabe para mudar de pasta, ou cancela o que está na fila.")
        } else if jobs.iter().any(|j| j.por_guardar) {
            Some("Há na fila trabalho feito que falta gravar. Carrega em \"Tentar de novo\", ou fecha-o, antes de mudar de pasta.")
        } else if let Some(m) = self.estudo.motivo_para_nao_fechar() {
            Some(match m {
                "respostaPorGuardar" => "Há uma resposta do Claude que falta gravar, no painel Estudo. Carrega em \"Guardar agora\", ou deita-a fora, antes de mudar de pasta.",
                _ => "Espera que o Claude acabe de responder, no painel Estudo, para mudar de pasta.",
            })
        } else if self.a_editar.load(SeqCst) {
            Some("Acaba de editar os apontamentos para mudar de pasta.")
        } else {
            None
        })
    }

    // MARK: O curso e a cadeira

    pub fn preferencias(&self, curso: &str) -> R<PreferenciasDto> {
        Ok(preferencias_dto(&self.biblioteca()?.preferencias(curso)))
    }

    /// Muda só o que vier no pedido, e só grava se ficou diferente.
    pub fn mudar_preferencias(&self, curso: &str, p: PedidoPreferencias) -> R<PreferenciasDto> {
        let inicios: Option<Vec<i64>> = p.inicios.map(|l| l.into_iter().map(i64::from).collect());
        let conhecido = p.idioma.as_deref().is_none_or(e_idioma)
            && p.lingua.as_deref().is_none_or(|l| LinguaApontamentos::de_texto(l).is_some())
            && p.organizacao.as_deref().is_none_or(|o| matches!(o, "anoESemestre" | "ano" | "nenhuma"))
            && inicios.as_deref().is_none_or(periodos_validos)
            && p.duracao.is_none_or(|d| ANOS.contains(&d));
        if !conhecido {
            return Err(ErroUi::novo("preferencias", "Esta escolha não existe nesta versão do Recap."));
        }
        let b = self.biblioteca()?;
        let feito = b.alterar_preferencias(curso, |d| {
            d.contexto_curso = p.contexto.unwrap_or(std::mem::take(&mut d.contexto_curso));
            d.idioma_aulas = p.idioma.unwrap_or(std::mem::take(&mut d.idioma_aulas));
            d.lingua_apontamentos = p.lingua.unwrap_or(std::mem::take(&mut d.lingua_apontamentos));
            d.organizacao = p.organizacao.unwrap_or(std::mem::take(&mut d.organizacao));
            d.inicios_periodos = inicios.unwrap_or(std::mem::take(&mut d.inicios_periodos));
            d.duracao_curso = p.duracao.map_or(d.duracao_curso, i64::from);
        });
        if let Some(f) = feito.map_err(|e| por_ler("As definições deste curso", "_recap/definicoes.json", e))? {
            self.proprias.registar(&f);
            f.parent().iter().for_each(|p| self.proprias.registar_pasta(p));
        }
        Ok(preferencias_dto(&b.preferencias(curso)))
    }

    pub fn cadeira_editavel(&self, pasta: &str) -> R<CadeiraEditavelDto> {
        let b = self.biblioteca()?;
        let p = self.validar_cadeira(&b, pasta)?;
        let meta = match insistir(|| ler::<CadeiraMeta>(&p.join("cadeira.json"))) {
            Ok(d) => d.valor,
            Err(ErroDisco::NaoExiste) => CadeiraMeta::default(),
            Err(e) => return Err(por_ler("As definições desta cadeira", "cadeira.json", e)),
        };
        let curso = b.curso_da_aula(&p.join("aula")).unwrap_or_default();
        Ok(CadeiraEditavelDto {
            glossario: meta.glossario,
            idioma: meta.idioma.filter(|i| e_idioma(i)).unwrap_or_default(),
            cor: meta.cor.and_then(|c| i32::try_from(c).ok()).filter(|c| (0..CORES).contains(c)),
            idioma_do_curso: IdiomaAula::de_codigo(&b.preferencias(&curso).definicoes.idioma_aulas).codigo().to_string(),
        })
    }

    pub fn guardar_cadeira(&self, p: PedidoCadeira) -> R<()> {
        if !p.idioma.as_deref().is_none_or(|i| i.is_empty() || e_idioma(i)) || !p.cor.is_none_or(|c| (-1..CORES).contains(&c)) {
            return Err(ErroUi::novo("cadeira", "Esta escolha não existe nesta versão do Recap."));
        }
        let b = self.biblioteca()?;
        let pasta = self.validar_cadeira(&b, &p.pasta)?;
        alterar_cadeira(&pasta, |m| {
            if let Some(g) = p.glossario {
                m.glossario = g;
            }
            if let Some(i) = p.idioma {
                m.idioma = Some(i).filter(|i| !i.is_empty());
            }
            if let Some(c) = p.cor {
                m.cor = (c >= 0).then_some(i64::from(c));
            }
        })
        .map_err(|e| por_ler("As definições desta cadeira", "cadeira.json", e))?;
        self.proprias.registar(&pasta.join("cadeira.json"));
        Ok(())
    }
}

fn e_idioma(codigo: &str) -> bool {
    IdiomaAula::TODOS.into_iter().any(|i| i.codigo() == codigo)
}

fn preferencias_dto(p: &Preferencias) -> PreferenciasDto {
    let d = &p.definicoes;
    PreferenciasDto {
        contexto: d.contexto_curso.clone(),
        idioma: IdiomaAula::de_codigo(&d.idioma_aulas).codigo().into(),
        lingua: LinguaApontamentos::de_texto(&d.lingua_apontamentos).unwrap_or_default().texto().into(),
        organizacao: nome_da_organizacao(p).into(),
        inicios: p.inicios().into_iter().map(|m| m as i32).collect(),
        duracao: i32::try_from(p.duracao()).unwrap_or(1),
        por_ler: p.por_ler.as_ref().map(|e| e.to_string()),
    }
}
