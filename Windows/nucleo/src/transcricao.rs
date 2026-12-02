//! Do vídeo à transcrição: lê o áudio por blocos de uma `FonteAudio` (no Windows, o Media Foundation),
//! entrega cada bloco ao `Reconhecedor` e junta os segmentos, com os tempos somados ao início do bloco.
//!
//! Comportamento igual ao do Mac (`Transcriber.swift`): blocos de 300 s mais 20 s de margem, cortados na
//! pausa mais funda depois dos 300 s, para não partir palavras; só um bloco de áudio em memória de cada vez
//! (uma aula de 90 min nunca está toda em RAM).

use crate::modelos::Segmento;
use crate::motor::{ErroMotor, Reconhecedor};
use std::cell::Cell;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

/// Taxa do áudio que o motor recebe: 16 kHz, mono, `f32`.
pub const TAXA: f64 = 16_000.0;
/// Segundos de áudio em memória de cada vez (≈ 19 MB).
pub const JANELA: f64 = 300.0;
/// Margem lida depois da janela para encontrar uma pausa onde cortar.
pub const MARGEM_CORTE: f64 = 20.0;
/// O Mac corta o prompt do glossário aos 200 tokens. Aqui não há tokenizador: corta-se em termos inteiros
/// num orçamento de caracteres seguro (o whisper.cpp fica com os ÚLTIMOS tokens de um prompt comprido, por
/// isso nunca se deve passar do limite).
pub const LIMITE_PROMPT: usize = 600;
/// Tecto de segurança para uma fonte que nunca acaba (horas de áudio).
const LIMITE_HORAS: f64 = 48.0;

// ---------------------------------------------------------------------------
// Idioma da aula
// ---------------------------------------------------------------------------

/// A língua em que as aulas são dadas (`IdiomaAula.swift`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdiomaAula {
    Espanhol,
    Portugues,
    Ingles,
    Frances,
    Italiano,
    Alemao,
}

impl IdiomaAula {
    pub const TODOS: [IdiomaAula; 6] = [
        IdiomaAula::Espanhol,
        IdiomaAula::Portugues,
        IdiomaAula::Ingles,
        IdiomaAula::Frances,
        IdiomaAula::Italiano,
        IdiomaAula::Alemao,
    ];

    /// Do código guardado em `transcricao.json`; um código desconhecido conta como espanhol (as aulas antigas).
    pub fn de_codigo(codigo: &str) -> IdiomaAula {
        match codigo {
            "es" => IdiomaAula::Espanhol,
            "pt" => IdiomaAula::Portugues,
            "en" => IdiomaAula::Ingles,
            "fr" => IdiomaAula::Frances,
            "it" => IdiomaAula::Italiano,
            "de" => IdiomaAula::Alemao,
            _ => IdiomaAula::Espanhol,
        }
    }

    pub fn codigo(self) -> &'static str {
        match self {
            IdiomaAula::Espanhol => "es",
            IdiomaAula::Portugues => "pt",
            IdiomaAula::Ingles => "en",
            IdiomaAula::Frances => "fr",
            IdiomaAula::Italiano => "it",
            IdiomaAula::Alemao => "de",
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            IdiomaAula::Espanhol => "Espanhol",
            IdiomaAula::Portugues => "Português",
            IdiomaAula::Ingles => "Inglês",
            IdiomaAula::Frances => "Francês",
            IdiomaAula::Italiano => "Italiano",
            IdiomaAula::Alemao => "Alemão",
        }
    }

    /// Como aparece a meio de uma frase dos prompts ("transcrição em espanhol").
    pub fn nome_no_prompt(self) -> String {
        self.nome().to_lowercase()
    }

    /// A palavra "Glossário" na língua da aula, para o prompt do Whisper.
    pub fn glossario(self) -> &'static str {
        match self {
            IdiomaAula::Espanhol => "Glosario",
            IdiomaAula::Portugues => "Glossário",
            IdiomaAula::Ingles => "Glossary",
            IdiomaAula::Frances => "Glossaire",
            IdiomaAula::Italiano => "Glossario",
            IdiomaAula::Alemao => "Glossar",
        }
    }

    /// Frases que o Whisper inventa em silêncio nesta língua (créditos de legendas, despedidas de vídeos).
    pub fn alucinacoes(self) -> &'static [&'static str] {
        match self {
            IdiomaAula::Espanhol => &[
                "amara.org",
                "subtítulos realizados por",
                "subtitulado por",
                "subtítulos por la comunidad",
                "¡suscríbete",
                "gracias por ver el video",
            ],
            IdiomaAula::Portugues => &[
                "amara.org",
                "legendas pela comunidade",
                "legendado por",
                "obrigado por assistir",
                "inscreva-se",
                "inscrevam-se",
            ],
            IdiomaAula::Ingles => {
                &["amara.org", "subtitles by", "thanks for watching", "thank you for watching", "subscribe to"]
            }
            IdiomaAula::Frances => {
                &["amara.org", "sous-titres réalisés par", "sous-titrage", "merci d'avoir regardé", "abonnez-vous"]
            }
            IdiomaAula::Italiano => &[
                "amara.org",
                "sottotitoli creati da",
                "sottotitoli a cura di",
                "grazie per aver guardato",
                "iscriviti",
            ],
            IdiomaAula::Alemao => {
                &["amara.org", "untertitel von", "untertitelung", "danke fürs zuschauen", "abonniert"]
            }
        }
    }

    /// Segmentos que, sozinhos (em minúsculas), costumam ser o Whisper a preencher silêncio.
    pub fn sozinhos_em_silencio(self) -> Vec<&'static str> {
        let proprios: &[&str] = match self {
            IdiomaAula::Espanhol => &["gracias.", "gracias", "¡gracias!", "gracias!"],
            IdiomaAula::Portugues => &["obrigado.", "obrigado", "obrigada.", "obrigada"],
            IdiomaAula::Ingles => &["thank you.", "thank you", "thanks.", "thanks"],
            IdiomaAula::Frances => &["merci.", "merci"],
            IdiomaAula::Italiano => &["grazie.", "grazie"],
            IdiomaAula::Alemao => &["danke.", "danke"],
        };
        let mut v = vec!["...", "…"];
        v.extend_from_slice(proprios);
        v
    }
}

// ---------------------------------------------------------------------------
// Erros e a fonte de áudio
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum ErroAudio {
    /// O ficheiro não tem faixa de áudio.
    SemSom,
    /// O Windows não tem o descodificador (o nome do codec, por exemplo "HEVC" ou "AAC").
    CodecEmFalta(String),
    /// Não se conseguiu abrir ou ler o ficheiro (a mensagem diz porquê).
    NaoLido(String),
}

impl fmt::Display for ErroAudio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroAudio::SemSom => write!(f, "Este vídeo não tem som."),
            ErroAudio::CodecEmFalta(c) if c.eq_ignore_ascii_case("HEVC") => write!(
                f,
                "O Windows não tem o codec deste vídeo ({c}). Instala a extensão HEVC da Microsoft Store ou converte o vídeo para H.264."
            ),
            ErroAudio::CodecEmFalta(c) => {
                write!(f, "O Windows não tem o codec deste vídeo ({c}). Converte o vídeo para um formato comum (MP4 com H.264 e AAC).")
            }
            ErroAudio::NaoLido(m) => write!(f, "Não foi possível ler o áudio do vídeo: {m}"),
        }
    }
}

impl std::error::Error for ErroAudio {}

/// Quem sabe tirar áudio de um ficheiro. As amostras são `f32`, 16 kHz, mono.
pub trait FonteAudio {
    /// Duração que o contentor declara, em segundos; `0` se não declara nenhuma. Serve só para o progresso:
    /// pode ser errada (maior ou menor que o áudio verdadeiro) e quem transcreve não confia nela.
    fn duracao(&self) -> f64;
    /// Até `duracao` segundos a partir de `inicio`.
    ///
    /// Contrato: devolve SEMPRE o que se pediu, a não ser que o áudio acabe antes. Menos amostras do que as
    /// pedidas significa "o áudio acabou aqui" (e nenhuma, "acabou antes de `inicio`"). Um buraco no meio
    /// do ficheiro preenche-se com silêncio; nunca se devolve uma leitura curta por causa dele.
    fn ler(&mut self, inicio: f64, duracao: f64) -> Result<Vec<f32>, ErroAudio>;
}

/// O que sai de uma transcrição. `duracao_lida` é o áudio que se leu de facto até ao fim: quem chama pode
/// avisar se ficou muito aquém da duração declarada do ficheiro.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultadoTranscricao {
    pub segmentos: Vec<Segmento>,
    pub duracao_lida: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ErroTranscricao {
    Audio(ErroAudio),
    Motor(ErroMotor),
    /// O motor não encontrou fala (só silêncio, ou só frases que ele inventa em silêncio).
    SemFala,
    Cancelado,
}

impl fmt::Display for ErroTranscricao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroTranscricao::Audio(e) => e.fmt(f),
            ErroTranscricao::Motor(e) => e.fmt(f),
            ErroTranscricao::SemFala => write!(f, "Não foi encontrada fala no áudio."),
            ErroTranscricao::Cancelado => write!(f, "Transcrição cancelada."),
        }
    }
}

impl std::error::Error for ErroTranscricao {}

impl From<ErroAudio> for ErroTranscricao {
    fn from(e: ErroAudio) -> Self {
        ErroTranscricao::Audio(e)
    }
}

impl From<ErroMotor> for ErroTranscricao {
    fn from(e: ErroMotor) -> Self {
        match e {
            ErroMotor::Cancelado => ErroTranscricao::Cancelado,
            outro => ErroTranscricao::Motor(outro),
        }
    }
}

// ---------------------------------------------------------------------------
// Transcrever
// ---------------------------------------------------------------------------

/// Transcreve a fonte inteira por blocos, até ao fim verdadeiro do áudio (uma leitura curta). `progresso`
/// recebe valores entre 0 e 1 que nunca recuam, calculados com a duração declarada (sem ela, só se avisa o fim);
/// só chega a 1 no fim. `cancelado` vê-se entre blocos e passa ao motor.
pub fn transcrever(
    fonte: &mut dyn FonteAudio,
    motor: &mut dyn Reconhecedor,
    glossario: &str,
    idioma: IdiomaAula,
    progresso: &dyn Fn(f64),
    cancelado: &AtomicBool,
) -> Result<ResultadoTranscricao, ErroTranscricao> {
    let declarada = fonte.duracao();
    let declarada = if declarada.is_finite() && declarada > 0.0 { declarada } else { 0.0 };
    let prompt = prompt_do_glossario(glossario, idioma);
    let ultimo = Cell::new(0.0_f64);
    // Só deixa passar valores finitos, dentro de 0..1 e nunca menores que o último.
    let avisar = |p: f64| {
        if p.is_finite() {
            let p = p.clamp(0.0, 1.0).max(ultimo.get());
            ultimo.set(p);
            progresso(p);
        }
    };
    // Antes do fim não se promete 100%: a duração declarada pode estar errada.
    let fracao = |lido: f64| if declarada > 0.0 { (lido / declarada).min(0.99) } else { 0.0 };

    let pedido = JANELA + MARGEM_CORTE;
    let esperadas = (pedido * TAXA).round() as usize;
    let mut inicio = 0.0_f64;
    let mut todos: Vec<Segmento> = Vec::new();
    loop {
        if cancelado.load(Ordering::SeqCst) {
            return Err(ErroTranscricao::Cancelado);
        }
        if inicio > LIMITE_HORAS * 3600.0 {
            break; // uma fonte que nunca acaba não prende a app para sempre
        }
        let mut amostras = fonte.ler(inicio, pedido)?;
        if amostras.is_empty() {
            break;
        }
        // Menos do que o pedido: o áudio acabou aqui, e este é o último bloco.
        let acabou = amostras.len() < esperadas;
        if !acabou {
            let corte = ponto_de_corte(&amostras, (JANELA * TAXA) as usize);
            amostras.truncate(corte);
        }
        let tamanho = amostras.len() as f64 / TAXA;
        let base = inicio;
        let segs = motor
            .transcrever(
                &amostras,
                idioma.codigo(),
                &prompt,
                &|p| avisar(fracao(base + f64::from(p) * tamanho)),
                cancelado,
            )
            .map_err(ErroTranscricao::from)?;
        // O motor pode ser cancelado e ainda assim devolver o que tinha: o cancelamento manda.
        if cancelado.load(Ordering::SeqCst) {
            return Err(ErroTranscricao::Cancelado);
        }
        for mut s in segs {
            if !s.inicio.is_finite() || !s.fim.is_finite() {
                continue;
            }
            s.inicio = s.inicio.clamp(0.0, tamanho);
            s.fim = s.fim.clamp(s.inicio, tamanho);
            s.inicio += base;
            s.fim += base;
            todos.push(s);
        }
        inicio += tamanho;
        avisar(fracao(inicio));
        if acabou {
            break;
        }
    }
    let segmentos = limpar(todos, idioma);
    if segmentos.is_empty() {
        return Err(ErroTranscricao::SemFala);
    }
    avisar(1.0);
    Ok(ResultadoTranscricao { segmentos, duracao_lida: inicio })
}

// ---------------------------------------------------------------------------
// Auxiliares puros
// ---------------------------------------------------------------------------

/// Índice da pausa mais funda depois de `minimo` (janelas de 100 ms), para cortar o bloco entre frases.
pub fn ponto_de_corte(amostras: &[f32], minimo: usize) -> usize {
    let passo = (TAXA / 10.0) as usize;
    if amostras.len() <= minimo + passo {
        return amostras.len();
    }
    let mut melhor = minimo;
    let mut menor = f32::MAX;
    let mut i = minimo;
    while i + passo <= amostras.len() {
        let soma: f32 = amostras[i..i + passo].iter().map(|x| x * x).sum();
        if soma < menor {
            menor = soma;
            melhor = i + passo / 2;
        }
        i += passo;
    }
    melhor
}

/// Só os termos na língua da aula: cada linha do glossário até ao primeiro `=`, `→`, `->` ou `|`.
/// Corta em termos inteiros, guardando os primeiros, para caber em `LIMITE_PROMPT` caracteres.
pub fn prompt_do_glossario(glossario: &str, idioma: IdiomaAula) -> String {
    let termos = glossario
        .split(|c: char| matches!(c, '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'))
        .filter_map(|linha| {
            let mut termo = linha;
            for separador in ["=", "→", "->", "|"] {
                if let Some(p) = termo.find(separador) {
                    termo = &termo[..p];
                }
            }
            let termo = termo.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '*' | '•'));
            (!termo.is_empty()).then_some(termo)
        });
    let inicio = format!("{}: ", idioma.glossario());
    let mut texto = inicio.clone();
    let mut usados = 0;
    let mut tamanho = inicio.chars().count() + 1; // o ponto final
    for termo in termos {
        let custo = termo.chars().count() + if usados > 0 { 2 } else { 0 };
        if tamanho + custo > LIMITE_PROMPT {
            break;
        }
        if usados > 0 {
            texto.push_str(", ");
        }
        texto.push_str(termo);
        tamanho += custo;
        usados += 1;
    }
    if usados == 0 {
        return String::new();
    }
    texto.push('.');
    texto
}

/// O contentor declara uma duração que se possa usar?
pub fn duracao_conhecida(declarada: f64) -> bool {
    declarada.is_finite() && declarada > 0.0
}

/// Onde saltar antes de ler: as posições a tentar, em segundos e por ordem. Passa-se à seguinte quando o
/// Windows recusa a anterior por ficar fora do que o ficheiro tem; qualquer outra recusa é um erro.
///
/// Nunca se pede ao Windows um salto para lá do fim declarado (a recusa pode vir só na leitura seguinte,
/// ou o salto pode ir direto para o fim e truncar em silêncio um ficheiro com a duração mal declarada):
/// um alvo no fim ou depois dele vira "um segundo antes do fim declarado" e lê-se dali para a frente (o corte
/// por tempos tira o que sobra; se o áudio acabou de facto, a leitura sai vazia).
/// Sem duração não há como saber se o alvo existe: tenta-se só ele, e `reagir_depois_do_salto` trata do resto.
pub fn plano_de_salto(alvo: f64, declarada: f64) -> Vec<f64> {
    let alvo = if alvo.is_finite() { alvo.max(0.0) } else { 0.0 };
    if !duracao_conhecida(declarada) || alvo < declarada {
        return vec![alvo];
    }
    let perto_do_fim = (declarada - 1.0).max(0.0);
    if perto_do_fim > 0.0 {
        vec![perto_do_fim, 0.0]
    } else {
        vec![0.0]
    }
}

/// O que pode interromper uma leitura depois de um salto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contratempo {
    /// O salto foi recusado, ou uma leitura falhou (seja qual for o código).
    Falha,
    /// O leitor diz que o fluxo acabou.
    FimDoFluxo,
}

/// O que fazer perante um `Contratempo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reacao {
    /// Deitar fora o leitor, abrir o ficheiro de novo e ler a partir do zero.
    Reabrir,
    /// É o fim verdadeiro do áudio.
    Fim,
    /// É um erro a sério.
    Erro,
}

/// Sem duração declarada, o salto pode ter ido para lá do fim, e cada formato mostra-o à sua maneira: recusa o
/// salto, falha a primeira leitura ou diz logo que o fluxo acabou. Enquanto não chegar uma amostra depois do
/// salto, nada disso é de fiar: reabre-se o ficheiro, uma só vez por leitura, e lê-se do zero. Em todos os
/// outros casos vale o que o Windows diz.
pub fn reagir_depois_do_salto(duracao_conhecida: bool, amostra_vista: bool, ja_reaberto: bool, c: Contratempo) -> Reacao {
    if !duracao_conhecida && !amostra_vista && !ja_reaberto {
        return Reacao::Reabrir;
    }
    match c {
        Contratempo::Falha => Reacao::Erro,
        Contratempo::FimDoFluxo => Reacao::Fim,
    }
}

/// Junta `canais` canais intercalados num só (média). Uma amostra incompleta no fim deita-se fora.
pub fn para_mono(amostras: &[f32], canais: usize) -> Vec<f32> {
    match canais {
        0 => Vec::new(),
        1 => amostras.to_vec(),
        n => amostras.chunks_exact(n).map(|c| c.iter().sum::<f32>() / n as f32).collect(),
    }
}

/// Ordena, tira segmentos vazios ou alucinados (as frases que o Whisper inventa em silêncio nessa língua)
/// e junta repetições consecutivas.
pub fn limpar(mut segmentos: Vec<Segmento>, idioma: IdiomaAula) -> Vec<Segmento> {
    let alucinacoes = idioma.alucinacoes();
    let sozinhos = idioma.sozinhos_em_silencio();
    segmentos.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
    let mut saida: Vec<Segmento> = Vec::new();
    for mut s in segmentos {
        s.texto = s.texto.trim().to_string();
        if s.texto.is_empty() {
            continue;
        }
        let minusculas = s.texto.to_lowercase();
        if alucinacoes.iter().any(|a| minusculas.contains(a)) || sozinhos.contains(&minusculas.as_str()) {
            continue;
        }
        if let Some(ultimo) = saida.last_mut() {
            if ultimo.texto == s.texto {
                ultimo.fim = ultimo.fim.max(s.fim);
                continue;
            }
        }
        saida.push(s);
    }
    saida
}
