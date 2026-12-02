//! Funções puras da biblioteca, da procura e dos caminhos longos. Correm em qualquer sistema.

use chrono::{Local, TimeZone};
use nucleo::biblioteca::{mesmo_caminho, numero_pdf_professor, periodos_validos, semestre_letivo};
use nucleo::disco::{caminho_fs, prefixar_longo};
use nucleo::pesquisa::{limpar_markdown, trecho};
use nucleo::texto::{comparar_natural, dobrar, nfc};
use nucleo::{OrganizacaoCurso, Semestre};
use std::cmp::Ordering;
use std::path::Path;

// ---------------------------------------------------------------------------
// Caminhos longos
// ---------------------------------------------------------------------------

#[test]
fn prefixo_longo_numa_unidade() {
    assert_eq!(prefixar_longo(r"C:\Users\ana\Aulas"), r"\\?\C:\Users\ana\Aulas");
    assert_eq!(prefixar_longo("c:/Users/ana/Aulas"), r"\\?\c:\Users\ana\Aulas");
    assert_eq!(prefixar_longo(r"C:\"), r"\\?\C:\");
    assert_eq!(prefixar_longo("C:/"), r"\\?\C:\");
}

#[test]
fn prefixo_longo_normaliza_antes_porque_o_prefixo_desliga_a_normalizacao() {
    assert_eq!(prefixar_longo(r"C:/a/./b/../c//d\\e\"), r"\\?\C:\a\c\d\e");
    assert_eq!(prefixar_longo(r"C:\a\..\..\b"), r"\\?\C:\b", "o .. não passa da raiz");
    assert_eq!(prefixar_longo(r"C:\a\.."), r"\\?\C:\");
}

#[test]
fn prefixo_longo_em_partilhas_de_rede() {
    assert_eq!(prefixar_longo(r"\\servidor\partilha\pasta\a.json"), r"\\?\UNC\servidor\partilha\pasta\a.json");
    assert_eq!(prefixar_longo("//servidor/partilha/x/../y"), r"\\?\UNC\servidor\partilha\y");
    assert_eq!(prefixar_longo(r"\\servidor\partilha"), r"\\?\UNC\servidor\partilha");
    assert_eq!(prefixar_longo(r"\\servidor\partilha\..\.."), r"\\?\UNC\servidor\partilha", "nem sai da partilha");
}

#[test]
fn prefixo_longo_deixa_o_resto_como_esta() {
    for s in [
        r"\\?\C:\a\b",
        r"\\?\UNC\servidor\partilha\x",
        r"\\.\pipe\nome",
        r"aulas\x",
        "aulas/x",
        r"\x\y",
        r"C:x",
        r"\\servidor",
        r"\\",
        "",
        "/Users/ana/Aulas",
    ] {
        assert_eq!(prefixar_longo(s), s, "{s}");
    }
}

#[test]
fn caminho_fs_e_a_identidade_fora_do_windows() {
    #[cfg(not(windows))]
    {
        let p = Path::new("/Users/ana/Aulas/../Cálculo");
        assert_eq!(caminho_fs(p), p);
        assert_eq!(caminho_fs(Path::new("relativo/x")), Path::new("relativo/x"));
    }
    #[cfg(windows)]
    {
        assert_eq!(caminho_fs(Path::new(r"C:\a\b")), Path::new(r"\\?\C:\a\b"));
        assert_eq!(caminho_fs(Path::new(r"relativo\x")), Path::new(r"relativo\x"));
    }
}

// ---------------------------------------------------------------------------
// Texto
// ---------------------------------------------------------------------------

#[test]
fn nfc_junta_os_acentos() {
    let nfd = "Cálculo".chars().flat_map(|c| if c == 'á' { vec!['a', '\u{301}'] } else { vec![c] }).collect::<String>();
    assert_ne!(nfd, "Cálculo");
    assert_eq!(nfc(&nfd), "Cálculo");
    assert_eq!(nfc("Cálculo"), "Cálculo");
}

#[test]
fn dobrar_tira_acentos_e_maiusculas() {
    assert_eq!(dobrar("FUNÇÃO Función"), "funcao funcion");
    assert_eq!(dobrar("Límites"), "limites");
    assert_eq!(dobrar("a\u{301}"), "a");
    assert_eq!(dobrar("λ ∇"), "λ ∇");
}

#[test]
fn comparar_natural_como_o_localized_standard() {
    let ordem = |v: &[&str]| {
        let mut x: Vec<String> = v.iter().map(|s| s.to_string()).collect();
        x.sort_by(|a, b| comparar_natural(a, b));
        x
    };
    assert_eq!(ordem(&["Aula 10", "Aula 2", "aula 1"]), vec!["aula 1", "Aula 2", "Aula 10"]);
    // Sem contar acentos nem maiúsculas primeiro; só no empate, sem acento antes de com acento e minúscula antes de maiúscula.
    assert_eq!(ordem(&["Zebra", "Álgebra", "Algoritmos", "álgebra", "Algebra"]), vec!["Algebra", "álgebra", "Álgebra", "Algoritmos", "Zebra"]);
    assert_eq!(comparar_natural("a", "A"), Ordering::Less);
    assert_eq!(comparar_natural("abc", "abc"), Ordering::Equal);
    assert_eq!(comparar_natural("", "a"), Ordering::Less);
    assert_eq!(comparar_natural("a1", "a"), Ordering::Greater);
    assert_eq!(comparar_natural("1999999999999999999999999", "2"), Ordering::Greater, "números enormes não rebentam");
}

// ---------------------------------------------------------------------------
// Calendário letivo e semestres
// ---------------------------------------------------------------------------

#[test]
fn o_ano_letivo_e_o_periodo_de_uma_data() {
    let d = |a, m| Local.with_ymd_and_hms(a, m, 15, 12, 0, 0).unwrap();
    // [9, 2]: setembro a janeiro é o 1.º semestre, fevereiro a agosto o 2.º.
    assert_eq!(semestre_letivo(d(2025, 9), &[9, 2]), (2025, 1));
    assert_eq!(semestre_letivo(d(2025, 12), &[9, 2]), (2025, 1));
    assert_eq!(semestre_letivo(d(2026, 1), &[9, 2]), (2025, 1));
    assert_eq!(semestre_letivo(d(2026, 2), &[9, 2]), (2025, 2));
    assert_eq!(semestre_letivo(d(2026, 8), &[9, 2]), (2025, 2));
    // Trimestres de setembro, janeiro e abril.
    assert_eq!(semestre_letivo(d(2026, 1), &[9, 1, 4]), (2025, 2));
    assert_eq!(semestre_letivo(d(2026, 5), &[9, 1, 4]), (2025, 3));
    // Ano inteiro.
    assert_eq!(semestre_letivo(d(2026, 3), &[9]), (2025, 1));
    // Inválido: o por defeito.
    assert_eq!(semestre_letivo(d(2026, 2), &[13]), (2025, 2));
    assert_eq!(semestre_letivo(d(2026, 2), &[]), (2025, 2));
}

#[test]
fn periodos_validos_como_o_calendario_letivo() {
    assert!(periodos_validos(&[9, 2]));
    assert!(periodos_validos(&[2, 8]));
    assert!(periodos_validos(&[9, 1, 4]));
    assert!(periodos_validos(&[9]));
    assert!(!periodos_validos(&[]));
    assert!(!periodos_validos(&[13]));
    assert!(!periodos_validos(&[0, 2]));
    assert!(!periodos_validos(&[9, 9]));
    assert!(!periodos_validos(&[9, 4, 2]), "fora da ordem do ano letivo");
}

#[test]
fn o_grupo_da_barra_lateral() {
    let s = |ano, numero| Semestre { ano, numero, extra: Default::default() };
    use OrganizacaoCurso::*;
    assert_eq!(Semestre::grupo(None, s(2, 1), AnoESemestre), s(2, 1));
    assert_eq!(Semestre::grupo(Some(&s(3, 2)), s(1, 1), AnoESemestre), s(3, 2));
    assert_eq!(Semestre::grupo(Some(&s(3, 0)), s(1, 2), AnoESemestre), s(3, 2));
    assert_eq!(Semestre::grupo(Some(&s(3, 2)), s(1, 1), Ano), s(3, 0));
    assert_eq!(Semestre::grupo(None, s(2, 1), Ano), s(2, 0));
    assert_eq!(Semestre::grupo(Some(&s(3, 2)), s(1, 1), Nenhuma), s(0, 0));
    assert_eq!(OrganizacaoCurso::de_texto("ano"), Ano);
    assert_eq!(OrganizacaoCurso::de_texto("nenhuma"), Nenhuma);
    assert_eq!(OrganizacaoCurso::de_texto("anoESemestre"), AnoESemestre);
    assert_eq!(OrganizacaoCurso::de_texto("outra coisa"), AnoESemestre);
}

// ---------------------------------------------------------------------------
// PDFs do professor
// ---------------------------------------------------------------------------

#[test]
fn so_estes_nomes_sao_pdfs_do_professor() {
    assert_eq!(numero_pdf_professor("slides-professor.pdf"), Some(1));
    assert_eq!(numero_pdf_professor("slides-professor-2.pdf"), Some(2));
    assert_eq!(numero_pdf_professor("slides-professor-10.pdf"), Some(10));
    for n in [
        "slides-professor-1.pdf",
        "slides-professor-02.pdf",
        "slides-professor-0.pdf",
        "slides-professor-+2.pdf",
        "slides-professor--2.pdf",
        "slides-professor-.pdf",
        "slides-professor-x.pdf",
        "slides-professor-2.PDF",
        "slides-professor-2.pdf.bak",
        "slides-professor.PDF",
        "apontamentos.pdf",
        "programa.pdf",
        "meus-slides-professor.pdf",
        "slides-professor-99999999999999999999.pdf",
    ] {
        assert_eq!(numero_pdf_professor(n), None, "{n}");
    }
}

// ---------------------------------------------------------------------------
// Trecho e Markdown
// ---------------------------------------------------------------------------

#[test]
fn o_trecho_corta_a_volta_da_palavra() {
    let longo = format!("{}autovalor{}", "relleno ".repeat(30), " más".repeat(30));
    let t = trecho(&longo, &["autovalor"]);
    assert!(t.contains("autovalor"));
    assert!(t.starts_with('…') && t.ends_with('…'));
    assert!(t.chars().count() <= 142);
    // 50 caracteres antes da palavra e 140 no total (mais as reticências).
    assert_eq!(t.chars().count(), 142);
    assert_eq!(t.chars().skip(1).take(50).collect::<String>(), longo.chars().skip(190).take(50).collect::<String>());
}

#[test]
fn o_trecho_curto_fica_como_esta_e_sem_palavra_tambem() {
    assert_eq!(trecho("  uma frase curta  ", &["frase"]), "uma frase curta");
    let longo = "x".repeat(200);
    assert_eq!(trecho(&longo, &["nada"]), longo, "sem a palavra não se corta (como no Mac)");
}

#[test]
fn o_trecho_no_inicio_e_no_fim_so_tem_uma_reticencia() {
    let fim = format!("autovalor {}", "y".repeat(200));
    let t = trecho(&fim, &["autovalor"]);
    assert!(!t.starts_with('…') && t.ends_with('…'));
    assert_eq!(t.chars().count(), 141);
    let ini = format!("{} autovalor", "y".repeat(200));
    let t = trecho(&ini, &["autovalor"]);
    assert!(t.starts_with('…') && !t.ends_with('…'));
    assert!(t.ends_with("autovalor"));
}

#[test]
fn o_trecho_usa_a_primeira_palavra_da_lista_que_aparece_nao_a_primeira_no_texto() {
    let texto = format!("zebra {} gato {}", "r".repeat(100), "s".repeat(100));
    let t = trecho(&texto, &["gato", "zebra"]);
    assert!(t.contains("gato"));
    assert!(!t.contains("zebra"));
}

#[test]
fn o_trecho_acha_a_palavra_sem_acentos_nem_maiusculas() {
    let texto = format!("{}FUNÇÃO{}", "a ".repeat(100), " b".repeat(100));
    let t = trecho(&texto, &["funcao"]);
    assert!(t.contains("FUNÇÃO"));
    assert!(t.starts_with('…'));
}

#[test]
fn limpar_markdown_como_o_mac() {
    assert_eq!(limpar_markdown("> **Definição — valor próprio.** $Av = \\lambda_{1} v$"), "Definição — valor próprio. Av = λ1 v");
    assert_eq!(limpar_markdown("## Resumo"), "Resumo");
    assert_eq!(limpar_markdown("- * item"), "item");
    assert_eq!(limpar_markdown("   \t# x"), "x");
    assert_eq!(limpar_markdown("$\\alpha + \\foo$"), "α + foo");
    assert_eq!(limpar_markdown("a_b {c} d\\e"), "ab c de");
}

// ---------------------------------------------------------------------------
// Listar pastas
// ---------------------------------------------------------------------------

#[test]
fn listar_uma_pasta_que_nao_existe_e_vazio_e_um_ficheiro_e_erro() {
    use nucleo::disco::listar;
    let base = std::env::temp_dir().join(format!("recap-listar-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    assert!(listar(&base.join("nao-existe")).unwrap().is_empty());
    std::fs::write(base.join("f"), "x").unwrap();
    assert!(listar(&base.join("f")).is_err(), "um ficheiro não é uma pasta que se liste");
    std::fs::write(base.join("g"), "x").unwrap();
    std::fs::create_dir_all(base.join("d")).unwrap();
    let mut v: Vec<(String, bool)> = listar(&base).unwrap().into_iter().map(|e| (e.nome, e.pasta)).collect();
    v.sort();
    assert_eq!(v, vec![("d".to_string(), true), ("f".to_string(), false), ("g".to_string(), false)]);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------------------------------------------------------------------------
// Caminhos iguais
// ---------------------------------------------------------------------------

#[test]
fn o_mesmo_caminho_escrito_de_outra_forma() {
    assert!(mesmo_caminho(Path::new("/aulas/C\u{e1}lculo/"), Path::new("/aulas/./Ca\u{301}lculo")));
    assert!(!mesmo_caminho(Path::new("/aulas/Cálculo"), Path::new("/aulas/Cálculo 2")));
    #[cfg(windows)]
    {
        assert!(mesmo_caminho(Path::new(r"C:\Aulas\Cálculo"), Path::new(r"\\?\c:\aulas\CÁLCULO")));
        assert!(mesmo_caminho(Path::new(r"\\srv\p\x"), Path::new(r"\\?\UNC\srv\p\x")));
        assert!(mesmo_caminho(Path::new("C:/Aulas/X"), Path::new(r"C:\Aulas\X")));
    }
}

#[test]
fn o_curso_de_uma_aula_pelo_caminho() {
    let b = nucleo::Biblioteca::abrir("/aulas".into());
    let curso = |p: &str| b.curso_da_aula(Path::new(p));
    assert_eq!(curso("/aulas/Cálculo/2026-10-01_A").as_deref(), Some(""));
    assert_eq!(curso("/aulas/_recap/cursos/Engenharia/Física/A").as_deref(), Some("Engenharia"));
    for fora in ["/aulas/A", "/aulas", "/outras/Cálculo/A", "/aulas/a/b/c/d", "/", "A"] {
        assert_eq!(curso(fora), None, "{fora}");
    }
}

// ---------------------------------------------------------------------------
// Ficheiros em uso por um momento
// ---------------------------------------------------------------------------

#[test]
fn insistir_so_repete_o_que_esta_por_ler() {
    use nucleo::disco::insistir_com;
    use nucleo::ErroDisco;
    use std::cell::Cell;
    let caso = |erros: u32, erro: ErroDisco| {
        let (vezes, esperas) = (Cell::new(0), Cell::new(0));
        let r = insistir_com(
            || {
                vezes.set(vezes.get() + 1);
                if vezes.get() <= erros { Err(erro.clone()) } else { Ok(7) }
            },
            &|_| esperas.set(esperas.get() + 1),
        );
        (r.ok(), vezes.get(), esperas.get())
    };
    let em_uso = || ErroDisco::PorLer("em uso".into());
    assert_eq!(caso(0, em_uso()), (Some(7), 1, 0));
    assert_eq!(caso(3, em_uso()), (Some(7), 4, 3));
    assert_eq!(caso(9, em_uso()), (None, 5, 4));
    assert_eq!(caso(9, ErroDisco::NaoExiste), (None, 1, 0));
    assert_eq!(caso(9, ErroDisco::Json("x".into())), (None, 1, 0));
}
