//! As versões novas: ver se há, descarregar e instalar, com o updater do Tauri. O `latest.json` e o instalador estão nas releases do
//! repo público `recap-windows`; a chave pública que confere a assinatura e o endereço estão em `tauri.conf.json`.
//!
//! Nada disto se faz sozinho, fora a pergunta de uma vez por dia ao abrir. Instalar acaba o processo sem passar pelo fim normal da
//! app: quem larga a fila é o `antes_de_sair`, mesmo antes de o instalador arrancar.

use crate::dto::ErroUi;
use crate::dto_ajustes::AtualizacaoDto;
use std::time::Duration;
use tauri::async_runtime::Mutex;
use tauri::{AppHandle, Config, Runtime};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// Como se chama este PC no `latest.json`.
const ALVO: &str = "windows-x86_64";
const PRAZO_A_PROCURAR: Duration = Duration::from_secs(20);
/// Para dez megas, numa ligação muito má.
const PRAZO_A_DESCARREGAR: Duration = Duration::from_secs(15 * 60);

struct Achada {
    update: Update,
    /// Já descarregado e com a assinatura conferida.
    instalador: Option<Vec<u8>>,
}

pub struct Atualizacoes {
    ligadas: bool,
    achada: Mutex<Option<Achada>>,
}

/// Enquanto `plugins.updater.pubkey` estiver vazia em `tauri.conf.json`, o Recap não procura atualizações nem fala nelas.
pub fn tem_chave(config: &Config) -> bool {
    let chave = config.plugins.0.get("updater").and_then(|u| u.get("pubkey")).and_then(|c| c.as_str());
    chave.is_some_and(|c| !c.trim().is_empty())
}

fn erro(mensagem: &str) -> ErroUi {
    ErroUi::novo("atualizacao", mensagem)
}

fn ao_procurar(e: Error) -> ErroUi {
    match e {
        Error::Reqwest(_) => erro("Não foi possível procurar atualizações. Vê a ligação à internet e tenta outra vez."),
        _ => erro("Não foi possível saber se há uma versão nova: o sítio das atualizações não respondeu como devia. Tenta mais tarde."),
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
    pub fn novas(ligadas: bool) -> Self {
        Atualizacoes { ligadas, achada: Mutex::new(None) }
    }

    pub fn ligadas(&self) -> bool {
        self.ligadas
    }

    /// A versão nova, se há uma. `antes_de_sair` corre ao instalar, mesmo antes de o processo acabar.
    pub async fn procurar<R: Runtime>(&self, app: &AppHandle<R>, antes_de_sair: impl Fn() + Send + Sync + 'static) -> Result<Option<AtualizacaoDto>, ErroUi> {
        if !self.ligadas {
            return Ok(None);
        }
        let procura = app.updater_builder().target(ALVO).timeout(PRAZO_A_PROCURAR).on_before_exit(antes_de_sair).build().map_err(ao_procurar)?;
        let mut achada = self.achada.lock().await;
        let Some(mut update) = procura.check().await.map_err(ao_procurar)? else {
            *achada = None;
            return Ok(None);
        };
        update.timeout = Some(PRAZO_A_DESCARREGAR);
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
