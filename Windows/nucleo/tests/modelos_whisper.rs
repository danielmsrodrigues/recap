//! Download dos modelos contra um servidor HTTP local (nunca vai à rede).

use nucleo::modelos_whisper::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

fn hex(dados: &[u8]) -> String {
    Sha256::digest(dados).iter().map(|b| format!("{b:02x}")).collect()
}

/// Bytes sem padrão, sempre os mesmos.
fn conteudo(n: usize) -> Vec<u8> {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Normal,
    /// Responde 200 com o ficheiro inteiro mesmo que peçam um intervalo.
    IgnoraRange,
    /// No primeiro pedido envia só esta quantidade e fecha a ligação; depois comporta-se bem.
    CortaNoPrimeiro(usize),
    /// Responde sempre com 404.
    NaoExiste,
}

struct Servidor {
    url: String,
    /// O cabeçalho `Range` de cada pedido (None se não veio).
    pedidos: Arc<Mutex<Vec<Option<String>>>>,
    parar: Arc<AtomicBool>,
    fio: Option<JoinHandle<()>>,
    endereco: String,
}

impl Servidor {
    fn novo(corpo: Vec<u8>, modo: Modo) -> Servidor {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let endereco = ouvinte.local_addr().unwrap().to_string();
        let pedidos = Arc::new(Mutex::new(Vec::new()));
        let parar = Arc::new(AtomicBool::new(false));
        let (p2, parar2) = (pedidos.clone(), parar.clone());
        let contagem = Arc::new(AtomicUsize::new(0));
        let fio = std::thread::spawn(move || {
            for ligacao in ouvinte.incoming() {
                if parar2.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut s) = ligacao else { continue };
                let n = contagem.fetch_add(1, Ordering::SeqCst);
                let _ = Servidor::atender(&mut s, &corpo, modo, n, &p2);
                let _ = s.shutdown(Shutdown::Both);
            }
        });
        Servidor { url: format!("http://{endereco}"), pedidos, parar, fio: Some(fio), endereco }
    }

    fn atender(s: &mut TcpStream, corpo: &[u8], modo: Modo, n: usize, pedidos: &Mutex<Vec<Option<String>>>) -> std::io::Result<()> {
        let mut cabecalho = Vec::new();
        let mut b = [0u8; 1];
        while !cabecalho.ends_with(b"\r\n\r\n") {
            if s.read(&mut b)? == 0 {
                return Ok(());
            }
            cabecalho.push(b[0]);
        }
        let texto = String::from_utf8_lossy(&cabecalho).to_string();
        let range = texto
            .lines()
            .find_map(|l| l.to_ascii_lowercase().strip_prefix("range:").map(|v| v.trim().to_string()));
        pedidos.lock().unwrap().push(range.clone());
        let total = corpo.len();
        if modo == Modo::NaoExiste {
            return s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
        let inicio = match (&range, modo) {
            (Some(r), m) if m != Modo::IgnoraRange => r.strip_prefix("bytes=").and_then(|v| v.strip_suffix('-')).and_then(|v| v.parse::<usize>().ok()),
            _ => None,
        };
        match inicio {
            Some(i) if i >= total => s.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()),
            Some(i) => {
                let resto = &corpo[i..];
                s.write_all(format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {i}-{}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", total - 1, resto.len()).as_bytes())?;
                Servidor::corpo(s, resto, modo, n)
            }
            None => {
                s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n").as_bytes())?;
                Servidor::corpo(s, corpo, modo, n)
            }
        }
    }

    fn corpo(s: &mut TcpStream, dados: &[u8], modo: Modo, n: usize) -> std::io::Result<()> {
        match modo {
            Modo::CortaNoPrimeiro(quanto) if n == 0 => s.write_all(&dados[..quanto.min(dados.len())]),
            _ => s.write_all(dados),
        }
    }

    fn ranges(&self) -> Vec<Option<String>> {
        self.pedidos.lock().unwrap().clone()
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(&self.endereco);
        if let Some(f) = self.fio.take() {
            let _ = f.join();
        }
    }
}

struct Pasta(PathBuf);
impl Pasta {
    fn nova() -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("recap-teste-modelos-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }
}
impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn nao_cancelado() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn os_modelos_tem_os_valores_do_hugging_face() {
    assert_eq!(ModeloWhisper::TurboQ5.ficheiro(), "ggml-large-v3-turbo-q5_0.bin");
    assert_eq!(ModeloWhisper::SmallQ5.ficheiro(), "ggml-small-q5_1.bin");
    assert_eq!(ModeloWhisper::TurboQ5.bytes(), 574_041_195);
    assert_eq!(ModeloWhisper::SmallQ5.bytes(), 190_085_487);
    assert_eq!(ModeloWhisper::TurboQ5.sha256(), "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2");
    assert_eq!(ModeloWhisper::SmallQ5.sha256(), "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb");
    for m in ModeloWhisper::TODOS {
        assert_eq!(m.sha256().len(), 64);
        assert!(m.sha256().chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
        assert!(!m.nome().is_empty());
    }
    assert_eq!(
        URL_BASE,
        "https://huggingface.co/ggerganov/whisper.cpp/resolve/main"
    );
}

#[test]
fn o_modelo_sugerido_depende_da_memoria_e_da_placa() {
    assert_eq!(sugerido(6, false), ModeloWhisper::SmallQ5);
    assert_eq!(sugerido(6, true), ModeloWhisper::TurboQ5);
    assert_eq!(sugerido(16, false), ModeloWhisper::TurboQ5);
    assert_eq!(sugerido(7, false), ModeloWhisper::SmallQ5);
    // 8 GB menos o que o firmware guarda para si, e 8 GB certos.
    assert_eq!([7_900 << 20, 8 << 30, 6 << 30].map(memoria_em_gb), [8, 8, 6]);
    assert_eq!(sugerido(8, false), ModeloWhisper::TurboQ5);
    assert_eq!(sugerido(32, true), ModeloWhisper::TurboQ5);
}

fn ficheiro<'a>(dados: &[u8], sha: &'a str) -> Ficheiro<'a> {
    Ficheiro { nome: "modelo-teste.bin", bytes: dados.len() as u64, sha256: sha }
}

#[test]
fn descarrega_verifica_e_renomeia() {
    let dados = conteudo(300_000);
    let sha = hex(&dados);
    let srv = Servidor::novo(dados.clone(), Modo::Normal);
    let pasta = Pasta::nova();
    let vistos = std::cell::RefCell::new(Vec::<f32>::new());
    let url = format!("{}/modelo-teste.bin", srv.url);
    let f = ficheiro(&dados, &sha);
    let caminho = descarregar_ficheiro(&url, &f, &pasta.0, &|p| vistos.borrow_mut().push(p), &nao_cancelado()).unwrap();
    assert_eq!(caminho, pasta.0.join("modelo-teste.bin"));
    assert_eq!(fs::read(&caminho).unwrap(), dados);
    assert!(!pasta.0.join("modelo-teste.bin.parcial").exists());
    let v = vistos.borrow();
    assert!(v.windows(2).all(|w| w[0] <= w[1]), "o progresso só cresce: {v:?}");
    assert!(v.iter().all(|p| (0.0..=1.0).contains(p)));
    assert_eq!(*v.last().unwrap(), 1.0);
    assert_eq!(srv.ranges(), vec![None], "sem parcial não se pede intervalo");
    assert!(esta_descarregado_ficheiro(&f, &pasta.0));
}

#[test]
fn cria_a_pasta_do_modelo_se_nao_existir() {
    let dados = conteudo(10_000);
    let sha = hex(&dados);
    let srv = Servidor::novo(dados.clone(), Modo::Normal);
    let pasta = Pasta::nova();
    let fundo = pasta.0.join("a").join("b");
    let f = ficheiro(&dados, &sha);
    descarregar_ficheiro(&format!("{}/x", srv.url), &f, &fundo, &|_| {}, &nao_cancelado()).unwrap();
    assert!(fundo.join("modelo-teste.bin").exists());
}

#[test]
fn retoma_o_parcial_com_range() {
    let dados = conteudo(300_000);
    let sha = hex(&dados);
    let srv = Servidor::novo(dados.clone(), Modo::Normal);
    let pasta = Pasta::nova();
    fs::write(pasta.0.join("modelo-teste.bin.parcial"), &dados[..100_000]).unwrap();
    let primeiro = std::cell::Cell::new(None);
    let f = ficheiro(&dados, &sha);
    let c = descarregar_ficheiro(&format!("{}/x", srv.url), &f, &pasta.0, &|p| {
        if primeiro.get().is_none() {
            primeiro.set(Some(p));
        }
    }, &nao_cancelado())
    .unwrap();
    assert_eq!(fs::read(c).unwrap(), dados);
    assert_eq!(srv.ranges(), vec![Some("bytes=100000-".to_string())]);
    assert!(primeiro.get().unwrap() >= 0.33, "o progresso parte do que já lá estava: {:?}", primeiro.get());
}

#[test]
fn servidor_que_ignora_o_range_recomeca_do_principio() {
    let dados = conteudo(200_000);
    let sha = hex(&dados);
    let srv = Servidor::novo(dados.clone(), Modo::IgnoraRange);
    let pasta = Pasta::nova();
    fs::write(pasta.0.join("modelo-teste.bin.parcial"), &dados[..50_000]).unwrap();
    let f = ficheiro(&dados, &sha);
    let c = descarregar_ficheiro(&format!("{}/x", srv.url), &f, &pasta.0, &|_| {}, &nao_cancelado()).unwrap();
    assert_eq!(fs::read(c).unwrap(), dados, "não pode acrescentar o ficheiro inteiro ao parcial");
}

#[test]
fn parcial_ja_completo_responde_416_e_fica_verificado() {
    let dados = conteudo(150_000);
    let sha = hex(&dados);
    let srv = Servidor::novo(dados.clone(), Modo::Normal);
    let pasta = Pasta::nova();
    fs::write(pasta.0.join("modelo-teste.bin.parcial"), &dados).unwrap();
    let f = ficheiro(&dados, &sha);
    let c = descarregar_ficheiro(&format!("{}/x", srv.url), &f, &pasta.0, &|_| {}, &nao_cancelado()).unwrap();
    assert_eq!(fs::read(c).unwrap(), dados);
    assert_eq!(srv.ranges(), vec![Some("bytes=150000-".to_string())]);
    assert!(!pasta.0.join("modelo-teste.bin.parcial").exists());
}

#[test]
fn parcial_maior_que_o_modelo_e_deitado_fora() {
    let dados = conteudo(100_000);
    let sha = hex(&dados);
    let srv = Servidor::novo(dados.clone(), Modo::Normal);
    let pasta = Pasta::nova();
    fs::write(pasta.0.join("modelo-teste.bin.parcial"), conteudo(150_000)).unwrap();
    let f = ficheiro(&dados, &sha);
    let c = descarregar_ficheiro(&format!("{}/x", srv.url), &f, &pasta.0, &|_| {}, &nao_cancelado()).unwrap();
    assert_eq!(fs::read(c).unwrap(), dados);
    assert_eq!(srv.ranges(), vec![None]);
}

#[test]
fn sha256_errado_apaga_o_ficheiro_e_falha() {
    let dados = conteudo(120_000);
    let sha_errado = hex(b"outra coisa");
    let srv = Servidor::novo(dados.clone(), Modo::Normal);
    let pasta = Pasta::nova();
    let f = ficheiro(&dados, &sha_errado);
    let r = descarregar_ficheiro(&format!("{}/x", srv.url), &f, &pasta.0, &|_| {}, &nao_cancelado());
    assert_eq!(r, Err(ErroDescarga::Corrompido));
    assert!(!pasta.0.join("modelo-teste.bin").exists());
    assert!(!pasta.0.join("modelo-teste.bin.parcial").exists(), "um parcial com o hash errado não serve para retomar");
    assert!(ErroDescarga::Corrompido.to_string().contains("transferência"));
}

#[test]
fn ligacao_cortada_a_meio_guarda_o_parcial_e_a_seguinte_retoma() {
    let dados = conteudo(400_000);
    let sha = hex(&dados);
    let srv = Servidor::novo(dados.clone(), Modo::CortaNoPrimeiro(150_000));
    let pasta = Pasta::nova();
    let f = ficheiro(&dados, &sha);
    let url = format!("{}/x", srv.url);
    match descarregar_ficheiro(&url, &f, &pasta.0, &|_| {}, &nao_cancelado()) {
        Err(ErroDescarga::Rede(m)) => assert!(!m.is_empty()),
        outro => panic!("{outro:?}"),
    }
    let parcial = pasta.0.join("modelo-teste.bin.parcial");
    let guardado = fs::metadata(&parcial).expect("o parcial fica").len();
    assert!(guardado > 0 && guardado <= 150_000, "{guardado}");
    let c = descarregar_ficheiro(&url, &f, &pasta.0, &|_| {}, &nao_cancelado()).unwrap();
    assert_eq!(fs::read(c).unwrap(), dados);
    assert_eq!(srv.ranges()[1], Some(format!("bytes={guardado}-")));
}

#[test]
fn cancelar_para_e_guarda_o_parcial() {
    let dados = conteudo(2_000_000);
    let sha = hex(&dados);
    let srv = Servidor::novo(dados.clone(), Modo::Normal);
    let pasta = Pasta::nova();
    let cancelado = AtomicBool::new(false);
    let f = ficheiro(&dados, &sha);
    let r = descarregar_ficheiro(&format!("{}/x", srv.url), &f, &pasta.0, &|p| {
        if p > 0.3 {
            cancelado.store(true, Ordering::SeqCst);
        }
    }, &cancelado);
    assert_eq!(r, Err(ErroDescarga::Cancelado));
    let guardado = fs::metadata(pasta.0.join("modelo-teste.bin.parcial")).unwrap().len();
    assert!(guardado > 0 && guardado < 2_000_000);
    assert!(!pasta.0.join("modelo-teste.bin").exists());
}

#[test]
fn erro_http_do_servidor_diz_o_codigo() {
    let srv = Servidor::novo(conteudo(10), Modo::NaoExiste);
    let pasta = Pasta::nova();
    let f = Ficheiro { nome: "m.bin", bytes: 10, sha256: "00" };
    let r = descarregar_ficheiro(&format!("{}/x", srv.url), &f, &pasta.0, &|_| {}, &nao_cancelado());
    assert_eq!(r, Err(ErroDescarga::Servidor(404)));
    assert!(!pasta.0.join("m.bin.parcial").exists());
}

#[test]
fn servidor_em_baixo_e_erro_de_rede() {
    let porta = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let pasta = Pasta::nova();
    let f = Ficheiro { nome: "m.bin", bytes: 10, sha256: "00" };
    let r = descarregar_ficheiro(&format!("http://127.0.0.1:{porta}/x"), &f, &pasta.0, &|_| {}, &nao_cancelado());
    assert!(matches!(r, Err(ErroDescarga::Rede(_))), "{r:?}");
    let msg = r.unwrap_err().to_string();
    assert!(msg.contains("ligação") || msg.contains("Internet"), "{msg}");
}

#[test]
fn disco_cheio_diz_que_falta_espaco() {
    let e = erro_de_escrita(&std::io::Error::from(std::io::ErrorKind::StorageFull));
    assert!(matches!(e, ErroDescarga::SemEspaco(_)));
    let msg = e.to_string();
    assert!(msg.contains("espaço"), "{msg}");
    #[cfg(windows)]
    {
        assert!(matches!(erro_de_escrita(&std::io::Error::from_raw_os_error(112)), ErroDescarga::SemEspaco(_)));
    }
    assert!(matches!(erro_de_escrita(&std::io::Error::from(std::io::ErrorKind::PermissionDenied)), ErroDescarga::Disco(_)));
}

#[test]
fn esta_descarregado_so_com_o_ficheiro_final_completo() {
    let pasta = Pasta::nova();
    let f = Ficheiro { nome: "m.bin", bytes: 8, sha256: "00" };
    assert!(!esta_descarregado_ficheiro(&f, &pasta.0));
    fs::write(pasta.0.join("m.bin.parcial"), [0u8; 8]).unwrap();
    assert!(!esta_descarregado_ficheiro(&f, &pasta.0), "o parcial não conta");
    fs::write(pasta.0.join("m.bin"), [0u8; 5]).unwrap();
    assert!(!esta_descarregado_ficheiro(&f, &pasta.0), "tamanho errado");
    fs::write(pasta.0.join("m.bin"), [0u8; 8]).unwrap();
    assert!(esta_descarregado_ficheiro(&f, &pasta.0));
    assert!(!esta_descarregado(ModeloWhisper::SmallQ5, &pasta.0));
}

#[test]
fn apagar_tira_o_modelo_e_o_parcial() {
    let pasta = Pasta::nova();
    let m = ModeloWhisper::SmallQ5;
    fs::write(caminho(m, &pasta.0), b"x").unwrap();
    fs::write(format!("{}.parcial", caminho(m, &pasta.0).display()), b"y").unwrap();
    fs::write(pasta.0.join("outro.bin"), b"z").unwrap();
    apagar(m, &pasta.0).unwrap();
    assert!(!caminho(m, &pasta.0).exists());
    assert!(!pasta.0.join(format!("{}.parcial", m.ficheiro())).exists());
    assert!(pasta.0.join("outro.bin").exists());
    // Apagar o que não existe não é erro.
    apagar(m, &pasta.0).unwrap();
}

#[test]
fn modelo_ja_descarregado_nao_volta_a_pedir_nada() {
    let srv = Servidor::novo(Vec::new(), Modo::NaoExiste);
    let pasta = Pasta::nova();
    let f = Ficheiro { nome: "m.bin", bytes: 8, sha256: "00" };
    fs::write(pasta.0.join("m.bin"), [0u8; 8]).unwrap();
    let c = descarregar_ficheiro(&format!("{}/x", srv.url), &f, &pasta.0, &|_| {}, &nao_cancelado()).unwrap();
    assert_eq!(c, pasta.0.join("m.bin"));
    assert!(srv.ranges().is_empty());
}
