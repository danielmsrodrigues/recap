//! Modelos do Whisper (ggml, quantizados) e o seu download: retoma onde ficou, confere o tamanho e o SHA-256
//! e só então dá o nome final ao ficheiro. Sem runtime assíncrono: um cliente HTTP bloqueante (`ureq`) e quem
//! chama põe isto numa thread.

use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Onde estão os modelos. Cada ficheiro é `<URL_BASE>/<ficheiro>`.
pub const URL_BASE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

const EXTENSAO_PARCIAL: &str = "parcial";
const BLOCO: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeloWhisper {
    /// large-v3-turbo quantizado a 5 bits: o melhor, ~574 MB.
    TurboQ5,
    /// small quantizado a 5 bits: para computadores com pouca memória e sem placa gráfica, ~190 MB.
    SmallQ5,
}

/// O que é preciso saber de um ficheiro para o descarregar e conferir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ficheiro<'a> {
    pub nome: &'a str,
    pub bytes: u64,
    pub sha256: &'a str,
}

impl ModeloWhisper {
    pub const TODOS: [ModeloWhisper; 2] = [ModeloWhisper::TurboQ5, ModeloWhisper::SmallQ5];

    pub fn ficheiro(self) -> &'static str {
        match self {
            ModeloWhisper::TurboQ5 => "ggml-large-v3-turbo-q5_0.bin",
            ModeloWhisper::SmallQ5 => "ggml-small-q5_1.bin",
        }
    }

    /// Tamanho exato do ficheiro (o `x-linked-size` do Hugging Face).
    pub fn bytes(self) -> u64 {
        match self {
            ModeloWhisper::TurboQ5 => 574_041_195,
            ModeloWhisper::SmallQ5 => 190_085_487,
        }
    }

    /// SHA-256 do ficheiro, tirado do cabeçalho `x-linked-etag` do Hugging Face.
    pub fn sha256(self) -> &'static str {
        match self {
            ModeloWhisper::TurboQ5 => "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
            ModeloWhisper::SmallQ5 => "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            ModeloWhisper::TurboQ5 => "Large v3 Turbo",
            ModeloWhisper::SmallQ5 => "Small",
        }
    }

    pub fn info(self) -> Ficheiro<'static> {
        Ficheiro { nome: self.ficheiro(), bytes: self.bytes(), sha256: self.sha256() }
    }
}

/// A memória em GB. Um PC de 8 GB diz ter um pouco menos (o firmware reserva parte dela), e conta como 8.
pub fn memoria_em_gb(bytes: u64) -> u64 {
    bytes.div_ceil(1 << 30)
}

/// O modelo a propor num computador: o Turbo se há placa gráfica ou 8 GB de memória, senão o Small.
pub fn sugerido(ram_gb: u64, tem_gpu: bool) -> ModeloWhisper {
    if tem_gpu || ram_gb >= 8 {
        ModeloWhisper::TurboQ5
    } else {
        ModeloWhisper::SmallQ5
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDescarga {
    Cancelado,
    SemEspaco(String),
    Disco(String),
    Rede(String),
    /// O servidor respondeu com este código HTTP.
    Servidor(u16),
    /// O ficheiro não tem o tamanho ou o SHA-256 esperados: foi apagado.
    Corrompido,
}

impl fmt::Display for ErroDescarga {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDescarga::Cancelado => write!(f, "Transferência cancelada. O que já foi transferido fica guardado."),
            ErroDescarga::SemEspaco(_) => write!(
                f,
                "Não há espaço livre no disco para guardar o modelo. Liberte espaço e tente outra vez: o que já foi transferido fica guardado."
            ),
            ErroDescarga::Disco(d) => write!(f, "Não foi possível guardar o modelo no disco: {d}"),
            ErroDescarga::Rede(d) => write!(
                f,
                "Falhou a ligação ao servidor dos modelos ({d}). Verifique a ligação à Internet: o que já foi transferido fica guardado e a transferência retoma de onde ficou."
            ),
            ErroDescarga::Servidor(c) => {
                write!(f, "O servidor dos modelos respondeu com o erro {c}. Tente outra vez mais tarde.")
            }
            ErroDescarga::Corrompido => write!(
                f,
                "A transferência do modelo ficou corrompida (a verificação falhou) e foi apagada. Tente outra vez."
            ),
        }
    }
}

impl std::error::Error for ErroDescarga {}

/// O disco está cheio? (`ERROR_DISK_FULL` e `ERROR_HANDLE_DISK_FULL` no Windows.)
pub fn disco_cheio(e: &io::Error) -> bool {
    if e.kind() == io::ErrorKind::StorageFull {
        return true;
    }
    #[cfg(windows)]
    {
        return matches!(e.raw_os_error(), Some(112) | Some(39));
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn erro_de_escrita(e: &io::Error) -> ErroDescarga {
    if disco_cheio(e) {
        ErroDescarga::SemEspaco(e.to_string())
    } else {
        ErroDescarga::Disco(e.to_string())
    }
}

fn erro_de_rede(e: ureq::Error) -> ErroDescarga {
    match e {
        ureq::Error::HostNotFound => ErroDescarga::Rede("não encontrei o servidor".to_string()),
        ureq::Error::Timeout(_) => ErroDescarga::Rede("o servidor demorou demasiado a responder".to_string()),
        ureq::Error::Io(e) => ErroDescarga::Rede(e.to_string()),
        outro => ErroDescarga::Rede(outro.to_string()),
    }
}

pub fn caminho(modelo: ModeloWhisper, pasta: &Path) -> PathBuf {
    pasta.join(modelo.ficheiro())
}

fn caminho_parcial(f: &Ficheiro, pasta: &Path) -> PathBuf {
    pasta.join(format!("{}.{EXTENSAO_PARCIAL}", f.nome))
}

/// O modelo está inteiro na pasta? (Só o ficheiro final conta, e com o tamanho certo: o SHA-256 foi
/// conferido antes de lhe dar este nome.)
pub fn esta_descarregado(modelo: ModeloWhisper, pasta: &Path) -> bool {
    esta_descarregado_ficheiro(&modelo.info(), pasta)
}

pub fn esta_descarregado_ficheiro(f: &Ficheiro, pasta: &Path) -> bool {
    fs::metadata(pasta.join(f.nome)).map(|m| m.is_file() && m.len() == f.bytes).unwrap_or(false)
}

/// Os bytes que já vieram de uma transferência a meio; 0 se não há nenhuma.
pub fn ja_transferido(modelo: ModeloWhisper, pasta: &Path) -> u64 {
    fs::metadata(caminho_parcial(&modelo.info(), pasta)).map_or(0, |m| m.len())
}

/// Apaga o modelo e o que sobrou de uma transferência a meio. O que não existe não é erro.
pub fn apagar(modelo: ModeloWhisper, pasta: &Path) -> io::Result<()> {
    let f = modelo.info();
    for c in [pasta.join(f.nome), caminho_parcial(&f, pasta)] {
        match fs::remove_file(&c) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

pub fn descarregar(
    modelo: ModeloWhisper,
    pasta: &Path,
    progresso: &dyn Fn(f32),
    cancelado: &AtomicBool,
) -> Result<PathBuf, ErroDescarga> {
    descarregar_de(URL_BASE, modelo, pasta, progresso, cancelado)
}

/// Como `descarregar`, mas de outro servidor (os testes usam um local).
pub fn descarregar_de(
    base: &str,
    modelo: ModeloWhisper,
    pasta: &Path,
    progresso: &dyn Fn(f32),
    cancelado: &AtomicBool,
) -> Result<PathBuf, ErroDescarga> {
    let url = format!("{}/{}", base.trim_end_matches('/'), modelo.ficheiro());
    descarregar_ficheiro(&url, &modelo.info(), pasta, progresso, cancelado)
}

/// Descarrega `url` para `<pasta>/<nome>.parcial` (retomando o que lá estiver), confere tamanho e SHA-256 e
/// renomeia para `<pasta>/<nome>`. `progresso` recebe a fração de 0 a 1. Se `cancelado` passar a verdadeiro
/// pára e o parcial fica. Erros de rede e de disco também o deixam; um SHA-256 errado apaga-o.
pub fn descarregar_ficheiro(
    url: &str,
    f: &Ficheiro,
    pasta: &Path,
    progresso: &dyn Fn(f32),
    cancelado: &AtomicBool,
) -> Result<PathBuf, ErroDescarga> {
    fs::create_dir_all(pasta).map_err(|e| erro_de_escrita(&e))?;
    let final_ = pasta.join(f.nome);
    if esta_descarregado_ficheiro(f, pasta) {
        progresso(1.0);
        return Ok(final_);
    }
    let parcial = caminho_parcial(f, pasta);
    transferir(url, f, &parcial, progresso, cancelado)?;

    let hash = sha256_de(&parcial, cancelado)?;
    if !hash.eq_ignore_ascii_case(f.sha256) {
        let _ = fs::remove_file(&parcial);
        return Err(ErroDescarga::Corrompido);
    }
    match fs::remove_file(&final_) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(erro_de_escrita(&e)),
    }
    fs::rename(&parcial, &final_).map_err(|e| erro_de_escrita(&e))?;
    progresso(1.0);
    Ok(final_)
}

/// Traz os bytes que faltam para `parcial` (até ter `f.bytes`), com `Range` se já lá houver alguns.
fn transferir(
    url: &str,
    f: &Ficheiro,
    parcial: &Path,
    progresso: &dyn Fn(f32),
    cancelado: &AtomicBool,
) -> Result<(), ErroDescarga> {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        // Os códigos 4xx e 5xx tratam-se aqui (o 416 não é um erro).
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        // Uma ligação parada deixa de esperar ao fim de 20 s (e o cancelamento só é visto entre leituras).
        .timeout_per_read(Some(Duration::from_secs(20)))
        .build()
        .into();

    // No máximo duas voltas: a segunda recomeça do zero depois de se deitar fora um parcial que não serve.
    for volta in 0..2 {
        if cancelado.load(Ordering::SeqCst) {
            return Err(ErroDescarga::Cancelado);
        }
        let mut comeco = fs::metadata(parcial).map(|m| m.len()).unwrap_or(0);
        if comeco > f.bytes {
            // Maior que o modelo: não é deste ficheiro.
            let _ = fs::remove_file(parcial);
            comeco = 0;
        }
        let mut pedido = agente.get(url);
        if comeco > 0 {
            pedido = pedido.header("Range", format!("bytes={comeco}-"));
        }
        let resposta = pedido.call().map_err(erro_de_rede)?;
        let estado = resposta.status().as_u16();

        let acrescentar = match estado {
            206 => {
                let inicio = resposta
                    .headers()
                    .get("content-range")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.strip_prefix("bytes "))
                    .and_then(|v| v.split(['-', '/']).next())
                    .and_then(|v| v.trim().parse::<u64>().ok());
                if inicio != Some(comeco) {
                    // Respondeu com outro pedaço: o que há no parcial não encaixa.
                    let _ = fs::remove_file(parcial);
                    if volta == 0 {
                        continue;
                    }
                    return Err(ErroDescarga::Corrompido);
                }
                comeco > 0
            }
            // O servidor ignorou o `Range` e mandou o ficheiro todo: recomeça-se do princípio.
            200 => false,
            // Pedimos a partir do fim: se o parcial já tem tudo, só falta conferir.
            416 if comeco == f.bytes => return Ok(()),
            416 => {
                let _ = fs::remove_file(parcial);
                if volta == 0 {
                    continue;
                }
                return Err(ErroDescarga::Servidor(416));
            }
            outro => return Err(ErroDescarga::Servidor(outro)),
        };

        let mut ficheiro = if acrescentar {
            OpenOptions::new().append(true).open(parcial)
        } else {
            File::create(parcial)
        }
        .map_err(|e| erro_de_escrita(&e))?;
        let mut escrito = if acrescentar { comeco } else { 0 };
        let total = f.bytes.max(1) as f64;
        let mut ultimo = escrito as f64 / total;
        progresso(ultimo as f32);

        let mut leitor = resposta.into_body().into_reader();
        let mut buf = vec![0u8; BLOCO];
        loop {
            if cancelado.load(Ordering::SeqCst) {
                return Err(ErroDescarga::Cancelado);
            }
            let n = match leitor.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(ErroDescarga::Rede(e.to_string())),
            };
            if escrito + n as u64 > f.bytes {
                // Mais bytes do que o modelo tem: o servidor está a dar outro ficheiro.
                drop(ficheiro);
                let _ = fs::remove_file(parcial);
                return Err(ErroDescarga::Corrompido);
            }
            ficheiro.write_all(&buf[..n]).map_err(|e| erro_de_escrita(&e))?;
            escrito += n as u64;
            let fracao = escrito as f64 / total;
            if fracao - ultimo >= 0.001 {
                ultimo = fracao;
                progresso(fracao as f32);
            }
        }
        ficheiro.flush().map_err(|e| erro_de_escrita(&e))?;
        if escrito < f.bytes {
            return Err(ErroDescarga::Rede("a ligação foi cortada antes do fim".to_string()));
        }
        return Ok(());
    }
    Err(ErroDescarga::Corrompido)
}

fn sha256_de(caminho: &Path, cancelado: &AtomicBool) -> Result<String, ErroDescarga> {
    let mut f = File::open(caminho).map_err(|e| ErroDescarga::Disco(e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if cancelado.load(Ordering::SeqCst) {
            return Err(ErroDescarga::Cancelado);
        }
        let n = f.read(&mut buf).map_err(|e| ErroDescarga::Disco(e.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
