//! As atualizações, do lado que não fala com a rede: de quanto em quanto tempo se procura, e o que se diz antes de fechar o Recap.

use super::*;
use nucleo::fila::Fila;

#[test]
fn ao_abrir_so_se_procura_uma_vez_por_dia() {
    let b = banco();
    assert!(b.app.falta_procurar_hoje());
    // Sem rede não conta: a próxima vez que se abrir, tenta-se outra vez.
    assert!(b.app.falta_procurar_hoje());
    b.app.procurou_atualizacoes();
    assert!(!b.app.falta_procurar_hoje());
    let guardadas = fs::read_to_string(b.pasta.caminho("Recap/definicoes.json")).unwrap();
    assert!(guardadas.contains(&chrono::Local::now().format("%Y-%m-%d").to_string()), "{guardadas}");
    // No dia seguinte volta-se a procurar.
    fs::write(b.pasta.caminho("Recap/definicoes.json"), r#"{"procurouAtualizacoes": "2020-01-01"}"#).unwrap();
    let outra = DefinicoesGuardadas::nova(b.pasta.caminho("Recap/definicoes.json"), b.raiz.clone());
    assert_eq!(outra.atuais().procurou_atualizacoes, "2020-01-01");
}

#[test]
fn com_aulas_a_processar_ou_a_espera_nao_se_instala_sem_avisar() {
    let b = banco();
    assert!(b.app.motivos_para_nao_instalar().is_empty());
    let portao = b.servicos.prender_o_motor();
    let v = b.oferecer("aula.mp4");
    b.app.importar_video(b.pedido(&v, "Cálculo")).unwrap();
    portao.esperar_chegada();
    assert_eq!(b.app.motivos_para_nao_instalar(), ["aProcessar"]);
    // Fechar o Recap com uma aula só à espera não pergunta nada; instalar avisa.
    use nucleo::EstadoJob::*;
    let motivo = |jobs: &[(nucleo::EstadoJob, bool)]| recap_lib::aplicacao::motivo_para_nao_instalar(jobs.iter().copied());
    assert_eq!(motivo(&[(EmEspera, false)]), Some("emEspera"));
    assert_eq!(motivo(&[(Pausado, false), (Falhou, false)]), Some("emEspera"));
    assert_eq!(motivo(&[(EmEspera, false), (ACorrer, false)]), Some("aProcessar"));
    assert_eq!(motivo(&[(EmEspera, false), (Falhou, true)]), Some("porGuardar"));
    assert_eq!(motivo(&[(Falhou, false), (Concluido, false), (Cancelado, false)]), None);
}

#[test]
fn a_editar_grava_se_antes_de_instalar() {
    let b = banco();
    b.app.arranque();
    b.app.a_editar(true);
    assert_eq!(b.app.motivos_para_nao_instalar(), ["aEditar"]);
}

#[test]
fn com_um_pdf_a_meio_tambem_se_avisa() {
    let b = banco();
    let aula = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    fs::write(aula.join("apontamentos.md"), "# Aula\n").unwrap();
    let d = b.app.escolhido(&aula.to_string_lossy(), true, b.pasta.caminho("aula.pdf")).unwrap();
    let vistos = Mutex::new(Vec::new());
    b.app
        .exportar_pdf(&d.id, &|_, _| {
            *vistos.lock().unwrap() = b.app.motivos_para_nao_instalar();
            Ok(b"%PDF-1.7".to_vec())
        })
        .unwrap();
    assert_eq!(*vistos.lock().unwrap(), ["aExportar"]);
    assert!(b.app.motivos_para_nao_instalar().is_empty());
}

#[test]
fn uma_atualizacao_que_nao_ficou_instalada_diz_se_ao_reabrir_e_so_uma_vez() {
    let b = banco();
    assert!(b.app.arranque().avisos.is_empty());
    b.app.vai_instalar();
    let avisos = b.app.arranque().avisos;
    assert!(avisos.len() == 1 && avisos[0].contains("não ficou instalada") && avisos[0].contains(nucleo::VERSAO), "{avisos:?}");
    assert!(b.app.arranque().avisos.is_empty());
    // Ficou instalada: a versão de antes já não é esta.
    fs::write(b.pasta.caminho("Recap/definicoes.json"), r#"{"aAtualizarDe": "0.0.1"}"#).unwrap();
    let outro = banco_em(&b, "Recap/outra-fila.json");
    assert!(outro.arranque().avisos.is_empty());
}

/// A mesma saída de sempre, e a que o instalador usa: com os apontamentos já escritos pelo Claude, não se perdem nem se voltam a pagar.
#[test]
fn sair_para_instalar_com_os_apontamentos_por_guardar_nao_os_perde() {
    let b = banco();
    b.app.arranque();
    let aula = b.aula("Álgebra", "2026-10-01_Aula 1", "Aula 1", dia(2026, 10, 1));
    com_transcricao(&aula);
    b.servicos.claude.responder(comum::claude_fingido::resposta("# matrizes\n\nX"));
    let portao = Arc::new(comum::servicos_fingidos::Portao::default());
    let p = portao.clone();
    b.servicos.claude.a_meio(move |pedido, cancelado| {
        if comum::claude_fingido::e_revisao(pedido) {
            p.passar(cancelado);
        }
    });
    b.app.gerar_apontamentos(&s(&aula)).unwrap();
    portao.esperar_chegada();
    // Já não há nada a perder: a pergunta é a de uma aula a meio.
    assert_eq!(b.app.motivos_para_nao_instalar(), ["aProcessar"]);
    b.app.terminar();
    assert!(!aula.join("apontamentos.md").exists());
    let outra = Fila::nova(b.pasta.caminho("Recap/fila.json"), b.servicos.clone(), Box::new(|| {}));
    outra.recuperar();
    ate("guardarem-se", || aula.join("apontamentos.md").exists());
    assert_eq!(b.servicos.claude.pedidos_de_notas(), 1);
}

/// O Recap aberto outra vez com as mesmas definições.
pub fn banco_em(b: &Banco, fila: &str) -> Arc<Aplicacao> {
    Aplicacao::nova(Pecas {
        definicoes: Arc::new(DefinicoesGuardadas::nova(b.pasta.caminho("Recap/definicoes.json"), b.raiz.clone())),
        sistema: b.sistema.clone(),
        credenciais: b.cofre.clone(),
        servicos: b.servicos.clone(),
        descargas: Arc::new(Descargas::com(b.pasta.caminho("modelos"), sem_modelos())),
        fila_json: b.pasta.caminho(fila),
        vigiar: vigiar_a_serio(),
        avisar: Box::new(|_| ()),
    })
}

/// `scripts/testar-instalado.ps1` deixa esta aula na fila antes de abrir o Recap instalado, e espera pela transcrição.
#[test]
fn a_aula_que_o_actions_deixa_na_fila_transcreve_se_ao_abrir() {
    let b = banco();
    let aula = b.raiz.join("Discursos/2026-12-02_Discurso");
    fs::create_dir_all(&aula).unwrap();
    let audio = b.video("jfk.wav");
    let por = |nome: &str, em: PathBuf| {
        let modelo = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/dados/instalado").join(nome)).unwrap();
        let em_json = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
        fs::create_dir_all(em.parent().unwrap()).unwrap();
        fs::write(em, modelo.replace("{AULA}", &em_json(&aula)).replace("{AUDIO}", &em_json(&audio))).unwrap();
    };
    por("cadeira.json", aula.parent().unwrap().join("cadeira.json"));
    por("aula.json", aula.join("aula.json"));
    por("fila.json", b.pasta.caminho("Recap/fila.json"));
    por("definicoes.json", b.pasta.caminho("Recap/definicoes.json"));
    b.app.arrancar();
    ate("haver transcrição", || aula.join("transcricao.json").exists());
    let idioma = ler::<Transcricao>(&aula.join("transcricao.json")).unwrap().valor.idioma;
    assert_eq!(idioma, "en");
    ate("a fila ficar vazia", || fs::read_to_string(b.pasta.caminho("Recap/fila.json")).unwrap().contains("\"jobs\": []"));
    let d = DefinicoesGuardadas::nova(b.pasta.caminho("Recap/definicoes.json"), b.raiz.clone());
    assert_eq!(d.atuais().modelo_escolhido(), Some(ModeloWhisper::SmallQ5));
}
