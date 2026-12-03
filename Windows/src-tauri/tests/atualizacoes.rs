//! Procurar, descarregar e conferir uma atualização com o updater do Tauri a sério, contra um servidor deste PC. O `latest.json` é o
//! que `scripts/latest.mjs` escreve (`tests/latest.test.ts` compara-o), a chave e a assinatura são de um par descartável, feito com
//! `tauri signer`, e o token é inventado. Instalar só existe no Windows, e só a sério: ver `docs/teste-no-pc.md`.

use recap_lib::atualizacoes::{token, Atualizacoes};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use tauri::async_runtime::block_on;
use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};
use tauri::App;

const INSTALADOR: &str = "Recap_9.9.9_x64-setup.exe";
const TOKEN: &str = "github_pat_inventado";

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
    /// O que chegou em cada pedido, em minúsculas.
    cabecalhos: Arc<Mutex<Vec<String>>>,
}

impl Servidor {
    fn pedido(&self, i: usize) -> String {
        self.cabecalhos.lock().unwrap()[i].clone()
    }
}

/// Dá o `latest.json` (com o endereço do instalador neste servidor) e o instalador.
fn servidor(mudar: impl Fn(String) -> String, instalador: Vec<u8>) -> Servidor {
    servidor_que(mudar, move |_| ("200 OK".to_string(), instalador.clone()))
}

/// `pedir_instalador`: o que responde a quem pede o instalador, a partir do estado e dos cabeçalhos da resposta.
fn servidor_que(mudar: impl Fn(String) -> String, pedir_instalador: impl Fn(&str) -> (String, Vec<u8>) + Send + 'static) -> Servidor {
    let porta = TcpListener::bind("127.0.0.1:0").unwrap();
    let endereco = format!("http://{}", porta.local_addr().unwrap());
    let json: serde_json::Value = serde_json::from_str(&texto("latest.json")).unwrap();
    let url = json["platforms"]["windows-x86_64"]["url"].as_str().unwrap().to_string();
    let latest = mudar(texto("latest.json").replace(&url, &format!("{endereco}/assets/1")));
    let pedidos: Arc<AtomicUsize> = Arc::default();
    let contar = pedidos.clone();
    let cabecalhos: Arc<Mutex<Vec<String>>> = Arc::default();
    let apontar = cabecalhos.clone();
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
            let pedido = String::from_utf8_lossy(&pedido).into_owned();
            apontar.lock().unwrap().push(pedido.to_lowercase());
            let caminho = pedido.split(' ').nth(1).unwrap_or_default().to_string();
            let (estado, corpo) = match caminho.as_str() {
                "/latest.json" => ("200 OK".to_string(), latest.clone().into_bytes()),
                "/assets/1" => pedir_instalador(&pedido),
                _ => ("404 Not Found".to_string(), Vec::new()),
            };
            let _ = l.write_all(format!("HTTP/1.1 {estado}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", corpo.len()).as_bytes());
            let _ = l.write_all(&corpo);
        }
    });
    Servidor { endereco, pedidos, cabecalhos }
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
    assert!(token(app.config(), Some(TOKEN)).is_some());
    let a = Atualizacoes::novas(Some(TOKEN));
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
        assert!(block_on(Atualizacoes::novas(Some(TOKEN)).procurar(app.handle(), || ())).unwrap().is_none());
    }
}

#[test]
fn um_instalador_que_nao_e_o_assinado_nao_se_aceita() {
    let mut mudado = dados(INSTALADOR);
    mudado[10] ^= 1;
    // Outro ficheiro, e o ficheiro certo anunciado como se fosse de outra versão.
    for s in [servidor(|l| l, mudado), servidor(|l| l.replace("\"9.9.9\"", "\"9.9.10\""), dados(INSTALADOR))] {
        let app = app(&s.endereco, &texto("chave.pub"), "0.1.0");
        let a = Atualizacoes::novas(Some(TOKEN));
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
    let e = block_on(Atualizacoes::novas(Some(TOKEN)).procurar(sem_rede.handle(), || ())).unwrap_err();
    assert!(e.mensagem.contains("ligação à internet"), "{}", e.mensagem);

    let s = servidor(|l| l, dados(INSTALADOR));
    let nada = app(&format!("{}/outro", s.endereco), &texto("chave.pub"), "0.1.0");
    let e = block_on(Atualizacoes::novas(Some(TOKEN)).procurar(nada.handle(), || ())).unwrap_err();
    assert!(e.mensagem.contains("Tenta mais tarde"), "{}", e.mensagem);
}

#[test]
fn sem_chave_publica_nao_se_pergunta_nada_a_ninguem() {
    let s = servidor(|l| l, dados(INSTALADOR));
    let app = app(&s.endereco, " ", "0.1.0");
    assert!(token(app.config(), Some(TOKEN)).is_none());
}

#[test]
fn sem_token_nao_se_pergunta_nada_a_ninguem() {
    let s = servidor(|l| l, dados(INSTALADOR));
    let app = app(&s.endereco, &texto("chave.pub"), "0.1.0");
    for t in [None, Some(""), Some(" \n")] {
        let a = Atualizacoes::novas(token(app.config(), t));
        assert!(!a.ligadas());
        assert!(block_on(a.procurar(app.handle(), || ())).unwrap().is_none());
    }
    assert_eq!(s.pedidos.load(SeqCst), 0);
    assert_eq!(token(app.config(), Some(" token\n")), Some("token"));
}

#[test]
fn pede_se_como_a_api_do_github_quer() {
    let s = servidor(|l| l, dados(INSTALADOR));
    let app = app(&s.endereco, &texto("chave.pub"), "0.1.0");
    let a = Atualizacoes::novas(Some(TOKEN));
    block_on(a.procurar(app.handle(), || ())).unwrap().unwrap();
    block_on(a.descarregar()).unwrap();
    for (i, aceita) in ["application/vnd.github.raw+json", "application/octet-stream"].into_iter().enumerate() {
        let p = s.pedido(i);
        assert!(p.contains(&format!("\r\nauthorization: bearer {TOKEN}\r\n")), "{p}");
        assert!(p.contains(&format!("\r\naccept: {aceita}\r\n")) && p.matches("\r\naccept:").count() == 1, "{p}");
        assert!(p.contains("\r\nuser-agent: "), "{p}");
    }
}

#[test]
fn o_token_nao_vai_para_onde_o_github_guarda_os_ficheiros() {
    // O GitHub responde com um desvio para outro sítio.
    let armazem = servidor(|l| l, dados(INSTALADOR));
    let para = format!("302 Found\r\nLocation: {}/assets/1", armazem.endereco);
    let s = servidor_que(|l| l, move |_| (para.clone(), Vec::new()));
    let app = app(&s.endereco, &texto("chave.pub"), "0.1.0");
    let a = Atualizacoes::novas(Some(TOKEN));
    block_on(a.procurar(app.handle(), || ())).unwrap().unwrap();
    block_on(a.descarregar()).unwrap();
    assert!(s.pedido(1).contains(TOKEN));
    assert_eq!(armazem.pedidos.load(SeqCst), 1);
    assert!(!armazem.pedido(0).contains(TOKEN) && !armazem.pedido(0).contains("authorization"), "{}", armazem.pedido(0));
}

#[test]
fn um_latest_que_aponte_para_outro_sitio_nao_leva_para_la_o_token() {
    let outro = servidor(|l| l, dados(INSTALADOR));
    let para = format!("{}/assets/1", outro.endereco);
    let s = servidor(|l| {
        let mut j: serde_json::Value = serde_json::from_str(&l).unwrap();
        j["platforms"]["windows-x86_64"]["url"] = para.clone().into();
        j.to_string()
    }, Vec::new());
    let app = app(&s.endereco, &texto("chave.pub"), "0.1.0");
    let a = Atualizacoes::novas(Some(TOKEN));
    block_on(a.procurar(app.handle(), || ())).unwrap().unwrap();
    block_on(a.descarregar()).unwrap();
    assert!(!outro.pedido(0).contains(TOKEN), "{}", outro.pedido(0));
}

#[test]
fn com_o_token_recusado_os_erros_nao_o_mostram() {
    let s = servidor_que(|l| l, |_| ("401 Unauthorized".to_string(), b"Bad credentials".to_vec()));
    let certa = app(&s.endereco, &texto("chave.pub"), "0.1.0");
    let a = Atualizacoes::novas(Some(TOKEN));
    block_on(a.procurar(certa.handle(), || ())).unwrap().unwrap();
    let ao_descarregar = block_on(a.descarregar()).unwrap_err();
    let recusada = app(&format!("{}/outro", s.endereco), &texto("chave.pub"), "0.1.0");
    let ao_procurar = block_on(Atualizacoes::novas(Some(TOKEN)).procurar(recusada.handle(), || ())).unwrap_err();
    // Um que nem num cabeçalho cabe.
    let estragado = block_on(Atualizacoes::novas(Some("github_pat_in\nventado")).procurar(certa.handle(), || ())).unwrap_err();
    for e in [&ao_descarregar, &ao_procurar, &estragado] {
        assert!(!format!("{e:?}").contains("github_pat"), "{e:?}");
    }
    // O token acaba um dia, e quem tem esta versão só sai daí com um instalador novo.
    assert!(ao_procurar.mensagem.contains("instalador novo"), "{}", ao_procurar.mensagem);
}

#[test]
fn a_configuracao_da_app_e_a_que_o_updater_le() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let c: tauri_plugin_updater::Config = serde_json::from_value(conf["plugins"]["updater"].clone()).unwrap();
    assert!(c.require_signed_version && !c.allow_downgrades && !c.dangerous_insecure_transport_protocol);
    assert_eq!(c.endpoints.len(), 1);
    assert_eq!(c.endpoints[0].host_str(), Some("api.github.com"));
}
