//! O áudio dos vídeos através do Media Foundation (`IMFSourceReader`), sem ffmpeg e sem sair do PC.
//!
//! Pede-se ao leitor PCM `f32`, 16 kHz, mono; é ele que insere o descodificador e o reamostrador. Se recusar
//! mono, pede-se com os canais da fonte e a média faz-se aqui (`para_mono`). Só a faixa de áudio é
//! selecionada: os fotogramas do vídeo nunca são descodificados, por isso um HEVC com AAC lê-se na mesma,
//! mesmo sem a extensão HEVC instalada.
//!
//! A fonte tem de ser aberta e usada na mesma thread (o COM e o Media Foundation inicializam-se por thread,
//! e desfazem-se quando a fonte morre).

use nucleo::transcricao::{
    duracao_conhecida, para_mono, plano_de_salto, reagir_depois_do_salto, Contratempo, ErroAudio, FonteAudio, Reacao,
};
use std::ffi::OsStr;
use std::marker::PhantomData;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use windows::core::{Error, Interface, GUID, HRESULT, PCWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, IStream, COINIT_MULTITHREADED, STGM_READ, STGM_SHARE_DENY_NONE,
};
use windows::Win32::System::Variant::{VT_I8, VT_UI8};
use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;

const TAXA_HZ: u32 = 16_000;
/// Unidades de 100 ns por segundo (o tempo do Media Foundation).
const CEM_NS: f64 = 10_000_000.0;
/// Diferenças de tempo até 10 ms entre amostras seguidas são ruído do descodificador, não buracos.
const TOLERANCIA: i64 = 160;
/// Leituras seguidas sem áudio nem fim até desistir (o Windows não devia nunca chegar aqui).
const MAX_LEITURAS_VAZIAS: u32 = 20_000;
/// Fluxos a espreitar à procura do áudio.
const MAX_FLUXOS: u32 = 128;
/// Maior caminho que o Media Foundation aceita por URL (MAX_PATH, com o zero final).
const MAX_PATH: usize = 260;
/// Segundos antes de `inicio` onde se salta, para o descodificador aquecer.
const PRE_ROLO: f64 = 1.0;
/// Quantas vezes se repete o pedido de formato quando muda a meio da leitura.
const MAX_REPEDIDOS: u32 = 3;

const RPC_E_CHANGED_MODE: HRESULT = HRESULT(0x8001_0106_u32 as i32);
/// ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION.
const WIN32_ERROS: [(u32, &str); 5] = [
    (2, "O ficheiro não existe."),
    (3, "A pasta do ficheiro não existe."),
    (5, "O Windows não deixa abrir este ficheiro (sem permissão)."),
    (32, "O ficheiro está a ser usado por outra aplicação. Fecha-a e tenta outra vez."),
    (33, "O ficheiro está bloqueado por outra aplicação. Fecha-a e tenta outra vez."),
];

/// O código do Windows dentro de um HRESULT, venha ele do Win32 (`0x8007…`) ou dos fluxos COM (`0x8003…`, os
/// `STG_E_…`, que usam os mesmos números para ficheiro inexistente, sem permissão, em uso e bloqueado).
fn codigo_win32(c: HRESULT) -> Option<u32> {
    let c = c.0 as u32;
    matches!(c >> 16, 0x8007 | 0x8003).then_some(c & 0xFFFF)
}

/// O ficheiro está aberto por outra aplicação (partilha ou bloqueio)?
fn em_uso(c: HRESULT) -> bool {
    matches!(codigo_win32(c), Some(32 | 33))
}

/// Falta um descodificador ou um leitor do contentor (ou é o que o Media Foundation diz).
fn sem_codec(c: HRESULT) -> bool {
    c == MF_E_TOPO_CODEC_NOT_FOUND || c == MF_E_UNSUPPORTED_BYTESTREAM_TYPE
}

// ---------------------------------------------------------------------------
// COM e Media Foundation por thread
// ---------------------------------------------------------------------------

/// Inicialização do COM e do Media Foundation nesta thread; desfaz-se quando morre.
struct Plataforma {
    com: bool,
}

impl Plataforma {
    fn iniciar() -> Result<Plataforma, ErroAudio> {
        // SAFETY: chamadas simples sem ponteiros; cada sucesso é desfeito no Drop (ou logo abaixo, se falhar).
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // S_OK e S_FALSE (já iniciado nesta thread) pedem CoUninitialize; uma thread já em modo apartamento
        // (RPC_E_CHANGED_MODE) serve na mesma, mas não é nossa para desfazer.
        let com = if hr.is_ok() {
            true
        } else if hr == RPC_E_CHANGED_MODE {
            false
        } else {
            return Err(ErroAudio::NaoLido(format!("Não foi possível iniciar o COM do Windows ({}).", hr.message())));
        };
        // SAFETY: MFStartup não recebe ponteiros; o MFShutdown correspondente está no Drop.
        if let Err(e) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) } {
            if com {
                // SAFETY: par do CoInitializeEx bem-sucedido acima.
                unsafe { CoUninitialize() };
            }
            return Err(ErroAudio::NaoLido(format!(
                "Não foi possível iniciar o Media Foundation (falta o Windows Media Feature Pack?): {}",
                e.message()
            )));
        }
        Ok(Plataforma { com })
    }
}

impl Drop for Plataforma {
    fn drop(&mut self) {
        // SAFETY: pares do MFStartup e do CoInitializeEx feitos em `iniciar`, na mesma thread (a fonte não é Send).
        unsafe {
            let _ = MFShutdown();
            if self.com {
                CoUninitialize();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Caminhos e erros
// ---------------------------------------------------------------------------

/// O Media Foundation nem sempre aceita o prefixo `\\?\`: tira-o quando o resto é um caminho normal.
pub fn sem_prefixo_longo(caminho: &str) -> String {
    if let Some(resto) = caminho.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{resto}");
    }
    if let Some(resto) = caminho.strip_prefix(r"\\?\") {
        let b = resto.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
            return resto.to_string();
        }
    }
    caminho.to_string()
}

fn largo(texto: impl AsRef<OsStr>) -> Vec<u16> {
    texto.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

fn hex(e: &Error) -> String {
    format!("{} (0x{:08X})", e.message().trim(), e.code().0 as u32)
}

/// O leitor, o fluxo (se foi preciso), o índice da faixa de áudio e o seu subtipo.
type LeitorAberto = (IMFSourceReader, Option<IMFByteStream>, u32, GUID);

/// Abre o ficheiro com só a primeira faixa de áudio selecionada.
///
/// Um vídeo ainda a ser gravado ou copiado pode estar incompleto, e o Media Foundation diz então que não conhece
/// o formato, ou outra coisa qualquer. Se não abre e alguém o tem aberto para escrita, é isso que se diz. Um vídeo
/// sem som é outra coisa: o ficheiro leu-se, e não é por fechar a outra aplicação que passa a ter áudio.
fn abrir_leitor(caminho: &Path) -> Result<LeitorAberto, ErroAudio> {
    tentar_abrir_leitor(caminho).map_err(|e| match e {
        ErroAudio::SemSom => e,
        ErroAudio::CodecEmFalta(_) | ErroAudio::NaoLido(_) => match aberto_para_escrita(caminho) {
            Some(uso) => classificar(&uso, &nome_do_formato(caminho)),
            None => e,
        },
    })
}

fn tentar_abrir_leitor(caminho: &Path) -> Result<LeitorAberto, ErroAudio> {
    let formato = nome_do_formato(caminho);
    let (leitor, fluxo) = criar_leitor(caminho).map_err(|e| classificar(&e, &formato))?;
    // Só o áudio: nenhum fotograma é descodificado.
    // SAFETY: o leitor é válido; os índices especiais são constantes do Media Foundation (negativos, em u32).
    unsafe { leitor.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false) }.map_err(|e| classificar(&e, &formato))?;
    let (indice, subtipo) = primeira_faixa_de_audio(&leitor)?;
    // SAFETY: como acima.
    unsafe { leitor.SetStreamSelection(indice, true) }.map_err(|e| classificar(&e, &formato))?;
    Ok((leitor, fluxo, indice, subtipo))
}

/// O que o utilizador deve ler quando o Media Foundation falha. `codec` é o formato em causa (para a mensagem).
/// Só a falta de um descodificador (ou de um leitor do contentor) é `CodecEmFalta`: `MF_E_INVALIDMEDIATYPE` quer
/// dizer que havia descodificador e recusou o formato pedido, o que é outro problema (`NaoLido`, com o código).
fn classificar(e: &Error, codec: &str) -> ErroAudio {
    let c = e.code();
    if sem_codec(c) {
        return ErroAudio::CodecEmFalta(codec.to_string());
    }
    if let Some((_, m)) = WIN32_ERROS.iter().find(|(n, _)| codigo_win32(c) == Some(*n)) {
        return ErroAudio::NaoLido((*m).to_string());
    }
    ErroAudio::NaoLido(hex(e))
}

fn nome_do_codec(subtipo: &GUID) -> String {
    let nomes: [(GUID, &str); 12] = [
        (MFAudioFormat_AAC, "AAC"),
        (MFAudioFormat_MP3, "MP3"),
        (MFAudioFormat_MPEG, "MPEG"),
        (MFAudioFormat_WMAudioV8, "WMA"),
        (MFAudioFormat_WMAudioV9, "WMA"),
        (MFAudioFormat_Dolby_AC3, "AC-3"),
        (MFAudioFormat_Dolby_DDPlus, "E-AC-3"),
        (MFAudioFormat_FLAC, "FLAC"),
        (MFAudioFormat_Opus, "Opus"),
        (MFAudioFormat_ALAC, "ALAC"),
        (MFAudioFormat_PCM, "PCM"),
        (MFAudioFormat_Float, "PCM"),
    ];
    match nomes.iter().find(|(g, _)| g == subtipo) {
        Some((_, n)) => (*n).to_string(),
        None => format!("áudio {:08X}", subtipo.data1),
    }
}

/// O Windows recusa saltos para lá do fim da apresentação com estes códigos (o ASF usa o seu).
fn fora_do_fim(c: HRESULT) -> bool {
    c == MF_E_INVALIDREQUEST || c == MF_E_ASF_OUTOFRANGE
}

fn nome_do_formato(caminho: &Path) -> String {
    match caminho.extension().and_then(|e| e.to_str()) {
        Some(e) if !e.is_empty() => e.to_uppercase(),
        _ => "formato desconhecido".to_string(),
    }
}

// ---------------------------------------------------------------------------
// A fonte
// ---------------------------------------------------------------------------

pub struct FonteMediaFoundation {
    // A ordem importa: o leitor e o fluxo morrem antes do `MFShutdown`.
    leitor: IMFSourceReader,
    _fluxo: Option<IMFByteStream>,
    /// Para reabrir o ficheiro se um salto estragar o leitor.
    caminho: PathBuf,
    indice: u32,
    canais: usize,
    duracao: f64,
    codec: String,
    _plataforma: Plataforma,
    /// A fonte pertence à thread que a abriu.
    _fixa: PhantomData<*const ()>,
}

impl FonteMediaFoundation {
    /// Abre o ficheiro e deixa só a primeira faixa de áudio selecionada, em `f32`, 16 kHz.
    pub fn abrir(caminho: &Path) -> Result<FonteMediaFoundation, ErroAudio> {
        match std::fs::metadata(caminho) {
            Ok(m) if m.is_dir() => return Err(ErroAudio::NaoLido("Isto é uma pasta, não um vídeo.".into())),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(ErroAudio::NaoLido("O ficheiro não existe.".into())),
            Err(_) => {} // permissões e outros casos: o Media Foundation diz melhor
        }
        let plataforma = Plataforma::iniciar()?;
        let (leitor, fluxo, indice, subtipo) = abrir_leitor(caminho)?;
        let codec = nome_do_codec(&subtipo);

        // Sem duração declarada (ou ilegível) abre-se na mesma: lê-se até ao fim verdadeiro do áudio.
        let duracao = duracao_em_segundos(&leitor).unwrap_or(0.0);
        let mut fonte = FonteMediaFoundation {
            leitor,
            _fluxo: fluxo,
            caminho: caminho.to_path_buf(),
            indice,
            canais: 1,
            duracao,
            codec,
            _plataforma: plataforma,
            _fixa: PhantomData,
        };
        fonte.pedir_formato()?;
        Ok(fonte)
    }

    /// Como `abrir`, mas a fingir que o ficheiro não declara duração (para testar a recuperação dos saltos).
    #[cfg(test)]
    pub fn abrir_sem_duracao(caminho: &Path) -> Result<FonteMediaFoundation, ErroAudio> {
        let mut fonte = FonteMediaFoundation::abrir(caminho)?;
        fonte.duracao = 0.0;
        Ok(fonte)
    }

    /// Pede PCM `f32` a 16 kHz: primeiro mono; se o leitor recusar, com os canais da faixa (a média faz-se aqui).
    fn pedir_formato(&mut self) -> Result<(), ErroAudio> {
        let nativos = canais_nativos(&self.leitor, self.indice).unwrap_or(2).max(1);
        let mut tentativas = vec![1u32];
        if nativos > 1 {
            tentativas.push(nativos);
        }
        let mut ultimo: Option<Error> = None;
        for canais in tentativas {
            match pedir_saida(&self.leitor, self.indice, canais) {
                Ok(()) => {
                    let f = formato_atual(&self.leitor, self.indice).map_err(|e| classificar(&e, &self.codec))?;
                    if !f.serve() {
                        return Err(ErroAudio::NaoLido(format!(
                            "O Windows entregou áudio a {} Hz, {} canais, {} bits{} em vez de f32 a 16 kHz.",
                            f.taxa,
                            f.canais,
                            f.bits,
                            if f.decimal { " (decimal)" } else { " (inteiro)" }
                        )));
                    }
                    self.canais = f.canais as usize;
                    return Ok(());
                }
                // Um erro de codec é definitivo; outro (formato recusado) pode ceder a mais canais.
                Err(e) if e.code() == MF_E_TOPO_CODEC_NOT_FOUND => return Err(classificar(&e, &self.codec)),
                Err(e) => ultimo = Some(e),
            }
        }
        Err(match ultimo {
            Some(e) => classificar(&e, &self.codec),
            None => ErroAudio::NaoLido("O Windows não aceitou o formato de áudio pedido.".into()),
        })
    }

    /// Posiciona o leitor `PRE_ROLO` segundos antes da amostra absoluta `amostra` (sem passar do início),
    /// seguindo o `plano_de_salto`: passa-se à posição seguinte do plano quando o Windows recusa por estar
    /// fora do ficheiro; qualquer outra recusa, ou a da última posição, é um erro.
    fn saltar(&self, amostra: i64) -> Result<(), ErroAudio> {
        let alvo = (amostra as f64 / f64::from(TAXA_HZ) - PRE_ROLO).max(0.0);
        let mut recusa: Option<Error> = None;
        for posicao in plano_de_salto(alvo, self.duracao) {
            match self.posicionar(posicao) {
                Ok(()) => return Ok(()),
                Err(e) if fora_do_fim(e.code()) => recusa = Some(e),
                Err(e) => return Err(self.erro(&e)),
            }
        }
        Err(match recusa {
            Some(e) => self.erro(&e),
            None => ErroAudio::NaoLido("O Windows não aceitou nenhuma posição no ficheiro.".into()),
        })
    }

    /// Troca o leitor por um novo (o antigo pode ter ficado inutilizável depois de um salto). Um leitor acabado
    /// de abrir está no início: não se salta, porque há ficheiros que não aceitam salto nenhum.
    fn reabrir(&mut self) -> Result<(), ErroAudio> {
        let (leitor, fluxo, indice, subtipo) = abrir_leitor(&self.caminho)?;
        self.leitor = leitor;
        self._fluxo = fluxo;
        self.indice = indice;
        self.codec = nome_do_codec(&subtipo);
        self.pedir_formato()
    }

    /// Uma chamada ao `ReadSample`. A falha pode vir no código ou só na bandeira de erro: aqui é sempre `Err`.
    fn ler_uma(&self) -> Result<Leitura, ErroAudio> {
        let mut flags = 0u32;
        let mut tempo = 0i64;
        let mut amostra: Option<IMFSample> = None;
        // SAFETY: os três ponteiros de saída apontam para locais que vivem até ao fim da chamada.
        unsafe { self.leitor.ReadSample(self.indice, 0, None, Some(&mut flags), Some(&mut tempo), Some(&mut amostra)) }
            .map_err(|e| self.erro(&e))?;
        let flags = flags as i32;
        if flags & MF_SOURCE_READERF_ERROR.0 != 0 {
            return Err(ErroAudio::NaoLido("O Windows falhou a meio da leitura do áudio.".into()));
        }
        Ok(Leitura { flags, tempo, amostra })
    }

    fn posicionar(&self, segundos: f64) -> Result<(), Error> {
        let destino = position((segundos * CEM_NS) as i64);
        // SAFETY: GUID_NULL e o PROPVARIANT (VT_I8, sem recursos a libertar) vivem até ao fim da chamada.
        unsafe { self.leitor.SetCurrentPosition(&GUID::zeroed(), &destino) }
    }

    fn erro(&self, e: &Error) -> ErroAudio {
        classificar(e, &self.codec)
    }
}

/// O que o `ReadSample` devolveu.
struct Leitura {
    flags: i32,
    tempo: i64,
    amostra: Option<IMFSample>,
}

/// O que fazer ao leitor antes da próxima leitura.
enum Preparar {
    /// Nada: continua de onde está.
    Nada,
    /// Saltar para perto do `cursor`.
    Saltar,
    /// Abrir o ficheiro de novo e ler do zero.
    Reabrir,
}

impl FonteAudio for FonteMediaFoundation {
    fn duracao(&self) -> f64 {
        self.duracao
    }

    fn ler(&mut self, inicio: f64, duracao: f64) -> Result<Vec<f32>, ErroAudio> {
        let inicio = if inicio.is_finite() { inicio.max(0.0) } else { 0.0 };
        let pedidas = if duracao.is_finite() { (duracao.max(0.0) * f64::from(TAXA_HZ)).round() as usize } else { 0 };
        if pedidas == 0 {
            return Ok(Vec::new());
        }
        let primeira = (inicio * f64::from(TAXA_HZ)).round() as i64;
        let fim = primeira + pedidas as i64;

        let mut saida: Vec<f32> = Vec::with_capacity(pedidas.min(TAXA_HZ as usize * 400));
        let mut cursor = primeira; // índice absoluto da próxima amostra a escrever
        let mut vazias = 0u32;
        let mut refeitos = 0u32;

        // Salta um pouco antes de `inicio`: os descodificadores (AAC, MP3…) precisam de um pré-rolo para a
        // primeira amostra sair certa. As amostras antes de `inicio` cortam-se mais abaixo, pelo tempo.
        let mut preparar = Preparar::Saltar;
        let mut amostra_vista = false; // chegou áudio desde o último salto (os buracos e as leituras vazias não contam)
        let mut reaberto = false;
        let conhecida = duracao_conhecida(self.duracao);
        while cursor < fim {
            let pronto = match std::mem::replace(&mut preparar, Preparar::Nada) {
                Preparar::Nada => Ok(()),
                Preparar::Saltar => {
                    amostra_vista = false;
                    // Se foi preciso reabrir, os saltos deste ficheiro não são de fiar: só se volta ao zero.
                    self.saltar(if reaberto { 0 } else { cursor })
                }
                Preparar::Reabrir => {
                    reaberto = true;
                    vazias = 0;
                    self.reabrir()
                }
            };
            let lida = pronto.and_then(|()| {
                if vazias > MAX_LEITURAS_VAZIAS {
                    return Err(ErroAudio::NaoLido("O Windows deixou de devolver áudio.".into()));
                }
                self.ler_uma()
            });
            let Leitura { flags: f, tempo, amostra } = match lida {
                Ok(l) => l,
                Err(e) => match reagir_depois_do_salto(conhecida, amostra_vista, reaberto, Contratempo::Falha) {
                    Reacao::Reabrir => {
                        preparar = Preparar::Reabrir;
                        continue;
                    }
                    Reacao::Fim | Reacao::Erro => return Err(e),
                },
            };
            if f & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 != 0 {
                // O formato de saída mudou a meio. Se continua f32 a 16 kHz, só mudou o número de canais e a
                // amostra que já temos serve. Senão, ela é de um formato que não sabemos ler: deita-se fora,
                // repede-se o formato e volta-se a `cursor` (o que já se juntou fica, o resto relê-se).
                let atual = formato_atual(&self.leitor, self.indice).map_err(|e| self.erro(&e))?;
                if atual.serve() {
                    self.canais = atual.canais as usize;
                } else {
                    refeitos += 1;
                    if refeitos > MAX_REPEDIDOS {
                        return Err(ErroAudio::NaoLido("O formato do áudio mudou várias vezes a meio do ficheiro.".into()));
                    }
                    self.pedir_formato()?;
                    preparar = Preparar::Saltar;
                    continue;
                }
            }
            if f & MF_SOURCE_READERF_STREAMTICK.0 != 0 && amostra.is_none() && (conhecida || amostra_vista) {
                // Buraco na faixa até `tempo`: silêncio. Enquanto o salto não for de fiar não se escreve nada:
                // se o buraco for verdadeiro, enche-o o `juntar` quando chegar a amostra seguinte.
                preencher_ate(&mut saida, &mut cursor, primeira, fim, hns_para_amostras(tempo));
            }
            match amostra {
                Some(a) => {
                    vazias = 0;
                    // Sem tempo próprio, vale o que o ReadSample devolveu (nunca o cursor: com o pré-rolo, isso meteria áudio antigo).
                    // SAFETY: `a` é uma amostra válida devolvida pelo leitor.
                    let ts = unsafe { a.GetSampleTime() }.ok().unwrap_or(tempo);
                    let ts = Some(hns_para_amostras(ts));
                    let dados = ler_amostras(&a, self.canais).map_err(|e| self.erro(&e))?;
                    amostra_vista |= !dados.is_empty();
                    if conhecida || amostra_vista {
                        juntar(&mut saida, &mut cursor, primeira, fim, ts, &dados);
                    }
                }
                None => vazias += 1,
            }
            if f & MF_SOURCE_READERF_ENDOFSTREAM.0 != 0 {
                match reagir_depois_do_salto(conhecida, amostra_vista, reaberto, Contratempo::FimDoFluxo) {
                    Reacao::Reabrir => preparar = Preparar::Reabrir,
                    Reacao::Fim | Reacao::Erro => break,
                }
            }
        }
        Ok(saida)
    }
}

// ---------------------------------------------------------------------------
// Peças
// ---------------------------------------------------------------------------

fn hns_para_amostras(hns: i64) -> i64 {
    (hns as f64 * f64::from(TAXA_HZ) / CEM_NS).round() as i64
}

fn position(hns: i64) -> PROPVARIANT {
    let mut pv = PROPVARIANT::default();
    // SAFETY: escreve-se num PROPVARIANT acabado de zerar; VT_I8 não tem nada a libertar.
    unsafe {
        let interior = &mut *pv.Anonymous.Anonymous;
        interior.vt = VT_I8;
        interior.Anonymous.hVal = hns;
    }
    pv
}

/// Acrescenta silêncio até ao índice absoluto `ate` (sem passar de `fim`, e só se o buraco for maior que a tolerância).
fn preencher_ate(saida: &mut Vec<f32>, cursor: &mut i64, primeira: i64, fim: i64, ate: i64) {
    let ate = ate.min(fim);
    if ate - *cursor > TOLERANCIA {
        let zeros = (ate - *cursor) as usize;
        saida.resize(saida.len() + zeros, 0.0);
        *cursor = ate;
        debug_assert_eq!(*cursor - primeira, saida.len() as i64);
    }
}

/// Mete as amostras de `dados` (que começam em `inicio`, se o tempo se conhece) na posição certa:
/// o que fica antes do que já temos corta-se (o salto para o ponto-chave deixa amostras antes do pedido, e
/// as sobreposições também), buracos maiores que a tolerância enchem-se de silêncio, e nunca se passa de `fim`.
fn juntar(saida: &mut Vec<f32>, cursor: &mut i64, primeira: i64, fim: i64, inicio: Option<i64>, dados: &[f32]) {
    let inicio = inicio.unwrap_or(*cursor);
    if inicio > *cursor {
        preencher_ate(saida, cursor, primeira, fim, inicio);
    }
    let salto = (*cursor - inicio).max(0) as usize;
    if salto >= dados.len() {
        return;
    }
    let cabem = (fim - *cursor).max(0) as usize;
    let dados = &dados[salto..];
    let dados = &dados[..dados.len().min(cabem)];
    saida.extend_from_slice(dados);
    *cursor += dados.len() as i64;
}

/// Cria o leitor: por URL com um caminho normal; por um fluxo de ficheiro (que também abre ficheiros em uso e
/// caminhos compridos) quando o caminho passa do MAX_PATH ou o URL falha, seja qual for o código: com o ficheiro
/// aberto por outra aplicação, o Media Foundation nem sempre diz "em uso" (pode dizer que não conhece o formato).
///
/// Se o fluxo também falhar, vale o erro dele quando é "em uso"; senão, o do URL.
fn criar_leitor(caminho: &Path) -> Result<(IMFSourceReader, Option<IMFByteStream>), Error> {
    let erro_do_url = match leitor_por_url(caminho) {
        Some(Ok(leitor)) => return Ok((leitor, None)),
        Some(Err(e)) => Some(e),
        None => None,
    };
    let por_fluxo = fluxo_de_ficheiro(&absoluto_longo(caminho)).and_then(|f| leitor_do_fluxo(&f).map(|l| (l, Some(f))));
    por_fluxo.map_err(|e| if em_uso(e.code()) { e } else { erro_do_url.unwrap_or(e) })
}

/// `None` se o caminho for comprido demais para um URL do Media Foundation.
fn leitor_por_url(caminho: &Path) -> Option<Result<IMFSourceReader, Error>> {
    let url = largo(sem_prefixo_longo(&caminho.to_string_lossy()));
    // SAFETY: `url` termina em zero e vive até ao fim da chamada.
    (url.len() <= MAX_PATH).then(|| unsafe { MFCreateSourceReaderFromURL(PCWSTR(url.as_ptr()), None::<&IMFAttributes>) })
}

fn leitor_do_fluxo(fluxo: &IMFByteStream) -> Result<IMFSourceReader, Error> {
    // SAFETY: o fluxo é válido.
    unsafe { MFCreateSourceReaderFromByteStream(fluxo, None::<&IMFAttributes>) }
}

/// O erro de partilha, se outra aplicação tiver o ficheiro aberto para escrita: pede-se para ler sem deixar
/// ninguém escrever, o que o Windows recusa enquanto houver um escritor. O ficheiro fecha-se logo.
fn aberto_para_escrita(caminho: &Path) -> Option<Error> {
    const PARTILHA_LER_E_APAGAR: u32 = 1 | 4; // FILE_SHARE_READ | FILE_SHARE_DELETE
    let aberto = std::fs::OpenOptions::new().read(true).share_mode(PARTILHA_LER_E_APAGAR).open(absoluto_longo(caminho));
    aberto.err().map(Error::from).filter(|e| em_uso(e.code()))
}

/// O que dá cada forma de abrir o ficheiro, com os códigos, para os testes explicarem uma falha.
#[cfg(test)]
pub fn diagnostico_da_abertura(caminho: &Path) -> String {
    fn texto<T>(r: &Result<T, Error>) -> String {
        r.as_ref().map_or_else(hex, |_| "abriu".to_string())
    }
    let _plataforma = match Plataforma::iniciar() {
        Ok(p) => p,
        Err(e) => return format!("Media Foundation não inicia: {e}"),
    };
    let url = leitor_por_url(caminho).map_or_else(|| "caminho comprido demais".to_string(), |r| texto(&r));
    let fluxo = fluxo_de_ficheiro(&absoluto_longo(caminho));
    let leitor = fluxo.as_ref().map_or_else(|_| "não se tentou".to_string(), |f| texto(&leitor_do_fluxo(f)));
    let escritor = aberto_para_escrita(caminho).map_or_else(|| "não".to_string(), |e| hex(&e));
    format!("por URL: {url}; abrir o fluxo: {}; leitor sobre o fluxo: {leitor}; aberto para escrita: {escritor}", texto(&fluxo))
}

/// Caminho absoluto com o prefixo `\\?\` (ou `\\?\UNC\`): um `C:\…` com mais de 260 caracteres, como o que
/// um diálogo de ficheiros dá, só se abre assim.
fn absoluto_longo(caminho: &Path) -> std::path::PathBuf {
    let absoluto = std::path::absolute(caminho).unwrap_or_else(|_| caminho.to_path_buf());
    nucleo::disco::caminho_fs(&absoluto)
}

/// `IMFByteStream` sobre o ficheiro aberto sem exclusividade; o nome do ficheiro ajuda o Windows a reconhecer o formato.
fn fluxo_de_ficheiro(caminho: &Path) -> Result<IMFByteStream, Error> {
    let completo = largo(caminho.as_os_str());
    // SAFETY: `completo` termina em zero e vive até ao fim da chamada.
    let stream: IStream = unsafe {
        SHCreateStreamOnFileEx(PCWSTR(completo.as_ptr()), STGM_READ.0 | STGM_SHARE_DENY_NONE.0, 0, false, None::<&IStream>)
    }?;
    // SAFETY: o IStream é válido.
    let fluxo = unsafe { MFCreateMFByteStreamOnStream(&stream) }?;
    if let Some(nome) = caminho.file_name() {
        let nome = largo(nome);
        if let Ok(atributos) = fluxo.cast::<IMFAttributes>() {
            // SAFETY: `nome` termina em zero e vive até ao fim da chamada. A dica é opcional: ignora-se a falha.
            let _ = unsafe { atributos.SetString(&MF_BYTESTREAM_ORIGIN_NAME, PCWSTR(nome.as_ptr())) };
        }
    }
    Ok(fluxo)
}

/// Índice e subtipo da primeira faixa de áudio; sem nenhuma, `SemSom`.
fn primeira_faixa_de_audio(leitor: &IMFSourceReader) -> Result<(u32, GUID), ErroAudio> {
    for i in 0..MAX_FLUXOS {
        // SAFETY: o leitor é válido.
        let tipo = match unsafe { leitor.GetNativeMediaType(i, 0) } {
            Ok(t) => t,
            Err(e) if e.code() == MF_E_INVALIDSTREAMNUMBER => break,
            Err(_) => continue, // um fluxo sem tipos legíveis não é o que procuramos
        };
        // SAFETY: o tipo é válido.
        let principal = unsafe { tipo.GetGUID(&MF_MT_MAJOR_TYPE) };
        if principal.is_ok_and(|g| g == MFMediaType_Audio) {
            // SAFETY: como acima.
            let subtipo = unsafe { tipo.GetGUID(&MF_MT_SUBTYPE) }.unwrap_or_default();
            return Ok((i, subtipo));
        }
    }
    Err(ErroAudio::SemSom)
}

fn duracao_em_segundos(leitor: &IMFSourceReader) -> Result<f64, Error> {
    // SAFETY: o leitor e o GUID são válidos; um UI8 não tem nada a libertar.
    let pv = unsafe { leitor.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION) }?;
    // SAFETY: o campo lido corresponde ao `vt` verificado.
    let hns = unsafe {
        let interior = &*pv.Anonymous.Anonymous;
        if interior.vt == VT_UI8 {
            interior.Anonymous.uhVal
        } else if interior.vt == VT_I8 {
            interior.Anonymous.hVal.max(0) as u64
        } else {
            0
        }
    };
    Ok(hns as f64 / CEM_NS)
}

fn canais_nativos(leitor: &IMFSourceReader, indice: u32) -> Option<u32> {
    // SAFETY: o leitor e o tipo são válidos.
    let tipo = unsafe { leitor.GetNativeMediaType(indice, 0) }.ok()?;
    unsafe { tipo.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS) }.ok()
}

/// O formato que o leitor entrega neste momento.
struct FormatoSaida {
    canais: u32,
    taxa: u32,
    bits: u32,
    decimal: bool,
}

impl FormatoSaida {
    /// É o que se pediu (f32, 16 kHz) com pelo menos um canal.
    fn serve(&self) -> bool {
        self.decimal && self.bits == 32 && self.taxa == TAXA_HZ && self.canais > 0
    }
}

fn formato_atual(leitor: &IMFSourceReader, indice: u32) -> Result<FormatoSaida, Error> {
    // SAFETY: o leitor e o tipo são válidos.
    unsafe {
        let tipo = leitor.GetCurrentMediaType(indice)?;
        Ok(FormatoSaida {
            canais: tipo.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?,
            taxa: tipo.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?,
            bits: tipo.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(0),
            decimal: tipo.GetGUID(&MF_MT_SUBTYPE).is_ok_and(|g| g == MFAudioFormat_Float),
        })
    }
}

/// Pede PCM `f32` a 16 kHz com `canais` canais.
fn pedir_saida(leitor: &IMFSourceReader, indice: u32, canais: u32) -> Result<(), Error> {
    // SAFETY: todos os objetos são válidos e os GUIDs apontam para constantes.
    unsafe {
        let tipo = MFCreateMediaType()?;
        tipo.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        tipo.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        tipo.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, canais)?;
        tipo.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, TAXA_HZ)?;
        tipo.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32)?;
        tipo.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, canais * 4)?;
        tipo.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, canais * 4 * TAXA_HZ)?;
        tipo.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        leitor.SetCurrentMediaType(indice, None, &tipo)
    }
}

/// Todas as amostras de uma `IMFSample`, em mono (valores que não são números viram silêncio).
fn ler_amostras(amostra: &IMFSample, canais: usize) -> Result<Vec<f32>, Error> {
    // SAFETY: o buffer fica bloqueado só durante a cópia; `Lock` devolve `len` bytes válidos a partir de `ptr`.
    let bytes = unsafe {
        let buffer = amostra.ConvertToContiguousBuffer()?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut len = 0u32;
        buffer.Lock(&mut ptr, None, Some(&mut len))?;
        let copia = if ptr.is_null() { Vec::new() } else { std::slice::from_raw_parts(ptr, len as usize).to_vec() };
        buffer.Unlock()?;
        copia
    };
    let floats: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .map(|x| if x.is_finite() { x } else { 0.0 })
        .collect();
    Ok(para_mono(&floats, canais))
}
