//! A vigia da pasta das aulas: avisa do que muda fora da app e cala-se com o que ela própria escreve.

#[path = "../../nucleo/tests/comum/mod.rs"]
mod comum;

use comum::servicos_fingidos::ate;
use comum::*;
use recap_lib::vigia::{e_temporario, vigiar_a_serio, Ouvido, Proprias, Vigia};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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

/// O Mac avisa com o caminho verdadeiro (`/private/var/…`); no Windows esse leva um prefixo que a app não usa.
fn raiz_de(p: &Pasta) -> PathBuf {
    if cfg!(windows) { p.0.clone() } else { fs::canonicalize(&p.0).unwrap() }.join("Aulas")
}

fn contador() -> (Arc<AtomicUsize>, Box<dyn Fn() + Send>) {
    let n = Arc::new(AtomicUsize::new(0));
    let dele = n.clone();
    (n, Box::new(move || {
        dele.fetch_add(1, SeqCst);
    }))
}

#[test]
fn volta_a_vigiar_uma_pasta_que_saiu_e_voltou() {
    for mudar_de_nome in [false, true] {
        let p = Pasta::nova();
        let raiz = raiz_de(&p);
        fs::create_dir_all(raiz.join("Álgebra")).unwrap();
        let (n, mudou) = contador();
        let vigia = Vigia::nova(vigiar_a_serio(), Arc::default(), Box::new(|_| false), mudou);
        ate("ficar sob vigia", || vigia.vigiar(&raiz));
        std::thread::sleep(Duration::from_millis(1500));
        let antes = n.load(SeqCst);
        // Sair também é uma mudança: a página tem de saber.
        if mudar_de_nome {
            fs::rename(&raiz, p.caminho("Outra")).unwrap();
        } else {
            fs::remove_dir_all(&raiz).unwrap();
        }
        ate("avisar que saiu", || n.load(SeqCst) > antes);
        // No Windows a pasta só acaba de sair quando a vigia antiga a largar.
        ate("poder voltar a criá-la", || fs::create_dir_all(raiz.join("Cálculo")).is_ok());
        let saiu = n.load(SeqCst);
        ate("avisar que voltou", || n.load(SeqCst) > saiu);
        std::thread::sleep(Duration::from_millis(1500));
        let voltou = n.load(SeqCst);
        escrever(&raiz.join("Cálculo/aula/aula.json"), "{}");
        ate("ver o que muda na que voltou", || n.load(SeqCst) > voltou);
    }
}

#[test]
fn um_erro_de_leitura_da_a_vigia_por_perdida_e_volta_a_po_la() {
    let p = Pasta::nova();
    let raiz = raiz_de(&p);
    fs::create_dir_all(&raiz).unwrap();
    let ouvidos: Arc<Mutex<Vec<Ouvido>>> = Arc::default();
    let deles = ouvidos.clone();
    let (n, mudou) = contador();
    let armar = Box::new(move |_: &Path, o: Ouvido| {
        deles.lock().unwrap().push(o);
        Some(Box::new(()) as Box<dyn std::any::Any>)
    });
    let vigia = Vigia::nova(armar, Arc::default(), Box::new(|_| false), mudou);
    assert!(vigia.vigiar(&raiz));
    assert!(vigia.vigiar(&raiz));
    assert_eq!(ouvidos.lock().unwrap().len(), 1);
    let inicio = Instant::now();
    let primeiro = ouvidos.lock().unwrap()[0].clone();
    primeiro.receber(Err(notify::Error::generic("o disco saiu")));
    ate("avisar", || n.load(SeqCst) == 1);
    ate("voltar a vigiar", || ouvidos.lock().unwrap().len() == 2);
    // Com calma: uma pasta que falhe sempre não pode pôr a página a reler sem parar.
    assert!(inicio.elapsed() > Duration::from_secs(1));
    ate("avisar que voltou", || n.load(SeqCst) == 2);
    // O que ainda vier da vigia antiga não deita abaixo a nova.
    primeiro.receber(Err(notify::Error::generic("eco")));
    std::thread::sleep(Duration::from_millis(800));
    assert!(vigia.vigiar(&raiz));
    assert_eq!(ouvidos.lock().unwrap().len(), 2);
}

#[test]
fn uma_vigia_que_se_perde_sempre_nao_poe_a_pagina_a_reler_sem_parar() {
    let p = Pasta::nova();
    let raiz = raiz_de(&p);
    fs::create_dir_all(&raiz).unwrap();
    let (postas, contar) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (da_armar, avisos) = (postas.clone(), contar.clone());
    // Põe-se bem e falha logo a seguir, como numa partilha que não deixa vigiar.
    let armar = Box::new(move |_: &Path, o: Ouvido| {
        da_armar.fetch_add(1, SeqCst);
        std::thread::spawn(move || o.receber(Err(notify::Error::generic("não dá"))));
        Some(Box::new(()) as Box<dyn std::any::Any>)
    });
    let (mandar, pedidos) = std::sync::mpsc::channel();
    let vigia = Arc::new(Vigia::nova(armar, Arc::default(), Box::new(|_| false), Box::new(move || {
        avisos.fetch_add(1, SeqCst);
        let _ = mandar.send(());
    })));
    // A página relê a cada aviso, e reler pede a vigia outra vez.
    let (da_pagina, r) = (vigia.clone(), raiz.clone());
    std::thread::spawn(move || while pedidos.recv().is_ok() {
        da_pagina.vigiar(&r);
    });
    vigia.vigiar(&raiz);
    std::thread::sleep(Duration::from_secs(7));
    // Ao princípio, e daí a 4 s; o seguinte só daí a 8.
    assert!((1..=3).contains(&postas.load(SeqCst)), "{}", postas.load(SeqCst));
    assert!(contar.load(SeqCst) <= 5, "{}", contar.load(SeqCst));
    // O F5 é alguém a pedir: tenta-se já.
    let antes = postas.load(SeqCst);
    vigia.refazer();
    vigia.vigiar(&raiz);
    assert_eq!(postas.load(SeqCst), antes + 1);
}

#[test]
fn largar_a_vigia_acaba_com_a_thread_dela_e_com_o_que_vigiava() {
    let p = Pasta::nova();
    let viva = Arc::new(());
    let (da_armar, ouvidos) = (viva.clone(), Arc::new(Mutex::new(Vec::new())));
    let deles = ouvidos.clone();
    let armar = Box::new(move |_: &Path, o: Ouvido| {
        // Um ouvido que sobra do lado do sistema não a pode manter viva.
        deles.lock().unwrap().push(o);
        Some(Box::new(da_armar.clone()) as Box<dyn std::any::Any>)
    });
    let vigia = Vigia::nova(armar, Arc::default(), Box::new(|_| false), Box::new(|| {}));
    assert!(vigia.vigiar(&raiz_de(&p)));
    assert_eq!(Arc::strong_count(&viva), 3);
    drop(vigia);
    let limite = Instant::now() + Duration::from_secs(3);
    while Arc::strong_count(&viva) > 1 {
        assert!(Instant::now() < limite, "a thread da vigia não acabou");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn avisa_uma_vez_do_que_muda_por_fora() {
    let p = Pasta::nova();
    let raiz = raiz_de(&p);
    let n = Arc::new(AtomicUsize::new(0));
    let dela = n.clone();
    let vigia = Vigia::nova(vigiar_a_serio(), Arc::default(), Box::new(|c| c.to_string_lossy().contains("a-correr")), Box::new(move || {
        dela.fetch_add(1, SeqCst);
    }));
    // Sem pasta ainda não há o que vigiar; não é um erro para ninguém.
    assert!(!vigia.vigiar(&raiz));
    fs::create_dir_all(raiz.join("Álgebra/a-correr")).unwrap();
    // Da primeira vez o sistema pode levar mais do que o instante que se espera por ele.
    ate("ficar sob vigia", || vigia.vigiar(&raiz));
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
