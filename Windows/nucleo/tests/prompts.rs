//! Os prompts: iguais aos da app do Mac (os testes leem os Swift do repositório) e com as línguas bem postas.

mod comum;

use comum::swift::{self, bloco_apos, entre, exigir, exigir_lista, literais, Literal};
use nucleo::lingua::*;
use nucleo::prompts::{aplicar, frase, FRASE_COM_CONTEXTO, FRASE_GENERICA, SISTEMA_EXERCICIOS, SISTEMA_EXPLICACOES, SISTEMA_NOTAS, SISTEMA_PERGUNTAS};
use nucleo::transcricao::IdiomaAula;

const ESTUDO: &str = "Apontamentos/Services/Estudo.swift";
const EXPLICACOES: &str = "Apontamentos/Services/ExplicacoesExtra.swift";
const LINGUA: &str = "Apontamentos/Services/LinguaApontamentos.swift";
const IDIOMA: &str = "Apontamentos/Services/IdiomaAula.swift";
const PROMPT_NOTAS: &str = "Apontamentos/Resources/prompt_sistema_default.md";

#[path = "../prompt_do_mac.rs"]
mod prompt_do_mac;

/// O git no Windows tira os textos do repositório com CRLF: o que vai para dentro do executável não pode mudar com isso.
#[test]
fn o_prompt_leva_as_quebras_de_linha_do_mac_venha_da_copia_ou_do_original() {
    let mac = swift::fonte(PROMPT_NOTAS);
    assert!(!SISTEMA_NOTAS.contains('\r'));
    let do_windows = mac.replace('\n', "\r\n");
    let p = comum::Pasta::nova();
    let nucleo = p.caminho("Windows/nucleo");
    std::fs::create_dir_all(&nucleo).unwrap();
    assert_eq!(prompt_do_mac::ler(&nucleo), None);
    comum::escrever(&p.caminho(PROMPT_NOTAS), &do_windows);
    assert!(prompt_do_mac::ler(&nucleo).as_deref() == Some(mac.as_str()), "do original");
    std::fs::remove_file(p.caminho(PROMPT_NOTAS)).unwrap();
    comum::escrever(&nucleo.join(prompt_do_mac::COPIA), &do_windows);
    assert!(prompt_do_mac::ler(&nucleo).as_deref() == Some(mac.as_str()), "da cópia");
}

fn comeca_por<'a>(lits: &'a [Literal], inicio: &str) -> &'a Literal {
    lits.iter()
        .find(|l| l.pecas[0].starts_with(inicio))
        .unwrap_or_else(|| panic!("não encontrei no Swift o texto que começa por «{inicio}»: foi apagado ou mudou?"))
}

// ---------------------------------------------------------------------------
// Iguais aos do Mac
// ---------------------------------------------------------------------------

#[test]
fn prompts_iguais_ao_swift() {
    let estudo = literais(&swift::fonte(ESTUDO));
    let comum = so_texto(comeca_por(&estudo, "## Língua e formato"));
    let marca = comeca_por(&estudo, "<!-- pdf -->").pecas[0].clone();
    let valor = |e: &str| match e {
        "comum" => Some(comum.clone()),
        "PerguntaAula.marcaPDF" => Some(marca.clone()),
        _ => None,
    };

    let casos: [(&str, &str, &str, &[Literal]); 2] = [
        ("Estudo.sistemaPerguntas", "Respondes às perguntas de um estudante", SISTEMA_PERGUNTAS, &estudo),
        ("Estudo.sistemaExercicios", "Crias exercícios de treino", SISTEMA_EXERCICIOS, &estudo),
    ];
    for (simbolo, inicio, rust, lits) in casos {
        let swift = comeca_por(lits, inicio).expandido(&valor);
        assert!(swift == rust, "{simbolo} mudou no Swift: {}. Muda também o prompt no Rust (prompts.rs).", swift::diferenca(rust, &swift));
    }

    let extra = literais(&swift::fonte(EXPLICACOES));
    let swift = comeca_por(&extra, "Revês apontamentos de uma aula universitária").expandido(&|_| None);
    assert!(
        swift == SISTEMA_EXPLICACOES,
        "ExplicacoesExtra.sistema mudou no Swift: {}. Muda também o prompt no Rust (prompts.rs).",
        swift::diferenca(SISTEMA_EXPLICACOES, &swift)
    );
}

fn so_texto(l: &Literal) -> String {
    assert!(l.exprs.is_empty(), "«{}» tem interpolações", l.pecas[0]);
    l.pecas[0].clone()
}

#[test]
fn o_prompt_dos_apontamentos_e_o_do_mac() {
    // O que o Rust leva é o ficheiro do Mac, mesmo que a cópia em `gerado/` esteja desatualizada.
    let mac = swift::fonte(PROMPT_NOTAS);
    assert!(
        SISTEMA_NOTAS == mac,
        "O prompt dos apontamentos que o Rust leva não é o do Mac ({}): corre `npm run partilhados` e compila outra vez.",
        swift::diferenca(SISTEMA_NOTAS, &mac)
    );
    assert!(SISTEMA_NOTAS.contains("{{regras_lingua}}") && SISTEMA_NOTAS.contains("{{seccao_glossario}}"));
}

#[test]
fn a_lingua_dos_apontamentos_e_igual_a_do_swift() {
    let fonte = swift::fonte(LINGUA);
    let textos = |lits: &[Literal]| -> Vec<String> { lits.iter().filter_map(|l| l.sem_interpolacoes().map(String::from)).collect() };
    let v = |a: &[&str]| -> Vec<String> { a.iter().map(|s| s.to_string()).collect() };

    // Os nomes e os códigos.
    let nomes = textos(&literais(&bloco_apos(&fonte, "var nome: String {")));
    exigir_lista("LinguaApontamentos.nome", &nomes, &LinguaApontamentos::TODAS.map(|l| l.nome().to_string()));
    let no_prompt = textos(&literais(&bloco_apos(&fonte, "var nomeNoPrompt: String {")));
    exigir_lista("LinguaApontamentos.nomeNoPrompt", &no_prompt, &LinguaApontamentos::TODAS.map(|l| l.nome_no_prompt().to_string()));
    let codigos = textos(&literais(&bloco_apos(&fonte, "var codigo: String {")));
    exigir_lista("LinguaApontamentos.codigo", &codigos, &v(&["pt", "es", "en"]));
    let brutos = textos(&literais(&entre(&fonte, "case ptPT = ", "\n")));
    exigir_lista("LinguaApontamentos (rawValue)", &brutos, &v(&["pt-PT", "pt-BR"]));

    // As regras de língua, pela ordem do Swift: PT-PT, PT-BR, espanhol, inglês.
    let regras: Vec<String> = textos(&literais(&bloco_apos(&fonte, "var regras: String {")))
        .into_iter()
        .filter(|t| t.chars().count() > 10)
        .collect();
    let mut rust = Vec::new();
    for r in [REGRAS_PTPT, REGRAS_PTBR, REGRAS_ES, REGRAS_EN] {
        rust.extend(r.iter().map(|s| s.to_string()));
    }
    exigir_lista("LinguaApontamentos.regras", &regras, &rust);

    // A tabela dos rótulos: os textos, pela ordem (os `nil` não são textos).
    let tabela = textos(&literais(&entre(&fonte, "private static let tabela", "/// O rótulo `pt`")));
    let mut rust = Vec::new();
    for (pt, br, es, en) in TABELA {
        rust.push(pt.to_string());
        rust.extend(br.map(String::from));
        rust.push(es.to_string());
        rust.push(en.to_string());
    }
    exigir_lista("RotulosApontamentos.tabela", &tabela, &rust);

    // A instrução dos rótulos.
    let instrucao = literais(&bloco_apos(&fonte, "static func instrucao(_ lingua: LinguaApontamentos) -> String? {"));
    exigir("RotulosApontamentos.instrucao (um par)", &instrucao, INSTRUCAO_PAR, &["$0.0", "$0.1"]);
    exigir("RotulosApontamentos.instrucao (o princípio)", &instrucao, INSTRUCAO_INICIO, &["lista"]);
    exigir("RotulosApontamentos.instrucao (o fim)", &instrucao, INSTRUCAO_FIM, &[]);
    exigir("RotulosApontamentos.instrucao (o separador)", &instrucao, INSTRUCAO_SEPARADOR, &[]);

    // As secções do glossário.
    let glossario = literais(&bloco_apos(&fonte, "func seccaoGlossario(aulas idioma: IdiomaAula) -> String {"));
    exigir("LinguaApontamentos.seccaoGlossario (logística)", &glossario, &[LOGISTICA], &[]);
    exigir(
        "LinguaApontamentos.seccaoGlossario (mesma língua)",
        &glossario,
        GLOSSARIO_IGUAL,
        &["r(\"Glossário\")", "r(\"Termo\")", "r(\"Significado\")", "logistica"],
    );
    exigir(
        "LinguaApontamentos.seccaoGlossario (tradução)",
        &glossario,
        GLOSSARIO_TRADUCAO,
        &[
            "r(\"Glossário\")",
            "de",
            "para",
            "r(\"Original\")",
            "para.prefix(1).uppercased() + para.dropFirst()",
            "r(\"Nota\")",
            "logistica",
        ],
    );

    // As línguas das aulas, que entram nos prompts pelo nome.
    let idioma = swift::fonte(IDIOMA);
    let nomes = textos(&literais(&bloco_apos(&idioma, "var nome: String {")));
    exigir_lista("IdiomaAula.nome", &nomes, &IdiomaAula::TODOS.map(|i| i.nome().to_string()));
}

// ---------------------------------------------------------------------------
// As línguas nos prompts (LinguaApontamentosTests)
// ---------------------------------------------------------------------------

fn com(texto: &str, lingua: LinguaApontamentos) -> String {
    aplicar(texto, IdiomaAula::Espanhol, "mestrado em Gestão", lingua)
}

#[test]
fn pt_pt_como_antes() {
    let p = com(SISTEMA_NOTAS, LinguaApontamentos::PtPT);
    assert!(!p.contains("{{"));
    assert!(p.contains("## Língua\n- Escreve tudo em português europeu (PT-PT), nunca em português do Brasil: \"ficheiro\""));
    assert!(p.contains("\n- Mantém em inglês os termos que se usam assim em português (\"overfitting\""));
    assert!(!p.contains("escrevem-se assim"));
    assert!(p.contains(
        "## Glossário (espanhol → português)\n| Original | Português | Nota |\n|---|---|---|\nOs termos técnicos da matéria que apareceram na aula (não os da logística, como \"época de exames\")."
    ));
    // Sem a língua dos apontamentos, como até aqui.
    assert_eq!(aplicar("{{regras_lingua}}", IdiomaAula::Espanhol, "", LinguaApontamentos::default()), LinguaApontamentos::PtPT.regras());
}

#[test]
fn apontamentos_em_ingles() {
    let p = com(SISTEMA_NOTAS, LinguaApontamentos::En);
    assert!(!p.contains("{{"));
    assert!(p.contains("- Escreve tudo em inglês, embora estas instruções estejam em português."));
    assert!(p.contains("\"Sobre a cadeira\" → \"About the course\""));
    assert!(p.contains("\"Resolução\" → \"Solution\""));
    assert!(!p.contains("ficheiro"));
    assert!(p.contains("## Glossary (Spanish → English)\n| Original | English | Note |"));
}

#[test]
fn glossario_sem_traducao_na_mesma_lingua() {
    assert!(LinguaApontamentos::PtPT.seccao_glossario(IdiomaAula::Portugues).starts_with("## Glossário\n| Termo | Significado |"));
    assert!(LinguaApontamentos::En.seccao_glossario(IdiomaAula::Ingles).starts_with("## Glossary\n| Term | Meaning |"));
    assert!(LinguaApontamentos::Es.seccao_glossario(IdiomaAula::Espanhol).starts_with("## Glosario\n| Término | Significado |"));
    assert!(LinguaApontamentos::PtPT.seccao_glossario(IdiomaAula::Ingles).starts_with("## Glossário (inglês → português)"));
    // Em espanhol, os nomes das línguas são espanhóis.
    assert!(LinguaApontamentos::Es.seccao_glossario(IdiomaAula::Ingles).starts_with("## Glosario (inglés → español)\n| Original | Español | Nota |"));
}

#[test]
fn pt_br_so_traduz_o_que_muda() {
    let p = com(SISTEMA_NOTAS, LinguaApontamentos::PtBR);
    assert!(p.contains("português do Brasil (PT-BR)"));
    assert!(p.contains("\"Sobre a cadeira\" → \"Sobre a disciplina\""));
    assert!(!p.contains("\"Resumo\" →"));
}

#[test]
fn prompts_do_estudo() {
    for sistema in [SISTEMA_PERGUNTAS, SISTEMA_EXERCICIOS] {
        assert!(!sistema.contains("PT-PT"));
        assert!(!sistema.contains("Português de Portugal"));
        let p = com(sistema, LinguaApontamentos::Es);
        assert!(!p.contains("{{"));
        assert!(p.contains("espanhol de Espanha"));
    }
    // As perguntas levam a marca do PDF e as regras comuns; os exercícios só as regras comuns.
    assert!(SISTEMA_PERGUNTAS.contains("começa a resposta exatamente com a linha `<!-- pdf -->`"));
    assert!(SISTEMA_EXERCICIOS.contains("## Língua e formato\n{{regras_lingua}}"));
    assert!(!SISTEMA_EXPLICACOES.contains("{{"));
}

#[test]
fn o_contexto_do_curso_entra_numa_frase() {
    assert_eq!(frase("mestrado em Gestão"), "As aulas são de mestrado em Gestão.");
    assert_eq!(frase("  mestrado em Gestão. \n"), "As aulas são de mestrado em Gestão.");
    assert_eq!(frase(""), "As aulas são de um curso universitário.");
    assert_eq!(frase(" . "), "As aulas são de um curso universitário.");
    let p = aplicar("{{contexto}} Em {{idioma}}, para {{lingua_apontamentos}}.", IdiomaAula::Italiano, "Física", LinguaApontamentos::PtBR);
    assert_eq!(p, "As aulas são de Física. Em italiano, para português do Brasil (PT-BR).");
}

#[test]
fn rotulos_e_titulos() {
    assert_eq!(Rotulos::rotulo("Aula", LinguaApontamentos::En), "Lecture");
    assert_eq!(Rotulos::rotulo("Não existe", LinguaApontamentos::En), "Não existe");
    assert_eq!(Rotulos::rotulo("Sobre a cadeira", LinguaApontamentos::PtBR), "Sobre a disciplina");
    assert_eq!(Rotulos::todas("Resumo"), vec!["Resumo", "Resumen", "Summary"]);
    assert_eq!(Rotulos::todas("Sobre a cadeira").len(), 4);
    assert_eq!(Rotulos::instrucao(LinguaApontamentos::PtPT), None);
    let en = Rotulos::instrucao(LinguaApontamentos::En).unwrap();
    assert!(en.starts_with("Os títulos e os rótulos que estas instruções indicam em português escrevem-se assim: \"Resumo\" → \"Summary\", "));
    assert!(en.ends_with(". Os outros (Teorema, Propriedade, Fácil/Médio/Difícil, as secções da ficha…) traduzem-se da mesma maneira."));
    assert_eq!(LinguaApontamentos::de_texto("pt-BR"), Some(LinguaApontamentos::PtBR));
    assert_eq!(LinguaApontamentos::de_texto("fr"), None);
}

#[test]
fn a_frase_do_curso_e_igual_a_do_swift() {
    let fonte = swift::fonte(IDIOMA);
    let lits = literais(&bloco_apos(&fonte, "static func frase(_ contexto: String) -> String {"));
    exigir("ContextoCurso.frase (sem contexto)", &lits, &[FRASE_GENERICA], &[]);
    exigir("ContextoCurso.frase (com contexto)", &lits, FRASE_COM_CONTEXTO, &["c"]);
    for marca in ["{{contexto}}", "{{idioma}}", "{{lingua_apontamentos}}", "{{regras_lingua}}", "{{seccao_glossario}}"] {
        let aplicar = literais(&bloco_apos(&fonte, "static func aplicar("));
        exigir("ContextoCurso.aplicar (marca)", &aplicar, &[marca], &[]);
    }
}
