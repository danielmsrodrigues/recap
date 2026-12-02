//! Ler e gravar no formato do Recap. Só usa pastas temporárias e aulas inventadas.

use chrono::NaiveDate;
use nucleo::*;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// Pasta temporária que se apaga sozinha.
struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("recap-nucleo-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }
    fn caminho(&self, nome: &str) -> PathBuf {
        self.0.join(nome)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn json(caminho: &Path) -> Value {
    serde_json::from_slice(&fs::read(caminho).unwrap()).unwrap()
}

fn nomes_na_pasta(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

const AULA: &str = "tests/dados/aula.json";

#[test]
fn volta_igual() {
    let pasta = Pasta::nova();
    let destino = pasta.caminho("aula.json");
    let doc = ler::<AulaMeta>(Path::new(AULA)).unwrap();
    gravar(&destino, &doc).unwrap();
    assert_eq!(json(&destino), json(Path::new(AULA)));
    // E o que se gravou volta a ler-se igual.
    assert_eq!(ler::<AulaMeta>(&destino).unwrap(), doc);
}

#[test]
fn campos_desconhecidos_sobrevivem_a_todos_os_niveis() {
    let doc = ler::<AulaMeta>(Path::new(AULA)).unwrap();
    let a = &doc.valor;
    assert_eq!(a.extra["inventado"]["a"], 1);
    assert_eq!(a.geracoes[0].extra["inventado"]["lista"][0]["b"][1], 2);
    assert_eq!(a.video.as_ref().unwrap().extra["inventado"]["a"], 1);
    assert_eq!(a.nao_percebi.as_ref().unwrap()[0].extra["inventado"], "x");
    assert_eq!(a.video.as_ref().unwrap().bookmark.as_deref(), Some("Ym9va21hcmsgaW52ZW50YWRv"));
}

#[test]
fn numeros_grandes_nao_perdem_digitos() {
    let pasta = Pasta::nova();
    let destino = pasta.caminho("aula.json");
    gravar(&destino, &ler::<AulaMeta>(Path::new(AULA)).unwrap()).unwrap();
    let texto = fs::read_to_string(&destino).unwrap();
    assert!(texto.contains("123456789012345678901234567890"), "{texto}");
    assert!(texto.contains("0.1000000000000000055511151231257827"), "{texto}");
}

#[test]
fn formato_como_o_do_mac() {
    let pasta = Pasta::nova();
    let destino = pasta.caminho("aula.json");
    gravar(&destino, &ler::<AulaMeta>(Path::new(AULA)).unwrap()).unwrap();
    let texto = fs::read_to_string(&destino).unwrap();
    // Chaves ordenadas, 2 espaços, barras sem escape, datas UTC sem frações.
    assert!(texto.starts_with("{\n  \"criadaEm\": \"2026-10-24T12:30:00Z\",\n  \"data\""), "{texto}");
    assert!(texto.contains("\"caminho\": \"/Users/aluno/Movies/aula 3.mp4\""), "{texto}");
    assert!(texto.contains("\"barra\": \"a/b\""), "{texto}");
    assert!(texto.contains("\"id\": \"6F1E2A3B-4C5D-4E6F-8A9B-0C1D2E3F4A5B\""), "{texto}");
    let lido = json(&destino);
    let chaves: Vec<&String> = lido.as_object().unwrap().keys().collect();
    let mut ordenadas = chaves.clone();
    ordenadas.sort();
    assert_eq!(chaves, ordenadas);
}

#[test]
fn aula_antiga_so_com_o_essencial() {
    let pasta = Pasta::nova();
    let origem = pasta.caminho("aula.json");
    fs::write(&origem, r#"{"titulo": "Aula 1", "data": "2026-09-20T10:00:00Z"}"#).unwrap();
    let a = ler::<AulaMeta>(&origem).unwrap().valor;
    assert_eq!(a.criada_em, a.data); // sem criadaEm, vale a data
    assert!(a.geracoes.is_empty());
    assert!(!a.revista);
    // Os opcionais ausentes não aparecem ao gravar; os que o Swift escreve sempre, sim.
    let destino = pasta.caminho("saida.json");
    gravar(&destino, &Documento::novo(a)).unwrap();
    let v = json(&destino);
    let chaves: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(chaves, ["criadaEm", "data", "geracoes", "revista", "titulo"]);
}

#[test]
fn campos_obrigatorios_como_no_swift() {
    let pasta = Pasta::nova();
    let f = pasta.caminho("aula.json");
    fs::write(&f, r#"{"titulo": "Sem data"}"#).unwrap();
    assert!(matches!(ler::<AulaMeta>(&f), Err(ErroDisco::Json(_))));
    // Numa geração, tudo o que não é opcional é obrigatório (aqui falta o id).
    fs::write(&f, r#"{"titulo": "A", "data": "2026-09-20T10:00:00Z", "geracoes": [{"data": "2026-09-20T10:00:00Z"}]}"#).unwrap();
    assert!(matches!(ler::<AulaMeta>(&f), Err(ErroDisco::Json(_))));
}

#[test]
fn datas_com_desvio_e_fracoes_lem_se_e_gravam_se_em_utc() {
    let pasta = Pasta::nova();
    let f = pasta.caminho("aula.json");
    fs::write(&f, r#"{"titulo": "A", "data": "2026-10-24T15:07:00.250+01:00", "editadoEm": "2026-10-25T09:15:30.5Z"}"#).unwrap();
    let doc = ler::<AulaMeta>(&f).unwrap();
    gravar(&f, &doc).unwrap();
    let v = json(&f);
    assert_eq!(v["data"], "2026-10-24T14:07:00Z");
    assert_eq!(v["editadoEm"], "2026-10-25T09:15:30Z");
    assert_eq!(v["criadaEm"], "2026-10-24T14:07:00Z");
}

#[test]
fn inteiro_ou_decimal_em_duracao() {
    let pasta = Pasta::nova();
    let f = pasta.caminho("aula.json");
    fs::write(&f, r#"{"titulo": "A", "data": "2026-10-24T14:07:00Z", "duracao": 3600.0}"#).unwrap();
    let doc = ler::<AulaMeta>(&f).unwrap();
    assert_eq!(doc.valor.duracao, Some(3600.0));
    gravar(&f, &doc).unwrap();
    // Qualquer das formas (3600 ou 3600.0) o Mac lê como Double.
    assert_eq!(ler::<AulaMeta>(&f).unwrap().valor.duracao, Some(3600.0));
}

#[test]
fn cadeira_tolera_tudo_em_falta() {
    let pasta = Pasta::nova();
    let f = pasta.caminho("cadeira.json");
    fs::write(&f, r#"{"semestre": {"ano": 2, "numero": 0, "novo": true}, "regiaoIgnorar": "valorNovo", "futuro": [1]}"#).unwrap();
    let c = ler::<CadeiraMeta>(&f).unwrap();
    assert_eq!(c.valor.glossario, "");
    assert_eq!(c.valor.regiao_ignorar, "valorNovo");
    assert_eq!(c.valor.semestre.as_ref().unwrap().extra["novo"], true);
    gravar(&f, &c).unwrap();
    let v = json(&f);
    assert_eq!(v["glossario"], "");
    assert_eq!(v["futuro"][0], 1);
    assert_eq!(v["semestre"]["novo"], true);
    // Vazio, escreve o que o Swift escreve por omissão.
    fs::write(&f, "{}").unwrap();
    let vazia = ler::<CadeiraMeta>(&f).unwrap();
    assert_eq!(vazia.valor, CadeiraMeta::default());
    gravar(&f, &vazia).unwrap();
    assert_eq!(json(&f), serde_json::json!({"glossario": "", "regiaoIgnorar": "automatica"}));
}

#[test]
fn curso_e_definicoes() {
    let pasta = Pasta::nova();
    let f = pasta.caminho("curso.json");
    fs::write(&f, r#"{"estado": "arquivado", "concluidoEm": "2027-06-30T10:00:00Z", "x": 1}"#).unwrap();
    let c = ler::<CursoMeta>(&f).unwrap();
    assert_eq!(c.valor.estado.as_deref(), Some("arquivado"));
    gravar(&f, &c).unwrap();
    assert_eq!(json(&f), serde_json::json!({"estado": "arquivado", "concluidoEm": "2027-06-30T10:00:00Z", "x": 1}));

    let d = pasta.caminho("definicoes.json");
    gravar(&d, &Documento::novo(DefinicoesPartilhadas::por_defeito())).unwrap();
    assert_eq!(
        json(&d),
        serde_json::json!({
            "contextoCurso": "", "linguaApontamentos": "pt-PT", "idiomaAulas": "es",
            "organizacao": "anoESemestre", "iniciosPeriodos": [9, 2], "duracaoCurso": 4
        })
    );
}

#[test]
fn definicoes_com_campos_em_falta_ou_nulos_usam_o_por_defeito() {
    let pasta = Pasta::nova();
    let d = pasta.caminho("definicoes.json");
    let defeito = DefinicoesPartilhadas::por_defeito();
    // Como o init(from:) do Swift: cada campo em falta (ou null) vale o de porDefeito.
    fs::write(&d, "{}").unwrap();
    assert_eq!(ler::<DefinicoesPartilhadas>(&d).unwrap().valor, defeito);
    fs::write(
        &d,
        r#"{"contextoCurso": null, "linguaApontamentos": null, "idiomaAulas": "fr", "organizacao": null,
            "iniciosPeriodos": null, "duracaoCurso": 3, "futuro": 1}"#,
    )
    .unwrap();
    let lida = ler::<DefinicoesPartilhadas>(&d).unwrap();
    assert_eq!(lida.valor.idioma_aulas, "fr");
    assert_eq!(lida.valor.duracao_curso, 3);
    assert_eq!(lida.valor.lingua_apontamentos, "pt-PT");
    assert_eq!(lida.valor.inicios_periodos, vec![9, 2]);
    assert_eq!(lida.valor.extra["futuro"], 1);
}

#[test]
fn nulos_valem_o_mesmo_que_campo_em_falta() {
    let pasta = Pasta::nova();
    let f = pasta.caminho("aula.json");
    fs::write(
        &f,
        r#"{"titulo": "A", "data": "2026-10-24T14:07:00Z", "criadaEm": null, "geracoes": null, "revista": null,
            "video": null, "duracao": null, "editadoEm": null, "nomesPDFs": null, "naoPercebi": null}"#,
    )
    .unwrap();
    let a = ler::<AulaMeta>(&f).unwrap().valor;
    assert_eq!(a.criada_em, a.data);
    assert!(a.geracoes.is_empty());
    assert!(!a.revista);
    assert!(a.video.is_none() && a.duracao.is_none() && a.editado_em.is_none());

    let c = pasta.caminho("cadeira.json");
    fs::write(&c, r#"{"glossario": null, "regiaoIgnorar": null, "semestre": null, "cor": null}"#).unwrap();
    assert_eq!(ler::<CadeiraMeta>(&c).unwrap().valor, CadeiraMeta::default());

    // Um tipo errado (não nulo) continua a ser erro, como no Swift.
    fs::write(&c, r#"{"glossario": 5}"#).unwrap();
    assert!(matches!(ler::<CadeiraMeta>(&c), Err(ErroDisco::Json(_))));
}

#[test]
fn slides_e_transcricao() {
    let pasta = Pasta::nova();
    let s = pasta.caminho("slides.json");
    fs::write(&s, r#"[{"ficheiro": "slide-001.jpg", "inicio": 0, "fim": 12.5, "reaparicoes": [30, 44.5], "extra": "sim"}]"#).unwrap();
    let doc = ler::<Vec<Slide>>(&s).unwrap();
    assert_eq!(doc.valor[0].reaparicoes, [30.0, 44.5]);
    gravar(&s, &doc).unwrap();
    assert_eq!(json(&s)[0]["extra"], "sim");

    let t = pasta.caminho("transcricao.json");
    fs::write(
        &t,
        r#"{"idioma": "es", "modelo": "m", "duracao": 70, "criadaEm": "2026-10-24T14:07:00Z", "novo": 7,
            "segmentos": [{"inicio": 0, "fim": 4, "texto": "Hola", "extra": 1}, {"inicio": 65, "fim": 70, "texto": "Sí", "orador": "aluno"}]}"#,
    )
    .unwrap();
    let doc = ler::<Transcricao>(&t).unwrap();
    assert_eq!(doc.valor.texto_com_timestamps(), "[00:00] Hola\n[01:05] (aluno) Sí");
    gravar(&t, &doc).unwrap();
    let v = json(&t);
    assert_eq!(v["novo"], 7);
    assert_eq!(v["segmentos"][0]["extra"], 1);
    assert!(v["segmentos"][0].get("orador").is_none());
}

#[test]
fn nomes() {
    assert_eq!(nome_de_pasta("Tema 1: limites?"), "Tema 1- limites");
    assert_eq!(nome_de_pasta("A/B"), "A-B");
    assert_eq!(nome_de_pasta("A\\B"), "A-B");
    assert_eq!(nome_de_pasta("fim. "), "fim");
    assert_eq!(nome_de_pasta("CON"), "CON_");
    assert_eq!(nome_de_pasta("con"), "con_");
    assert_eq!(nome_de_pasta("Com1.txt"), "Com1_.txt");
    assert_eq!(nome_de_pasta("LPT9"), "LPT9_");
    assert_eq!(nome_de_pasta("Console"), "Console");
    assert_eq!(nome_de_pasta("COM0"), "COM0");
    assert_eq!(nome_de_pasta(""), "Sem título");
    assert_eq!(nome_de_pasta("..."), "Sem título");
    assert_eq!(nome_de_pasta("?*\"<>|"), "Sem título");
    assert_eq!(nome_de_pasta("  muitos   espaços\te\nlinhas "), "muitos espaços e linhas");
    assert_eq!(nome_de_pasta("a\u{7}b\u{0}c"), "abc");
    assert_eq!(nome_de_pasta("..oculta"), "oculta");
    assert_eq!(nome_de_pasta(&"a".repeat(100)).chars().count(), 80);
    // O limite conta caracteres, não bytes.
    assert_eq!(nome_de_pasta(&"ç".repeat(100)), "ç".repeat(80));
    // Cortar a 80 pode deixar um ponto ou espaço no fim.
    assert_eq!(nome_de_pasta(&format!("{}. resto", "b".repeat(79))), "b".repeat(79));
}

#[test]
fn pasta_da_aula() {
    let pasta = Pasta::nova();
    let dia = NaiveDate::from_ymd_opt(2026, 10, 24).unwrap();
    let nome = nome_pasta_aula("Derivadas", dia);
    assert_eq!(nome, "2026-10-24_Derivadas");
    let primeira = pasta_livre(&nome, &pasta.0).unwrap();
    assert_eq!(primeira, pasta.caminho("2026-10-24_Derivadas"));
    fs::create_dir(&primeira).unwrap();
    let segunda = pasta_livre(&nome, &pasta.0).unwrap();
    assert_eq!(segunda, pasta.caminho("2026-10-24_Derivadas (2)"));
    fs::create_dir(&segunda).unwrap();
    assert_eq!(pasta_livre(&nome, &pasta.0).unwrap(), pasta.caminho("2026-10-24_Derivadas (3)"));
}

fn pergunta(texto: &str) -> PerguntaAula {
    serde_json::from_value(serde_json::json!({
        "id": "0A1B2C3D-0000-4000-8000-000000000001", "pergunta": texto, "resposta": "r",
        "data": "2026-10-24T14:07:00Z"
    }))
    .unwrap()
}

#[test]
fn perguntas_juntam_se_e_guardam_o_desconhecido() {
    let pasta = Pasta::nova();
    assert_eq!(ler_perguntas(&pasta.0).unwrap(), vec![]);
    let f = pasta.caminho(PERGUNTAS_JSON);
    fs::write(
        &f,
        r#"[{"id": "0A1B2C3D-0000-4000-8000-0000000000AA", "pergunta": "p", "resposta": "r", "data": "2026-10-24T14:07:00Z",
             "citacao": {"texto": "t", "origem": "transcricao", "inicio": 65, "novo": 1}, "anexos": ["a.pdf"], "novo": {"x": 2}}]"#,
    )
    .unwrap();
    juntar_pergunta(&pasta.0, pergunta("segunda")).unwrap();
    let v = json(&f);
    assert_eq!(v.as_array().unwrap().len(), 2);
    assert_eq!(v[0]["novo"]["x"], 2);
    assert_eq!(v[0]["citacao"]["novo"], 1);
    assert_eq!(v[1]["pergunta"], "segunda");
    assert!(v[1].get("citacao").is_none());
}

#[test]
fn ilegivel_nao_se_substitui() {
    let pasta = Pasta::nova();
    let f = pasta.caminho(PERGUNTAS_JSON);
    fs::write(&f, "[{\"id\": \"estragado").unwrap();
    let antes = fs::read(&f).unwrap();
    let erro = juntar_pergunta(&pasta.0, pergunta("nova")).unwrap_err();
    assert!(matches!(erro, ErroDisco::PorLer(_) | ErroDisco::Json(_)), "{erro:?}");
    assert_eq!(fs::read(&f).unwrap(), antes);
    // Um ficheiro vazio (a meio de chegar da nuvem) também não se substitui.
    fs::write(&f, "").unwrap();
    assert!(juntar_pergunta(&pasta.0, pergunta("nova")).is_err());
    assert_eq!(fs::read(&f).unwrap(), b"");
    // Nem um objeto no lugar do array.
    fs::write(&f, "{}").unwrap();
    assert!(juntar_pergunta(&pasta.0, pergunta("nova")).is_err());
    assert_eq!(fs::read(&f).unwrap(), b"{}");
    // Nem o que existe mas não se abre como ficheiro (aqui, uma pasta).
    fs::remove_file(&f).unwrap();
    fs::create_dir(&f).unwrap();
    assert!(matches!(juntar_pergunta(&pasta.0, pergunta("nova")), Err(ErroDisco::PorLer(_))));
    assert!(f.is_dir());
}

#[test]
fn ler_distingue_o_que_falta_do_que_nao_se_le() {
    let pasta = Pasta::nova();
    assert_eq!(ler::<AulaMeta>(&pasta.caminho("nao-existe.json")).unwrap_err(), ErroDisco::NaoExiste);
    fs::write(pasta.caminho("mau.json"), "isto não é json").unwrap();
    assert!(matches!(ler::<AulaMeta>(&pasta.caminho("mau.json")), Err(ErroDisco::Json(_))));
    fs::create_dir(pasta.caminho("pasta.json")).unwrap();
    assert!(matches!(ler::<AulaMeta>(&pasta.caminho("pasta.json")), Err(ErroDisco::PorLer(_))));
}

#[test]
fn gravar_substitui_sem_deixar_temporarios() {
    let pasta = Pasta::nova();
    let f = pasta.caminho("aula.json");
    fs::write(&f, "antigo").unwrap();
    gravar_bytes(&f, b"novo").unwrap();
    assert_eq!(fs::read(&f).unwrap(), b"novo");
    assert_eq!(nomes_na_pasta(&pasta.0), ["aula.json"]);
}

#[test]
fn sem_meios_ficheiros() {
    let pasta = Pasta::nova();
    let f = pasta.caminho("aula.json");
    fs::write(&f, "original").unwrap();
    let nunca_espera = |_: Duration| panic!("não devia esperar");
    let escrever = |p: &Path, d: &[u8]| fs::write(p, d);

    // A escrita falha a meio: o temporário (já meio escrito) desaparece e o original fica.
    let meio = |p: &Path, d: &[u8]| {
        fs::write(p, &d[..2])?;
        Err(io::Error::new(io::ErrorKind::Other, "disco cheio"))
    };
    let erro = gravar_bytes_com(&f, b"novo", &meio, &|a, b| fs::rename(a, b), &nunca_espera).unwrap_err();
    assert!(matches!(erro, ErroDisco::Escrita(_)));
    assert_eq!(fs::read(&f).unwrap(), b"original");
    assert_eq!(nomes_na_pasta(&pasta.0), ["aula.json"]);

    // A troca falha por outra razão: não se repete, o temporário desaparece e o original fica.
    let trocas = Cell::new(0);
    let erro = gravar_bytes_com(&f, b"novo", &escrever, &|_, _| {
        trocas.set(trocas.get() + 1);
        Err(io::Error::new(io::ErrorKind::NotFound, "sumiu"))
    }, &nunca_espera)
    .unwrap_err();
    assert!(matches!(erro, ErroDisco::Escrita(_)));
    assert_eq!(trocas.get(), 1);
    assert_eq!(fs::read(&f).unwrap(), b"original");
    assert_eq!(nomes_na_pasta(&pasta.0), ["aula.json"]);
}

#[test]
fn ficheiro_em_uso_repete_cinco_vezes_com_100_ms() {
    let pasta = Pasta::nova();
    let f = pasta.caminho("aula.json");
    fs::write(&f, "original").unwrap();
    let escrever = |p: &Path, d: &[u8]| fs::write(p, d);
    let em_uso = || io::Error::new(io::ErrorKind::PermissionDenied, "em uso");

    // Sempre em uso: 5 tentativas, 4 esperas de 100 ms (sem dormir de verdade), e falha limpa.
    let tentativas = Cell::new(0);
    let esperas = RefCell::new(Vec::new());
    let erro = gravar_bytes_com(&f, b"novo", &escrever, &|_, _| {
        tentativas.set(tentativas.get() + 1);
        Err(em_uso())
    }, &|d| esperas.borrow_mut().push(d))
    .unwrap_err();
    assert!(matches!(erro, ErroDisco::Escrita(_)));
    assert_eq!(tentativas.get(), 5);
    assert_eq!(*esperas.borrow(), vec![Duration::from_millis(100); 4]);
    assert_eq!(fs::read(&f).unwrap(), b"original");
    assert_eq!(nomes_na_pasta(&pasta.0), ["aula.json"]);

    // Fica livre à terceira: grava.
    tentativas.set(0);
    gravar_bytes_com(&f, b"novo", &escrever, &|de, para| {
        tentativas.set(tentativas.get() + 1);
        if tentativas.get() < 3 { Err(em_uso()) } else { fs::rename(de, para) }
    }, &|_| {})
    .unwrap();
    assert_eq!(tentativas.get(), 3);
    assert_eq!(fs::read(&f).unwrap(), b"novo");
    assert_eq!(nomes_na_pasta(&pasta.0), ["aula.json"]);
}

#[test]
fn gravar_numa_pasta_que_nao_existe_falha_sem_deixar_nada() {
    let pasta = Pasta::nova();
    let erro = gravar_bytes(&pasta.caminho("falta/aula.json"), b"x").unwrap_err();
    assert!(matches!(erro, ErroDisco::Escrita(_)));
    assert!(nomes_na_pasta(&pasta.0).is_empty());
}
