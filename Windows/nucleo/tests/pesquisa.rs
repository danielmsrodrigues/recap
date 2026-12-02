//! A procura nas aulas: títulos, apontamentos e transcrições. Só usa pastas temporárias e aulas inventadas.

mod comum;

use comum::*;
use nucleo::*;
use std::fs;
use std::path::Path;

/// Uma aula com apontamentos e, se `fala` não for vazio, transcrição (um segmento por item, de 10 em 10 s).
fn aula_com(raiz: &Path, cadeira: &str, pasta: &str, titulo: &str, data: chrono::DateTime<chrono::Local>, md: &str, fala: &[&str]) {
    let dir = raiz.join(cadeira).join(pasta);
    escrever_aula(&dir, titulo, data);
    if !md.is_empty() {
        escrever(&dir.join("apontamentos.md"), md);
    }
    if !fala.is_empty() {
        let segmentos: Vec<_> = fala
            .iter()
            .enumerate()
            .map(|(i, t)| serde_json::json!({"inicio": i as f64 * 10.0, "fim": i as f64 * 10.0 + 9.0, "texto": t}))
            .collect();
        let t = serde_json::json!({"idioma":"es","modelo":"x","duracao":60,"criadaEm":"2026-09-01T10:00:00Z","segmentos":segmentos});
        escrever(&dir.join("transcricao.json"), &t.to_string());
    }
}

fn aulas(p: &Pasta) -> Vec<Aula> {
    Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap().into_iter().flat_map(|c| c.aulas).collect()
}

#[test]
fn procura_sem_maiusculas_nem_acentos() {
    let p = Pasta::nova();
    aula_com(&p.0, "Cálculo", "2026-09-01_A", "Tema 1", dia(2026, 9, 1), "# Tema\n\nA Função contínua.\nOutra linha.\nA FUNÇÃO derivada.\nSem nada.\n", &[]);

    let r = procurar(&aulas(&p), "funcao");

    assert_eq!(r.len(), 2);
    assert!(r.iter().all(|x| x.origem == Origem::Apontamentos && x.inicio.is_none()));
    assert_eq!(r[0].trecho, "A Função contínua.");
    assert_eq!(r[1].trecho, "A FUNÇÃO derivada.");
    // O contrário: com acento no termo, sem acento no texto.
    let q = Pasta::nova();
    aula_com(&q.0, "Cálculo", "2026-09-01_A", "Tema 1", dia(2026, 9, 1), "La funcion lineal\n", &[]);
    assert_eq!(procurar(&aulas(&q), "FUNCIÓN").len(), 1);
}

#[test]
fn todas_as_palavras_tem_de_estar_na_mesma_linha() {
    let p = Pasta::nova();
    aula_com(
        &p.0,
        "Cálculo",
        "2026-09-01_A",
        "Tema 1",
        dia(2026, 9, 1),
        "A função tem limite.\nA função\ntem derivada.\nO limite de uma sucessão.\n",
        &[],
    );
    let r = procurar(&aulas(&p), "  FUNCAO   limite ");
    assert_eq!(r.iter().map(|x| x.trecho.as_str()).collect::<Vec<_>>(), vec!["A função tem limite."]);
    assert!(procurar(&aulas(&p), "função sucessão").is_empty());
    assert!(procurar(&aulas(&p), "").is_empty());
    assert!(procurar(&aulas(&p), "   \t ").is_empty());
}

#[test]
fn a_ordem_das_palavras_e_das_origens() {
    let p = Pasta::nova();
    aula_com(&p.0, "Álgebra", "2026-09-01_A", "Tema 3 matrizes", dia(2026, 9, 1), "# Aula\nValores próprios das matrizes.\n", &["Hoy vemos las matrices.", "Calculamos las matrizes"]);
    aula_com(&p.0, "Álgebra", "2026-09-10_B", "Outra", dia(2026, 9, 10), "matrizes aqui\n", &[]);

    let r = procurar(&aulas(&p), "matrizes");

    // A aula mais recente primeiro; dentro da aula: título, apontamentos, transcrição.
    assert_eq!(r.len(), 4);
    assert!(r[0].aula.ends_with("2026-09-10_B"));
    assert_eq!(r[0].origem, Origem::Apontamentos);
    assert!(r[1].aula.ends_with("2026-09-01_A"));
    assert_eq!(r[1].origem, Origem::Titulo);
    assert_eq!(r[1].trecho, "Tema 3 matrizes");
    assert_eq!(r[2].origem, Origem::Apontamentos);
    assert_eq!(r[3].origem, Origem::Transcricao);
    assert_eq!(r[3].inicio, Some(10.0));
    assert_eq!(r[3].trecho, "Calculamos las matrizes");
}

#[test]
fn a_transcricao_traz_o_segundo_do_segmento() {
    let p = Pasta::nova();
    aula_com(&p.0, "Álgebra", "2026-09-01_A", "T", dia(2026, 9, 1), "", &["uno", "dos autovalores", "tres"]);
    let r = procurar(&aulas(&p), "AUTOVALORES");
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].origem, r[0].inicio), (Origem::Transcricao, Some(10.0)));
}

#[test]
fn no_maximo_4_por_aula() {
    let p = Pasta::nova();
    let md: String = (0..10).map(|i| format!("limite número {i}\n")).collect();
    aula_com(&p.0, "Cálculo", "2026-09-01_A", "Limite", dia(2026, 9, 1), &md, &["el limite uno", "el limite dos", "el limite tres"]);

    let r = procurar(&aulas(&p), "limite");

    assert_eq!(r.len(), 4);
    // O título conta, e depois os apontamentos pela ordem do ficheiro.
    assert_eq!(r[0].origem, Origem::Titulo);
    assert_eq!(r[1].trecho, "limite número 0");
    assert_eq!(r[3].trecho, "limite número 2");
}

#[test]
fn no_maximo_200_no_total() {
    let p = Pasta::nova();
    let md: String = (0..10).map(|i| format!("limite {i}\n")).collect();
    for n in 0..60 {
        aula_com(&p.0, "Cálculo", &format!("2026-09-01_A{n:02}"), &format!("A{n:02}"), dia(2026, 9, 1), &md, &[]);
    }
    let r = procurar(&aulas(&p), "limite");
    assert_eq!(r.len(), 200);
    // 60 aulas × 4 = 240 possíveis: a procura pára nos 200, ao fim de 50 aulas.
    let mut distintas: Vec<_> = r.iter().map(|x| x.aula.clone()).collect();
    distintas.dedup();
    assert_eq!(distintas.len(), 50);
}

#[test]
fn uma_aula_sem_ficheiros_ou_com_transcricao_estragada_nao_estraga_a_procura() {
    let p = Pasta::nova();
    aula_com(&p.0, "Cálculo", "2026-09-01_A", "A", dia(2026, 9, 1), "", &[]);
    escrever_aula(&p.caminho("Cálculo/2026-09-02_B"), "B", dia(2026, 9, 2));
    escrever(&p.caminho("Cálculo/2026-09-02_B/transcricao.json"), "{estragado");
    escrever_aula(&p.caminho("Cálculo/2026-09-03_C"), "C limite", dia(2026, 9, 3));
    fs::create_dir_all(p.caminho("Cálculo/2026-09-03_C/apontamentos.md")).unwrap(); // não se lê
    let r = procurar(&aulas(&p), "limite");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].origem, Origem::Titulo);
}

#[test]
fn o_cache_acompanha_a_data_de_modificacao() {
    let p = Pasta::nova();
    aula_com(&p.0, "Cálculo", "2026-09-01_A", "A", dia(2026, 9, 1), "limite primeiro\n", &[]);
    let lista = aulas(&p);
    assert_eq!(procurar(&lista, "limite").len(), 1);
    assert_eq!(procurar(&lista, "limite").len(), 1, "2.ª vez, do cache");
    assert!(procurar(&lista, "derivada").is_empty());

    // O ficheiro muda (e a hora de modificação também): a procura vê o novo.
    let md = p.caminho("Cálculo/2026-09-01_A/apontamentos.md");
    fs::write(&md, "derivada nova, mais comprida\nlimite segundo\nlimite terceiro\n").unwrap();
    let futuro = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    fs::File::options().write(true).open(&md).unwrap().set_modified(futuro).unwrap();
    assert_eq!(procurar(&lista, "limite").len(), 2);
    assert_eq!(procurar(&lista, "derivada").len(), 1);

    // O ficheiro desaparece: já não se encontra nada.
    fs::remove_file(&md).unwrap();
    assert!(procurar(&lista, "limite").is_empty());
}

#[test]
fn procurar_de_varias_threads_ao_mesmo_tempo() {
    let p = Pasta::nova();
    for n in 0..8 {
        aula_com(&p.0, "Cálculo", &format!("2026-09-0{}_A", n + 1), &format!("A{n}"), dia(2026, 9, n + 1), "limite aqui\nderivada ali\n", &["el limite"]);
    }
    let lista = aulas(&p);
    std::thread::scope(|s| {
        for i in 0..8 {
            let lista = &lista;
            s.spawn(move || {
                for _ in 0..20 {
                    let termo = if i % 2 == 0 { "limite" } else { "derivada" };
                    let n = procurar(lista, termo).len();
                    assert!(n == 16 || n == 8, "{n}");
                }
            });
        }
    });
}

#[test]
fn o_trecho_de_uma_linha_longa_corta_se_a_volta_da_palavra() {
    let p = Pasta::nova();
    let longa = format!("{}autovalor{}", "relleno ".repeat(30), " más".repeat(30));
    aula_com(&p.0, "Álgebra", "2026-09-01_A", "T", dia(2026, 9, 1), &longa, &[]);
    let r = procurar(&aulas(&p), "AUTOVALOR");
    assert_eq!(r.len(), 1);
    assert!(r[0].trecho.contains("autovalor"));
    assert!(r[0].trecho.starts_with('…') && r[0].trecho.ends_with('…'));
    assert!(r[0].trecho.chars().count() <= 142);
}

#[test]
fn o_markdown_limpa_se_no_trecho() {
    let p = Pasta::nova();
    aula_com(&p.0, "Álgebra", "2026-09-01_A", "T", dia(2026, 9, 1), "> **Definição — valor próprio.** $Av = \\lambda_{1} v$\n", &[]);
    let r = procurar(&aulas(&p), "valor");
    assert_eq!(r[0].trecho, "Definição — valor próprio. Av = λ1 v");
}

/// Um ficheiro que não se lê agora (a chegar da nuvem, em uso) não pode ficar "sem linhas" para sempre só
/// porque a data e o tamanho não mudaram quando passa a ler-se.
#[cfg(unix)]
#[test]
fn um_ficheiro_ilegivel_nao_fica_esquecido_quando_passa_a_ler_se() {
    let p = Pasta::nova();
    aula_com(&p.0, "Cálculo", "2026-09-01_A", "A", dia(2026, 9, 1), "limite nos apontamentos\n", &["el limite hablado"]);
    let lista = aulas(&p);
    let md = p.caminho("Cálculo/2026-09-01_A/apontamentos.md");
    let json = p.caminho("Cálculo/2026-09-01_A/transcricao.json");
    let (Some(g1), Some(g2)) = (SemAcesso::tirar(&md), SemAcesso::tirar(&json)) else { return };

    assert!(procurar(&lista, "limite").is_empty(), "sem acesso, nada a mostrar");
    assert!(procurar(&lista, "limite").is_empty());

    // Passa a ler-se, com a mesma data de modificação e o mesmo tamanho.
    g1.repor();
    g2.repor();
    let r = procurar(&lista, "limite");
    assert_eq!(r.iter().map(|x| x.origem).collect::<Vec<_>>(), vec![Origem::Apontamentos, Origem::Transcricao]);
}

/// Um ficheiro lido que não é JSON (ou vazio) é um resultado de verdade e pode ficar em cache.
#[test]
fn uma_transcricao_estragada_fica_em_cache_sem_resultados() {
    let p = Pasta::nova();
    aula_com(&p.0, "Cálculo", "2026-09-01_A", "A", dia(2026, 9, 1), "", &[]);
    escrever(&p.caminho("Cálculo/2026-09-01_A/transcricao.json"), "{estragado");
    let lista = aulas(&p);
    assert!(procurar(&lista, "limite").is_empty());
    assert!(procurar(&lista, "limite").is_empty());
}
