//! As definições na janela: a pasta das aulas, o Claude e a chave, o modelo, o curso e a cadeira.

use super::*;
use recap_lib::dto_ajustes::*;
use recap_lib::servicos::Credenciais;

/// O Gestor de Credenciais, em memória.
#[derive(Default)]
pub struct CofreFingido {
    pub chave: Mutex<Option<String>>,
    pub avariado: AtomicBool,
}

impl Credenciais for CofreFingido {
    fn chave_api(&self) -> Option<String> {
        self.chave.lock().unwrap().clone()
    }
    fn tem_chave(&self) -> Result<bool, String> {
        if self.avariado.load(SeqCst) { Err("o cofre não abre".into()) } else { Ok(self.chave.lock().unwrap().is_some()) }
    }
    fn guardar(&self, chave: &str) -> Result<(), String> {
        if self.avariado.load(SeqCst) {
            return Err("o cofre não abre".into());
        }
        *self.chave.lock().unwrap() = Some(chave.into());
        Ok(())
    }
    fn apagar(&self) -> Result<(), String> {
        *self.chave.lock().unwrap() = None;
        Ok(())
    }
}

const CHAVE: &str = "sk-ant-api03-SEGREDO";

fn pedir(app: &Aplicacao, f: impl FnOnce(&mut PedidoDefinicoes)) -> Result<DefinicoesDto, ErroUi> {
    let mut p = PedidoDefinicoes::default();
    f(&mut p);
    app.mudar_definicoes(p)
}

fn tudo_o_que_ha_no_disco(p: &Path) -> String {
    let mut t = String::new();
    for e in nucleo::disco::listar(p).unwrap() {
        t += &if e.pasta { tudo_o_que_ha_no_disco(&e.caminho) } else { String::from_utf8_lossy(&fs::read(&e.caminho).unwrap()).into_owned() };
    }
    t
}

#[test]
fn as_definicoes_comecam_como_no_mac_e_os_modelos_e_os_textos_sao_os_dele() {
    let b = banco();
    b.sistema.gpu.store(true, SeqCst);
    let d = b.app.definicoes().unwrap();
    assert_eq!((d.motor.as_str(), d.modelo_claude.as_str(), d.esforco.as_str(), d.caminho_claude.as_str()), ("claudeCode", "claude-sonnet-5-5", "high", ""));
    assert_eq!((d.pasta.as_str(), d.usa_a_por_defeito, d.tem_chave), (s(&b.raiz).as_str(), true, false));
    let swift = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Apontamentos/Services/Definicoes.swift")).unwrap();
    assert_eq!(d.modelos_claude.len(), swift.matches("(\"claude-").count());
    for m in &d.modelos_claude {
        assert!(swift.contains(&format!("(\"{}\", \"{}\")", m.valor, m.nome)), "{m:?}");
    }
    for e in &d.esforcos {
        assert!(swift.contains(&format!("case .{}: \"{}\"", e.valor, e.nome)), "{e:?}");
    }
    assert_eq!(d.esforcos.len(), 5);
    let turbo = &d.modelos[0];
    assert!(turbo.sugerido && turbo.escolhido && !turbo.descarregado && !d.modelos[1].escolhido);
    // Ver não grava nada.
    assert!(!b.pasta.caminho("Recap/definicoes.json").exists());
}

#[test]
fn mudar_o_claude_grava_se_e_o_que_nao_existe_recusa_se() {
    let b = banco();
    let d = pedir(&b.app, |p| (p.motor, p.modelo_claude, p.esforco) = (Some("api".into()), Some("claude-opus-5-5".into()), Some("max".into()))).unwrap();
    assert_eq!((d.motor.as_str(), d.modelo_claude.as_str(), d.esforco.as_str()), ("api", "claude-opus-5-5", "max"));
    let gravadas = fs::read_to_string(b.pasta.caminho("Recap/definicoes.json")).unwrap();
    assert!(gravadas.contains("claude-opus-5-5"));
    assert_eq!(pedir(&b.app, |p| p.modelo_claude = Some("outro".into())).unwrap_err().codigo, "definicoes");
    assert_eq!(pedir(&b.app, |p| p.motor = Some("outro".into())).unwrap_err().codigo, "definicoes");
    assert_eq!(pedir(&b.app, |p| p.esforco = Some("outro".into())).unwrap_err().codigo, "definicoes");
    assert_eq!(fs::read_to_string(b.pasta.caminho("Recap/definicoes.json")).unwrap(), gravadas);
}

#[test]
fn a_chave_da_api_nunca_vai_para_um_ficheiro_nem_volta_a_interface() {
    let b = banco();
    b.app.guardar_chave(format!("  {CHAVE}\n")).unwrap();
    assert_eq!(b.cofre.chave.lock().unwrap().as_deref(), Some(CHAVE));
    pedir(&b.app, |p| p.motor = Some("api".into())).unwrap();
    let d = b.app.definicoes().unwrap();
    assert!(d.tem_chave);
    let visto = format!("{d:?}{}{:?}", serde_json::to_string(&d).unwrap(), b.app.preparacao(false).unwrap());
    assert!(!visto.contains("SEGREDO"));
    assert!(!tudo_o_que_ha_no_disco(&b.pasta.0).contains("SEGREDO"));

    // Nem num erro: nem a que não serve, nem a que o cofre não aceitou.
    for ma in ["", "   ", "sk-ant SEGREDO", "SEGREDO\u{0}x", "SEGREDOé", &"SEGREDO".repeat(400)] {
        let e = b.app.guardar_chave(ma.into()).unwrap_err();
        assert!(e.codigo == "chave" && !e.mensagem.contains("SEGREDO"), "{e:?}");
    }
    assert_eq!(b.cofre.chave.lock().unwrap().as_deref(), Some(CHAVE), "a que lá estava fica");
    b.app.apagar_chave().unwrap();
    assert!(!b.app.definicoes().unwrap().tem_chave);
    b.cofre.avariado.store(true, SeqCst);
    assert!(b.app.guardar_chave(CHAVE.into()).unwrap_err().mensagem.contains("o cofre não abre"));
    assert_eq!(b.app.definicoes().unwrap().chave_por_ler.as_deref(), Some("o cofre não abre"));
}

/// O Gestor de Credenciais a sério, com outro nome para não tocar na chave de ninguém.
#[cfg(windows)]
#[test]
fn o_gestor_de_credenciais_guarda_troca_e_apaga() {
    use recap_lib::plataforma::credenciais::GestorDeCredenciais;
    let g = GestorDeCredenciais::com_nome(windows::core::w!("Recap: teste automático"));
    g.apagar().unwrap();
    assert_eq!((g.chave_api(), g.tem_chave()), (None, Ok(false)));
    for chave in [CHAVE, "outra-mais-curta"] {
        g.guardar(chave).unwrap();
        assert_eq!((g.chave_api().as_deref(), g.tem_chave()), (Some(chave), Ok(true)));
    }
    g.apagar().unwrap();
    g.apagar().unwrap();
    assert_eq!(g.tem_chave(), Ok(false));
}

// MARK: A pasta das aulas

#[test]
fn mudar_a_pasta_recarrega_a_biblioteca_sem_mover_nada() {
    let b = banco();
    let a = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    let outra = b.pasta.caminho("Outras");
    escrever_aula(&outra.join("Física/2026-10-02_Ondas"), "Ondas", dia(2026, 10, 2));
    assert_eq!(b.app.cadeiras("").unwrap().cadeiras[0].nome, "Álgebra");

    let p = b.app.propor_pasta(outra.clone()).unwrap().unwrap();
    assert_eq!((p.pasta.as_str(), p.cadeiras, p.aulas, p.vazia), (s(&outra).as_str(), 1, 1, false));
    assert_eq!(b.app.cadeiras("").unwrap().cadeiras[0].nome, "Álgebra", "propor ainda não muda");
    b.app.mudar_pasta(false).unwrap();
    assert_eq!(b.app.cadeiras("").unwrap().cadeiras[0].nome, "Física");
    assert!(a.join("aula.json").exists());
    assert!(!b.app.definicoes().unwrap().usa_a_por_defeito);
    // A aula da pasta antiga já não é desta biblioteca.
    assert_eq!(b.app.aula(&s(&a)).unwrap_err().codigo, "caminho");

    // A vigia passou para a nova.
    b.app.cursos().unwrap();
    b.avisos.lock().unwrap().clear();
    escrever_aula(&outra.join("Física/2026-10-09_Som"), "Som", dia(2026, 10, 9));
    ate("a vigia ver a pasta nova", || b.avisos.lock().unwrap().contains(&Aviso::PastaMudou));

    b.app.mudar_pasta(true).unwrap();
    assert!(b.app.definicoes().unwrap().usa_a_por_defeito);
    assert_eq!(b.app.cadeiras("").unwrap().cadeiras[0].nome, "Álgebra");
    assert!(b.app.propor_pasta(b.raiz.clone()).unwrap().is_none(), "é a mesma");
    assert_eq!(b.app.propor_pasta(b.raiz.join("Álgebra")).unwrap_err().codigo, "pasta");
    assert_eq!(b.app.mudar_pasta(false).unwrap_err().codigo, "pasta", "não há nenhuma proposta");
}

#[test]
fn a_pasta_do_recap_no_icloud_encontra_se_sozinha() {
    let b = banco();
    let contentor = b.pasta.caminho("iCloudDrive/iCloud~pt~danielrodrigues~Recap");
    assert_eq!(b.app.pasta_do_icloud().unwrap(), None);
    assert_eq!(b.app.propor_pasta_do_icloud().unwrap_err().codigo, "pasta");
    // Ainda a chegar: sem nenhuma aula, não se propõe.
    fs::create_dir_all(contentor.join("Documents/_recap")).unwrap();
    assert_eq!(b.app.pasta_do_icloud().unwrap(), None);

    // Sem a pasta `Documents`, como o Windows costuma mostrar.
    escrever_aula(&contentor.join("Física/2026-10-02_Ondas"), "Ondas", dia(2026, 10, 2));
    assert_eq!(b.app.pasta_do_icloud().unwrap(), Some(s(&contentor)));
    fs::remove_dir_all(contentor.join("Física")).unwrap();

    // Com ela, e com as aulas dentro de um curso.
    let documentos = contentor.join("Documents");
    escrever_aula(&documentos.join("Engenharia/Física/2026-10-02_Ondas"), "Ondas", dia(2026, 10, 2));
    assert_eq!(b.app.pasta_do_icloud().unwrap(), Some(s(&documentos)));

    // Vê-la não toma o lugar da que se está a escolher.
    let outra = b.pasta.caminho("Outras");
    escrever_aula(&outra.join("Química/2026-10-03_Sais"), "Sais", dia(2026, 10, 3));
    b.app.propor_pasta(outra.clone()).unwrap();
    b.app.pasta_do_icloud().unwrap();
    b.app.mudar_pasta(false).unwrap();
    assert_eq!(b.app.definicoes().unwrap().pasta, s(&outra));

    assert_eq!(b.app.propor_pasta_do_icloud().unwrap().unwrap().pasta, s(&documentos));
    b.app.mudar_pasta(false).unwrap();
    assert_eq!(b.app.definicoes().unwrap().pasta, s(&documentos));
    assert_eq!(b.app.pasta_do_icloud().unwrap(), None, "já é a de agora");
}

#[test]
fn com_uma_aula_na_fila_ou_a_editar_a_pasta_nao_muda() {
    let b = banco();
    let outra = b.pasta.caminho("Outras");
    fs::create_dir_all(&outra).unwrap();
    let portao = b.servicos.prender_o_motor();
    let v = b.oferecer("aula.mp4");
    let aula = b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap().pasta;
    portao.esperar_chegada();
    assert!(b.app.propor_pasta(outra.clone()).unwrap().unwrap().vazia);
    let e = b.app.mudar_pasta(false).unwrap_err();
    assert!(e.codigo == "ocupada" && e.mensagem.contains("Espera que a aula em curso acabe"), "{e:?}");
    assert!(b.app.definicoes().unwrap().usa_a_por_defeito);
    portao.abrir();
    ate("acabar", || b.job_da(&aula).estado == "concluido");

    b.app.a_editar(true);
    assert!(b.app.mudar_pasta(false).unwrap_err().mensagem.contains("editar"));
    b.app.a_editar(false);
    // A pasta proposta continua a valer, e os trabalhos parados saem da fila com as aulas deles.
    b.app.mudar_pasta(false).unwrap();
    assert!(b.app.fila_estado(None).unwrap().jobs.is_empty());
    assert!(b.app.cadeiras("").unwrap().cadeiras.is_empty());
}

/// Com o disco das aulas desligado a fila ainda não se leu, e por isso nada impede de mudar de pasta: o `fila.json` não pode ficar sem os
/// apontamentos que o Claude já escreveu para uma aula da pasta antiga.
#[test]
fn mudar_de_pasta_com_a_antiga_em_falta_nao_perde_os_apontamentos_por_guardar() {
    let b = banco();
    let aula = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    com_transcricao(&aula);
    b.app.cadeiras("").unwrap();
    fs::write(aula.join("apontamentos.md"), "antigos").unwrap();
    fs::create_dir_all(aula.join("apontamentos.anterior.md/ocupado")).unwrap();
    b.servicos.claude.responder(comum::claude_fingido::resposta("# matrizes\n\nX"));
    b.app.gerar_apontamentos(&s(&aula)).unwrap();
    ate("falhar", || b.job_da(&s(&aula)).estado == "falhou");
    fs::remove_dir_all(aula.join("apontamentos.anterior.md")).unwrap();
    let outra = b.pasta.caminho("Outras");
    fs::create_dir_all(&outra).unwrap();
    b.app.propor_pasta(outra.clone()).unwrap();
    assert!(b.app.mudar_pasta(false).unwrap_err().mensagem.contains("falta gravar"));
    b.app.terminar();

    let fora = b.pasta.caminho("Desligado");
    fs::rename(&b.raiz, &fora).unwrap();
    let app = atualizacoes::banco_em(&b, "Recap/fila.json");
    assert_eq!(app.cursos().unwrap_err().codigo, "semPasta");
    app.propor_pasta(outra).unwrap();
    app.mudar_pasta(false).unwrap();
    *b.servicos.raiz.lock().unwrap() = b.pasta.caminho("Outras");
    app.cursos().unwrap();
    let job = || app.fila_estado(None).unwrap().jobs.remove(0);
    assert!(job().estado == "falhou" && job().por_guardar, "{:?}", job());
    fs::rename(&fora, &b.raiz).unwrap();
    app.fila_repetir(&job().id).unwrap();
    ate("guardarem-se", || job().estado == "concluido");
    assert!(fs::read_to_string(aula.join("apontamentos.md")).unwrap().contains("Matrizes"));
    assert_eq!(b.servicos.claude.pedidos_de_notas(), 1);
}

#[test]
fn lembram_se_todas_as_pastas_que_ja_tiveram_aulas() {
    let b = banco();
    b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    b.app.cadeiras("").unwrap();
    let outra = b.pasta.caminho("Outras");
    escrever_aula(&outra.join("Física/2026-10-02_Ondas"), "Ondas", dia(2026, 10, 2));
    b.app.propor_pasta(outra.clone()).unwrap();
    b.app.mudar_pasta(false).unwrap();
    b.app.cadeiras("").unwrap();
    fs::rename(&b.raiz, b.pasta.caminho("Fora")).unwrap();
    // De volta à de origem, que entretanto saiu do sítio: não é uma primeira vez.
    b.app.mudar_pasta(true).unwrap();
    assert_eq!(b.app.cursos().unwrap_err().codigo, "semPasta");
    assert!(!b.raiz.exists());
    let d = DefinicoesGuardadas::nova(b.pasta.caminho("Recap/definicoes.json"), b.raiz.clone());
    assert!(d.ja_teve_aulas(&b.raiz) && d.ja_teve_aulas(&outra));
}

// MARK: O modelo

#[test]
fn cada_modelo_descarrega_se_escolhe_se_e_apaga_se() {
    let b = banco_com(Box::new(|m, pasta, _, _| {
        fs::create_dir_all(pasta).unwrap();
        let f = fs::File::create(pasta.join(m.ficheiro())).unwrap();
        f.set_len(m.bytes()).unwrap();
        Ok(pasta.join(m.ficheiro()))
    }));
    b.sistema.gpu.store(true, SeqCst);
    let small = ModeloWhisper::SmallQ5.ficheiro();
    let do_small = || b.app.definicoes().unwrap().modelos.into_iter().find(|m| m.id == small).unwrap();
    b.app.modelo_descarregar_este(small).unwrap();
    ate("descarregar", || do_small().descarregado);
    // Descarregar um não é escolhê-lo.
    assert!(!do_small().escolhido && b.app.definicoes().unwrap().modelos[0].escolhido);
    let d = pedir(&b.app, |p| p.modelo_whisper = Some(small.into())).unwrap();
    assert!(d.modelos[1].escolhido && !d.modelos[1].sugerido);
    assert_eq!(pedir(&b.app, |p| p.modelo_whisper = Some("../x".into())).unwrap_err().codigo, "definicoes");

    let portao = b.servicos.prender_o_motor();
    b.app.importar_video(b.pedido(&b.oferecer("aula.mp4"), "Cálculo")).unwrap();
    portao.esperar_chegada();
    assert_eq!(b.app.modelo_apagar(small).unwrap_err().codigo, "ocupada");
    portao.abrir();
    ate("acabar", || b.app.fila_estado(None).unwrap().jobs[0].estado == "concluido");
    b.app.modelo_apagar(small).unwrap();
    assert!(!do_small().descarregado);
    assert_eq!(b.app.modelo_apagar("../definicoes.json").unwrap_err().codigo, "definicoes");
}

// MARK: O curso e a cadeira

#[test]
fn as_preferencias_do_curso_gravam_se_so_quando_se_mudam() {
    let b = banco();
    let f = b.raiz.join("_recap/definicoes.json");
    let d = b.app.preferencias("").unwrap();
    assert_eq!((d.idioma.as_str(), d.lingua.as_str(), d.organizacao.as_str(), &d.inicios[..], d.duracao), ("es", "pt-PT", "anoESemestre", &[9, 2][..], 4));
    b.app.mudar_preferencias("", PedidoPreferencias::default()).unwrap();
    b.app.mudar_preferencias("", PedidoPreferencias { idioma: Some("es".into()), ..Default::default() }).unwrap();
    assert!(!f.exists());
    let d = b.app.mudar_preferencias("", PedidoPreferencias { idioma: Some("pt".into()), inicios: Some(vec![9, 1, 4]), ..Default::default() }).unwrap();
    assert_eq!((d.idioma.as_str(), &d.inicios[..]), ("pt", &[9, 1, 4][..]));
    assert_eq!(b.app.cadeiras("").unwrap().periodo, "trimestre");
    for mau in [
        PedidoPreferencias { idioma: Some("xx".into()), ..Default::default() },
        PedidoPreferencias { lingua: Some("xx".into()), ..Default::default() },
        PedidoPreferencias { organizacao: Some("xx".into()), ..Default::default() },
        PedidoPreferencias { inicios: Some(vec![13]), ..Default::default() },
        PedidoPreferencias { duracao: Some(0), ..Default::default() },
    ] {
        assert_eq!(b.app.mudar_preferencias("", mau).unwrap_err().codigo, "preferencias");
    }
    escrever(&f, "{ a meio");
    assert!(b.app.preferencias("").unwrap().por_ler.is_some());
    let e = b.app.mudar_preferencias("", PedidoPreferencias { idioma: Some("en".into()), ..Default::default() }).unwrap_err();
    assert!(e.codigo == "porLer" && e.mensagem.contains("_recap/definicoes.json"), "{e:?}");
    assert_eq!(fs::read_to_string(&f).unwrap(), "{ a meio");
}

#[test]
fn editar_a_cadeira_muda_so_o_que_se_pediu() {
    let b = banco();
    let cadeira = b.raiz.join("Álgebra");
    escrever(&cadeira.join("cadeira.json"), r#"{"glossario":"a","idioma":"ca","futuro":1.50}"#);
    let c = b.app.cadeira_editavel(&s(&cadeira)).unwrap();
    assert_eq!((c.glossario.as_str(), c.idioma.as_str(), c.cor, c.idioma_do_curso.as_str()), ("a", "", None, "es"));
    let pedido = |f: &dyn Fn(&mut PedidoCadeira)| {
        let mut p = PedidoCadeira { pasta: s(&cadeira), glossario: None, idioma: None, cor: None };
        f(&mut p);
        b.app.guardar_cadeira(p)
    };
    pedido(&|p| (p.glossario, p.cor) = (Some("a\nb = c".into()), Some(2))).unwrap();
    let texto = fs::read_to_string(cadeira.join("cadeira.json")).unwrap();
    // A língua que esta versão não conhece continua lá.
    assert!(texto.contains("\"ca\"") && texto.contains("1.50") && texto.contains("a\\nb = c") && texto.contains("\"cor\": 2"), "{texto}");
    pedido(&|p| (p.idioma, p.cor) = (Some("pt".into()), Some(-1))).unwrap();
    assert_eq!(b.app.cadeiras("").unwrap().cadeiras[0].idioma, "pt");
    assert_eq!(b.app.cadeiras("").unwrap().cadeiras[0].cor, None);
    pedido(&|p| p.idioma = Some("".into())).unwrap();
    assert!(!fs::read_to_string(cadeira.join("cadeira.json")).unwrap().contains("idioma"));
    assert_eq!(pedido(&|p| p.idioma = Some("xx".into())).unwrap_err().codigo, "cadeira");
    assert_eq!(pedido(&|p| p.cor = Some(8)).unwrap_err().codigo, "cadeira");
    let fora = b.pasta.caminho("Fora");
    fs::create_dir_all(&fora).unwrap();
    let p = PedidoCadeira { pasta: s(&fora), glossario: Some("x".into()), idioma: None, cor: None };
    assert_eq!(b.app.guardar_cadeira(p).unwrap_err().codigo, "caminho");
    escrever(&cadeira.join("cadeira.json"), "{ a meio");
    assert_eq!(b.app.cadeira_editavel(&s(&cadeira)).unwrap_err().codigo, "porLer");
    assert_eq!(pedido(&|p| p.glossario = Some("x".into())).unwrap_err().codigo, "porLer");
}
