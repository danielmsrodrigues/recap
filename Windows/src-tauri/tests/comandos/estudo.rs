//! O painel Estudo: perguntar, exercícios e materiais.

use super::*;
use comum::servicos_fingidos::Portao;
use nucleo::claude::{Bloco, Esforco, Evento};
use nucleo::disco::ler_perguntas;
use nucleo::prompts::SISTEMA_EXERCICIOS;

fn com_sessao(b: &Banco) {
    *b.sistema.claude.lock().unwrap() = Some("/x/claude".into());
    b.sistema.sessao.store(true, SeqCst);
}

/// Uma aula transcrita e o Claude pronto.
fn pronta(b: &Banco, n: u32) -> PathBuf {
    com_sessao(b);
    let a = b.aula("Álgebra", &format!("2026-10-{n:02}_Aula {n}"), &format!("Aula {n}"), dia(2026, 10, n));
    com_transcricao(&a);
    a
}

fn perguntar(b: &Banco, aula: &Path, pergunta: &str) -> Result<(), ErroUi> {
    b.app.perguntar(PedidoPergunta { aula: s(aula), pergunta: pergunta.into(), citacao: None })
}

fn pedidos(b: &Banco, aula: &Path) -> Vec<PedidoEstudoDto> {
    b.app.estudo_pedidos(&s(aula))
}

fn acabar(b: &Banco, aula: &Path) {
    ate("o pedido acabar", || pedidos(b, aula).is_empty());
}

fn falhou(b: &Banco, aula: &Path) -> PedidoEstudoDto {
    ate("o pedido falhar", || pedidos(b, aula).iter().any(|p| p.estado != "aCorrer"));
    pedidos(b, aula).remove(0)
}

/// Um Claude que fica à espera do portão a meio de cada resposta.
fn com_portao(b: &Banco) -> Arc<Portao> {
    let portao = Arc::new(Portao::default());
    let p = portao.clone();
    b.servicos.claude.a_meio(move |_, cancelado| {
        p.passar(cancelado);
    });
    portao
}

#[test]
fn a_resposta_junta_se_as_do_mac_e_o_pedido_leva_a_conversa_com_esforco_medio() {
    let b = banco();
    let a = pronta(&b, 1);
    escrever(&a.join("apontamentos.md"), "\u{feff}# Aula 1\n\n## Resumo\nX.");
    escrever(&a.join("anexos-chat/folha.txt"), "do iPhone");
    escrever(
        &a.join("perguntas.json"),
        r#"[{"id":"0A1B2C3D-0000-4000-8000-0000000000AA","pergunta":"Antes?","resposta":"Sim.","data":"2026-10-24T14:07:00Z","anexos":["folha.txt"],"futuro":1.50}]"#,
    );
    b.servicos.claude.responder(resposta("  Resposta [00:02].\n"));
    let citacao = Some(CitacaoDto { texto: "A derivada.".into(), origem: "transcricao".into(), inicio: Some(0.0) });
    b.app.perguntar(PedidoPergunta { aula: s(&a), pergunta: " ".into(), citacao: citacao.clone() }).unwrap();
    acabar(&b, &a);

    let lido = b.app.estudo(&s(&a)).unwrap();
    assert_eq!((lido.perguntas.len(), lido.perguntas_por_ler), (2, None));
    let nova = &lido.perguntas[1];
    assert_eq!((nova.pergunta.as_str(), nova.resposta.as_str(), &nova.citacao), ("Explica este trecho", "Resposta [00:02].", &citacao));
    assert_eq!(lido.perguntas[0].anexos, ["folha.txt"]);
    let texto = ler_texto(&a.join("perguntas.json")).unwrap();
    assert!(texto.contains("1.50") && texto.contains("folha.txt"), "{texto}");

    let p = b.servicos.claude.pedidos.lock().unwrap();
    assert_eq!((p.len(), p[0].esforco), (1, Esforco::Medium));
    assert!(p[0].sistema.starts_with("Respondes às perguntas") && !p[0].sistema.contains("{{"));
    let tudo = p[0].conteudo.iter().filter_map(|x| if let Bloco::Texto(t) = x { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join("\n====\n");
    for t in ["## Resumo\nX.", "- [Aula 1](#aula-1)\n  - [Resumo](#resumo)", "Pergunta: Antes?\n(Juntou: \"folha.txt\")", "do iPhone", "dito aos [00:00]:\n\n<trecho>\nA derivada.\n</trecho>\n\nExplica este trecho"] {
        assert!(tudo.contains(t), "falta {t:?} em {tudo}");
    }
    assert!(b.avisos.lock().unwrap().contains(&Aviso::Estudo));
}

#[test]
fn responde_se_enquanto_a_fila_trabalha_e_a_resposta_continua_ao_mudar_de_aula() {
    let b = banco();
    let (a, outra) = (pronta(&b, 1), pronta(&b, 2));
    let portao = com_portao(&b);
    b.servicos.claude.eventos.lock().unwrap().extend([Evento::Texto("não vale".into()), Evento::Recomecar, Evento::Texto("Uma ".into()), Evento::Texto("resposta".into())]);
    b.servicos.claude.responder(resposta("Uma resposta."));
    // A fila fica presa a gerar os apontamentos da outra aula, e mesmo assim responde-se.
    b.app.gerar_apontamentos(&s(&outra)).unwrap();
    portao.esperar_chegada();
    perguntar(&b, &a, "Porquê?").unwrap();
    ate("chegar o texto", || pedidos(&b, &a).first().is_some_and(|p| p.texto == "Uma resposta"));
    let p = pedidos(&b, &a).remove(0);
    assert_eq!((p.tipo.as_str(), p.estado.as_str(), p.pergunta.as_deref(), p.erro), ("pergunta", "aCorrer", Some("Porquê?"), None));
    assert!(pedidos(&b, &outra).is_empty());
    // Uma de cada vez por aula; exercícios podem ir ao mesmo tempo, e outra aula também.
    assert_eq!(perguntar(&b, &a, "E esta?").unwrap_err().codigo, "ocupado");
    perguntar(&b, &outra, "Outra?").unwrap();
    b.app.gerar_exercicios(&s(&a)).unwrap();
    assert_eq!(b.app.gerar_exercicios(&s(&a)).unwrap_err().codigo, "ocupado");
    // O resto das respostas, seja qual for a ordem por que se leem.
    for _ in 0..3 {
        b.servicos.claude.responder(resposta("Uma resposta."));
    }
    portao.abrir();
    acabar(&b, &a);
    acabar(&b, &outra);
    assert_eq!(b.app.estudo(&s(&a)).unwrap().perguntas[0].resposta, "Uma resposta.");
    assert_eq!(b.app.estudo(&s(&outra)).unwrap().perguntas[0].pergunta, "Outra?");
    assert!(b.app.estudo(&s(&a)).unwrap().exercicios.is_some());
}

#[test]
fn uma_pergunta_falhada_guarda_o_texto_e_tenta_se_de_novo() {
    let b = banco();
    let a = pronta(&b, 1);
    b.servicos.claude.responder(Err(ErroClaude::Falhou("rebentou".into())));
    let citacao = Some(CitacaoDto { texto: "x".into(), origem: "apontamentos".into(), inicio: None });
    b.app.perguntar(PedidoPergunta { aula: s(&a), pergunta: "Porquê?".into(), citacao: citacao.clone() }).unwrap();
    let p = falhou(&b, &a);
    assert_eq!((p.estado.as_str(), p.pergunta.as_deref(), &p.citacao), ("falhou", Some("Porquê?"), &citacao));
    assert!(p.erro.unwrap().contains("rebentou"));
    assert!(!a.join("perguntas.json").exists());

    b.servicos.claude.responder(resposta("Agora sim."));
    b.app.repetir_estudo(&s(&a), "pergunta").unwrap();
    acabar(&b, &a);
    let lida = &b.app.estudo(&s(&a)).unwrap().perguntas[0];
    assert_eq!((lida.pergunta.as_str(), &lida.citacao), ("Porquê?", &citacao));

    b.servicos.claude.responder(Err(ErroClaude::RespostaVazia));
    perguntar(&b, &a, "Outra?").unwrap();
    falhou(&b, &a);
    b.app.esquecer_estudo(&s(&a), "pergunta").unwrap();
    assert!(pedidos(&b, &a).is_empty());
}

#[test]
fn parar_uma_resposta_nao_deixa_nada_e_pode_perguntar_se_logo_outra() {
    let b = banco();
    let a = pronta(&b, 1);
    let portao = com_portao(&b);
    perguntar(&b, &a, "Porquê?").unwrap();
    portao.esperar_chegada();
    assert!(b.app.cancelar_estudo(&s(&a), "pergunta").unwrap());
    assert!(pedidos(&b, &a).is_empty() && !a.join("perguntas.json").exists());
    // Sem nada a correr, não há nada que parar.
    assert!(!b.app.cancelar_estudo(&s(&a), "pergunta").unwrap());
    b.servicos.claude.responder(resposta("R."));
    portao.abrir();
    perguntar(&b, &a, "E agora?").unwrap();
    acabar(&b, &a);
    assert_eq!(b.app.estudo(&s(&a)).unwrap().perguntas.len(), 1);
}

#[test]
fn uma_resposta_paga_que_nao_se_guarda_fica_a_vista_e_volta_a_guardar_se_sem_pedir_outra() {
    let b = banco();
    let a = pronta(&b, 1);
    let portao = com_portao(&b);
    b.servicos.claude.responder(resposta("Uma resposta paga."));
    perguntar(&b, &a, "Porquê?").unwrap();
    portao.esperar_chegada();
    // Enquanto se respondia, o ficheiro deixou de se ler (a chegar da nuvem).
    let f = a.join("perguntas.json");
    escrever(&f, "a meio de chegar");
    portao.abrir();
    let p = falhou(&b, &a);
    assert_eq!((p.estado.as_str(), p.texto.as_str()), ("porGuardar", "Uma resposta paga."));
    assert_eq!(fs::read_to_string(&f).unwrap(), "a meio de chegar");
    b.app.arranque();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("respostaPorGuardar"));
    // Outra pergunta não a pode deitar fora, nem "parar".
    assert_eq!(perguntar(&b, &a, "Outra?").unwrap_err().codigo, "porGuardar");
    assert!(!b.app.cancelar_estudo(&s(&a), "pergunta").unwrap());
    assert_eq!(pedidos(&b, &a).len(), 1);

    escrever(&f, r#"[{"id":"0A1B2C3D-0000-4000-8000-0000000000AA","pergunta":"Do Mac?","resposta":"Sim.","data":"2026-10-24T14:07:00Z"}]"#);
    let pedido = std::time::Instant::now();
    b.app.repetir_estudo(&s(&a), "pergunta").unwrap();
    acabar(&b, &a);
    assert!(pedido.elapsed() < Duration::from_secs(10), "é já, e não na próxima tentativa do Recap");
    let lidas: Vec<_> = ler_perguntas(&a).unwrap().into_iter().map(|p| p.resposta).collect();
    assert_eq!(lidas, ["Sim.", "Uma resposta paga."]);
    assert_eq!(b.servicos.claude.pedidos.lock().unwrap().len(), 1, "não se pediu outra vez");
}

#[test]
fn sem_se_lerem_as_perguntas_anteriores_nem_se_pergunta_ao_claude() {
    let b = banco();
    let a = pronta(&b, 1);
    escrever(&a.join("perguntas.json"), "a meio de chegar");
    perguntar(&b, &a, "Porquê?").unwrap();
    let p = falhou(&b, &a);
    assert!(p.erro.unwrap().starts_with("As perguntas anteriores ainda não se conseguem ler"));
    assert!(b.servicos.claude.pedidos.lock().unwrap().is_empty());
    let lido = b.app.estudo(&s(&a)).unwrap();
    assert!(lido.perguntas.is_empty() && lido.perguntas_por_ler.is_some());
}

#[test]
fn sem_se_ver_a_sessao_pede_se_na_mesma_e_a_fila_tambem() {
    let b = banco();
    let a = pronta(&b, 1);
    b.sistema.sessao.store(false, SeqCst);
    b.servicos.claude.responder(resposta("R."));
    perguntar(&b, &a, "Porquê?").unwrap();
    acabar(&b, &a);
    b.servicos.claude.responder(resposta("# Exercícios"));
    b.app.gerar_exercicios(&s(&a)).unwrap();
    acabar(&b, &a);
    b.servicos.claude.responder(resposta("# Notas"));
    b.app.gerar_apontamentos(&s(&a)).unwrap();
    ate("a fila acabar", || b.job_da(&s(&a)).estado == "concluido");
}

#[test]
fn sem_mudar_de_pasta_a_meio_de_uma_resposta_nem_com_uma_por_guardar() {
    let b = banco();
    let a = pronta(&b, 1);
    let outra = b.pasta.caminho("Outras");
    fs::create_dir_all(&outra).unwrap();
    b.app.propor_pasta(outra).unwrap();
    let recusada = |com: &str| {
        let e = b.app.mudar_pasta(false).unwrap_err();
        assert!(e.codigo == "ocupada" && e.mensagem.contains(com), "{e:?}");
    };
    let portao = com_portao(&b);
    b.app.gerar_exercicios(&s(&a)).unwrap();
    portao.esperar_chegada();
    recusada("Espera que o Claude acabe");
    assert!(b.app.cancelar_estudo(&s(&a), "exercicios").unwrap());
    b.servicos.claude.responder(resposta("Paga."));
    perguntar(&b, &a, "Porquê?").unwrap();
    ate("chegar ao Claude", || b.servicos.claude.pedidos.lock().unwrap().len() == 2);
    escrever(&a.join("perguntas.json"), "a meio de chegar");
    portao.abrir();
    assert_eq!(falhou(&b, &a).estado, "porGuardar");
    recusada("falta gravar");
    b.app.esquecer_estudo(&s(&a), "pergunta").unwrap();
    // Uma falhada não impede, e sai com a pasta dela.
    perguntar(&b, &a, "Outra?").unwrap();
    assert_eq!(falhou(&b, &a).estado, "falhou");
    b.app.mudar_pasta(false).unwrap();
    assert!(pedidos(&b, &a).is_empty());
}

#[test]
fn uma_resposta_pedida_em_pdf_guarda_se_com_o_nome_do_titulo_dela() {
    let b = banco();
    let a = pronta(&b, 1);
    escrever(&a.join("apontamentos.md"), "# Notas");
    for r in ["<!-- pdf -->\n\n# Regras: as 3\n\nTexto.", "Normal."] {
        b.servicos.claude.responder(resposta(r));
        perguntar(&b, &a, "?").unwrap();
        acabar(&b, &a);
    }
    let l = b.app.estudo(&s(&a)).unwrap().perguntas;
    assert_eq!(b.app.nome_da_resposta(&s(&a), &l[0].id).unwrap(), "Regras- as 3.pdf");
    assert_eq!(b.app.nome_da_resposta(&s(&a), &l[1].id).unwrap_err().codigo, "exportar");
    let f = b.pasta.caminho("regras.pdf");
    let d = b.app.escolhido_para_resposta(&s(&a), &l[0].id, f.clone()).unwrap();
    b.app
        .exportar_pdf(&d.id, &|md, _| {
            assert_eq!(md, "# Regras: as 3\n\nTexto.");
            Ok(b"%PDF-1.7".to_vec())
        })
        .unwrap();
    assert_eq!(fs::read(f).unwrap(), b"%PDF-1.7");
    assert!(!a.join("apontamentos.pdf").exists(), "esse é só o dos apontamentos");
}

#[test]
fn sem_claude_code_ou_com_ele_em_pausa_diz_se_antes_de_enviar() {
    let b = banco();
    let a = pronta(&b, 1);
    *b.sistema.claude.lock().unwrap() = None;
    assert_eq!(b.app.gerar_exercicios(&s(&a)).unwrap_err().codigo, "semClaude");

    com_sessao(&b);
    let outra = pronta(&b, 2);
    b.servicos.claude.responder(Err(ErroClaude::Limite { reinicia_em: None }));
    b.app.gerar_apontamentos(&s(&outra)).unwrap();
    ate("a fila ficar em pausa", || b.app.fila_estado(None).unwrap().pausa.is_some());
    let e = perguntar(&b, &a, "Porquê?").unwrap_err();
    assert_eq!((e.codigo.as_str(), Some(e.mensagem)), ("pausa", b.app.fila_estado(None).unwrap().pausa));
    assert!(pedidos(&b, &a).is_empty());

    // Sem transcrição, ou sem nada escrito, também não há o que enviar.
    let vazia = b.aula("Álgebra", "2026-10-05_Aula 5", "Aula 5", dia(2026, 10, 5));
    b.servicos.claude.responder(resposta("x"));
    b.app.fila_retomar().unwrap();
    ate("a fila acabar", || b.app.fila_estado(None).unwrap().jobs.iter().all(|j| j.estado != "aCorrer" && j.estado != "emEspera"));
    perguntar(&b, &vazia, "Porquê?").unwrap();
    assert_eq!(falhou(&b, &vazia).erro.as_deref(), Some("Esta aula ainda não tem transcrição."));
    assert_eq!(perguntar(&b, &a, "  ").unwrap_err().codigo, "pergunta");
}

#[test]
fn os_exercicios_guardam_os_anteriores_e_usam_o_esforco_das_definicoes() {
    let b = banco();
    let a = pronta(&b, 1);
    escrever(&a.join("exercicios.md"), "# Antigos");
    b.servicos.opcoes.lock().unwrap().esforco = Esforco::Xhigh;
    b.servicos.claude.responder(resposta("# Exercícios: Aula 1\n"));
    b.app.gerar_exercicios(&s(&a)).unwrap();
    acabar(&b, &a);
    assert_eq!(b.app.estudo(&s(&a)).unwrap().exercicios.as_deref(), Some("# Exercícios: Aula 1"));
    assert_eq!(ler_texto(&a.join("exercicios.anterior.md")).unwrap(), "# Antigos");
    let p = b.servicos.claude.pedidos.lock().unwrap();
    assert_eq!(p[0].esforco, Esforco::Xhigh);
    assert_eq!(p[0].sistema[..40.min(SISTEMA_EXERCICIOS.len())], SISTEMA_EXERCICIOS[..40]);
}

#[test]
fn apagar_uma_pergunta_so_tira_essa() {
    let b = banco();
    let a = pronta(&b, 1);
    for r in ["Um.", "Dois."] {
        b.servicos.claude.responder(resposta(r));
        perguntar(&b, &a, "?").unwrap();
        acabar(&b, &a);
    }
    let id = b.app.estudo(&s(&a)).unwrap().perguntas[0].id.clone();
    b.app.apagar_pergunta(&s(&a), &id).unwrap();
    assert_eq!(b.app.estudo(&s(&a)).unwrap().perguntas.iter().map(|p| p.resposta.clone()).collect::<Vec<_>>(), ["Dois."]);
    assert!(b.app.apagar_pergunta(&s(&a), "não é um id").is_err());
}

#[test]
fn fechar_com_uma_resposta_a_meio_pergunta_primeiro_e_sair_para_o_claude() {
    let b = banco();
    let a = pronta(&b, 1);
    b.app.arranque();
    let portao = com_portao(&b);
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Fechar);
    perguntar(&b, &a, "Porquê?").unwrap();
    portao.esperar_chegada();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("aEstudar"));
    b.app.terminar();
    assert!(pedidos(&b, &a).is_empty());
    assert!(perguntar(&b, &a, "Outra?").is_err());
}

#[test]
fn com_uma_aula_a_processar_e_uma_resposta_a_meio_o_fecho_diz_as_duas() {
    let b = banco();
    let (a, outra) = (pronta(&b, 1), pronta(&b, 2));
    b.app.arranque();
    let portao = com_portao(&b);
    b.app.gerar_apontamentos(&s(&outra)).unwrap();
    portao.esperar_chegada();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("aProcessar"));
    b.app.fecho_visto();
    perguntar(&b, &a, "Porquê?").unwrap();
    assert_eq!(b.app.pedido_de_fecho(), Fecho::Perguntar("aProcessar+aEstudar"));
    // Só se fecha com os dois aceites; um a mais, que já passou, não estorva.
    let leu = |m: &[&str]| m.iter().map(|m| m.to_string()).collect::<Vec<_>>();
    assert_eq!(b.app.fechar(&leu(&["aProcessar"])), Fecho::Perguntar("aProcessar+aEstudar"));
    assert_eq!(b.app.fechar(&leu(&["aProcessar", "aEstudar", "aEditar"])), Fecho::Fechar);
    assert_eq!(b.app.falta_aceitar_para_instalar(&leu(&["aEstudar"])), ["aProcessar", "aEstudar"]);
}

// ---------------------------------------------------------------------------
// Materiais
// ---------------------------------------------------------------------------

#[test]
fn os_ficheiros_largados_que_nao_sao_videos_podem_juntar_se_a_aula() {
    let b = banco();
    let a = pronta(&b, 1);
    let (pdf, csv, video) = (b.pasta.caminho("Tema 1.pdf"), b.pasta.caminho("dados.csv"), b.video("aula.mp4"));
    escrever(&pdf, "%PDF-1");
    escrever(&csv, "a,b");
    let largados = b.app.largar_ficheiros(vec![pdf, video, csv]);
    assert_eq!((largados.videos.len(), largados.ignorados), (1, 2));
    let id = largados.materiais.unwrap();
    let r = b.app.juntar_largados(&s(&a), &id).unwrap();
    assert_eq!((r.pdfs, r.outros, r.erro), (1, 1, None));
    // Só uma vez, e só o que se largou.
    assert!(b.app.juntar_largados(&s(&a), &id).is_err());
    assert_eq!(b.app.largar_ficheiros(vec![b.video("outra.mp4")]).materiais, None);
    let vistos: Vec<_> = b.app.estudo(&s(&a)).unwrap().materiais.into_iter().map(|m| (m.id, m.nome, m.bytes, m.tipo)).collect();
    assert_eq!(
        vistos,
        [("slides-professor.pdf".into(), "Tema 1.pdf".into(), 6.0, "pdf".into()), ("materiais/dados.csv".into(), "dados.csv".to_string(), 3.0, "texto".to_string())]
    );
}

#[test]
fn abrir_e_remover_um_material_so_os_que_estao_na_lista() {
    let b = banco();
    let a = pronta(&b, 1);
    for (nome, texto) in [("dados.csv", "a,b"), ("script.js", "x"), ("virus.exe", "MZ")] {
        escrever(&a.join("materiais").join(nome), texto);
    }
    b.app.abrir_material(&s(&a), "materiais/dados.csv").unwrap();
    // Um `.js` corre-se no Windows: abre-se como texto. O que não se sabe o que é não se abre.
    b.app.abrir_material(&s(&a), "materiais/script.js").unwrap();
    assert!(b.app.abrir_material(&s(&a), "materiais/virus.exe").is_err());
    for mau in ["materiais/../aula.json", "aula.json", "/etc/passwd", "materiais/nao-ha.pdf"] {
        assert!(b.app.abrir_material(&s(&a), mau).is_err(), "{mau}");
        assert!(b.app.remover_material(&s(&a), mau).is_err(), "{mau}");
    }
    let abertos = b.sistema.ficheiros.lock().unwrap().clone();
    assert_eq!(abertos, [(a.join("materiais/dados.csv"), Abrir::NaApp), (a.join("materiais/script.js"), Abrir::ComoTexto)]);

    *b.sistema.sem_lixo.lock().unwrap() = Some("o disco não tem Reciclagem".into());
    let e = b.app.remover_material(&s(&a), "materiais/dados.csv").unwrap_err();
    assert!(e.mensagem.contains("não tem Reciclagem") && e.mensagem.contains("Não se apagou nada"), "{}", e.mensagem);
    assert!(a.join("materiais/dados.csv").exists());
    *b.sistema.sem_lixo.lock().unwrap() = None;
    b.app.remover_material(&s(&a), "materiais/dados.csv").unwrap();
    assert_eq!(*b.sistema.lixo.lock().unwrap(), [a.join("materiais/dados.csv")]);
    assert_eq!(b.app.estudo(&s(&a)).unwrap().materiais.len(), 2);
}

#[test]
fn o_painel_nao_sai_da_pasta_das_aulas() {
    let b = banco();
    com_sessao(&b);
    let fora = s(&b.pasta.caminho("Recap"));
    fs::create_dir_all(&fora).unwrap();
    assert_eq!(b.app.estudo(&fora).unwrap_err().codigo, "caminho");
    assert_eq!(perguntar(&b, Path::new(&fora), "x").unwrap_err().codigo, "caminho");
    assert_eq!(b.app.gerar_exercicios(&fora).unwrap_err().codigo, "caminho");
    assert_eq!(b.app.juntar_materiais(&fora, vec![]).unwrap_err().codigo, "caminho");
}
