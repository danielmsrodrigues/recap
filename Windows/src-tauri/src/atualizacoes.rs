//! As versões novas: ver se há, descarregar e instalar, com o updater do Tauri. O `latest.json` está no repo privado
//! `recap-windows` e os instaladores nas releases dele. Pedem-se à API do GitHub com um token que só lê esse repo e que vai dentro do
//! programa. A chave pública que confere a assinatura e o endereço estão em `tauri.conf.json`.
//!
//! Nada disto se faz sozinho, fora a pergunta de uma vez por dia ao abrir. Instalar acaba o processo sem passar pelo fim normal da
//! app: quem larga a fila é o `antes_de_sair`, mesmo antes de o instalador arrancar.

use crate::dto::ErroUi;
use crate::dto_ajustes::AtualizacaoDto;
use std::time::Duration;
use tauri::async_runtime::Mutex;
use tauri::http::header::{HeaderValue, ACCEPT, AUTHORIZATION};
use tauri::{AppHandle, Config, Runtime, Url};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// Como se chama este PC no `latest.json`.
const ALVO: &str = "windows-x86_64";
const PRAZO_A_PROCURAR: Duration = Duration::from_secs(20);
/// Para dez megas, numa ligação muito má.
const PRAZO_A_DESCARREGAR: Duration = Duration::from_secs(15 * 60);

/// O token com que se compilou: só o põe `scripts/publicar.mjs`, no Mac que publica. O Actions não o tem, porque o que lá se compila é público.
pub const TOKEN: Option<&str> = option_env!("RECAP_UPDATE_TOKEN");

struct Achada {
    update: Update,
    /// Já descarregado e com a assinatura conferida.
    instalador: Option<Vec<u8>>,
}

pub struct Atualizacoes {
    token: Option<&'static str>,
    achada: Mutex<Option<Achada>>,
}

fn do_updater<'a>(config: &'a Config, campo: &str) -> Option<&'a str> {
    config.plugins.0.get("updater")?.pointer(campo)?.as_str()
}

/// Se o endereço é do mesmo sítio de onde veio o `latest.json`. O `latest.json` não é assinado: não pode escolher a quem se dá o token.
/// (Nos desvios para outro sítio, que é como o GitHub dá os ficheiros, quem o tira é o `reqwest`.)
fn do_mesmo_sitio(config: &Config, url: &Url) -> bool {
    do_updater(config, "/endpoints/0").and_then(|e| Url::parse(e).ok()).is_some_and(|e| e.origin() == url.origin())
}

/// Sem token, ou com a `plugins.updater.pubkey` vazia em `tauri.conf.json`, o Recap não procura atualizações nem fala nelas.
pub fn token<'a>(config: &Config, embutido: Option<&'a str>) -> Option<&'a str> {
    let chave = do_updater(config, "/pubkey");
    embutido.map(str::trim).filter(|t| !t.is_empty() && chave.is_some_and(|c| !c.trim().is_empty()))
}

fn erro(mensagem: &str) -> ErroUi {
    ErroUi::novo("atualizacao", mensagem)
}

fn ao_procurar(e: Error) -> ErroUi {
    match e {
        Error::Reqwest(_) => erro("Não foi possível procurar atualizações. Vê a ligação à internet e tenta outra vez."),
        _ => erro("Não foi possível saber se há uma versão nova: o sítio das atualizações não respondeu como devia. Tenta mais tarde; se continuar assim, pede o instalador novo a quem te deu este."),
    }
}

fn ao_descarregar(e: Error) -> ErroUi {
    match e {
        Error::Reqwest(_) | Error::Network(_) => erro("Não foi possível descarregar a atualização. Vê a ligação à internet e tenta outra vez."),
        // A assinatura não confere, ou é de outra versão.
        _ => erro("O ficheiro que chegou não é o que foi publicado, por isso não se instalou nada. Tenta outra vez mais tarde."),
    }
}

impl Atualizacoes {
    pub fn novas(token: Option<&'static str>) -> Self {
        Atualizacoes { token, achada: Mutex::new(None) }
    }

    pub fn ligadas(&self) -> bool {
        self.token.is_some()
    }

    /// A versão nova, se há uma. `antes_de_sair` corre ao instalar, mesmo antes de o processo acabar.
    pub async fn procurar<R: Runtime>(&self, app: &AppHandle<R>, antes_de_sair: impl Fn() + Send + Sync + 'static) -> Result<Option<AtualizacaoDto>, ErroUi> {
        let Some(token) = self.token else { return Ok(None) };
        let mut autorizacao = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|e| ao_procurar(e.into()))?;
        // Assim nem num registo aparece.
        autorizacao.set_sensitive(true);
        let procura = app
            .updater_builder()
            .target(ALVO)
            .timeout(PRAZO_A_PROCURAR)
            .on_before_exit(antes_de_sair)
            .header(AUTHORIZATION, autorizacao)
            // O ficheiro, e não o que o GitHub tem a dizer sobre ele.
            .and_then(|p| p.header(ACCEPT, "application/vnd.github.raw+json"))
            .and_then(|p| p.build())
            .map_err(ao_procurar)?;
        let mut achada = self.achada.lock().await;
        let Some(mut update) = procura.check().await.map_err(ao_procurar)? else {
            *achada = None;
            return Ok(None);
        };
        update.timeout = Some(PRAZO_A_DESCARREGAR);
        update.headers.insert(ACCEPT, HeaderValue::from_static("application/octet-stream"));
        if !do_mesmo_sitio(app.config(), &update.download_url) {
            update.headers.remove(AUTHORIZATION);
        }
        let dto = AtualizacaoDto { versao: update.version.clone(), notas: update.body.clone().unwrap_or_default() };
        // O que já se descarregou serve, se for o mesmo ficheiro.
        let instalador = achada.take().filter(|a| a.update.signature == update.signature && a.update.version == update.version).and_then(|a| a.instalador);
        *achada = Some(Achada { update, instalador });
        Ok(Some(dto))
    }

    pub async fn descarregar(&self) -> Result<(), ErroUi> {
        let mut achada = self.achada.lock().await;
        let Some(a) = achada.as_mut() else { return Err(erro("Procura outra vez se há uma versão nova.")) };
        if a.instalador.is_none() {
            // Só volta com a assinatura conferida.
            a.instalador = Some(a.update.download(|_, _| (), || ()).await.map_err(ao_descarregar)?);
        }
        Ok(())
    }

    /// Corre o instalador, que fecha o Recap e volta a abri-lo: se tudo correr bem, isto não volta. Bloqueia: nunca na thread da
    /// janela.
    pub fn instalar(&self) -> Result<(), ErroUi> {
        let achada = self.achada.blocking_lock();
        let Some((update, bytes)) = achada.as_ref().and_then(|a| Some((&a.update, a.instalador.as_ref()?))) else {
            return Err(erro("A atualização ainda não está descarregada."));
        };
        if cfg!(not(windows)) {
            return Err(erro("Só se instala no Windows."));
        }
        update.install(bytes).map_err(|e| ErroUi::novo("atualizacao", format!("Não foi possível começar a instalar a atualização: {e}. O Recap continua como estava.")))
    }
}
