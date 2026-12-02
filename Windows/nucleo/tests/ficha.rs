//! A secção "Sobre a cadeira": tirá-la dos apontamentos e guardá-la em `sobre-aula.md` (casos de `FichaCadeiraTests.swift`).

mod comum;

use comum::*;
use nucleo::ficha::{escrever_excerto, separar};
use std::fs;

#[test]
fn separa_a_seccao_ate_ao_titulo_seguinte() {
    let md = "# Aula 1 · Tema\n\n## Resumo\nTexto.\n\n## Sobre a cadeira\n**Avaliação**\n- Exame: 60 %\n### Datas\n- Exame a 01/02\n\n## Conceito [00:00]\nMatéria.";
    let (apontamentos, sobre) = separar(md);
    assert_eq!(sobre.as_deref(), Some("**Avaliação**\n- Exame: 60 %\n### Datas\n- Exame a 01/02"));
    assert_eq!(apontamentos, "# Aula 1 · Tema\n\n## Resumo\nTexto.\n\n## Conceito [00:00]\nMatéria.");
}

#[test]
fn seccao_no_fim_e_sem_seccao() {
    let (a, s) = separar("## Resumo\nX\n\n## Sobre a cadeira\n- Aviso\n");
    assert_eq!(s.as_deref(), Some("- Aviso"));
    assert_eq!(a, "## Resumo\nX\n");
    let sem_nada = "## Resumo\nX\n### Sobre a cadeira\nnão é a secção";
    assert_eq!(separar(sem_nada), (sem_nada.to_string(), None));
    // Um título dentro de um bloco de código não é a secção, nem a acaba.
    assert_eq!(separar("```\n## Sobre a cadeira\n```").1, None);
    assert_eq!(separar("## Sobre a cadeira\n```\n## x\n```\nfim\n## Y").1.as_deref(), Some("```\n## x\n```\nfim"));
    // Uma secção vazia sai dos apontamentos e não há excerto.
    assert_eq!(separar("a\n\n## Sobre a cadeira\n\n## B"), ("a\n\n## B".to_string(), None));
}

#[test]
fn reconhece_a_seccao_em_todas_as_linguas() {
    for t in ["Sobre a cadeira", "Sobre a disciplina", "Sobre la asignatura", "About the course", "SOBRE A CADEIRA (avisos)"] {
        assert_eq!(separar(&format!("## {t}\n- X")).1.as_deref(), Some("- X"), "{t}");
    }
}

#[test]
fn o_excerto_escreve_se_e_sem_seccao_apaga_se() {
    let p = Pasta::nova();
    escrever_excerto(Some("- X"), &p.0).unwrap();
    assert_eq!(fs::read_to_string(p.caminho("sobre-aula.md")).unwrap(), "- X");
    escrever_excerto(None, &p.0).unwrap();
    assert!(!p.caminho("sobre-aula.md").exists());
    escrever_excerto(None, &p.0).unwrap();
}
