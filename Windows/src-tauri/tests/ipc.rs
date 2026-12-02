//! Os números pela ponte do Tauri, nos dois sentidos. O núcleo liga o `arbitrary_precision` do `serde_json`, e isso vale
//! para a app toda: um número dentro de um enum com etiqueta ou de um `flatten` deixa de se ler. Os DTO não usam nem um
//! nem outro; aqui vê-se que os números passam a sério, com uma janela fingida.

use recap_lib::dto::*;
use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
use tauri::webview::InvokeRequest;

#[tauri::command]
fn ida_e_volta(pedido: PedidoDeTeste, segundos: f64, vezes: u32, talvez: Option<f64>) -> Result<Value, ErroUi> {
    Ok(json!({ "pedido": pedido, "segundos": segundos, "vezes": vezes, "talvez": talvez }))
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct PedidoDeTeste {
    inicio: f64,
    inteiro: i64,
    lista: Vec<f64>,
    dentro: Option<Dentro>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Dentro {
    n: f64,
}

#[tauri::command]
fn estado() -> EstadoFilaDto {
    let etapa = |progresso| EtapaDto { etapa: "audio".into(), nome: "Extrair áudio".into(), fase: "emCurso".into(), progresso, detalhe: None };
    let job = JobDto {
        id: "1".into(),
        pasta: "C:\\Aulas\\Álgebra\\x".into(),
        chave: "c:/aulas/álgebra/x".into(),
        curso: Some("".into()),
        titulo: "Aula 1".into(),
        estado: "aCorrer".into(),
        erro: None,
        avisos: vec![],
        etapas: vec![etapa(Some(0.375)), etapa(Some(1.0)), etapa(None)],
        texto: "".into(),
        gerar_apontamentos: true,
        so_apontamentos: false,
        por_guardar: false,
    };
    EstadoFilaDto { jobs: vec![job], pausa: None, avisos: vec![] }
}

#[tauri::command]
fn aula_aberta() -> AulaAbertaDto {
    AulaAbertaDto {
        pasta: "x".into(),
        video: None,
        transcricao: Some(TranscricaoDto {
            idioma: "pt".into(),
            modelo: "m".into(),
            duracao: 5400.0,
            segmentos: vec![SegmentoDto { inicio: 0.0, fim: 12.34, texto: "a".into(), aluno: false }],
        }),
        transcricao_por_ler: None,
        apontamentos: None,
        apontamentos_por_ler: None,
        imagens: "".into(),
        gerar: GerarDto { pode: true, aviso: None },
        ultima_geracao: None,
        gerada_em: None,
        edicoes_manuais: false,
    }
}

#[test]
fn os_numeros_passam_inteiros_pela_ponte() {
    let app = mock_builder()
        .invoke_handler(tauri::generate_handler![ida_e_volta, estado, aula_aberta])
        .build(mock_context(noop_assets()))
        .unwrap();
    let janela = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
    let pedir = |cmd: &str, corpo: &str| -> String {
        let r = get_ipc_response(
            &janela,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" }.parse().unwrap(),
                // Como chega do WebView2: JSON em texto, lido pelo serde_json da app.
                body: InvokeBody::Json(serde_json::from_str(corpo).unwrap()),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        );
        match r.unwrap_or_else(|e| panic!("{cmd}: {e}")) {
            tauri::ipc::InvokeResponseBody::Json(t) => t,
            outro => panic!("{outro:?}"),
        }
    };
    let corpo = r#"{"pedido":{"inicio":12.34,"inteiro":574041195,"lista":[0,1.5,1e-7],"dentro":{"n":3}},"segundos":5400,"vezes":3,"talvez":0.1}"#;
    let volta = pedir("ida_e_volta", corpo);
    // Nada da forma por que o `arbitrary_precision` guarda os números por dentro.
    assert!(!volta.contains("$serde_json"), "{volta}");
    let v: Value = serde_json::from_str(&volta).unwrap();
    assert_eq!(v["pedido"]["inicio"].as_f64(), Some(12.34));
    assert_eq!(v["pedido"]["inteiro"].as_i64(), Some(574041195));
    assert_eq!(v["pedido"]["lista"][2].as_f64(), Some(1e-7));
    assert_eq!((v["pedido"]["dentro"]["n"].as_f64(), v["segundos"].as_f64(), v["vezes"].as_i64(), v["talvez"].as_f64()), (Some(3.0), Some(5400.0), Some(3), Some(0.1)));

    let e = pedir("estado", "{}");
    assert!(e.contains(r#""progresso":0.375"#) && e.contains(r#""progresso":1.0"#) && e.contains(r#""progresso":null"#), "{e}");
    let a = pedir("aula_aberta", "{}");
    assert!(a.contains(r#""fim":12.34"#) && a.contains(r#""duracao":5400.0"#) && !a.contains("$serde_json"), "{a}");
}

/// No Windows, o script que dá os comandos do Tauri entra em todas as páginas, também na iframe dos apontamentos, com a chave.
/// O que a para é a origem: o Tauri só aceita comandos de uma página que tome por sua, ou com uma `capability` que a nomeie
/// (não há nenhuma). Toma por sua a de qualquer esquema que a app registe, em `<esquema>.localhost`; a dos apontamentos está
/// num nome com mais uma parte, e por isso é de fora.
#[test]
fn a_pagina_dos_apontamentos_nao_chega_aos_comandos() {
    let nada = |_: tauri::UriSchemeContext<'_, tauri::test::MockRuntime>, _| tauri::http::Response::new(Vec::new());
    let app = mock_builder()
        .register_uri_scheme_protocol(recap_lib::esquema::NOTAS, nada)
        .register_uri_scheme_protocol(recap_lib::esquema::AULA, nada)
        .invoke_handler(tauri::generate_handler![estado])
        .build(mock_context(noop_assets()))
        .unwrap();
    let janela = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
    let pedir = |cmd: &str, origem: &str| {
        let pedido = InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: origem.parse().unwrap(),
            body: InvokeBody::default(),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        get_ipc_response(&janela, pedido).is_ok()
    };
    assert!(pedir("estado", if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" }));
    for cmd in ["estado", "plugin:event|listen"] {
        // Pelo `fetch` vem a origem; pelo `postMessage`, o endereço todo.
        assert!(!pedir(cmd, recap_lib::esquema::ORIGEM_DAS_NOTAS), "{cmd}");
        assert!(!pedir(cmd, &format!("{}/notas.html", recap_lib::esquema::ORIGEM_DAS_NOTAS)), "{cmd}");
    }
    // Isto é o que obriga ao nome: se deixar de ser assim, o nome pode voltar a ser o simples.
    #[cfg(windows)]
    assert!(pedir("estado", "http://recap-notas.localhost"));
}
