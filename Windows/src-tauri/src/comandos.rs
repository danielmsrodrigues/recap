//! Os comandos do Tauri: só passam o pedido à `Aplicacao`, sempre numa thread de trabalho (a da janela nunca espera pelo
//! disco, pela rede ou por um trinco), e abrem as janelas do sistema para escolher ficheiros.

use crate::aplicacao::{Aplicacao, Fecho, EXTENSOES};
use crate::atualizacoes::Atualizacoes;
use crate::dto::*;
use std::sync::Arc;
use tauri::{async_runtime, AppHandle, Manager, State, WebviewWindow};

pub(crate) type App<'a> = State<'a, Arc<Aplicacao>>;
pub(crate) type R<T> = Result<T, ErroUi>;

pub(crate) async fn a_parte<T: Send + 'static>(app: App<'_>, f: impl FnOnce(&Arc<Aplicacao>) -> R<T> + Send + 'static) -> R<T> {
    let app = app.inner().clone();
    async_runtime::spawn_blocking(move || f(&app)).await.unwrap_or_else(|_| Err(ErroUi::novo("inesperado", "Erro inesperado no Recap. Tenta de novo.")))
}

#[tauri::command]
pub async fn arranque(app: App<'_>, tauri: AppHandle) -> R<ArranqueDto> {
    let atualizacoes = tauri.state::<Atualizacoes>().ligadas();
    a_parte(app, move |a| Ok(ArranqueDto { atualizacoes, ..a.arranque() })).await
}

#[tauri::command]
pub async fn cursos(app: App<'_>) -> R<Vec<CursoDto>> {
    a_parte(app, |a| a.cursos()).await
}

#[tauri::command]
pub async fn cadeiras(app: App<'_>, curso: String) -> R<CadeirasDto> {
    a_parte(app, move |a| a.cadeiras(&curso)).await
}

/// O F5: a seguir a página volta a pedir os cursos e as cadeiras.
#[tauri::command]
pub async fn atualizar(app: App<'_>) -> R<()> {
    a_parte(app, |a| {
        a.atualizar();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn aula(app: App<'_>, pasta: String) -> R<AulaAbertaDto> {
    a_parte(app, move |a| a.aula(&pasta)).await
}

#[tauri::command]
pub async fn marcar_revista(app: App<'_>, aula: String, revista: bool) -> R<()> {
    a_parte(app, move |a| a.marcar_revista(&aula, revista)).await
}

#[tauri::command]
pub async fn guardar_apontamentos(app: App<'_>, pedido: PedidoGuardar) -> R<GuardadosDto> {
    a_parte(app, move |a| a.guardar_apontamentos(pedido)).await
}

/// A página começou ou acabou de editar: enquanto edita, fechar a janela passa primeiro por ela.
#[tauri::command]
pub async fn a_editar(app: App<'_>, sim: bool) -> R<()> {
    app.a_editar(sim);
    Ok(())
}

/// Um link dos apontamentos, no browser do utilizador.
#[tauri::command]
pub async fn abrir_ligacao(app: App<'_>, url: String) -> R<()> {
    a_parte(app, move |a| a.abrir_ligacao(&url)).await
}

#[tauri::command]
pub async fn mostrar_pasta(app: App<'_>, pasta: String) -> R<()> {
    a_parte(app, move |a| a.mostrar_pasta(&pasta)).await
}

#[tauri::command]
pub async fn procurar(app: App<'_>, curso: String, termo: String) -> R<Vec<ResultadoDto>> {
    a_parte(app, move |a| a.procurar(&curso, &termo)).await
}

#[tauri::command]
pub async fn criar_aula(app: App<'_>, pedido: PedidoAula) -> R<String> {
    a_parte(app, move |a| a.criar_aula(pedido)).await
}

#[tauri::command]
pub async fn importar_video(app: App<'_>, pedido: PedidoImportar) -> R<ImportadaDto> {
    a_parte(app, move |a| a.importar_video(pedido)).await
}

fn janela_de_videos(janela: &WebviewWindow, titulo: &str) -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new().set_parent(janela).set_title(titulo).add_filter("Vídeos", &EXTENSOES)
}

/// Abre a janela do sistema. `null` se a pessoa desistiu.
#[tauri::command]
pub async fn escolher_videos(app: App<'_>, janela: WebviewWindow) -> R<Option<VideosDto>> {
    let Some(escolhidos) = janela_de_videos(&janela, "Importar vídeo").pick_files().await else { return Ok(None) };
    let caminhos = escolhidos.iter().map(|f| f.path().to_path_buf()).collect();
    a_parte(app, move |a| Ok(Some(a.oferecer_videos(caminhos)))).await
}

/// `false` se a pessoa desistiu.
#[tauri::command]
pub async fn localizar_video(app: App<'_>, janela: WebviewWindow, aula: String) -> R<bool> {
    let Some(escolhido) = janela_de_videos(&janela, "Localizar vídeo").pick_file().await else { return Ok(false) };
    let caminho = escolhido.path().to_path_buf();
    a_parte(app, move |a| a.religar_video(&aula, caminho).map(|_| true)).await
}

#[tauri::command]
pub async fn gerar_apontamentos(app: App<'_>, aula: String) -> R<()> {
    a_parte(app, move |a| a.gerar_apontamentos(&aula)).await
}

#[tauri::command]
pub async fn transcrever(app: App<'_>, aula: String, gerar: bool) -> R<()> {
    a_parte(app, move |a| a.transcrever(&aula, gerar)).await
}

#[tauri::command]
pub async fn fila_estado(app: App<'_>, aula: Option<String>) -> R<EstadoFilaDto> {
    a_parte(app, move |a| a.fila_estado(aula.as_deref())).await
}

#[tauri::command]
pub async fn fila_cancelar(app: App<'_>, id: String) -> R<()> {
    a_parte(app, move |a| a.fila_cancelar(&id)).await
}

#[tauri::command]
pub async fn fila_repetir(app: App<'_>, id: String) -> R<()> {
    a_parte(app, move |a| a.fila_repetir(&id)).await
}

#[tauri::command]
pub async fn fila_remover(app: App<'_>, id: String) -> R<()> {
    a_parte(app, move |a| a.fila_remover(&id)).await
}

#[tauri::command]
pub async fn fila_retomar(app: App<'_>) -> R<()> {
    a_parte(app, |a| a.fila_retomar()).await
}

#[tauri::command]
pub async fn fila_esquecer_avisos(app: App<'_>) -> R<()> {
    a_parte(app, |a| a.fila_esquecer_avisos()).await
}

/// O que o painel Estudo e os materiais têm na pasta da aula.
#[tauri::command]
pub async fn estudo(app: App<'_>, aula: String) -> R<EstudoDto> {
    a_parte(app, move |a| a.estudo(&aula)).await
}

/// Os pedidos ao Claude desta aula, com o texto a chegar. Não vai ao disco.
#[tauri::command]
pub async fn estudo_pedidos(app: App<'_>, aula: String) -> R<Vec<PedidoEstudoDto>> {
    Ok(app.estudo_pedidos(&aula))
}

#[tauri::command]
pub async fn perguntar(app: App<'_>, pedido: PedidoPergunta) -> R<()> {
    a_parte(app, move |a| a.perguntar(pedido)).await
}

#[tauri::command]
pub async fn gerar_exercicios(app: App<'_>, aula: String) -> R<()> {
    a_parte(app, move |a| a.gerar_exercicios(&aula)).await
}

/// `false` se a resposta já tinha chegado.
#[tauri::command]
pub async fn cancelar_estudo(app: App<'_>, aula: String, tipo: String) -> R<bool> {
    a_parte(app, move |a| a.cancelar_estudo(&aula, &tipo)).await
}

#[tauri::command]
pub async fn repetir_estudo(app: App<'_>, aula: String, tipo: String) -> R<()> {
    a_parte(app, move |a| a.repetir_estudo(&aula, &tipo)).await
}

#[tauri::command]
pub async fn esquecer_estudo(app: App<'_>, aula: String, tipo: String) -> R<()> {
    a_parte(app, move |a| a.esquecer_estudo(&aula, &tipo)).await
}

#[tauri::command]
pub async fn apagar_pergunta(app: App<'_>, aula: String, id: String) -> R<()> {
    a_parte(app, move |a| a.apagar_pergunta(&aula, &id)).await
}

/// Abre a janela do sistema e junta à aula o que se escolher. `null` se a pessoa desistiu.
#[tauri::command]
pub async fn juntar_materiais(app: App<'_>, janela: WebviewWindow, aula: String) -> R<Option<JuntadosDto>> {
    let dialogo = rfd::AsyncFileDialog::new().set_parent(&janela).set_title("Juntar materiais do professor");
    let dialogo = dialogo.add_filter("Materiais", &nucleo::anexos::extensoes()).add_filter("Todos os ficheiros", &["*"]);
    let Some(escolhidos) = dialogo.pick_files().await else { return Ok(None) };
    let caminhos = escolhidos.iter().map(|f| f.path().to_path_buf()).collect();
    a_parte(app, move |a| a.juntar_materiais(&aula, caminhos).map(Some)).await
}

/// Junta os ficheiros largados na janela (`VideosDto::materiais`).
#[tauri::command]
pub async fn juntar_largados(app: App<'_>, aula: String, id: String) -> R<JuntadosDto> {
    a_parte(app, move |a| a.juntar_largados(&aula, &id)).await
}

#[tauri::command]
pub async fn abrir_material(app: App<'_>, aula: String, id: String) -> R<()> {
    a_parte(app, move |a| a.abrir_material(&aula, &id)).await
}

#[tauri::command]
pub async fn remover_material(app: App<'_>, aula: String, id: String) -> R<()> {
    a_parte(app, move |a| a.remover_material(&aula, &id)).await
}

#[tauri::command]
pub async fn preparacao(app: App<'_>, verificar: bool) -> R<PreparacaoDto> {
    a_parte(app, move |a| a.preparacao(verificar)).await
}

#[tauri::command]
pub async fn modelo_descarregar(app: App<'_>) -> R<()> {
    a_parte(app, |a| a.modelo_descarregar()).await
}

#[tauri::command]
pub async fn modelo_cancelar(app: App<'_>) -> R<()> {
    a_parte(app, |a| {
        a.modelo_cancelar();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn fecho_visto(app: App<'_>) -> R<()> {
    app.fecho_visto();
    Ok(())
}

/// A resposta à pergunta que a página faz quando recebe `fecho-pedido`, com os motivos que ela mostrou (`aceites`). Se entretanto há
/// outro, devolve-o, como vem em `fecho-pedido`, e não fecha.
#[tauri::command]
pub async fn fechar(app: App<'_>, janela: WebviewWindow, sim: bool, aceites: Vec<String>) -> R<Option<String>> {
    if !sim {
        app.fecho_visto();
        return Ok(None);
    }
    if let Fecho::Perguntar(motivo) = app.fechar(&aceites) {
        return Ok(Some(motivo.to_string()));
    }
    // Parar o motor e o Claude pode levar uns segundos: a janela não fica à vista parada.
    let _ = janela.hide();
    AppHandle::exit(janela.app_handle(), 0);
    Ok(None)
}
