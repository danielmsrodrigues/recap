//! Cursos, cadeiras e aulas lidos das pastas, como a app do Mac. Só usa pastas temporárias e aulas inventadas.

mod comum;

use chrono::{Local, Utc};
use comum::*;
use nucleo::biblioteca::alterar_cadeira;
use nucleo::*;
use std::fs;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

fn ids(cursos: &[Curso]) -> Vec<String> {
    cursos.iter().map(|c| c.id.clone()).collect()
}

fn nomes_de(cursos: &[Curso]) -> Vec<String> {
    cursos.iter().map(|c| c.nome.clone()).collect()
}

fn curso_novo(raiz: &Path, id: &str, curso_json: Option<&str>) -> std::path::PathBuf {
    let pasta = raiz.join("_recap").join("cursos").join(id);
    fs::create_dir_all(&pasta).unwrap();
    if let Some(j) = curso_json {
        escrever(&pasta.join("_recap").join("curso.json"), j);
    }
    pasta
}

// ---------------------------------------------------------------------------
// Cursos
// ---------------------------------------------------------------------------

#[test]
fn uma_pasta_de_hoje_e_um_curso_so_e_nao_escreve_nada() {
    let p = Pasta::nova();
    escrever_aula(&p.caminho("Cálculo/2026-09-01_Límites"), "Límites", dia(2026, 9, 1));
    let antes = nomes_na_pasta(&p.0);

    let cursos = Biblioteca::abrir(p.0.clone()).cursos().unwrap();

    assert_eq!(ids(&cursos), vec![""]);
    assert_eq!(cursos[0].nome, "O meu curso");
    assert_eq!(cursos[0].pasta, p.0);
    assert!(!cursos[0].concluido);
    assert_eq!(nomes_na_pasta(&p.0), antes, "ler não cria _recap nem nada");
}

#[test]
fn uma_pasta_vazia_ou_inexistente_tambem_e_um_curso() {
    let p = Pasta::nova();
    assert_eq!(ids(&Biblioteca::abrir(p.0.clone()).cursos().unwrap()), vec![""]);
    assert_eq!(ids(&Biblioteca::abrir(p.caminho("nao-existe")).cursos().unwrap()), vec![""]);
    assert!(!p.caminho("nao-existe").exists(), "abrir e ler não criam a pasta");
}

#[test]
fn cada_pasta_em_cursos_e_um_curso_e_o_recap_nao_conta() {
    let p = Pasta::nova();
    fs::create_dir_all(p.caminho("Cálculo")).unwrap();
    curso_novo(&p.0, "Fintech360", Some(r#"{"nome":"Fintech 360"}"#));
    // O curso.json pode ainda não ter chegado: continua a ser um curso, com o nome da pasta.
    curso_novo(&p.0, "Sem ficha", None);
    // O que não é pasta, ou está escondido, não é um curso.
    let cursos_dir = p.caminho("_recap/cursos");
    fs::write(cursos_dir.join("nota.txt"), "x").unwrap();
    fs::create_dir_all(cursos_dir.join(".escondida")).unwrap();

    let cursos = Biblioteca::abrir(p.0.clone()).cursos().unwrap();

    let mut v = ids(&cursos);
    v.sort();
    assert_eq!(v, vec!["", "Fintech360", "Sem ficha"]);
    let por_id = |id: &str| cursos.iter().find(|c| c.id == id).unwrap();
    assert_eq!(por_id("Fintech360").nome, "Fintech 360");
    assert_eq!(por_id("Sem ficha").nome, "Sem ficha");
    assert_eq!(por_id("").nome, "O meu curso");
    assert_eq!(por_id("Fintech360").pasta, cursos_dir.join("Fintech360"));
}

#[test]
fn a_raiz_sem_cadeiras_nem_nome_nao_e_curso() {
    let p = Pasta::nova();
    curso_novo(&p.0, "Fintech360", None);
    assert_eq!(ids(&Biblioteca::abrir(p.0.clone()).cursos().unwrap()), vec!["Fintech360"]);

    // Só o `_recap` não é uma cadeira.
    // Com nome, continua a ser um curso, mesmo sem cadeiras.
    escrever(&p.caminho("_recap/curso.json"), r#"{"nome":"Mestrado"}"#);
    let mut v = ids(&Biblioteca::abrir(p.0.clone()).cursos().unwrap());
    v.sort();
    assert_eq!(v, vec!["", "Fintech360"]);
}

#[test]
fn os_concluidos_ficam_no_fim_e_o_resto_por_nome() {
    let p = Pasta::nova();
    curso_novo(&p.0, "A", Some(r#"{"nome":"Antigo","estado":"concluido"}"#));
    curso_novo(&p.0, "B", Some(r#"{"nome":"Zebra"}"#));
    curso_novo(&p.0, "C", Some(r#"{"nome":"Curso 10"}"#));
    curso_novo(&p.0, "D", Some(r#"{"nome":"Curso 2"}"#));

    let cursos = Biblioteca::abrir(p.0.clone()).cursos().unwrap();

    assert_eq!(nomes_de(&cursos), vec!["Curso 2", "Curso 10", "Zebra", "Antigo"]);
    assert_eq!(cursos.iter().map(|c| c.concluido).collect::<Vec<_>>(), vec![false, false, false, true]);
}

#[test]
fn um_estado_desconhecido_nao_estraga_o_curso() {
    let p = Pasta::nova();
    curso_novo(&p.0, "Fintech360", Some(r#"{"nome":"Fintech","estado":"em-pausa","campoDoFuturo":1}"#));
    let c = &Biblioteca::abrir(p.0.clone()).cursos().unwrap()[0];
    assert_eq!(c.nome, "Fintech");
    assert!(!c.concluido);
    assert_eq!(c.meta.estado.as_deref(), Some("em-pausa"));
    assert_eq!(c.meta_por_ler, None);
}

#[test]
fn um_curso_json_ilegivel_nao_derruba_o_curso_mas_diz_se() {
    let p = Pasta::nova();
    curso_novo(&p.0, "Fintech360", Some("{isto não é json"));
    let c = &Biblioteca::abrir(p.0.clone()).cursos().unwrap()[0];
    assert_eq!(c.nome, "Fintech360");
    assert!(matches!(c.meta_por_ler, Some(ErroDisco::Json(_))), "{:?}", c.meta_por_ler);
}

#[test]
fn nome_vazio_no_curso_json_usa_o_da_pasta_e_o_nome_vem_em_nfc() {
    let p = Pasta::nova();
    curso_novo(&p.0, "Gestão", Some(r#"{"nome":"   "}"#));
    let c = &Biblioteca::abrir(p.0.clone()).cursos().unwrap()[0];
    assert_eq!(c.nome, "Gestão");
    assert_eq!(c.id, "Gestão".nfc().collect::<String>());
}

// ---------------------------------------------------------------------------
// Cadeiras e aulas
// ---------------------------------------------------------------------------

#[test]
fn o_recap_nunca_e_cadeira_e_pastas_sem_aula_json_sao_ignoradas() {
    let p = Pasta::nova();
    escrever_aula(&p.caminho("Cálculo/2026-09-01_Límites"), "Límites", dia(2026, 9, 1));
    fs::create_dir_all(p.caminho("Cálculo/rascunhos")).unwrap();
    escrever(&p.caminho("Cálculo/notas.txt"), "solto");
    escrever(&p.caminho("_recap/definicoes.json"), "{}");
    fs::create_dir_all(p.caminho(".escondida/2026-01-01_x")).unwrap();
    escrever(&p.caminho("solto.txt"), "x");

    let cadeiras = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap();

    assert_eq!(cadeiras.iter().map(|c| c.nome.as_str()).collect::<Vec<_>>(), vec!["Cálculo"]);
    assert_eq!(cadeiras[0].aulas.len(), 1);
    assert_eq!(cadeiras[0].aulas[0].meta.titulo, "Límites");
    assert_eq!(cadeiras[0].aulas[0].cadeira, "Cálculo");
    assert!(cadeiras[0].aulas_por_ler.is_empty(), "uma pasta sem aula.json não é uma aula por ler");
}

#[test]
fn uma_cadeira_sem_aulas_continua_a_ser_cadeira() {
    let p = Pasta::nova();
    fs::create_dir_all(p.caminho("Física")).unwrap();
    let c = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap();
    assert_eq!(c.len(), 1);
    assert!(c[0].aulas.is_empty());
}

#[test]
fn as_cadeiras_de_um_curso_novo_leem_se_de_la() {
    let p = Pasta::nova();
    let fintech = curso_novo(&p.0, "Fintech360", None);
    escrever_aula(&fintech.join("Pagamentos/2026-09-02_B"), "B", dia(2026, 9, 2));
    escrever_aula(&p.caminho("Cálculo/2026-09-01_A"), "A", dia(2026, 9, 1));
    let b = Biblioteca::abrir(p.0.clone());

    assert_eq!(b.cadeiras("Fintech360").unwrap().iter().map(|c| c.nome.as_str()).collect::<Vec<_>>(), vec!["Pagamentos"]);
    assert_eq!(b.cadeiras("").unwrap().iter().map(|c| c.nome.as_str()).collect::<Vec<_>>(), vec!["Cálculo"]);
    assert!(b.cadeiras("Não existe").unwrap().is_empty());
    assert!(b.cadeiras("../Cálculo").unwrap().is_empty(), "um id não sai da pasta dos cursos");
    assert!(b.cadeiras("Fintech360/..").unwrap().is_empty());
}

#[test]
fn as_cadeiras_ordenam_se_por_nome_com_numeros_e_acentos() {
    let p = Pasta::nova();
    for n in ["Cadeira 10", "Cadeira 2", "Zoologia", "Álgebra", "algoritmos"] {
        fs::create_dir_all(p.caminho(n)).unwrap();
    }
    let nomes: Vec<String> = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap().into_iter().map(|c| c.nome).collect();
    assert_eq!(nomes, vec!["Álgebra", "algoritmos", "Cadeira 2", "Cadeira 10", "Zoologia"]);
}

#[test]
fn as_aulas_vem_da_mais_recente_e_o_empate_desfaz_se_pela_criacao() {
    let p = Pasta::nova();
    let c = p.caminho("Cálculo");
    escrever_aula(&c.join("2026-09-01_A"), "A", dia(2026, 9, 1));
    escrever_aula(&c.join("2026-10-01_C"), "C", dia(2026, 10, 1));
    escrever_aula_criada(&c.join("2026-09-15_M1"), "M1", dia(2026, 9, 15), dia(2026, 9, 15));
    escrever_aula_criada(&c.join("2026-09-15_M2"), "M2", dia(2026, 9, 15), dia(2026, 9, 16));

    let titulos: Vec<String> = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap()[0].aulas.iter().map(|a| a.meta.titulo.clone()).collect();

    assert_eq!(titulos, vec!["C", "M2", "M1", "A"]);
}

#[test]
fn os_sinais_de_cada_aula_vem_dos_ficheiros() {
    let p = Pasta::nova();
    let c = p.caminho("Cálculo");
    let nada = c.join("2026-09-01_nada");
    let tudo = c.join("2026-09-02_tudo");
    escrever_aula(&nada, "nada", dia(2026, 9, 1));
    escrever_aula(&tudo, "tudo", dia(2026, 9, 2));
    escrever(&tudo.join("transcricao.json"), "{}");
    escrever(&tudo.join("apontamentos.md"), "# x");
    escrever(&tudo.join("slides.json"), "[]");
    escrever(&tudo.join("slides-professor.pdf"), "%PDF");

    let aulas = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap().remove(0).aulas;
    let a = |t: &str| aulas.iter().find(|a| a.meta.titulo == t).unwrap();

    assert!(!a("nada").tem_transcricao && !a("nada").tem_apontamentos && !a("nada").tem_slides && !a("nada").tem_pdfs);
    assert!(a("tudo").tem_transcricao && a("tudo").tem_apontamentos && a("tudo").tem_slides && a("tudo").tem_pdfs);
}

#[test]
fn tem_pdfs_so_com_os_pdfs_do_professor() {
    let p = Pasta::nova();
    let c = p.caminho("Cálculo");
    let casos: [(&str, &[&str], bool); 9] = [
        ("a", &["slides-professor.pdf"], true),
        ("b", &["slides-professor-2.pdf"], true),
        ("c", &["slides-professor-13.pdf"], true),
        ("d", &["apontamentos.pdf"], false),
        ("e", &["slides-professor-1.pdf", "slides-professor-02.pdf", "slides-professor-x.pdf", "slides-professor-.pdf"], false),
        ("f", &["slides-professor.pdf.bak", "meus-slides-professor.pdf"], false),
        ("g", &["slides.pdf", "livro.pdf"], false),
        ("h", &["apontamentos.pdf", "slides-professor-3.pdf"], true),
        ("i", &[], false),
    ];
    for (n, ficheiros, _) in casos {
        let pasta = c.join(format!("2026-09-01_{n}"));
        escrever_aula(&pasta, n, dia(2026, 9, 1));
        for f in ficheiros {
            escrever(&pasta.join(f), "%PDF");
        }
    }
    // Os materiais do professor não contam.
    let m = c.join("2026-09-01_m");
    escrever_aula(&m, "m", dia(2026, 9, 1));
    escrever(&m.join("materiais/slides-professor.pdf"), "%PDF");

    let aulas = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap().remove(0).aulas;
    for (n, _, esperado) in casos {
        let a = aulas.iter().find(|a| a.meta.titulo == n).unwrap();
        assert_eq!(a.tem_pdfs, esperado, "aula {n}");
    }
    assert!(!aulas.iter().find(|a| a.meta.titulo == "m").unwrap().tem_pdfs);
}

#[test]
fn tem_guia_so_com_o_programa_pdf_na_cadeira() {
    let p = Pasta::nova();
    escrever_aula(&p.caminho("Com/2026-09-01_a"), "a", dia(2026, 9, 1));
    escrever(&p.caminho("Com/programa.pdf"), "%PDF");
    escrever_aula(&p.caminho("Sem/2026-09-01_a"), "a", dia(2026, 9, 1));
    escrever(&p.caminho("Sem/2026-09-01_a/programa.pdf"), "%PDF"); // dentro de uma aula não é a guia
    escrever(&p.caminho("Sem/guia.pdf"), "%PDF");
    fs::create_dir_all(p.caminho("Pasta/programa.pdf")).unwrap(); // uma pasta com esse nome também não

    let cadeiras = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap();
    let guia = |n: &str| cadeiras.iter().find(|c| c.nome == n).unwrap().tem_guia;
    assert!(guia("Com"));
    assert!(!guia("Sem"));
    assert!(!guia("Pasta"));
}

#[test]
fn uma_aula_que_nao_se_le_nao_se_esquece_nem_se_toca() {
    let p = Pasta::nova();
    let c = p.caminho("Cálculo");
    escrever_aula(&c.join("2026-09-01_boa"), "boa", dia(2026, 9, 1));
    escrever(&c.join("2026-09-02_estragada/aula.json"), "{não é json");
    fs::create_dir_all(c.join("2026-09-03_bloqueada/aula.json")).unwrap(); // não se consegue ler (aqui, uma pasta)
    let antes = fs::read(c.join("2026-09-02_estragada/aula.json")).unwrap();

    let cadeira = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap().remove(0);

    assert_eq!(cadeira.aulas.len(), 1);
    assert_eq!(cadeira.aulas_por_ler.len(), 2);
    let mut por_ler = cadeira.aulas_por_ler.clone();
    por_ler.sort_by(|a, b| a.pasta.cmp(&b.pasta));
    assert_eq!(por_ler[0].pasta, c.join("2026-09-02_estragada"));
    assert!(matches!(por_ler[0].erro, ErroDisco::Json(_)), "{:?}", por_ler[0].erro);
    assert_eq!(por_ler[1].pasta, c.join("2026-09-03_bloqueada"));
    assert!(matches!(por_ler[1].erro, ErroDisco::PorLer(_)), "{:?}", por_ler[1].erro);
    assert_eq!(fs::read(c.join("2026-09-02_estragada/aula.json")).unwrap(), antes);
    assert_eq!(nomes_na_pasta(&c).len(), 3, "nada foi criado nem apagado");
}

#[test]
fn um_cadeira_json_ilegivel_diz_se_e_usa_o_por_defeito() {
    let p = Pasta::nova();
    escrever(&p.caminho("Cálculo/cadeira.json"), "{estragado");
    fs::create_dir_all(p.caminho("Física")).unwrap();
    escrever(&p.caminho("Química/cadeira.json"), r#"{"glossario":"autovalor"}"#);

    let cadeiras = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap();
    let c = |n: &str| cadeiras.iter().find(|c| c.nome == n).unwrap();

    assert!(matches!(c("Cálculo").meta_por_ler, Some(ErroDisco::Json(_))));
    assert_eq!(c("Cálculo").meta, CadeiraMeta::default());
    assert_eq!(c("Física").meta_por_ler, None);
    assert_eq!(c("Química").meta.glossario, "autovalor");
    assert_eq!(c("Química").meta_por_ler, None);
}

// ---------------------------------------------------------------------------
// Semestres
// ---------------------------------------------------------------------------

fn semestre_de(cadeiras: &[Cadeira], nome: &str) -> (i64, i64) {
    let s = &cadeiras.iter().find(|c| c.nome == nome).unwrap().semestre;
    (s.ano, s.numero)
}

fn tres_cadeiras(p: &Pasta) {
    escrever_aula(&p.caminho("A/2024-10-05_x"), "x", dia(2024, 10, 5)); // 1.º ano, 1.º semestre
    escrever_aula(&p.caminho("B/2025-03-10_x"), "x", dia(2025, 3, 10)); // 1.º ano, 2.º semestre
    escrever_aula(&p.caminho("C/2025-10-01_x"), "x", dia(2025, 10, 1)); // 2.º ano, 1.º semestre
    escrever_aula(&p.caminho("C/2026-01-20_y"), "y", dia(2026, 1, 20)); // a mais antiga é que conta
}

#[test]
fn o_semestre_deduz_se_da_aula_mais_antiga() {
    let p = Pasta::nova();
    tres_cadeiras(&p);
    let c = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap();
    assert_eq!(semestre_de(&c, "A"), (1, 1));
    assert_eq!(semestre_de(&c, "B"), (1, 2));
    assert_eq!(semestre_de(&c, "C"), (2, 1));
}

#[test]
fn a_organizacao_do_curso_muda_os_grupos() {
    let p = Pasta::nova();
    tres_cadeiras(&p);
    escrever(&p.caminho("_recap/definicoes.json"), r#"{"organizacao":"ano"}"#);
    let c = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap();
    assert_eq!((semestre_de(&c, "A"), semestre_de(&c, "B"), semestre_de(&c, "C")), ((1, 0), (1, 0), (2, 0)));

    escrever(&p.caminho("_recap/definicoes.json"), r#"{"organizacao":"nenhuma"}"#);
    let c = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap();
    assert_eq!(semestre_de(&c, "A"), (0, 0));
    assert_eq!(semestre_de(&c, "C"), (0, 0));
}

#[test]
fn os_periodos_do_ano_letivo_seguem_as_definicoes() {
    let p = Pasta::nova();
    // Calendário brasileiro: fevereiro e agosto.
    escrever(&p.caminho("_recap/definicoes.json"), r#"{"iniciosPeriodos":[2,8]}"#);
    escrever_aula(&p.caminho("A/2024-03-05_x"), "x", dia(2024, 3, 5));
    escrever_aula(&p.caminho("B/2024-09-05_x"), "x", dia(2024, 9, 5));
    escrever_aula(&p.caminho("C/2025-01-15_x"), "x", dia(2025, 1, 15)); // ainda é o 2.º período de 2024
    let c = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap();
    assert_eq!(semestre_de(&c, "A"), (1, 1));
    assert_eq!(semestre_de(&c, "B"), (1, 2));
    assert_eq!(semestre_de(&c, "C"), (1, 2));
}

#[test]
fn o_semestre_escolhido_a_mao_manda_e_so_ano_herda_o_periodo() {
    let p = Pasta::nova();
    escrever_aula(&p.caminho("A/2024-10-05_x"), "x", dia(2024, 10, 5));
    escrever(&p.caminho("A/cadeira.json"), r#"{"semestre":{"ano":3,"numero":2}}"#);
    escrever_aula(&p.caminho("B/2025-03-10_x"), "x", dia(2025, 3, 10));
    escrever(&p.caminho("B/cadeira.json"), r#"{"semestre":{"ano":2,"numero":0}}"#);
    let c = Biblioteca::abrir(p.0.clone()).cadeiras("").unwrap();
    assert_eq!(semestre_de(&c, "A"), (3, 2));
    assert_eq!(semestre_de(&c, "B"), (2, 2), "só o ano: o período vem das datas");
}

#[test]
fn uma_cadeira_sem_aulas_fica_no_semestre_de_hoje() {
    let p = Pasta::nova();
    fs::create_dir_all(p.caminho("Nova")).unwrap();
    let b = Biblioteca::abrir(p.0.clone());
    let hoje = dia(2027, 2, 10);
    let c = b.cadeiras_em("", hoje).unwrap();
    // Sozinha, é o 1.º ano; fevereiro cai no 2.º semestre.
    assert_eq!(semestre_de(&c, "Nova"), (1, 2));
}

// ---------------------------------------------------------------------------
// Criar
// ---------------------------------------------------------------------------

#[test]
fn criar_aula_sem_video_e_uma_aula_direta() {
    let p = Pasta::nova();
    let b = Biblioteca::abrir(p.0.clone());
    let pasta = b.criar_aula("", "Cálculo", "Límites: parte 1/2", dia(2026, 9, 1), None).unwrap();

    assert_eq!(pasta, p.caminho("Cálculo").join("2026-09-01_Límites- parte 1-2"));
    let meta = ler::<AulaMeta>(&pasta.join("aula.json")).unwrap().valor;
    assert_eq!(meta.titulo, "Límites: parte 1/2");
    assert_eq!(meta.origem.as_deref(), Some("direto"));
    assert!(meta.video.is_none() && !meta.revista && meta.geracoes.is_empty());
    assert_eq!(meta.data, dia(2026, 9, 1).with_timezone(&Utc));
    // A cadeira nasce com o seu cadeira.json, e o `_recap` não é criado.
    assert_eq!(ler::<CadeiraMeta>(&p.caminho("Cálculo/cadeira.json")).unwrap().valor, CadeiraMeta::default());
    assert_eq!(nomes_na_pasta(&p.0), vec!["Cálculo"]);
    // E lê-se de volta.
    let cadeiras = b.cadeiras("").unwrap();
    assert_eq!(cadeiras[0].aulas[0].pasta, pasta);
}

#[test]
fn criar_aula_com_video_guarda_a_referencia_e_nao_diz_direto() {
    let p = Pasta::nova();
    let video = p.caminho("gravacao.mp4");
    escrever(&video, "x");
    let b = Biblioteca::abrir(p.0.clone());
    let pasta = b.criar_aula("", "Cálculo", "A", dia(2026, 9, 1), Some(&video)).unwrap();
    let meta = ler::<AulaMeta>(&pasta.join("aula.json")).unwrap().valor;
    assert_eq!(meta.video.unwrap().caminho, video.to_string_lossy());
    assert_eq!(meta.origem, None);
}

#[test]
fn criar_aula_no_mesmo_dia_com_o_mesmo_titulo_junta_um_numero() {
    let p = Pasta::nova();
    let b = Biblioteca::abrir(p.0.clone());
    let a = b.criar_aula("", "Cálculo", "Tema", dia(2026, 9, 1), None).unwrap();
    let c = b.criar_aula("", "Cálculo", "Tema", dia(2026, 9, 1), None).unwrap();
    let d = b.criar_aula("", "Cálculo", "Tema", dia(2026, 9, 1), None).unwrap();
    assert_eq!(a.file_name().unwrap(), "2026-09-01_Tema");
    assert_eq!(c.file_name().unwrap(), "2026-09-01_Tema (2)");
    assert_eq!(d.file_name().unwrap(), "2026-09-01_Tema (3)");
}

#[test]
fn criar_aula_numa_cadeira_com_nome_em_nfd_reusa_a_pasta() {
    let p = Pasta::nova();
    let nfd: String = "Cálculo".nfd().collect();
    let nfc: String = "Cálculo".nfc().collect();
    assert_ne!(nfd, nfc);
    fs::create_dir_all(p.caminho(&nfd)).unwrap();
    escrever(&p.caminho(&nfd).join("cadeira.json"), r#"{"glossario":"limite"}"#);

    let b = Biblioteca::abrir(p.0.clone());
    let pasta = b.criar_aula("", &nfc, "Límites", dia(2026, 9, 1), None).unwrap();

    let nomes = nomes_na_pasta(&p.0);
    assert_eq!(nomes.len(), 1, "{nomes:?}: uma só pasta de cadeira");
    assert_eq!(nomes[0], nfd, "o nome em disco fica como estava");
    assert_eq!(pasta.parent().unwrap().file_name().unwrap().to_string_lossy(), nfd);
    // O cadeira.json que lá estava não foi tocado e a cadeira aparece em NFC.
    assert_eq!(ler::<CadeiraMeta>(&p.caminho(&nfd).join("cadeira.json")).unwrap().valor.glossario, "limite");
    let cadeiras = b.cadeiras("").unwrap();
    assert_eq!(cadeiras.len(), 1);
    assert_eq!(cadeiras[0].nome, nfc);
    assert_eq!(cadeiras[0].aulas[0].cadeira, nfc);
    assert_eq!(cadeiras[0].pasta.file_name().unwrap().to_string_lossy(), nfd);
}

#[test]
fn criar_aula_com_titulo_em_nfd_numa_pasta_em_nfd_tambem_junta_o_numero() {
    let p = Pasta::nova();
    let nfd: String = "Límites".nfd().collect();
    let nfc: String = "Límites".nfc().collect();
    fs::create_dir_all(p.caminho("Cálculo").join(format!("2026-09-01_{nfd}"))).unwrap();
    let b = Biblioteca::abrir(p.0.clone());
    let pasta = b.criar_aula("", "Cálculo", &nfc, dia(2026, 9, 1), None).unwrap();
    assert_eq!(pasta.file_name().unwrap().to_string_lossy(), format!("2026-09-01_{nfc} (2)"));
}

#[test]
fn criar_aula_num_curso_que_nao_existe_recusa_e_nao_cria_nada() {
    let p = Pasta::nova();
    let b = Biblioteca::abrir(p.0.clone());
    assert!(b.criar_aula("Fantasma", "Cálculo", "A", dia(2026, 9, 1), None).is_err());
    assert!(b.criar_cadeira("Fantasma", "Cálculo").is_err());
    assert!(b.criar_cadeira("../fora", "Cálculo").is_err());
    assert!(nomes_na_pasta(&p.0).is_empty());
}

#[test]
fn criar_aula_num_curso_novo_fica_la_dentro() {
    let p = Pasta::nova();
    let fintech = curso_novo(&p.0, "Fintech360", None);
    let b = Biblioteca::abrir(p.0.clone());
    let pasta = b.criar_aula("Fintech360", "Pagamentos", "A", dia(2026, 9, 1), None).unwrap();
    assert!(pasta.starts_with(fintech.join("Pagamentos")));
    assert_eq!(b.cadeiras("Fintech360").unwrap()[0].aulas.len(), 1);
    assert!(b.cadeiras("").unwrap().is_empty());
}

/// A pasta cabe no tamanho máximo de um caminho, o `cadeira.json` já não: a pasta acabada de criar não pode ficar, senão
/// aparecia uma cadeira vazia, e insistir já não lhe punha a língua.
#[cfg(target_os = "macos")]
#[test]
fn se_o_cadeira_json_nao_se_grava_a_pasta_nova_nao_fica() {
    let p = Pasta::nova();
    let mut funda = p.caminho("Aulas");
    while funda.as_os_str().len() < 880 {
        funda = funda.join("x".repeat(100));
    }
    funda = funda.join("y".repeat(1000 - funda.as_os_str().len() - 1));
    fs::create_dir_all(&funda).unwrap();
    let b = Biblioteca::abrir(funda.clone());
    assert!(b.criar_cadeira("", "Cálculo").is_err());
    assert!(nomes_na_pasta(&funda).is_empty(), "{:?}", nomes_na_pasta(&funda));
    // Uma que já lá estava, mesmo vazia, não é nossa para apagar.
    fs::create_dir(funda.join("Cálculo")).unwrap();
    b.criar_cadeira("", "Cálculo").unwrap();
    assert_eq!(nomes_na_pasta(&funda).len(), 1);
}

#[test]
fn criar_cadeira_e_idempotente_e_nao_estraga_a_que_existe() {
    let p = Pasta::nova();
    escrever(&p.caminho("Cálculo/cadeira.json"), r#"{"glossario":"limite","futuro":true}"#);
    let antes = fs::read(p.caminho("Cálculo/cadeira.json")).unwrap();
    let b = Biblioteca::abrir(p.0.clone());

    let a = b.criar_cadeira("", "Cálculo").unwrap();
    assert_eq!(a, p.caminho("Cálculo"));
    assert_eq!(fs::read(p.caminho("Cálculo/cadeira.json")).unwrap(), antes);

    let nova = b.criar_cadeira("", "Física: 1/2").unwrap();
    assert_eq!(nova, p.caminho("Física- 1-2"));
    assert!(nova.join("cadeira.json").is_file());
    assert_eq!(b.criar_cadeira("", "Física: 1/2").unwrap(), nova);
}

// ---------------------------------------------------------------------------
// Rever e numerar
// ---------------------------------------------------------------------------

#[test]
fn marcar_revista_so_muda_esse_campo() {
    let p = Pasta::nova();
    let pasta = p.caminho("Cálculo/2026-09-01_A");
    escrever(
        &pasta.join("aula.json"),
        r#"{"titulo":"A","data":"2026-09-01T10:00:00Z","criadaEm":"2026-09-01T10:00:00Z","geracoes":[],"revista":false,"campoDoFuturo":{"x":[1,2]}}"#,
    );
    let b = Biblioteca::abrir(p.0.clone());

    b.marcar_revista(&pasta, true).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&fs::read(pasta.join("aula.json")).unwrap()).unwrap();
    assert_eq!(v["revista"], true);
    assert_eq!(v["campoDoFuturo"]["x"][1], 2);
    assert_eq!(v["titulo"], "A");
    assert!(b.cadeiras("").unwrap()[0].aulas[0].meta.revista);

    b.marcar_revista(&pasta, false).unwrap();
    assert!(!b.cadeiras("").unwrap()[0].aulas[0].meta.revista);
}

#[test]
fn marcar_revista_numa_aula_ilegivel_falha_sem_tocar() {
    let p = Pasta::nova();
    let pasta = p.caminho("Cálculo/2026-09-01_A");
    escrever(&pasta.join("aula.json"), "{estragado");
    let b = Biblioteca::abrir(p.0.clone());
    assert!(matches!(b.marcar_revista(&pasta, true), Err(ErroDisco::Json(_))));
    assert_eq!(fs::read_to_string(pasta.join("aula.json")).unwrap(), "{estragado");
    assert!(matches!(b.marcar_revista(&p.caminho("Cálculo/2026-09-02_nao"), true), Err(ErroDisco::NaoExiste)));
    assert!(!p.caminho("Cálculo/2026-09-02_nao").exists());
}

#[test]
fn o_numero_da_aula_conta_as_anteriores_na_cadeira() {
    let p = Pasta::nova();
    let c = p.caminho("Cálculo");
    escrever_aula(&c.join("2026-09-01_A"), "A", dia(2026, 9, 1));
    escrever_aula_criada(&c.join("2026-09-08_B"), "B", dia(2026, 9, 8), dia(2026, 9, 8));
    escrever_aula(&c.join("2026-09-15_C"), "C", dia(2026, 9, 15));
    escrever_aula(&p.caminho("Física/2026-08-01_Z"), "Z", dia(2026, 8, 1)); // outra cadeira não conta
    escrever_aula_criada(&c.join("2026-09-08_B2"), "B2", dia(2026, 9, 8), dia(2026, 9, 9));
    let b = Biblioteca::abrir(p.0.clone());

    assert_eq!(b.numero_da_aula(&c.join("2026-09-01_A")).unwrap(), 1);
    assert_eq!(b.numero_da_aula(&c.join("2026-09-08_B")).unwrap(), 2);
    assert_eq!(b.numero_da_aula(&c.join("2026-09-08_B2")).unwrap(), 3, "mesma data: pela criação");
    assert_eq!(b.numero_da_aula(&c.join("2026-09-15_C")).unwrap(), 4);
    assert_eq!(b.numero_da_aula(&p.caminho("Física/2026-08-01_Z")).unwrap(), 1);
    // Uma pasta que não é aula não tem número: conta como a primeira.
    assert_eq!(b.numero_da_aula(&c.join("nao-e-aula")).unwrap(), 1);
}

// ---------------------------------------------------------------------------
// Preferências
// ---------------------------------------------------------------------------

#[test]
fn sem_definicoes_json_valem_as_por_defeito() {
    let p = Pasta::nova();
    let r = Biblioteca::abrir(p.0.clone()).preferencias("");
    assert_eq!(r.por_ler, None);
    assert_eq!(r.definicoes, DefinicoesPartilhadas::por_defeito());
}

#[test]
fn as_preferencias_lem_se_do_curso_certo() {
    let p = Pasta::nova();
    escrever(&p.caminho("_recap/definicoes.json"), r#"{"idiomaAulas":"pt","contextoCurso":"raiz"}"#);
    let fintech = curso_novo(&p.0, "Fintech360", None);
    escrever(&fintech.join("_recap/definicoes.json"), r#"{"idiomaAulas":"en","duracaoCurso":0,"iniciosPeriodos":[13],"organizacao":"outra"}"#);
    let b = Biblioteca::abrir(p.0.clone());

    let raiz = b.preferencias("");
    assert_eq!((raiz.definicoes.idioma_aulas.as_str(), raiz.definicoes.contexto_curso.as_str()), ("pt", "raiz"));
    assert_eq!(raiz.por_ler, None);

    let f = b.preferencias("Fintech360");
    assert_eq!(f.definicoes.idioma_aulas, "en");
    assert_eq!(f.por_ler, None);
    // Como o Swift: valores que não valem lêem-se como os de recurso.
    assert_eq!(f.organizacao(), OrganizacaoCurso::AnoESemestre);
    assert_eq!(f.inicios(), vec![9, 2]);
    assert_eq!(f.duracao(), 1);
}

#[test]
fn definicoes_ilegiveis_dizem_por_ler_em_vez_de_devolver_o_por_defeito_calado() {
    let p = Pasta::nova();
    escrever(&p.caminho("_recap/definicoes.json"), "{estragado");
    let r = Biblioteca::abrir(p.0.clone()).preferencias("");
    assert!(matches!(r.por_ler, Some(ErroDisco::Json(_))), "{:?}", r.por_ler);
    assert_eq!(r.definicoes, DefinicoesPartilhadas::por_defeito());
    assert_eq!(fs::read_to_string(p.caminho("_recap/definicoes.json")).unwrap(), "{estragado");

    let q = Pasta::nova();
    fs::create_dir_all(q.caminho("_recap/definicoes.json")).unwrap(); // existe mas não se lê
    let r = Biblioteca::abrir(q.0.clone()).preferencias("");
    assert!(matches!(r.por_ler, Some(ErroDisco::PorLer(_))), "{:?}", r.por_ler);
}

// ---------------------------------------------------------------------------
// Acentos em NFD e caminhos longos
// ---------------------------------------------------------------------------

#[test]
fn nfd_e_longo() {
    let p = Pasta::nova();
    // Um caminho de mais de 300 caracteres, em componentes de 100.
    let mut raiz = p.0.clone();
    for i in 0..3 {
        raiz = raiz.join(format!("{i}{}", "x".repeat(99)));
    }
    let nfd: String = "Cálculo".nfd().collect();
    let cadeira = raiz.join(&nfd);
    let aula = cadeira.join("2026-09-01_Límites");
    fs::create_dir_all(&aula).unwrap();
    assert!(aula.to_string_lossy().chars().count() > 300);
    let meta = AulaMeta::nova("Límites", dia(2026, 9, 1).with_timezone(&Utc), None);
    gravar(&aula.join("aula.json"), &Documento::novo(meta)).unwrap();
    escrever(&aula.join("apontamentos.md"), "# Límites");

    let b = Biblioteca::abrir(raiz.clone());
    let cadeiras = b.cadeiras("").unwrap();
    assert_eq!(cadeiras.len(), 1);
    assert_eq!(cadeiras[0].nome, "Cálculo".nfc().collect::<String>());
    assert_eq!(cadeiras[0].aulas.len(), 1);
    assert!(cadeiras[0].aulas[0].tem_apontamentos);

    b.marcar_revista(&aula, true).unwrap();
    assert!(b.cadeiras("").unwrap()[0].aulas[0].meta.revista);
    let nova = b.criar_aula("", "Cálculo", "Derivadas", dia(2026, 9, 2), None).unwrap();
    assert!(nova.starts_with(&cadeira), "reusa a pasta em NFD: {nova:?}");
    assert_eq!(b.cadeiras("").unwrap()[0].aulas.len(), 2);
    assert_eq!(b.numero_da_aula(&nova).unwrap(), 2);
}

#[test]
fn a_hora_local_decide_o_dia_da_pasta() {
    // 23:30 locais de 1 de setembro dão a pasta de 1 de setembro, qualquer que seja o fuso.
    use chrono::TimeZone;
    let p = Pasta::nova();
    let tarde = Local.with_ymd_and_hms(2026, 9, 1, 23, 30, 0).unwrap();
    let pasta = Biblioteca::abrir(p.0.clone()).criar_aula("", "Cálculo", "A", tarde, None).unwrap();
    assert_eq!(pasta.file_name().unwrap(), "2026-09-01_A");
}

// ---------------------------------------------------------------------------
// Pastas que não se listam
// ---------------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn uma_pasta_das_aulas_que_nao_se_lista_nao_parece_uma_biblioteca_vazia() {
    let p = Pasta::nova();
    escrever_aula(&p.caminho("Cálculo/2026-09-01_A"), "A", dia(2026, 9, 1));
    let Some(_g) = SemAcesso::tirar(&p.0) else { return };
    let b = Biblioteca::abrir(p.0.clone());
    assert!(matches!(b.cursos(), Err(ErroDisco::PorLer(_))));
    assert!(matches!(b.cadeiras(""), Err(ErroDisco::PorLer(_))));
    // E não se cria nada por "não haver nada".
    assert!(matches!(b.criar_cadeira("", "Física"), Err(ErroDisco::PorLer(_))));
    assert!(matches!(b.criar_aula("", "Cálculo", "B", dia(2026, 9, 2), None), Err(ErroDisco::PorLer(_))));
}

#[cfg(unix)]
#[test]
fn a_pasta_dos_cursos_que_nao_se_lista_e_um_erro() {
    let p = Pasta::nova();
    escrever_aula(&p.caminho("Cálculo/2026-09-01_A"), "A", dia(2026, 9, 1));
    let cursos = curso_novo(&p.0, "Fintech360", None).parent().unwrap().to_path_buf();
    let Some(_g) = SemAcesso::tirar(&cursos) else { return };
    let b = Biblioteca::abrir(p.0.clone());
    assert!(matches!(b.cursos(), Err(ErroDisco::PorLer(_))));
    assert!(matches!(b.cadeiras("Fintech360"), Err(ErroDisco::PorLer(_))));
    assert!(matches!(b.criar_cadeira("Fintech360", "X"), Err(ErroDisco::PorLer(_))));
    assert!(matches!(b.preferencias("Fintech360").por_ler, Some(ErroDisco::PorLer(_))));
}

#[cfg(unix)]
#[test]
fn uma_cadeira_que_nao_se_lista_diz_porque_nao_tem_aulas() {
    let p = Pasta::nova();
    escrever_aula(&p.caminho("Cálculo/2026-09-01_A"), "A", dia(2026, 9, 1));
    escrever_aula(&p.caminho("Física/2026-09-01_B"), "B", dia(2026, 9, 1));
    let Some(_g) = SemAcesso::tirar(&p.caminho("Cálculo")) else { return };
    let b = Biblioteca::abrir(p.0.clone());

    let cadeiras = b.cadeiras("").unwrap();
    let calculo = cadeiras.iter().find(|c| c.nome == "Cálculo").unwrap();
    assert!(matches!(calculo.por_listar, Some(ErroDisco::PorLer(_))));
    assert!(calculo.aulas.is_empty() && calculo.aulas_por_ler.is_empty());
    let fisica = cadeiras.iter().find(|c| c.nome == "Física").unwrap();
    assert_eq!((fisica.por_listar.clone(), fisica.aulas.len()), (None, 1));

    // Nem se cria uma aula nem se numera uma sem saber o que lá está.
    assert!(matches!(b.criar_aula("", "Cálculo", "C", dia(2026, 9, 3), None), Err(ErroDisco::PorLer(_))));
    assert!(matches!(b.numero_da_aula(&p.caminho("Cálculo/2026-09-01_A")), Err(ErroDisco::PorLer(_))));
}

#[test]
fn uma_pasta_que_nao_existe_continua_a_ser_so_vazia() {
    let p = Pasta::nova();
    let b = Biblioteca::abrir(p.caminho("nao-existe"));
    assert_eq!(ids(&b.cursos().unwrap()), vec![""]);
    assert!(b.cadeiras("").unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// Corrida ao criar a pasta da aula
// ---------------------------------------------------------------------------

#[test]
fn a_pasta_que_aparece_entre_escolher_o_nome_e_criar_nao_e_aproveitada() {
    use std::cell::Cell;
    let p = Pasta::nova();
    let pai = p.caminho("Cálculo");
    fs::create_dir_all(&pai).unwrap();
    let alheia = pai.join("2026-09-01_Tema");
    let vezes = Cell::new(0);
    // Outro programa cria a pasta (com a sua aula) logo depois de se ter escolhido o nome.
    let entre = |candidato: &Path| {
        vezes.set(vezes.get() + 1);
        if vezes.get() == 1 {
            assert_eq!(candidato, alheia);
            escrever(&alheia.join("aula.json"), "{\"da\":\"outra\"}");
        }
    };

    let pasta = criar_pasta_livre_com("2026-09-01_Tema", &pai, &entre).unwrap();

    assert_eq!(pasta, pai.join("2026-09-01_Tema (2)"));
    assert!(pasta.is_dir());
    assert_eq!(fs::read_to_string(alheia.join("aula.json")).unwrap(), "{\"da\":\"outra\"}");
    assert_eq!(vezes.get(), 2);
}

#[test]
fn criar_pasta_livre_nao_cria_a_cadeira_em_falta() {
    let p = Pasta::nova();
    assert!(criar_pasta_livre("x", &p.caminho("nao-existe")).is_err());
    assert!(!p.caminho("nao-existe").exists());
}

// ---------------------------------------------------------------------------
// Mudar as preferências do curso e a cadeira
// ---------------------------------------------------------------------------

#[test]
fn as_preferencias_do_curso_so_se_gravam_quando_alguem_as_muda() {
    let p = Pasta::nova();
    let b = Biblioteca::abrir(p.0.clone());
    let f = p.caminho("_recap/definicoes.json");
    assert_eq!(b.preferencias("").definicoes, DefinicoesPartilhadas::por_defeito());
    // Pôr o que já lá está não é mudar.
    assert_eq!(b.alterar_preferencias("", |d| d.idioma_aulas = "es".into()).unwrap(), None);
    assert!(!p.caminho("_recap").exists());

    assert_eq!(b.alterar_preferencias("", |d| d.idioma_aulas = "pt".into()).unwrap(), Some(f.clone()));
    assert_eq!(b.preferencias("").definicoes.idioma_aulas, "pt");
}

#[test]
fn mudar_uma_preferencia_mantem_os_campos_e_os_valores_que_nao_se_conhecem() {
    let p = Pasta::nova();
    let f = p.caminho("_recap/definicoes.json");
    escrever(&f, r#"{"idiomaAulas":"ca","organizacao":"porCreditos","futuro":{"a":1.50}}"#);
    Biblioteca::abrir(p.0.clone()).alterar_preferencias("", |d| d.contexto_curso = "Física".into()).unwrap();
    let texto = fs::read_to_string(&f).unwrap();
    for parte in ["\"ca\"", "\"porCreditos\"", "1.50", "\"Física\""] {
        assert!(texto.contains(parte), "{texto}");
    }
}

#[test]
fn preferencias_que_nao_se_leem_nao_se_substituem() {
    let p = Pasta::nova();
    let f = p.caminho("_recap/definicoes.json");
    escrever(&f, "{ a meio");
    let b = Biblioteca::abrir(p.0.clone());
    assert!(b.alterar_preferencias("", |d| d.idioma_aulas = "pt".into()).is_err());
    assert_eq!(fs::read_to_string(&f).unwrap(), "{ a meio");
    // Um curso que já não existe não volta por causa disto.
    assert!(b.alterar_preferencias("Mestrado", |d| d.idioma_aulas = "pt".into()).is_err());
    assert!(!p.caminho("_recap/cursos").exists());
}

#[test]
fn mudar_a_cadeira_mantem_o_que_nao_se_conhece_e_recusa_se_nao_se_le() {
    let p = Pasta::nova();
    let cadeira = p.caminho("Álgebra");
    let f = cadeira.join("cadeira.json");
    escrever(&f, r#"{"glossario":"a","regiaoIgnorar":"nova","semestre":{"ano":2,"numero":1,"x":1},"futuro":1.50}"#);
    alterar_cadeira(&cadeira, |m| (m.glossario, m.cor) = ("autovalor = valor próprio\n".into(), Some(3))).unwrap();
    let texto = fs::read_to_string(&f).unwrap();
    for parte in ["\"nova\"", "\"x\": 1", "1.50", "autovalor = valor próprio", "\"cor\": 3"] {
        assert!(texto.contains(parte), "{texto}");
    }
    escrever(&f, "{ a meio");
    assert!(alterar_cadeira(&cadeira, |m| m.cor = None).is_err());
    assert_eq!(fs::read_to_string(&f).unwrap(), "{ a meio");
    // Sem ficheiro (uma pasta feita à mão), cria-se; sem a pasta, não.
    fs::remove_file(&f).unwrap();
    alterar_cadeira(&cadeira, |m| m.cor = Some(1)).unwrap();
    assert!(f.exists());
    assert!(alterar_cadeira(&p.caminho("Não há"), |m| m.cor = Some(1)).is_err());
    assert!(!p.caminho("Não há").exists());
}
