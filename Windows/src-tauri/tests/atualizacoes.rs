//! Procurar, descarregar e conferir uma atualização com o updater do Tauri a sério, contra um servidor deste PC. O `latest.json` é o
//! que `scripts/latest.mjs` escreve (`tests/latest.test.ts` compara-o), e a chave e a assinatura são de um par descartável, feito com
//! `tauri signer`. Instalar só existe no Windows, e só a sério: ver `docs/teste-no-pc.md`.

use recap_lib::atualizacoes::{tem_chave, Atualizacoes};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;
use tauri::async_runtime::block_on;
use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};
use tauri::App;

const INSTALADOR: &str = "Recap_9.9.9_x64-setup.exe";

fn dados(nome: &str) -> Vec<u8> {
    let pasta: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/dados/atualizacao");
    std::fs::read(pasta.join(nome)).unwrap()
}

fn texto(nome: &str) -> String {
    String::from_utf8(dados(nome)).unwrap().trim().to_string()
}

struct Servidor {
    endereco: String,
    pedidos: Arc<AtomicUsize>,
}

/// Dá o `latest.json` (com o endereço do instalador neste servidor) e o instalador.
fn servidor(mudar: impl Fn(String) -> String, instalador: Vec<u8>) -> Servidor {
    let porta = TcpListener::bind("127.0.0.1:0").unwrap();
    let endereco = format!("http://{}", porta.local_addr().unwrap());
    let json: serde_json::Value = serde_json::from_str(&texto("latest.json")).unwrap();
    let url = json["platforms"]["windows-x86_64"]["url"].as_str().unwrap().to_string();
    let latest = mudar(texto("latest.json").replace(&url, &format!("{endereco}/{INSTALADOR}")));
    let pedidos: Arc<AtomicUsize> = Arc::default();
    let contar = pedidos.clone();
    std::thread::spawn(move || {
        for ligacao in porta.incoming() {
            let mut l = ligacao.unwrap();
            let (mut pedido, mut bocado) = (Vec::new(), [0; 4096]);
            while !pedido.windows(4).any(|w| w == b"\r\n\r\n") {
                match l.read(&mut bocado) {
                    Ok(n) if n > 0 => pedido.extend(&bocado[..n]),
                    _ => break,
                }
            }
            contar.fetch_add(1, SeqCst);
            let caminho = String::from_utf8_lossy(&pedido).split(' ').nth(1).unwrap_or_default().to_string();
            let (estado, corpo) = match caminho.as_str() {
                "/latest.json" => ("200 OK", latest.clone().into_bytes()),
                c if c.ends_with(INSTALADOR) => ("200 OK", instalador.clone()),
                _ => ("404 Not Found", Vec::new()),
            };
            let _ = l.write_all(format!("HTTP/1.1 {estado}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", corpo.len()).as_bytes());
            let _ = l.write_all(&corpo);
        }
    });
    Servidor { endereco, pedidos }
}

fn app(endereco: &str, chave: &str, versao: &str) -> App<MockRuntime> {
    let mut contexto = mock_context(noop_assets());
    let updater = serde_json::json!({ "pubkey": chave, "endpoints": [format!("{endereco}/latest.json")], "requireSignedVersion": true });
    contexto.config_mut().plugins.0.insert("updater".into(), updater);
    contexto.package_info_mut().version = versao.parse().unwrap();
    mock_builder().plugin(tauri_plugin_updater::Builder::new().build()).build(contexto).unwrap()
}

#[test]
fn encontra_a_versao_nova_e_descarrega_a_com_a_assinatura_conferida() {
    let s = servidor(|l| l, dados(INSTALADOR));
    let app = app(&s.endereco, &texto("chave.pub"), "0.1.0");
    assert!(tem_chave(app.config()));
    let a = Atualizacoes::novas(true);
    let achada = block_on(a.procurar(app.handle(), || ())).unwrap().unwrap();
    assert_eq!((achada.versao.as_str(), achada.notas.as_str()), ("9.9.9", "Uma linha.\nOutra linha."));
    // Procurar não traz o instalador, e descarregar duas vezes só o traz uma.
    assert_eq!(s.pedidos.load(SeqCst), 1);
    block_on(a.descarregar()).unwrap();
    block_on(a.descarregar()).unwrap();
    assert_eq!(s.pedidos.load(SeqCst), 2);
    // Procurar outra vez a mesma não deita fora o que já veio.
    block_on(a.procurar(app.handle(), || ())).unwrap().unwrap();
    block_on(a.descarregar()).unwrap();
    assert_eq!(s.pedidos.load(SeqCst), 3);
}

#[test]
fn a_mesma_versao_ou_uma_mais_antiga_nao_e_uma_atualizacao() {
    let s = servidor(|l| l, dados(INSTALADOR));
    for versao in ["9.9.9", "10.0.0"] {
        let app = app(&s.endereco, &texto("chave.pub"), versao);
        assert!(block_on(Atualizacoes::novas(true).procurar(app.handle(), || ())).unwrap().is_none());
    }
}

#[test]
fn um_instalador_que_nao_e_o_assinado_nao_se_aceita() {
    let mut mudado = dados(INSTALADOR);
    mudado[10] ^= 1;
    // Outro ficheiro, e o ficheiro certo anunciado como se fosse de outra versão.
    for s in [servidor(|l| l, mudado), servidor(|l| l.replace("\"9.9.9\"", "\"9.9.10\""), dados(INSTALADOR))] {
        let app = app(&s.endereco, &texto("chave.pub"), "0.1.0");
        let a = Atualizacoes::novas(true);
        block_on(a.procurar(app.handle(), || ())).unwrap().unwrap();
        let e = block_on(a.descarregar()).unwrap_err();
        assert!(e.mensagem.contains("não é o que foi publicado"), "{}", e.mensagem);
        assert!(a.instalar().is_err());
    }
}

#[test]
fn sem_rede_e_sem_nada_publicado_diz_o_que_se_passa() {
    let livre = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let sem_rede = app(&format!("http://{livre}"), &texto("chave.pub"), "0.1.0");
    let e = block_on(Atualizacoes::novas(true).procurar(sem_rede.handle(), || ())).unwrap_err();
    assert!(e.mensagem.contains("ligação à internet"), "{}", e.mensagem);

    let s = servidor(|l| l, dados(INSTALADOR));
    let nada = app(&format!("{}/outro", s.endereco), &texto("chave.pub"), "0.1.0");
    let e = block_on(Atualizacoes::novas(true).procurar(nada.handle(), || ())).unwrap_err();
    assert!(e.mensagem.contains("Tenta mais tarde"), "{}", e.mensagem);
}

#[test]
fn sem_chave_publica_nao_se_pergunta_nada_a_ninguem() {
    let s = servidor(|l| l, dados(INSTALADOR));
    let app = app(&s.endereco, " ", "0.1.0");
    assert!(!tem_chave(app.config()));
    let a = Atualizacoes::novas(tem_chave(app.config()));
    assert!(!a.ligadas());
    assert!(block_on(a.procurar(app.handle(), || ())).unwrap().is_none());
    assert_eq!(s.pedidos.load(SeqCst), 0);
}

#[test]
fn a_configuracao_da_app_e_a_que_o_updater_le() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let c: tauri_plugin_updater::Config = serde_json::from_value(conf["plugins"]["updater"].clone()).unwrap();
    assert!(c.require_signed_version && !c.allow_downgrades && !c.dangerous_insecure_transport_protocol);
    assert_eq!(c.endpoints.len(), 1);
}
