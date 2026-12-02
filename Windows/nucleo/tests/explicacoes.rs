//! A segunda passagem pelos apontamentos (as explicações 💡), com os casos do `ExplicacoesExtraTests.swift` que não
//! precisam do guia, e o texto do pedido comparado com o do Mac.

mod comum;

use comum::swift::{self, bloco_apos, exigir, literais};
use nucleo::claude::{Bloco, Claude, ErroClaude, Esforco, Evento, Pedido, Resposta};
use nucleo::explicacoes::{aplicar, da_resposta, numeradas, pedido, rever, Explicacao, PEDIDO};
use nucleo::{Geracao, LinguaApontamentos};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

const MD: &str = "# Clase 1 · Gestión

## Niveles de gestión [68:07]
- **Estratégico:** donde se formulan las estrategias.
- **Operativo:** la operatividad diaria.

| Nivel | Qué es |
|---|---|
| **Táctico** | Desarrollo de proyectos |

> 👀 **Solo mencionado:** la matriz DOFA [70:10].

## Preguntas de repaso
1. **¿Qué es el nivel estratégico?**";

fn e(linha: i64, explicacao: &str) -> Explicacao {
    Explicacao { linha, explicacao: explicacao.to_string() }
}

#[test]
fn linhas_numeradas() {
    let n = numeradas(MD);
    assert!(n.contains("L4: - **Estratégico:** donde se formulan las estrategias."));
    assert!(n.contains("L1: # Clase 1 · Gestión"));
}

#[test]
fn acrescenta_na_mesma_linha_e_numa_tabela() {
    let r = aplicar(&[e(4, "Es la dirección: decide hacia dónde va la empresa."), e(9, "Llevar las estrategias a proyectos concretos.")], MD);
    let linhas: Vec<&str> = r.split('\n').collect();
    assert_eq!(linhas[3], "- **Estratégico:** donde se formulan las estrategias. 💡 *Ext.: Es la dirección: decide hacia dónde va la empresa.*");
    assert_eq!(linhas[8], "| **Táctico** | Desarrollo de proyectos 💡 *Ext.: Llevar las estrategias a proyectos concretos.* |");
    assert_eq!(linhas.len(), MD.split('\n').count());
    assert_eq!(linhas[4], "- **Operativo:** la operatividad diaria.");
}

/// Títulos, caixas 👀, linhas que já têm 💡 ou 📘, o cabeçalho das tabelas e o que vem depois das perguntas de revisão
/// ficam como estão, tal como números de linha que não existem.
#[test]
fn nao_mexe_no_que_nao_deve() {
    let itens: Vec<Explicacao> = [3, 7, 8, 11, 14, 99, 0, -1, i64::MIN].into_iter().map(|l| e(l, "x")).collect();
    assert_eq!(aplicar(&itens, MD), MD);
    for linha in ["- **A:** b. 💡 *c*", "- **A:** b. 📘 *Guía (p. 3): c*", "> 🔗 **Clase 2:** b", "![Slide 3](slide:3)", "$$x$$", ""] {
        assert_eq!(aplicar(&[e(1, "y")], linha), linha);
    }
}

#[test]
fn nao_mexe_dentro_de_codigo_e_cada_linha_leva_uma_so() {
    let md = "```mermaid\nflowchart LR\n```\n- **Otra:** cosa.  ";
    let itens: Vec<Explicacao> = [1, 2, 3, 4, 4].into_iter().map(|l| e(l, "x")).collect();
    assert_eq!(aplicar(&itens, md), "```mermaid\nflowchart LR\n```\n- **Otra:** cosa. 💡 *Ext.: x*");
}

/// Dentro de uma caixa 📘 (texto oficial do guia, de uma aula do Mac) nunca entra uma explicação, nem nas tabelas dela.
#[test]
fn nao_mexe_nas_caixas_do_guia() {
    let md = "> 📘 **Guía (1.3, p. 8):** Por tamaño:\n> - **Micro:** hasta 10.\n> | Tipo | Empleados |\n> |---|---|\n> | Micro | 10 |\n\n- **Otra:** cosa.";
    let itens: Vec<Explicacao> = (2..=7).map(|l| e(l, "x")).collect();
    assert_eq!(aplicar(&itens, md), format!("{md} 💡 *Ext.: x*"));
}

/// Tolera ``` à volta, chaves traduzidas e explicações com 💡 ou asteriscos a mais.
#[test]
fn le_a_resposta() {
    let texto = "```json\n[{\"linea\": 4, \"explicación\": \"💡 *Es la dirección.*\"}, {\"line\": \"9\", \"explanation\": \"Proyectos\\nconcretos.\"}, {\"linha\": \"L12\", \"explicacao\": \"Doce.\"}]\n```";
    assert_eq!(da_resposta(texto), [e(4, "Es la dirección."), e(9, "Proyectos concretos."), e(12, "Doce.")]);
    assert!(da_resposta("Nada a acrescentar.").is_empty());
    assert!(da_resposta("[]").is_empty());
    assert!(da_resposta("][").is_empty());
    assert!(da_resposta("[1, 2]").is_empty());
    assert_eq!(da_resposta(r#"[{"linha":3,"explicacao":"*Ext.: Regra.*"},{"linha":4,"explicacao":" "},{"explicacao":"sem linha"}]"#), [e(3, "Regra.")]);
}

/// Não há guia no pedido: uma resposta "da guia" entra como externa, e a página nunca se toma pelo número da linha.
#[test]
fn sem_guia_nunca_ha_guia() {
    assert_eq!(da_resposta(r#"[{"linea":2,"fuente":"guía","página":"7","explicación":"Y."}]"#), [e(2, "Y.")]);
    assert_eq!(da_resposta(r#"[{"explicacao":"Reglas.","fonte":"guia","linha":4,"pagina":48}]"#), [e(4, "Reglas.")]);
    assert_eq!(da_resposta(r#"[{"source":"ext","page":9,"line":5,"text":"Fuera."}]"#), [e(5, "Fuera.")]);
}

#[test]
fn o_pedido_diz_a_lingua_e_e_o_do_mac() {
    let p = pedido("- **A:** b.", LinguaApontamentos::Es);
    assert!(p.contains("espanhol de Espanha"));
    assert!(p.contains("L1: - **A:** b."));
    assert!(!p.contains("<seccao"));
    let fonte = swift::fonte("Apontamentos/Services/ExplicacoesExtra.swift");
    exigir("ExplicacoesExtra.pedido", &literais(&bloco_apos(&fonte, "static func pedido(")), PEDIDO, &["lingua.nomeNoPrompt", "numeradas(md)"]);
}

struct Falso {
    pedidos: Mutex<Vec<Pedido>>,
    resposta: Result<&'static str, ErroClaude>,
}

impl Claude for Falso {
    fn gerar(&self, p: &Pedido, _ao_receber: &dyn Fn(Evento), _cancelado: &AtomicBool) -> Result<Resposta, ErroClaude> {
        self.pedidos.lock().unwrap().push(p.clone());
        let geracao: Geracao = serde_json::from_str(
            r#"{"id":"00000000-0000-4000-8000-000000000001","data":"2026-12-02T10:00:00Z","modeloPedido":"m","modeloServido":"m","inputTokens":1,"outputTokens":2,"cacheReadTokens":3,"cacheWriteTokens":4,"custoUSD":0,"truncada":false}"#,
        )
        .unwrap();
        self.resposta.clone().map(|t| Resposta { texto: t.to_string(), geracao })
    }
}

#[test]
fn rever_pede_com_esforco_medio_e_aplica() {
    let c = Falso { pedidos: Mutex::default(), resposta: Ok(r#"[{"linha":1,"explicacao":"O que é."}]"#) };
    let (md, g) = rever("- **A:** b.", LinguaApontamentos::PtPT, &c, "claude-x", &AtomicBool::new(false)).unwrap();
    assert_eq!(md, "- **A:** b. 💡 *Ext.: O que é.*");
    assert_eq!(g.output_tokens, 2);
    let p = c.pedidos.lock().unwrap().remove(0);
    assert_eq!((p.modelo.as_str(), p.esforco, p.max_tokens), ("claude-x", Esforco::Medium, 8_000));
    assert_eq!(p.sistema, nucleo::prompts::SISTEMA_EXPLICACOES);
    assert_eq!(p.conteudo, [Bloco::Texto(pedido("- **A:** b.", LinguaApontamentos::PtPT))]);
}
