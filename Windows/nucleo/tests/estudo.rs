//! As perguntas, os exercícios e os materiais de uma aula (`EstudoTests`, `PerguntarSelecaoTests`, `PerguntasSegurasTests`,
//! `SeccoesTests` e a parte de `MateriaisTests` que tira coisas).

mod comum;

use comum::swift::{bloco_apos, exigir, fonte, literais};
use comum::*;
use nucleo::claude::Bloco;
use nucleo::estudo::{self, *};
use nucleo::materiais;
use nucleo::modelos::Extra;
use nucleo::seccoes::{self, ancora, indice};
use nucleo::*;
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

const ESTUDO: &str = "Apontamentos/Services/Estudo.swift";

fn citacao(texto: &str, origem: &str, inicio: Option<f64>) -> Citacao {
    Citacao { texto: texto.into(), origem: origem.into(), inicio, extra: Extra::new() }
}
fn das_notas() -> Citacao {
    citacao("> **Valor próprio.** $Av = \\lambda v$", "apontamentos", None)
}
fn da_fala() -> Citacao {
    citacao("el determinante tiene que ser cero", "transcricao", Some(754.0))
}

fn contexto() -> ContextoAula {
    let t = Transcricao {
        idioma: "es".into(), modelo: "m".into(), duracao: 60.0, criada_em: chrono::Utc::now(),
        segmentos: vec![Segmento { inicio: 1.0, fim: 2.0, texto: "Hola.".into(), orador: None, extra: Extra::new() }], extra: Extra::new(),
    };
    ContextoAula::nova("Álgebra", "Aula 1", dia(2026, 10, 1).to_utc(), "", t)
}

fn pergunta(n: usize) -> PerguntaAula {
    estudo::nova_pergunta(&format!("P{n}?"), &format!("R{n}."), None)
}

fn textos(blocos: &[Bloco]) -> Vec<&str> {
    blocos.iter().map(|b| match b { Bloco::Texto(t) => t.as_str(), _ => "(ficheiro)" }).collect()
}

// ---------------------------------------------------------------------------
// O trecho e a pergunta
// ---------------------------------------------------------------------------

#[test]
fn sem_pergunta_explica_o_trecho() {
    assert_eq!(pergunta_a_fazer("  ", None), None);
    assert_eq!(pergunta_a_fazer("\n", Some(&das_notas())).as_deref(), Some("Explica este trecho"));
    assert_eq!(pergunta_a_fazer(" Porquê o λ? ", Some(&das_notas())).as_deref(), Some("Porquê o λ?"));
    assert_eq!(pergunta_a_fazer("O que é?", None).as_deref(), Some("O que é?"));
}

#[test]
fn o_pedido_leva_o_trecho_antes_da_pergunta_com_a_origem() {
    assert_eq!(pedido_de("O que é?", None), "O que é?");
    assert_eq!(
        pedido_de("Porquê o λ?", Some(&das_notas())),
        "Sobre este trecho dos apontamentos:\n\n<trecho>\n> **Valor próprio.** $Av = \\lambda v$\n</trecho>\n\nPorquê o λ?"
    );
    assert_eq!(
        pedido_de("Explica este trecho", Some(&da_fala())),
        "Sobre este trecho da transcrição, dito aos [12:34]:\n\n<trecho>\nel determinante tiene que ser cero\n</trecho>\n\nExplica este trecho"
    );
}

#[test]
fn um_trecho_longo_e_cortado_numa_palavra() {
    let longo = citacao(&"autovalor ".repeat(400), "transcricao", Some(1.0));
    let c = cortar(&longo, LIMITE_TRECHO);
    assert!(c.texto.chars().count() <= LIMITE_TRECHO + 1 && c.texto.ends_with("autovalor…"));
    assert_eq!(c.inicio, Some(1.0));
    assert_eq!(cortar(&da_fala(), LIMITE_TRECHO), da_fala());
    assert!(cortar(&longo, 300).texto.chars().count() <= 301);
    // Sem espaços, corta onde calhar, mesmo no meio de letras com acentos.
    assert_eq!(cortar(&citacao(&"é".repeat(20), "apontamentos", None), 5).texto, "ééééé…");
}

// ---------------------------------------------------------------------------
// Os blocos
// ---------------------------------------------------------------------------

#[test]
fn a_pergunta_leva_os_blocos_do_mac_pela_mesma_ordem() {
    let mut c = contexto();
    c.anexos_anteriores = vec![Bloco::Pdf { base64: "x".into() }];
    let antes = [estudo::nova_pergunta("Porquê?", "Porque sim [00:10].", Some(da_fala()))];
    let b = blocos_pergunta(&c, "E agora?", Some(&das_notas()), &antes, Some("# Aula\n\n## Resumo\nX."), Some("Outras aulas."));
    let t = textos(&b);
    let n = pedido::materiais(&c).len();
    assert_eq!(b[..n], pedido::materiais(&c)[..]);
    assert_eq!(
        t[n..],
        [
            "Apontamentos já feitos desta aula:\n\n<apontamentos>\n# Aula\n\n## Resumo\nX.\n</apontamentos>",
            "Secções dos apontamentos, já como links para usar nas respostas:\n\n<seccoes>\n- [Aula](#aula)\n  - [Resumo](#resumo)\n</seccoes>",
            "Outras aulas.",
            "Perguntas anteriores sobre esta aula:\n\n<conversa>\nPergunta: Sobre este trecho da transcrição, dito aos [12:34]:\n\n<trecho>\nel determinante tiene que ser cero\n</trecho>\n\nPorquê?\n\nResposta: Porque sim [00:10].\n</conversa>",
            "Ficheiros que o estudante juntou às perguntas anteriores (voltam aqui para os poderes consultar):",
            "(ficheiro)",
            "Pergunta do estudante:\n\nSobre este trecho dos apontamentos:\n\n<trecho>\n> **Valor próprio.** $Av = \\lambda v$\n</trecho>\n\nE agora?",
        ]
    );
    // Sem nada disso, só os materiais e a pergunta; e uns apontamentos sem títulos não levam lista de secções.
    assert_eq!(textos(&blocos_pergunta(&contexto(), "Que?", None, &[], None, None))[n..], ["Pergunta do estudante:\n\nQue?"]);
    assert_eq!(blocos_pergunta(&contexto(), "Que?", None, &[], Some("Só texto."), None).len(), n + 2);
}

#[test]
fn vao_as_8_ultimas_perguntas_pela_ordem_e_os_nomes_dos_ficheiros() {
    let mut antes: Vec<PerguntaAula> = (1..=10).map(pergunta).collect();
    antes[9].anexos = Some(vec!["a.pdf".into(), "b \"c\".png".into()]);
    let b = blocos_pergunta(&contexto(), "Que?", None, &antes, None, None);
    let t = textos(&b);
    let conversa = t[t.len() - 2];
    assert!(!conversa.contains("P2?") && conversa.contains("<conversa>\nPergunta: P3?\n\nResposta: R3.\n\n---\n\nPergunta: P4?"), "{conversa}");
    assert!(conversa.ends_with("Pergunta: P10?\n(Juntou: \"a.pdf\", \"b \"c\".png\")\n\nResposta: R10.\n</conversa>"), "{conversa}");
}

#[test]
fn nas_perguntas_anteriores_o_trecho_vai_mais_curto() {
    let antes = [estudo::nova_pergunta("O quê?", "R.", Some(citacao(&"palavra ".repeat(100), "apontamentos", None)))];
    let b = blocos_pergunta(&contexto(), "Que?", None, &antes, None, None);
    let t = textos(&b);
    assert!(t[t.len() - 2].contains("palavra…\n</trecho>") && t[t.len() - 2].chars().count() < 450);
}

#[test]
fn os_exercicios_levam_os_apontamentos_e_o_pedido_do_mac() {
    let n = pedido::materiais(&contexto()).len();
    assert_eq!(
        textos(&blocos_exercicios(&contexto(), Some("# Aula")))[n..],
        ["Apontamentos desta aula:\n\n<apontamentos>\n# Aula\n</apontamentos>", "Cria os exercícios desta aula seguindo as instruções."]
    );
    assert_eq!(textos(&blocos_exercicios(&contexto(), None))[n..], ["Cria os exercícios desta aula seguindo as instruções."]);
}

#[test]
fn os_textos_do_pedido_sao_os_do_mac() {
    let f = fonte(ESTUDO);
    let l = literais(&f);
    let perguntar = literais(&bloco_apos(&f, "func perguntar(_ pergunta: String, sobre aula: Aula"));
    exigir("Estudo.perguntar (apontamentos)", &perguntar, NOTAS_NA_PERGUNTA, &["notas"]);
    exigir("Estudo.perguntar (secções)", &perguntar, SECCOES, &["Seccoes.indice(seccoes)"]);
    exigir(
        "Estudo.perguntar (uma anterior)", &perguntar, ANTERIOR,
        &["Self.pedido($0.pergunta, citacao: $0.citacao?.cortado(300))", "Self.juntou($0.anexos ?? [])", "$0.resposta"],
    );
    exigir("Estudo.perguntar (entre anteriores)", &perguntar, ENTRE_ANTERIORES, &[]);
    exigir("Estudo.perguntar (conversa)", &perguntar, CONVERSA, &["conversa"]);
    exigir("Estudo.perguntar (ficheiros anteriores)", &perguntar, FICHEIROS_ANTERIORES, &[]);
    exigir("Estudo.perguntar (ficheiros)", &perguntar, FICHEIROS, &[]);
    exigir("Estudo.perguntar (pergunta)", &perguntar, PERGUNTA, &["Self.pedido(pergunta, citacao: citacao)"]);
    assert!(f.contains("anteriores.suffix(8)") && ULTIMAS == 8);
    assert!(bloco_apos(&f, "func perguntar(_ pergunta: String, sobre aula: Aula").contains("esforco: .medium"));

    exigir("Estudo.perguntaSobreTrecho", &l, &[PERGUNTA_SOBRE_TRECHO], &[]);
    let juntou = literais(&bloco_apos(&f, "static func juntou("));
    exigir("Estudo.juntou", &juntou, &[JUNTOU[0]], &[]);
    exigir("Estudo.juntou (um)", &juntou, &["\"", "\""], &["$0"]);
    exigir("Estudo.juntou (entre)", &juntou, &[JUNTOU[1]], &[]);
    exigir("Estudo.juntou (fim)", &juntou, &[JUNTOU[2]], &[]);
    let pedido = literais(&bloco_apos(&f, "static func pedido("));
    exigir("Estudo.pedido", &pedido, PEDIDO_COM_TRECHO, &["onde", "citacao.texto", "pergunta"]);
    exigir("Estudo.pedido (apontamentos)", &pedido, &[DOS_APONTAMENTOS], &[]);
    exigir("Estudo.pedido (transcrição)", &pedido, &[DA_TRANSCRICAO], &[]);
    exigir("Estudo.pedido (momento)", &pedido, DITO_AOS, &["Timestamp.format($0)"]);

    let exercicios = literais(&bloco_apos(&f, "func gerarExercicios("));
    exigir("Estudo.gerarExercicios (apontamentos)", &exercicios, NOTAS_NOS_EXERCICIOS, &["notas"]);
    exigir("Estudo.gerarExercicios (pedido)", &exercicios, PEDIDO_DOS_EXERCICIOS, &[]);

    let outras = literais(&bloco_apos(&f, "private func outrasAulasParaPerguntas("));
    exigir(
        "Estudo.outrasAulasParaPerguntas", &outras, OUTRAS_AULAS,
        &[
            "completas.count == outras.count ? \"com os apontamentos completos\" : \"as ligadas a esta e as mais próximas com os apontamentos completos, as outras só com o resumo e os títulos\"",
            "lista",
        ],
    );
    exigir("Estudo.outrasAulasParaPerguntas (todas)", &outras, &[OUTRAS_COMPLETAS], &[]);
    exigir("Estudo.outrasAulasParaPerguntas (algumas)", &outras, &[OUTRAS_EM_PARTE], &[]);
    let uma = literais(&bloco_apos(&f, "static func aulaParaPerguntas("));
    exigir(
        "Estudo.aulaParaPerguntas", &uma, OUTRA_AULA,
        &[
            "titulo", "quando", "anterior ? \"anterior\" : \"seguinte\"", "Seccoes.indice(seccoes)", "completa ? \"apontamentos\" : \"resumo\"",
            "corpo.trimmingCharacters(in: .whitespacesAndNewlines)", "completa ? \"apontamentos\" : \"resumo\"",
        ],
    );
    assert!(f.contains("limiteOutrasAulas = 90_000") && LIMITE_OUTRAS_AULAS == 90_000);
}

// ---------------------------------------------------------------------------
// As secções
// ---------------------------------------------------------------------------

const NOTAS: &str = "# Aula 1 · Conceito de empresa

## Resumo
Texto do resumo.

## O que é uma empresa [00:00]

### Definição tradicional [00:00]

### Valor **não** é o mesmo que benefício [03:01]

```python
# isto é um comentário, não um título
```

### Exemplo: Amazon, que setor? [23:01]

## Valores próprios $\\lambda_1$ [41:20] ##

#semespaco não é título

> ## Dentro de uma citação também não

### Exemplo: Amazon, que setor? [52:00]
";

#[test]
fn as_seccoes_e_as_ancoras_sao_as_do_mac() {
    let s = seccoes::lista(NOTAS);
    let titulos: Vec<_> = s.iter().map(|x| x.titulo.as_str()).collect();
    assert_eq!(
        titulos,
        [
            "Aula 1 · Conceito de empresa", "Resumo", "O que é uma empresa", "Definição tradicional", "Valor não é o mesmo que benefício",
            "Exemplo: Amazon, que setor?", "Valores próprios λ1", "Exemplo: Amazon, que setor?",
        ]
    );
    assert_eq!(s.iter().map(|x| x.nivel).collect::<Vec<_>>(), [1, 2, 2, 3, 3, 3, 2, 3]);
    let ancoras: Vec<_> = s.iter().map(|x| x.ancora.as_str()).collect();
    assert_eq!(
        ancoras,
        [
            "aula-1-conceito-de-empresa", "resumo", "o-que-e-uma-empresa", "definicao-tradicional", "valor-nao-e-o-mesmo-que-beneficio",
            "exemplo-amazon-que-setor", "valores-proprios-1", "exemplo-amazon-que-setor-2",
        ]
    );
    assert_eq!(ancora("Ação & Reação — Ñandú"), "acao-reacao-nandu");
    assert_eq!(ancora("  --  "), "");
    assert_eq!(seccoes::lista("## $$ ##\r\n## C#\r\n## ##")[0].ancora, "seccao");
    assert_eq!(seccoes::lista("## C#")[0].titulo, "C#");
    let i = indice(&seccoes::lista("## Resumo\n### Definição tradicional [00:00]\n## Avisos"));
    assert_eq!(i, "- [Resumo](#resumo)\n  - [Definição tradicional](#definicao-tradicional)\n- [Avisos](#avisos)");
}

// ---------------------------------------------------------------------------
// As outras aulas da cadeira
// ---------------------------------------------------------------------------

const AULA_2: &str = "# Aula 2\n\n## Resumo\nIVA e IRPF.\n\n## Fiscalidad [27:26]\n![Slide 4](slides-pdf/pagina-04.jpg)\nEl IVA [35:41] lo paga el consumidor.\n";

fn aula(b: &Pasta, nome: &str, titulo: &str, d: u32, notas: Option<&str>) -> PathBuf {
    let p = b.caminho("Empresas").join(nome);
    escrever_aula(&p, titulo, dia(2026, 10, d));
    if let Some(n) = notas {
        escrever(&p.join("apontamentos.md"), n);
    }
    p
}

fn outras(b: &Pasta, pasta: &Path) -> Option<String> {
    let aberta = nucleo::aula::abrir(&Biblioteca::abrir(b.0.clone()), pasta).unwrap();
    outras_aulas(&aberta.aula, &aberta.cadeira)
}

#[test]
fn as_outras_aulas_vao_por_data_sem_tempos_nem_imagens_e_com_links_proprios() {
    let b = Pasta::nova();
    let esta = aula(&b, "2026-10-14_Aula 1", "Aula 1", 14, Some("# Aula 1"));
    assert_eq!(outras(&b, &esta), None);
    aula(&b, "2026-10-21_Aula 2", "Aula 2", 21, Some(AULA_2));
    aula(&b, "2026-10-07_Aula 0", "Aula 0", 7, Some("# Zero\n"));
    aula(&b, "2026-10-28_Aula 3", "Aula 3", 28, None);
    assert_eq!(
        outras(&b, &esta).unwrap(),
        "Outras aulas desta cadeira, por ordem (com os apontamentos completos):\n\n\
         <aula titulo=\"Aula 0\" data=\"7 de outubro de 2026\" anterior>\n<seccoes>\n- [Zero](#2026-10-07-aula-0/zero)\n</seccoes>\n<apontamentos>\n# Zero\n</apontamentos>\n</aula>\n\n\
         <aula titulo=\"Aula 2\" data=\"21 de outubro de 2026\" seguinte>\n<seccoes>\n- [Aula 2](#2026-10-21-aula-2/aula-2)\n  - [Resumo](#2026-10-21-aula-2/resumo)\n  - [Fiscalidad](#2026-10-21-aula-2/fiscalidad)\n</seccoes>\n\
         <apontamentos>\n# Aula 2\n\n## Resumo\nIVA e IRPF.\n\n## Fiscalidad\nEl IVA lo paga el consumidor.\n</apontamentos>\n</aula>"
    );
}

#[test]
fn passando_do_limite_as_afastadas_e_sem_ligacao_vao_so_com_o_resumo() {
    let b = Pasta::nova();
    let grande = |t: &str| format!("# {t}\n\n## Resumen\nEm duas palavras.\n\n## Resto [01:00]\n{}\n", "x".repeat(50_000));
    let esta = aula(&b, "2026-10-01_A", "A", 1, Some("# A"));
    aula(&b, "2026-10-02_B", "B", 2, Some(&grande("B")));
    let longe = aula(&b, "2026-10-20_Ç", "Ç", 20, Some(&grande("C")));
    let t = outras(&b, &esta).unwrap();
    assert!(t.starts_with("Outras aulas desta cadeira, por ordem (as ligadas a esta e as mais próximas com os apontamentos completos, as outras só com o resumo e os títulos):"));
    assert!(t.contains("titulo=\"B\" data=\"2 de outubro de 2026\" seguinte>\n<seccoes>\n- [B](#2026-10-02-b/b)\n  - [Resumen]"), "{}", &t[..400]);
    assert!(t.ends_with("<resumo>\n## Resumen\nEm duas palavras.\n## Resto\n</resumo>\n</aula>"));
    // A mais afastada passa à frente se o Mac a ligou a esta (com o nome na outra forma dos acentos, como no disco dele).
    escrever(&longe.join("ligacoes.json"), r#"{"ligacoes":[{"aula":"Empresas/2026-10-01_A","direcao":"anterior","conceitos":[],"explicacao":"x"}],"temas":[]}"#);
    assert!(outras(&b, &esta).unwrap().contains("<aula titulo=\"B\" data=\"2 de outubro de 2026\" seguinte>") && outras(&b, &esta).unwrap().ends_with("</apontamentos>\n</aula>"));
    fs::remove_file(longe.join("ligacoes.json")).unwrap();
    escrever(&esta.join("ligacoes.json"), "{\"ligacoes\":[{\"aula\":\"Empresas/2026-10-20_C\u{327}\"}]}");
    assert!(outras(&b, &esta).unwrap().ends_with("</apontamentos>\n</aula>"));
}

// ---------------------------------------------------------------------------
// Os ficheiros das perguntas do Mac
// ---------------------------------------------------------------------------

#[test]
fn os_ficheiros_das_ultimas_perguntas_vao_dos_mais_recentes_enquanto_couberem() {
    let p = Pasta::nova();
    escrever(&p.caminho("anexos-chat/velho.txt"), "velho");
    escrever(&p.caminho("anexos-chat/novo.txt"), "novo");
    fs::write(p.caminho("anexos-chat/grande.txt"), vec![b'x'; 9 * 1_048_576]).unwrap();
    fs::write(p.caminho("anexos-chat/outro.txt"), vec![b'x'; 2 * 1_048_576]).unwrap();
    let com = |n: usize, anexos: &[&str]| PerguntaAula { anexos: Some(anexos.iter().map(|s| s.to_string()).collect()), ..pergunta(n) };
    let antes = [com(1, &["velho.txt"]), com(2, &["grande.txt", "../fora.txt"]), com(3, &["outro.txt", "novo.txt"])];
    let escolhidos = anexos_anteriores(&p.0, &antes);
    // O que passa do limite fica de fora, e os mais pequenos que vêm depois ainda entram.
    assert!(!escolhidos.contains(&"grande.txt".to_string()) && escolhidos.contains(&"velho.txt".to_string()), "{escolhidos:?}");
    assert_eq!(escolhidos[..2], ["outro.txt", "novo.txt"]);
    // Os de antes das 8 últimas não contam.
    let muitas: Vec<_> = std::iter::once(com(0, &["velho.txt"])).chain((1..=8).map(pergunta)).collect();
    assert!(anexos_anteriores(&p.0, &muitas).is_empty());
}

// ---------------------------------------------------------------------------
// Guardar
// ---------------------------------------------------------------------------

fn perguntas_do_mac(p: &Path) -> PathBuf {
    let f = p.join(PERGUNTAS_JSON);
    escrever(
        &f,
        r#"[{"id": "0A1B2C3D-0000-4000-8000-0000000000AA", "pergunta": "p", "resposta": "r", "data": "2026-10-24T14:07:00Z", "anexos": ["a.pdf"], "novo": {"x": 1.50}},
           {"id": "0A1B2C3D-0000-4000-8000-0000000000BB", "pergunta": "q", "resposta": "s", "data": "2026-10-24T14:08:00Z"}]"#,
    );
    f
}

#[test]
fn uma_resposta_junta_se_as_anteriores_e_so_uma_vez() {
    let p = Pasta::nova();
    let f = perguntas_do_mac(&p.0);
    let nova = estudo::nova_pergunta("Nova?", "Sim.", Some(da_fala()));
    juntar_pergunta(&p.0, nova.clone()).unwrap();
    // Voltar a guardar a mesma resposta (não se soube se a primeira vez tinha corrido bem) não a repete.
    juntar_pergunta(&p.0, nova).unwrap();
    let lidas = ler_perguntas(&p.0).unwrap();
    assert_eq!(lidas.iter().map(|x| x.pergunta.as_str()).collect::<Vec<_>>(), ["p", "q", "Nova?"]);
    let texto = fs::read_to_string(&f).unwrap();
    assert!(texto.contains("a.pdf") && texto.contains("1.50"), "{texto}");
}

#[test]
fn com_o_ficheiro_em_falta_por_um_momento_as_anteriores_nao_se_perdem() {
    let p = Pasta::nova();
    let f = perguntas_do_mac(&p.0);
    let lidas = ler_perguntas(&p.0).unwrap();
    let do_mac = fs::read_to_string(&f).unwrap();
    let perguntas = || ler_perguntas(&p.0).unwrap().into_iter().map(|x| x.pergunta).collect::<Vec<_>>();
    // A nuvem tirou-o e volta a pô-lo durante a espera, já com outra: fica o que está no disco, e a nova.
    fs::remove_file(&f).unwrap();
    let voltou = |_| fs::write(&f, do_mac.replace("\"q\"", "\"mudada no Mac\"")).unwrap();
    juntar_pergunta_com(&p.0, pergunta(1), &lidas, &voltou).unwrap();
    assert_eq!(perguntas(), ["p", "mudada no Mac", "P1?"]);
    // Não voltou: ficam as que se tinham lido, com tudo o que traziam.
    fs::remove_file(&f).unwrap();
    juntar_pergunta_com(&p.0, pergunta(2), &lidas, &|_| {}).unwrap();
    assert_eq!(perguntas(), ["p", "q", "P2?"]);
    assert!(fs::read_to_string(&f).unwrap().contains("1.50"));
    // Nunca houve nenhuma: não se espera.
    fs::remove_file(&f).unwrap();
    juntar_pergunta_com(&p.0, pergunta(3), &[], &|_| panic!("não é preciso esperar")).unwrap();
    assert_eq!(perguntas(), ["P3?"]);
}

#[test]
fn um_pdf_chegado_do_mac_com_o_mesmo_numero_nao_se_substitui() {
    let (p, fora) = (Pasta::nova(), Pasta::nova());
    let a = p.caminho("Aula");
    escrever_aula(&a, "Aula 1", dia(2026, 10, 1));
    escrever(&fora.caminho("meu.pdf"), "%PDF-meu");
    let chega = |destino: &Path| {
        if destino.ends_with("slides-professor.pdf") {
            escrever(destino, "%PDF-do-mac");
            escrever(&a.join("slides-pdf-2/pagina-01.jpg"), "de um PDF antigo");
        }
    };
    let gravar_meta = |f: &Path, m: &AulaMeta| gravar(f, &Documento::novo(m.clone()));
    assert_eq!(materiais::juntar_pdf_entre(&fora.caminho("meu.pdf"), &a, &gravar_meta, &chega).unwrap(), 2);
    assert_eq!(fs::read_to_string(a.join("slides-professor.pdf")).unwrap(), "%PDF-do-mac");
    assert_eq!(fs::read_to_string(a.join("slides-professor-2.pdf")).unwrap(), "%PDF-meu");
    assert!(!a.join("slides-pdf-2").exists());
    assert_eq!(ler::<AulaMeta>(&a.join("aula.json")).unwrap().valor.nomes_pdfs.unwrap().get("slides-professor-2.pdf").map(String::as_str), Some("meu.pdf"));
}

#[test]
fn respostas_ao_mesmo_tempo_ficam_todas() {
    let p = Pasta::nova();
    std::thread::scope(|s| {
        for n in 0..12 {
            let pasta = &p.0;
            s.spawn(move || juntar_pergunta(pasta, pergunta(n)).unwrap());
        }
    });
    assert_eq!(ler_perguntas(&p.0).unwrap().len(), 12);
}

#[test]
fn apagar_uma_pergunta_deixa_as_outras_como_estavam() {
    let p = Pasta::nova();
    let f = perguntas_do_mac(&p.0);
    let ids: Vec<_> = ler_perguntas(&p.0).unwrap().iter().map(|x| x.id).collect();
    apagar_pergunta(&p.0, ids[1]).unwrap();
    let texto = fs::read_to_string(&f).unwrap();
    assert!(texto.contains("a.pdf") && texto.contains("1.50") && !texto.contains("\"q\""), "{texto}");
    // Já não estar lá não é um erro. Sem perguntas fica uma lista vazia: o ficheiro em falta podia ser a nuvem a trocá-lo.
    apagar_pergunta(&p.0, ids[1]).unwrap();
    apagar_pergunta(&p.0, ids[0]).unwrap();
    assert_eq!(fs::read_to_string(&f).unwrap(), "[]");
    fs::write(&f, "a meio de chegar").unwrap();
    assert!(apagar_pergunta(&p.0, ids[0]).is_err());
    assert_eq!(fs::read_to_string(&f).unwrap(), "a meio de chegar");
}

#[test]
fn os_exercicios_novos_guardam_os_anteriores() {
    let p = Pasta::nova();
    assert_eq!(ler_exercicios(&p.0).unwrap(), None);
    guardar_exercicios(&p.0, "# Um").unwrap();
    assert_eq!(nomes_na_pasta(&p.0), ["exercicios.md"]);
    guardar_exercicios(&p.0, "# Dois").unwrap();
    assert_eq!(ler_exercicios(&p.0).unwrap().as_deref(), Some("# Dois"));
    assert_eq!(fs::read_to_string(p.caminho("exercicios.anterior.md")).unwrap(), "# Um");
    // Guardar outra vez os mesmos não tira os anteriores de lá.
    guardar_exercicios(&p.0, "# Dois").unwrap();
    assert_eq!(fs::read_to_string(p.caminho("exercicios.anterior.md")).unwrap(), "# Um");
    // Se os que lá estão não se copiam, não se trocam.
    fs::remove_file(p.caminho("exercicios.anterior.md")).unwrap();
    fs::create_dir(p.caminho("exercicios.anterior.md")).unwrap();
    escrever(&p.caminho("exercicios.anterior.md/x"), "");
    assert!(guardar_exercicios(&p.0, "# Três").is_err());
    assert_eq!(ler_exercicios(&p.0).unwrap().as_deref(), Some("# Dois"));
}

// ---------------------------------------------------------------------------
// Materiais
// ---------------------------------------------------------------------------

#[test]
fn juntam_se_pdfs_e_materiais_de_uma_vez_e_lista_se_tudo_com_o_tamanho() {
    let (p, fora) = (Pasta::nova(), Pasta::nova());
    let a = p.caminho("Aula");
    escrever_aula(&a, "Aula 1", dia(2026, 10, 1));
    escrever(&fora.caminho("Tema 1.PDF"), "%PDF-1");
    escrever(&fora.caminho("dados.csv"), "a,b");
    escrever(&fora.caminho("programa.exe"), "MZ");
    let r = materiais::juntar_tudo(&[fora.caminho("dados.csv"), fora.caminho("Tema 1.PDF")], &a);
    assert_eq!((r.pdfs, r.outros, r.erro), (1, 1, None));
    // Os mesmos outra vez não entram.
    let r = materiais::juntar_tudo(&[fora.caminho("dados.csv"), fora.caminho("Tema 1.PDF")], &a);
    assert_eq!((r.pdfs, r.outros, r.erro), (0, 0, None));
    // O que não se sabe ler diz-se com a mensagem de sempre, e o que entrou antes fica.
    escrever(&fora.caminho("notas.txt"), "x");
    let r = materiais::juntar_tudo(&[fora.caminho("notas.txt"), fora.caminho("programa.exe")], &a);
    assert_eq!((r.pdfs, r.outros), (0, 1));
    assert!(r.erro.unwrap().to_string().starts_with("\"programa.exe\" não é um tipo de ficheiro que o Recap saiba ler."));

    let l = materiais::lista(&a).unwrap();
    let vistos: Vec<_> = l.iter().map(|m| (m.id.as_str(), m.nome.as_str(), m.bytes, m.pdf)).collect();
    assert_eq!(
        vistos,
        [("slides-professor.pdf", "Tema 1.PDF", 6, true), ("materiais/dados.csv", "dados.csv", 3, false), ("materiais/notas.txt", "notas.txt", 1, false)]
    );
    assert_eq!(l[0].caminho, a.join("slides-professor.pdf"));
    assert_eq!(materiais::achar(&a, "materiais/../aula.json").unwrap(), None);
    assert_eq!(materiais::achar(&a, "aula.json").unwrap(), None);
}

#[test]
fn remover_um_material_manda_o_para_o_lixo_e_se_falhar_nada_se_apaga() {
    let (p, fora) = (Pasta::nova(), Pasta::nova());
    let a = p.caminho("Aula");
    escrever_aula(&a, "Aula 1", dia(2026, 10, 1));
    escrever(&fora.caminho("Tema 1.pdf"), "%PDF-1");
    escrever(&fora.caminho("dados.csv"), "a,b");
    materiais::juntar_tudo(&[fora.caminho("dados.csv"), fora.caminho("Tema 1.pdf")], &a);
    escrever(&a.join("slides-pdf/pagina-01.jpg"), "jpeg");

    let nao_da = |_: &Path| Err("o disco não tem Reciclagem".to_string());
    for id in ["slides-professor.pdf", "materiais/dados.csv"] {
        let e = materiais::remover(&a, id, &nao_da).unwrap_err().to_string();
        assert!(e.contains("o disco não tem Reciclagem") && e.contains("Não se apagou nada"), "{e}");
    }
    // Dizer que sim sem o ter tirado também é falhar.
    assert!(materiais::remover(&a, "materiais/dados.csv", &|_| Ok(())).is_err());
    assert_eq!(materiais::lista(&a).unwrap().len(), 2);
    assert!(a.join("slides-pdf/pagina-01.jpg").exists());

    let lixo = RefCell::new(Vec::new());
    let deitar = |c: &Path| {
        lixo.borrow_mut().push(c.strip_prefix(&a).unwrap().to_string_lossy().replace('\\', "/"));
        fs::rename(c, fora.caminho(&format!("lixo-{}", lixo.borrow().len()))).map_err(|e| e.to_string())
    };
    materiais::remover(&a, "materiais/dados.csv", &deitar).unwrap();
    materiais::remover(&a, "slides-professor.pdf", &deitar).unwrap();
    assert_eq!(*lixo.borrow(), ["materiais/dados.csv", "slides-professor.pdf", "slides-pdf"]);
    assert!(materiais::lista(&a).unwrap().is_empty());
    let meta = ler::<AulaMeta>(&a.join("aula.json")).unwrap().valor;
    assert!(meta.nomes_pdfs.unwrap_or_default().is_empty());
    assert!(materiais::remover(&a, "materiais/dados.csv", &deitar).is_err());
    assert!(materiais::remover(&a, "aula.json", &deitar).is_err());
    assert!(a.join("aula.json").exists());
}
