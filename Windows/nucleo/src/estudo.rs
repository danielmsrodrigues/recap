//! Perguntar à aula e os exercícios extra: o que vai para o Claude e o que fica na pasta da aula (`Estudo.swift`). Os prompts
//! estão em `prompts`. Aqui não se fala com o Claude: quem o faz, com as threads e os erros, é a app (`src-tauri/src/estudo.rs`).
//!
//! Os textos do pedido são os do Mac, letra por letra: `tests/estudo.rs` lê o Swift e falha se algum mudar. Cada constante é a
//! lista dos bocados fixos à volta das interpolações (ver `montar`).

use crate::anexos;
use crate::biblioteca::{mesmo_caminho, Aula, Cadeira};
use crate::claude::Bloco;
use crate::disco::{gravar, gravar_bytes, insistir, ler_bytes, ler_perguntas, ler_texto, trinco_do_estudo, Documento, ErroDisco, PERGUNTAS_JSON};
use crate::geracao::APONTAMENTOS_MD;
use crate::lingua::Rotulos;
use crate::materiais::{self, TAMANHO_MAXIMO_PDF};
use crate::modelos::{formatar_timestamp, Extra, PerguntaAula};
use crate::pdfs::tamanho_pdfs;
use crate::pedido::{data_por_extenso, ContextoAula};
use crate::seccoes::{self, ancora, indice, sem_tempos, Seccao};
use crate::texto::{montar, nfc};
use chrono::{Local, Utc};
use std::collections::HashSet;
use std::path::Path;
use uuid::Uuid;

pub use crate::modelos::CitacaoPergunta as Citacao;

pub const MARCA_PDF: &str = "<!-- pdf -->";
pub const EXERCICIOS_MD: &str = "exercicios.md";
/// Os exercícios que havia antes de se gerarem outros.
pub const EXERCICIOS_ANTERIOR_MD: &str = "exercicios.anterior.md";
const LIGACOES_JSON: &str = "ligacoes.json";
/// Um trecho maior não acrescenta nada (a aula toda já vai para o Claude) e repetia-se nas perguntas seguintes.
pub const LIMITE_TRECHO: usize = 1500;
/// O das perguntas anteriores, que voltam a ir com cada uma nova.
const LIMITE_TRECHO_ANTERIOR: usize = 300;
/// As perguntas anteriores que vão com cada uma nova.
pub const ULTIMAS: usize = 8;
/// Quanto dos apontamentos das outras aulas vai com cada pergunta (~25 mil tokens). Passando disto, as aulas mais afastadas e
/// sem ligação vão só com o resumo e os títulos.
pub const LIMITE_OUTRAS_AULAS: usize = 90_000;

// ---------------------------------------------------------------------------
// Os textos
// ---------------------------------------------------------------------------

/// Enviar sem escrever nada com um trecho escolhido pede para o explicar (`Estudo.perguntaSobreTrecho`).
pub const PERGUNTA_SOBRE_TRECHO: &str = "Explica este trecho";
pub const NOTAS_NA_PERGUNTA: &[&str] = &["Apontamentos já feitos desta aula:\n\n<apontamentos>\n", "\n</apontamentos>"];
pub const SECCOES: &[&str] = &["Secções dos apontamentos, já como links para usar nas respostas:\n\n<seccoes>\n", "\n</seccoes>"];
/// Uma pergunta anterior: a pergunta, os ficheiros que levou e a resposta.
pub const ANTERIOR: &[&str] = &["Pergunta: ", "", "\n\nResposta: ", ""];
pub const ENTRE_ANTERIORES: &[&str] = &["\n\n---\n\n"];
pub const CONVERSA: &[&str] = &["Perguntas anteriores sobre esta aula:\n\n<conversa>\n", "\n</conversa>"];
pub const FICHEIROS_ANTERIORES: &[&str] = &["Ficheiros que o estudante juntou às perguntas anteriores (voltam aqui para os poderes consultar):"];
pub const FICHEIROS: &[&str] = &["Ficheiros que o estudante juntou a esta pergunta:"];
pub const PERGUNTA: &[&str] = &["Pergunta do estudante:\n\n", ""];
/// Que ficheiros acompanharam uma pergunta: o princípio, o que vai entre eles e o fim (`Estudo.juntou`).
pub const JUNTOU: [&str; 3] = ["\n(Juntou: ", ", ", ")"];
/// A pergunta com o trecho: de onde vem, o texto e a pergunta (`Estudo.pedido`).
pub const PEDIDO_COM_TRECHO: &[&str] = &["Sobre este trecho ", ":\n\n<trecho>\n", "\n</trecho>\n\n", ""];
pub const DOS_APONTAMENTOS: &str = "dos apontamentos";
pub const DA_TRANSCRICAO: &str = "da transcrição";
pub const DITO_AOS: &[&str] = &[", dito aos [", "]"];
pub const NOTAS_NOS_EXERCICIOS: &[&str] = &["Apontamentos desta aula:\n\n<apontamentos>\n", "\n</apontamentos>"];
pub const PEDIDO_DOS_EXERCICIOS: &[&str] = &["Cria os exercícios desta aula seguindo as instruções."];
/// As outras aulas da cadeira: como vão, e a lista (`Estudo.outrasAulasParaPerguntas`).
pub const OUTRAS_AULAS: &[&str] = &["Outras aulas desta cadeira, por ordem (", "):\n\n", ""];
pub const OUTRAS_COMPLETAS: &str = "com os apontamentos completos";
pub const OUTRAS_EM_PARTE: &str = "as ligadas a esta e as mais próximas com os apontamentos completos, as outras só com o resumo e os títulos";
/// Uma outra aula: título, data, anterior ou seguinte, as secções, a etiqueta, o texto e a etiqueta (`Estudo.aulaParaPerguntas`).
pub const OUTRA_AULA: &[&str] = &["<aula titulo=\"", "\" data=\"", "\" ", ">\n<seccoes>\n", "\n</seccoes>\n<", ">\n", "\n</", ">\n</aula>"];

// ---------------------------------------------------------------------------
// O trecho e a pergunta
// ---------------------------------------------------------------------------

/// A pergunta a enviar a partir do que foi escrito no campo, ou `None` se não houver nada para perguntar.
pub fn pergunta_a_fazer(escrito: &str, citacao: Option<&Citacao>) -> Option<String> {
    match escrito.trim() {
        "" => citacao.map(|_| PERGUNTA_SOBRE_TRECHO.to_string()),
        p => Some(p.to_string()),
    }
}

/// O mesmo trecho com no máximo `maximo` caracteres (cortado numa palavra, com "…").
pub fn cortar(citacao: &Citacao, maximo: usize) -> Citacao {
    let mut c = citacao.clone();
    if let Some((fim, _)) = c.texto.char_indices().nth(maximo) {
        let inicio = &c.texto[..fim];
        c.texto = format!("{}…", inicio.rfind(' ').map_or(inicio, |i| &inicio[..i]));
    }
    c
}

/// A pergunta como vai para o Claude: o trecho selecionado (e de onde vem) antes da pergunta.
pub fn pedido_de(pergunta: &str, citacao: Option<&Citacao>) -> String {
    let Some(c) = citacao else { return pergunta.to_string() };
    let onde = if c.origem == "transcricao" {
        DA_TRANSCRICAO.to_string() + &c.inicio.map(|i| montar(DITO_AOS, &[&formatar_timestamp(i)])).unwrap_or_default()
    } else {
        DOS_APONTAMENTOS.to_string()
    };
    montar(PEDIDO_COM_TRECHO, &[&onde, &c.texto, pergunta])
}

fn juntou(anexos: &[String]) -> String {
    if anexos.is_empty() {
        return String::new();
    }
    let nomes: Vec<String> = anexos.iter().map(|a| format!("\"{a}\"")).collect();
    format!("{}{}{}", JUNTOU[0], nomes.join(JUNTOU[1]), JUNTOU[2])
}

/// As que vão com a próxima pergunta.
fn ultimas(anteriores: &[PerguntaAula]) -> &[PerguntaAula] {
    &anteriores[anteriores.len().saturating_sub(ULTIMAS)..]
}

// ---------------------------------------------------------------------------
// Os pedidos
// ---------------------------------------------------------------------------

/// Uma pergunta sobre a aula. `notas`: os apontamentos dela; `outras`: as outras aulas da cadeira (`outras_aulas`).
pub fn blocos_pergunta(
    ctx: &ContextoAula,
    pergunta: &str,
    citacao: Option<&Citacao>,
    anteriores: &[PerguntaAula],
    notas: Option<&str>,
    outras: Option<&str>,
) -> Vec<Bloco> {
    let mut blocos = crate::pedido::materiais(ctx);
    let mut texto = |t: String| blocos.push(Bloco::Texto(t));
    if let Some(notas) = notas {
        texto(montar(NOTAS_NA_PERGUNTA, &[notas]));
        let seccoes = seccoes::lista(notas);
        if !seccoes.is_empty() {
            texto(montar(SECCOES, &[&indice(&seccoes)]));
        }
    }
    if let Some(outras) = outras {
        texto(outras.to_string());
    }
    if !anteriores.is_empty() {
        let uma = |p: &PerguntaAula| {
            let citacao = p.citacao.as_ref().map(|c| cortar(c, LIMITE_TRECHO_ANTERIOR));
            montar(ANTERIOR, &[&pedido_de(&p.pergunta, citacao.as_ref()), &juntou(p.anexos.as_deref().unwrap_or_default()), &p.resposta])
        };
        texto(montar(CONVERSA, &[&ultimas(anteriores).iter().map(uma).collect::<Vec<_>>().join(ENTRE_ANTERIORES[0])]));
    }
    for (titulo, ficheiros) in [(FICHEIROS_ANTERIORES, &ctx.anexos_anteriores), (FICHEIROS, &ctx.anexos)] {
        if !ficheiros.is_empty() {
            blocos.push(Bloco::Texto(titulo[0].to_string()));
            blocos.extend(ficheiros.iter().cloned());
        }
    }
    blocos.push(Bloco::Texto(montar(PERGUNTA, &[&pedido_de(pergunta, citacao)])));
    blocos
}

pub fn blocos_exercicios(ctx: &ContextoAula, notas: Option<&str>) -> Vec<Bloco> {
    let mut blocos = crate::pedido::materiais(ctx);
    blocos.extend(notas.map(|n| Bloco::Texto(montar(NOTAS_NOS_EXERCICIOS, &[n]))));
    blocos.push(Bloco::Texto(PEDIDO_DOS_EXERCICIOS[0].to_string()));
    blocos
}

/// Os ficheiros que o Mac juntou às últimas perguntas e que voltam a ir, os mais recentes primeiro, enquanto couberem ao lado
/// dos PDFs e dos materiais do professor (o Claude não se lembra deles, e o pedido todo não pode passar de ~32 MB).
pub fn anexos_anteriores(aula: &Path, anteriores: &[PerguntaAula]) -> Vec<String> {
    let nomes = ultimas(anteriores).iter().rev().flat_map(|p| p.anexos.clone().unwrap_or_default());
    let com_tamanho: Vec<(String, u64)> = nomes.map(|n| (n.clone(), anexos::tamanho(&n, aula, anexos::PASTA))).collect();
    let do_professor = tamanho_pdfs(aula).unwrap_or(0) + materiais::tamanho(aula).unwrap_or(0);
    anexos::para_o_pedido(&[], &com_tamanho, TAMANHO_MAXIMO_PDF.saturating_sub(do_professor)).map(|(_, a)| a).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// As outras aulas da cadeira
// ---------------------------------------------------------------------------

/// As outras aulas da cadeira com apontamentos, por data, para o chat. Enquanto couberem vão completas: primeiro as ligadas a
/// esta, depois as mais próximas no tempo. Cada uma com as suas secções já como links (`#<aula>/<secção>`), para a resposta
/// levar à outra aula. `None` se não houver nenhuma.
pub fn outras_aulas(aula: &Aula, cadeira: &Cadeira) -> Option<String> {
    let mut outras: Vec<(&Aula, String)> = cadeira
        .aulas
        .iter()
        .filter(|a| a.tem_apontamentos && !mesmo_caminho(&a.pasta, &aula.pasta))
        .map(|a| (a, ler_texto(&a.pasta.join(APONTAMENTOS_MD)).unwrap_or_default()))
        .collect();
    if outras.is_empty() {
        return None;
    }
    outras.sort_by_key(|(a, _)| a.meta.data);

    let esta = no_curso(&aula.pasta);
    let desta = ligadas_em(&aula.pasta);
    let ligada = |a: &Aula| desta.contains(&no_curso(&a.pasta)) || ligadas_em(&a.pasta).contains(&esta);
    let mut prioridade: Vec<usize> = (0..outras.len()).collect();
    prioridade.sort_by_cached_key(|&i| (!ligada(outras[i].0), (outras[i].0.meta.data - aula.meta.data).abs()));
    let mut sobra = LIMITE_OUTRAS_AULAS;
    let mut completas = HashSet::new();
    for i in prioridade {
        let tamanho = outras[i].1.chars().count();
        if tamanho <= sobra {
            completas.insert(i);
            sobra -= tamanho;
        }
    }
    let lista: Vec<String> = outras.iter().enumerate().map(|(i, (a, notas))| outra_aula(a, a.meta.data < aula.meta.data, notas, completas.contains(&i))).collect();
    Some(montar(OUTRAS_AULAS, &[if completas.len() == outras.len() { OUTRAS_COMPLETAS } else { OUTRAS_EM_PARTE }, &lista.join("\n\n")]))
}

/// Uma outra aula. Sem os [mm:ss] (na conversa levariam ao vídeo desta aula) nem as imagens dos slides.
fn outra_aula(a: &Aula, anterior: bool, notas: &str, completa: bool) -> String {
    let prefixo = prefixo_dos_links(&a.pasta);
    let seccoes: Vec<Seccao> = seccoes::lista(notas).into_iter().map(|s| Seccao { ancora: format!("{prefixo}/{}", s.ancora), ..s }).collect();
    let texto = if completa { notas.to_string() } else { esqueleto(notas) };
    let corpo = sem_tempos(&texto.lines().filter(|l| !l.starts_with("![")).collect::<Vec<_>>().join("\n"), true);
    let (etiqueta, quando) = (if completa { "apontamentos" } else { "resumo" }, data_por_extenso(a.meta.data.with_timezone(&Local).date_naive()));
    montar(OUTRA_AULA, &[&a.meta.titulo, &quando, if anterior { "anterior" } else { "seguinte" }, &indice(&seccoes), etiqueta, corpo.trim(), etiqueta])
}

/// O início dos links para as secções de uma aula: `[Fiscalidade](#2026-10-21-aula-2/fiscalidade)`. A página refá-lo para saber
/// aonde ir (`destinoDe` em `src/estudo.ts`).
pub fn prefixo_dos_links(pasta: &Path) -> String {
    ancora(&pasta.file_name().unwrap_or_default().to_string_lossy())
}

/// O resumo e os títulos dos apontamentos de uma aula.
fn esqueleto(md: &str) -> String {
    let resumos: Vec<String> = Rotulos::todas("Resumo").iter().map(|r| format!("## {}", r.to_lowercase())).collect();
    let mut no_resumo = false;
    let fica = |l: &&str| {
        if l.starts_with('#') {
            no_resumo = resumos.iter().any(|r| l.to_lowercase().starts_with(r));
            return !l.starts_with("# ");
        }
        no_resumo && !l.trim().is_empty()
    };
    md.lines().filter(fica).collect::<Vec<_>>().join("\n")
}

/// `Cadeira/aula`, que é como o `ligacoes.json` do Mac nomeia as aulas.
fn no_curso(aula: &Path) -> String {
    let nome = |p: Option<&Path>| p.and_then(|p| p.file_name()).map(|n| nfc(&n.to_string_lossy())).unwrap_or_default();
    format!("{}/{}", nome(aula.parent()), nome(Some(aula)))
}

/// As aulas a que o Mac ligou esta. Não se ler é como não haver: só muda que aulas vão inteiras.
fn ligadas_em(aula: &Path) -> HashSet<String> {
    let lido: Option<serde_json::Value> = ler_bytes(&aula.join(LIGACOES_JSON)).ok().and_then(|d| serde_json::from_slice(&d).ok());
    let ligacoes = lido.as_ref().and_then(|v| v["ligacoes"].as_array()).into_iter().flatten();
    ligacoes.filter_map(|l| l["aula"].as_str()).map(nfc).collect()
}

// ---------------------------------------------------------------------------
// O que fica na pasta da aula
// ---------------------------------------------------------------------------

pub fn nova_pergunta(pergunta: &str, resposta: &str, citacao: Option<Citacao>) -> PerguntaAula {
    PerguntaAula { id: Uuid::new_v4(), pergunta: pergunta.to_string(), resposta: resposta.to_string(), data: Utc::now(), citacao, anexos: None, extra: Extra::new() }
}

/// Tira uma pergunta. As outras ficam como estavam; se não se leem, não se lhes toca. Os ficheiros que o Mac lhe juntou ficam
/// em `anexos-chat/`: é ele que limpa os que já ninguém usa.
pub fn apagar_pergunta(aula: &Path, id: Uuid) -> Result<(), ErroDisco> {
    let _trinco = trinco_do_estudo();
    let mut perguntas = insistir(|| ler_perguntas(aula))?;
    let antes = perguntas.len();
    perguntas.retain(|p| p.id != id);
    let ficheiro = aula.join(PERGUNTAS_JSON);
    if perguntas.len() == antes {
        return Ok(());
    }
    // Sem nenhuma fica uma lista vazia, que o Mac lê como não haver: um ficheiro em falta pode ser a nuvem a trocá-lo, e as que uma
    // resposta a caminho leu voltavam (`juntar_pergunta_a`).
    gravar(&ficheiro, &Documento::novo(perguntas))
}

/// O documento de uma resposta pedida em PDF, sem a marca com que o Claude a começa; `None` numa resposta normal
/// (`PerguntaAula.documentoPDF`).
pub fn documento_pdf(resposta: &str) -> Option<&str> {
    resposta.trim().strip_prefix(MARCA_PDF).map(str::trim)
}

/// `None` sem ficheiro.
pub fn ler_exercicios(aula: &Path) -> Result<Option<String>, ErroDisco> {
    match insistir(|| ler_texto(&aula.join(EXERCICIOS_MD))) {
        Ok(t) => Ok(Some(t)),
        Err(ErroDisco::NaoExiste) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Os exercícios novos no lugar dos que havia, que ficam ao lado. Se esses não se copiam, não se trocam.
pub fn guardar_exercicios(aula: &Path, texto: &str) -> Result<(), ErroDisco> {
    let _trinco = trinco_do_estudo();
    let ficheiro = aula.join(EXERCICIOS_MD);
    match insistir(|| ler_bytes(&ficheiro)) {
        Ok(atuais) if atuais == texto.as_bytes() => return Ok(()),
        Ok(atuais) => gravar_bytes(&aula.join(EXERCICIOS_ANTERIOR_MD), &atuais)?,
        Err(ErroDisco::NaoExiste) => {}
        Err(e) => return Err(e),
    }
    gravar_bytes(&ficheiro, texto.as_bytes())
}
