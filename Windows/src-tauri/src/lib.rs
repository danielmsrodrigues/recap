pub mod aplicacao;
mod apontamentos;
pub mod atualizacoes;
mod comandos;
mod comandos_ajustes;
pub mod definicoes;
pub mod descargas;
pub mod dto;
pub mod dto_ajustes;
pub mod esquema;
pub mod estudo;
pub mod exportar;
mod icloud;
pub mod plataforma;
pub mod servicos;
pub mod sistema;
pub mod vigia;

use aplicacao::{Aplicacao, Aviso, Fecho, Pecas, EXTENSOES};
use atualizacoes::Atualizacoes;
use definicoes::DefinicoesGuardadas;
use descargas::Descargas;
use servicos::{Credenciais, ServicosDaApp};
use sistema::{Sistema, SistemaReal};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::plugin::TauriPlugin;
use tauri::{async_runtime, AppHandle, DragDropEvent, Emitter, Manager, RunEvent, Url, WindowEvent, Wry};

/// As pastas da app: as definições, o que é só deste PC (a fila e os modelos) e, por defeito, as aulas.
struct Pastas {
    definicoes: PathBuf,
    locais: PathBuf,
    aulas: PathBuf,
}

#[cfg(windows)]
fn pastas(app: &AppHandle) -> tauri::Result<Pastas> {
    let p = app.path();
    Ok(Pastas { definicoes: p.data_dir()?.join("Recap"), locais: p.local_data_dir()?.join("Recap"), aulas: p.home_dir()?.join("Aulas") })
}

/// Fora do Windows a app só se abre para desenvolver: tudo numa pasta temporária, longe das aulas a sério.
#[cfg(not(windows))]
fn pastas(_: &AppHandle) -> tauri::Result<Pastas> {
    let base = std::env::temp_dir().join("recap-windows-dev");
    Ok(Pastas { definicoes: base.join("definicoes"), locais: base.join("local"), aulas: base.join("Aulas") })
}

#[cfg(windows)]
fn credenciais() -> Arc<dyn Credenciais> {
    Arc::new(plataforma::credenciais::GestorDeCredenciais::default())
}

/// Nunca o Porta-chaves deste Mac.
#[cfg(not(windows))]
fn credenciais() -> Arc<dyn Credenciais> {
    Arc::new(servicos::SemCredenciais)
}

fn criar_aplicacao(app: &AppHandle) -> tauri::Result<Arc<Aplicacao>> {
    let pastas = pastas(app)?;
    // Os motores do Whisper instalam-se ao lado da app.
    let pasta_bin = std::env::current_exe()?.parent().map(PathBuf::from).unwrap_or_default();
    let definicoes = Arc::new(DefinicoesGuardadas::nova(pastas.definicoes.join("definicoes.json"), pastas.aulas));
    let descargas = Arc::new(Descargas::nova(pastas.locais.join("modelos")));
    let sistema: Arc<dyn Sistema> = Arc::new(SistemaReal);
    let credenciais = credenciais();
    let servicos = Arc::new(ServicosDaApp::novos(definicoes.clone(), descargas.clone(), sistema.clone(), credenciais.clone(), pasta_bin));
    let janela = app.clone();
    Ok(Aplicacao::nova(Pecas {
        definicoes,
        sistema,
        credenciais,
        servicos,
        descargas,
        fila_json: pastas.locais.join("fila.json"),
        vigiar: vigia::vigiar_a_serio(),
        avisar: Box::new(move |aviso| {
            let evento = match aviso {
                Aviso::Fila => "fila",
                Aviso::Modelo => "modelo",
                Aviso::PastaMudou => "pasta-mudou",
                Aviso::Estudo => "estudo",
            };
            // Sem página a ouvir não há a quem dizer.
            let _ = janela.emit(evento, ());
        }),
    }))
}

/// Ficheiros arrastados para a janela. Os caminhos ficam deste lado: a página recebe os vídeos, e o resto, já com `id`.
fn arrastar(app: &AppHandle, evento: &DragDropEvent) {
    match evento {
        DragDropEvent::Enter { paths, .. } => {
            let e_video = |p: &PathBuf| p.extension().is_some_and(|e| EXTENSOES.contains(&e.to_string_lossy().to_lowercase().as_str()));
            let e_material = |p: &PathBuf| nucleo::anexos::tipo(&p.to_string_lossy()).is_some();
            let o_que = if paths.iter().any(e_video) { Some("videos") } else { paths.iter().any(e_material).then_some("materiais") };
            let _ = app.emit("arrasto", o_que);
        }
        DragDropEvent::Leave => drop(app.emit("arrasto", None::<&str>)),
        DragDropEvent::Drop { paths, .. } => {
            let _ = app.emit("arrasto", None::<&str>);
            let (app, paths) = (app.clone(), paths.clone());
            // Ver as datas dos ficheiros pode demorar (um disco de rede).
            async_runtime::spawn_blocking(move || {
                let Some(a) = app.try_state::<Arc<Aplicacao>>() else { return };
                let _ = app.emit("videos", a.largar_ficheiros(paths));
            });
        }
        _ => {}
    }
}

fn mostrar_janela(app: &AppHandle) {
    if let Some(j) = app.get_webview_window("main") {
        let _ = j.unminimize();
        let _ = j.show();
        let _ = j.set_focus();
    }
}

/// A janela nunca sai da app: um endereço que lá caia (um link largado, por exemplo) não abre. No Windows isto só vê a janela;
/// a iframe dos apontamentos está presa pela `frame-src` da CSP e pelo `sandbox` dela.
fn so_a_app() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("so-a-app").on_navigation(|w, url| if exportar::e_do_pdf(w.label()) { *url == exportar::endereco() } else { pode_navegar(url) }).build()
}

fn pode_navegar(url: &Url) -> bool {
    let da_app = matches!((url.scheme(), url.host_str()), ("http", Some("tauri.localhost")) | ("tauri", _) | ("about", _));
    // No Mac (só a desenvolver) as iframes também passam por aqui.
    da_app || (cfg!(dev) && (url.host_str() == Some("localhost") || url.scheme() == esquema::NOTAS))
}

pub fn run() {
    esquema::registar(tauri::Builder::default())
        // Tem de ser o primeiro: duas apps abertas eram duas filas a escrever no mesmo `fila.json` e a fazer o mesmo.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| mostrar_janela(app)))
        .plugin(so_a_app())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            app.manage(Atualizacoes::novas(atualizacoes::token(app.config(), atualizacoes::TOKEN).filter(|_| cfg!(windows))));
            let aplicacao = criar_aplicacao(app.handle())?;
            app.manage(aplicacao.clone());
            async_runtime::spawn_blocking(move || aplicacao.arrancar());
            Ok(())
        })
        .on_window_event(|janela, evento| match evento {
            _ if exportar::e_do_pdf(janela.label()) => {}
            // Com um PDF a meio há outra janela, escondida: sem isto o Recap ficava aberto por causa dela.
            WindowEvent::Destroyed => janela.app_handle().exit(0),
            WindowEvent::CloseRequested { api, .. } => {
                let Some(a) = janela.try_state::<Arc<Aplicacao>>() else { return };
                if let Fecho::Perguntar(motivo) = a.pedido_de_fecho() {
                    api.prevent_close();
                    let _ = janela.emit("fecho-pedido", motivo);
                }
            }
            WindowEvent::DragDrop(e) => arrastar(janela.app_handle(), e),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            comandos::arranque,
            comandos::cursos,
            comandos::cadeiras,
            comandos::atualizar,
            comandos::aula,
            comandos::marcar_revista,
            comandos::guardar_apontamentos,
            comandos::a_editar,
            comandos::abrir_ligacao,
            comandos::mostrar_pasta,
            comandos::procurar,
            comandos::criar_aula,
            comandos::importar_video,
            comandos::escolher_videos,
            comandos::localizar_video,
            comandos::gerar_apontamentos,
            comandos::transcrever,
            comandos::fila_estado,
            comandos::fila_cancelar,
            comandos::fila_repetir,
            comandos::fila_remover,
            comandos::fila_retomar,
            comandos::fila_esquecer_avisos,
            comandos::estudo,
            comandos::estudo_pedidos,
            comandos::perguntar,
            comandos::gerar_exercicios,
            comandos::cancelar_estudo,
            comandos::repetir_estudo,
            comandos::esquecer_estudo,
            comandos::apagar_pergunta,
            comandos::juntar_materiais,
            comandos::juntar_largados,
            comandos::abrir_material,
            comandos::remover_material,
            comandos::preparacao,
            comandos::modelo_descarregar,
            comandos::modelo_cancelar,
            comandos::fecho_visto,
            comandos::fechar,
            comandos_ajustes::definicoes,
            comandos_ajustes::mudar_definicoes,
            comandos_ajustes::guardar_chave,
            comandos_ajustes::apagar_chave,
            comandos_ajustes::modelo_descarregar_este,
            comandos_ajustes::modelo_apagar,
            comandos_ajustes::escolher_pasta,
            comandos_ajustes::pasta_do_icloud,
            comandos_ajustes::propor_pasta_do_icloud,
            comandos_ajustes::mudar_pasta,
            comandos_ajustes::preferencias,
            comandos_ajustes::mudar_preferencias,
            comandos_ajustes::cadeira_editavel,
            comandos_ajustes::guardar_cadeira,
            comandos_ajustes::escolher_destino,
            comandos_ajustes::escolher_destino_da_resposta,
            comandos_ajustes::exportar_markdown,
            comandos_ajustes::exportar_pdf,
            comandos_ajustes::abrir_exportado,
            comandos_ajustes::procurar_atualizacao,
            comandos_ajustes::descarregar_atualizacao,
            comandos_ajustes::instalar_atualizacao,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao arrancar o Recap")
        .run(|app, evento| {
            // O Tauri acaba o processo sem largar nada: a fila larga-se aqui, senão cada saída a meio contava como uma queda.
            if let RunEvent::Exit = evento {
                if let Some(a) = app.try_state::<Arc<Aplicacao>>() {
                    a.terminar();
                }
            }
        });
}
