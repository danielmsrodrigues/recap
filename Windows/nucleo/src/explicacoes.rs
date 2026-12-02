//! O segundo passo dos apontamentos (`ExplicacoesExtra.swift`): o Claude relê-os só para encontrar os termos que
//! ficaram sem explicação e a app acrescenta-lhe, no fim da mesma linha, o que quer dizer: `💡 *Ext.: …*`. Nunca apaga
//! nem reescreve texto. Na fase 1 não há guia de estudo: tudo o que o Claude explica conta como conhecimento externo.

use crate::claude::{Bloco, Claude, ErroClaude, Esforco, Pedido};
use crate::lingua::{LinguaApontamentos, Rotulos};
use crate::modelos::Geracao;
use crate::prompts::SISTEMA_EXPLICACOES;
use crate::texto::montar;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;

/// O tecto da resposta: no máximo 10 explicações curtas.
pub const MAX_TOKENS: u32 = 8_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explicacao {
    /// Número da linha nos apontamentos, a contar de 1 (o "L" de `numeradas`).
    pub linha: i64,
    pub explicacao: String,
}

/// `ExplicacoesExtra.pedido` sem guia: os bocados à volta da língua e dos apontamentos numerados.
pub const PEDIDO: &[&str] = &[
    "Apontamentos, com o número de cada linha. Escreve as explicações em ",
    ", a língua destes apontamentos.\n\n<apontamentos>\n",
    "\n</apontamentos>",
];

/// Os apontamentos com o número de cada linha à frente ("L12: …"), para o Claude responder com o número.
pub fn numeradas(md: &str) -> String {
    md.split('\n').enumerate().map(|(i, l)| format!("L{}: {l}", i + 1)).collect::<Vec<_>>().join("\n")
}

/// A mensagem com os apontamentos numerados. As instruções estão em português: a língua das explicações vai aqui.
pub fn pedido(md: &str, lingua: LinguaApontamentos) -> String {
    montar(PEDIDO, &[lingua.nome_no_prompt(), &numeradas(md)])
}

/// Pede as explicações ao Claude (com esforço médio) e põe-nas nos apontamentos.
pub fn rever(md: &str, lingua: LinguaApontamentos, claude: &dyn Claude, modelo: &str, cancelado: &AtomicBool) -> Result<(String, Geracao), ErroClaude> {
    let p = Pedido {
        sistema: SISTEMA_EXPLICACOES.to_string(),
        conteudo: vec![Bloco::Texto(pedido(md, lingua))],
        modelo: modelo.to_string(),
        esforco: Esforco::Medium,
        max_tokens: MAX_TOKENS,
    };
    let r = claude.gerar(&p, &|_| {}, cancelado)?;
    Ok((aplicar(&da_resposta(&r.texto), md), r.geracao))
}

/// Lê a resposta (tolera ``` à volta e as chaves traduzidas). O que não se perceber fica de fora.
pub fn da_resposta(texto: &str) -> Vec<Explicacao> {
    let (Some(a), Some(b)) = (texto.find('['), texto.rfind(']')) else { return Vec::new() };
    if a >= b {
        return Vec::new();
    }
    let Ok(lista) = serde_json::from_str::<Vec<Map<String, Value>>>(&texto[a..=b]) else { return Vec::new() };
    lista.iter().filter_map(explicacao_de).collect()
}

/// A chave do número e a do texto vêm em qualquer língua: o número é o valor que se lê como inteiro. As da fonte e da
/// página (do guia, que aqui não há) põem-se de parte, para a página não passar por número da linha.
fn explicacao_de(objeto: &Map<String, Value>) -> Option<Explicacao> {
    const DE_PARTE: [&str; 6] = ["fonte", "fuente", "source", "pagina", "página", "page"];
    let (mut linha, mut explicacao) = (None, None);
    for (chave, valor) in objeto {
        if DE_PARTE.contains(&chave.to_lowercase().as_str()) {
            continue;
        }
        match valor {
            Value::Number(n) => linha = linha.or_else(|| n.as_i64()),
            Value::String(s) => match numero(s) {
                Some(n) => linha = linha.or(Some(n)),
                None => explicacao = explicacao.or_else(|| Some(limpar(s))),
            },
            _ => {}
        }
    }
    Some(Explicacao { linha: linha?, explicacao: explicacao.filter(|e| !e.is_empty())? })
}

/// "12" ou "L12" (o Claude às vezes copia o número tal como o viu).
fn numero(s: &str) -> Option<i64> {
    let t = s.trim();
    t.strip_prefix(['L', 'l']).unwrap_or(t).parse().ok()
}

fn limpar(s: &str) -> String {
    let aparar = |c: char| c == '*' || c.is_whitespace();
    let t = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    let t = t.strip_prefix(['💡', '📘']).unwrap_or(&t).trim_matches(aparar);
    t.strip_prefix("Ext.:").unwrap_or(t).trim_matches(aparar).to_string()
}

/// Os apontamentos com cada explicação no fim da sua linha (numa tabela, dentro da última célula).
/// Títulos, imagens, fórmulas, código, caixas 👀 e 🔗, linhas que já têm 💡 ou 📘, cabeçalhos de tabelas e tudo o que
/// vem a partir do glossário, das dúvidas ou das perguntas de revisão ficam como estão.
pub fn aplicar(itens: &[Explicacao], md: &str) -> String {
    let mut linhas: Vec<String> = md.split('\n').map(String::from).collect();
    let finais: Vec<String> = ["Glossário", "Dúvidas / pontos ambíguos", "Perguntas de revisão"].into_iter().flat_map(Rotulos::todas).collect();
    let seccao_final = |l: &String| l.strip_prefix("## ").is_some_and(|t| finais.iter().any(|f| t.starts_with(f.as_str())));
    let fim = linhas.iter().position(seccao_final).unwrap_or(linhas.len());
    let intocaveis = linhas_intocaveis(&linhas);
    let mut feitas = HashSet::new();
    for item in itens {
        let Some(i) = item.linha.checked_sub(1).and_then(|n| usize::try_from(n).ok()) else { continue };
        if i >= fim || feitas.contains(&i) || intocaveis.contains(&i) {
            continue;
        }
        if !pode(&linhas[i], linhas.get(i + 1).map_or("", String::as_str)) {
            continue;
        }
        let nota = format!("💡 *Ext.: {}*", item.explicacao);
        let base = linhas[i].trim_end();
        linhas[i] = match base.strip_suffix('|') {
            Some(celulas) if base.starts_with('|') => format!("{} {nota} |", celulas.trim_end()),
            _ => format!("{base} {nota}"),
        };
        feitas.insert(i);
    }
    linhas.join("\n")
}

/// As linhas onde nada se acrescenta: dentro de código e dentro das caixas 📘 (texto oficial do guia, nas aulas do Mac).
fn linhas_intocaveis(linhas: &[String]) -> HashSet<usize> {
    let mut fora = HashSet::new();
    let (mut em_codigo, mut na_caixa_do_guia) = (false, false);
    for (i, linha) in linhas.iter().enumerate() {
        let t = linha.trim();
        if t.starts_with("```") {
            em_codigo = !em_codigo;
            fora.insert(i);
        } else if em_codigo {
            fora.insert(i);
        }
        match t.strip_prefix('>') {
            Some(resto) => na_caixa_do_guia = na_caixa_do_guia || resto.trim().starts_with('📘'),
            None => na_caixa_do_guia = false,
        }
        if na_caixa_do_guia || (t.starts_with('>') && t.contains('|')) {
            fora.insert(i);
        }
    }
    fora
}

fn pode(linha: &str, seguinte: &str) -> bool {
    let t = linha.trim();
    let comeca = ["#", "![", "$$", "> 🔗"].iter().any(|p| t.starts_with(p));
    let tem = ["💡", "📘", "👀"].iter().any(|m| t.contains(m));
    let na_cabeca_da_tabela = separador_de_tabela(t) || (t.starts_with('|') && separador_de_tabela(seguinte.trim()));
    !(t.is_empty() || comeca || tem || na_cabeca_da_tabela)
}

fn separador_de_tabela(t: &str) -> bool {
    t.starts_with('|') && t.contains('-') && t.chars().all(|c| "|-: ".contains(c))
}
