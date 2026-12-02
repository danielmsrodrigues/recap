//! A vigia da pasta das aulas: avisa do que muda fora da app e cala-se com o que ela própria escreve.

#[path = "../../nucleo/tests/comum/mod.rs"]
mod comum;

use comum::servicos_fingidos::ate;
use comum::*;
use recap_lib::vigia::{e_temporario, Proprias, Vigia};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn os_ficheiros_temporarios_nao_contam() {
    let raiz = Path::new("/x/.oculta/Aulas");
    for t in [".aula.json.12-3.tmp", "~$exercicios.docx", "notas.md.tmp", ".DS_Store", "desktop.ini", "~WRL0001.tmp", "x.crdownload"] {
        assert!(e_temporario(raiz, &raiz.join("Álgebra/aula").join(t)), "{t}");
    }
    assert!(e_temporario(raiz, &raiz.join("Álgebra/.git/x.md")));
    for bom in ["Álgebra/aula/apontamentos.md", "Álgebra", "_recap/definicoes.json", "Álgebra/nova aula"] {
        assert!(!e_temporario(raiz, &raiz.join(bom)), "{bom}");
    }
}

#[test]
fn o_que_a_app_escreveu_reconhece_se_ate_alguem_lhe_mexer() {
    let p = Pasta::nova();
    let f = p.caminho("aula/aula.json");
    escrever(&f, "{}");
    let proprias = Proprias::default();
    assert!(!proprias.e_nossa(&f));
    proprias.registar(&p.caminho("aula"));
    assert!(proprias.e_nossa(&f) && proprias.e_nossa(&p.caminho("aula")));
    fs::write(&f, "{\"de\":\"fora\"}").unwrap();
    assert!(!proprias.e_nossa(&f));
    fs::remove_file(&f).unwrap();
    assert!(!proprias.e_nossa(&f));
    // Só a pasta: o que aparecer lá dentro não é nosso.
    proprias.registar_pasta(&p.0);
    escrever(&p.caminho("outra.md"), "x");
    assert!(proprias.e_nossa(&p.0) && !proprias.e_nossa(&p.caminho("outra.md")));
}

#[test]
fn avisa_uma_vez_do_que_muda_por_fora() {
    let p = Pasta::nova();
    let raiz = fs::canonicalize(&p.0).unwrap().join("Aulas");
    let n = Arc::new(AtomicUsize::new(0));
    let dela = n.clone();
    let vigia = Vigia::nova(Arc::default(), Box::new(|c| c.to_string_lossy().contains("a-correr")), Box::new(move || {
        dela.fetch_add(1, SeqCst);
    }));
    // Sem pasta ainda não há o que vigiar; não é um erro para ninguém.
    assert!(!vigia.vigiar(&raiz));
    fs::create_dir_all(raiz.join("Álgebra/a-correr")).unwrap();
    assert!(vigia.vigiar(&raiz));
    assert!(vigia.vigiar(&raiz));
    // O sistema ainda pode contar a criação das pastas: espera-se que se cale.
    std::thread::sleep(Duration::from_millis(1500));
    let antes = n.load(SeqCst);

    // O que se cala: temporários, a aula que a fila está a fazer e o que a app registou.
    escrever(&raiz.join("Álgebra/.x.tmp"), "x");
    escrever(&raiz.join("Álgebra/a-correr/transcricao.txt"), "x");
    escrever(&raiz.join("Álgebra/nossa.json"), "x");
    vigia.proprias().registar(&raiz.join("Álgebra/nossa.json"));
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(n.load(SeqCst), antes);

    for i in 0..5 {
        escrever(&raiz.join(format!("Álgebra/aula {i}/aula.json")), "{}");
    }
    ate("avisar", || n.load(SeqCst) > antes);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(n.load(SeqCst), antes + 1, "as mudanças juntas são um só aviso");
}
