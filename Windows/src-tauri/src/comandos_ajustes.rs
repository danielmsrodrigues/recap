//! Os comandos das definições, da cadeira e de exportar (as regras são as de `comandos.rs`).

use crate::atualizacoes::Atualizacoes;
use crate::comandos::{a_parte, App, R};
use crate::dto_ajustes::*;
use crate::exportar::imprimir;
use tauri::{AppHandle, Manager, WebviewWindow};

#[tauri::command]
pub async fn definicoes(app: App<'_>) -> R<DefinicoesDto> {
    a_parte(app, |a| a.definicoes()).await
}

#[tauri::command]
pub async fn mudar_definicoes(app: App<'_>, pedido: PedidoDefinicoes) -> R<DefinicoesDto> {
    a_parte(app, move |a| a.mudar_definicoes(pedido)).await
}

/// A chave vem uma vez, e nunca volta.
#[tauri::command]
pub async fn guardar_chave(app: App<'_>, chave: String) -> R<()> {
    a_parte(app, move |a| a.guardar_chave(chave)).await
}

#[tauri::command]
pub async fn apagar_chave(app: App<'_>) -> R<()> {
    a_parte(app, |a| a.apagar_chave()).await
}

#[tauri::command]
pub async fn modelo_descarregar_este(app: App<'_>, modelo: String) -> R<()> {
    a_parte(app, move |a| a.modelo_descarregar_este(&modelo)).await
}

#[tauri::command]
pub async fn modelo_apagar(app: App<'_>, modelo: String) -> R<()> {
    a_parte(app, move |a| a.modelo_apagar(&modelo)).await
}

/// Abre a janela do sistema. `null` se a pessoa desistiu, ou se escolheu a de agora. Ainda não muda nada.
#[tauri::command]
pub async fn escolher_pasta(app: App<'_>, janela: WebviewWindow) -> R<Option<PastaPropostaDto>> {
    let escolhida = rfd::AsyncFileDialog::new().set_parent(&janela).set_title("Pasta das aulas").pick_folder().await;
    let Some(pasta) = escolhida else { return Ok(None) };
    a_parte(app, move |a| a.propor_pasta(pasta.path().to_path_buf())).await
}

/// A pasta das aulas no iCloud Drive deste PC, se lá está e não é a de agora.
#[tauri::command]
pub async fn pasta_do_icloud(app: App<'_>) -> R<Option<String>> {
    a_parte(app, |a| a.pasta_do_icloud()).await
}

/// Como `escolher_pasta`, mas com essa.
#[tauri::command]
pub async fn propor_pasta_do_icloud(app: App<'_>) -> R<Option<PastaPropostaDto>> {
    a_parte(app, |a| a.propor_pasta_do_icloud()).await
}

#[tauri::command]
pub async fn mudar_pasta(app: App<'_>, por_defeito: bool) -> R<()> {
    a_parte(app, move |a| a.mudar_pasta(por_defeito)).await
}

#[tauri::command]
pub async fn preferencias(app: App<'_>, curso: String) -> R<PreferenciasDto> {
    a_parte(app, move |a| a.preferencias(&curso)).await
}

#[tauri::command]
pub async fn mudar_preferencias(app: App<'_>, curso: String, pedido: PedidoPreferencias) -> R<PreferenciasDto> {
    a_parte(app, move |a| a.mudar_preferencias(&curso, pedido)).await
}

#[tauri::command]
pub async fn cadeira_editavel(app: App<'_>, pasta: String) -> R<CadeiraEditavelDto> {
    a_parte(app, move |a| a.cadeira_editavel(&pasta)).await
}

#[tauri::command]
pub async fn guardar_cadeira(app: App<'_>, pedido: PedidoCadeira) -> R<()> {
    a_parte(app, move |a| a.guardar_cadeira(pedido)).await
}

/// Abre a janela do sistema, que pergunta se é para substituir um ficheiro que já lá esteja. `null` se a pessoa desistiu.
#[tauri::command]
pub async fn escolher_destino(app: App<'_>, janela: WebviewWindow, aula: String, pdf: bool) -> R<Option<DestinoDto>> {
    let pasta = aula.clone();
    let nome = a_parte(app.clone(), move |a| a.nome_para_exportar(&pasta, pdf)).await?;
    let (tipo, extensao, titulo) = if pdf { ("PDF", "pdf", "Guardar PDF") } else { ("Markdown", "md", "Guardar Markdown") };
    let janela = rfd::AsyncFileDialog::new().set_parent(&janela).set_title(titulo).set_file_name(nome).add_filter(tipo, &[extensao]);
    let Some(escolhido) = janela.save_file().await else { return Ok(None) };
    a_parte(app, move |a| a.escolhido(&aula, pdf, escolhido.path().to_path_buf()).map(Some)).await
}

/// O mesmo, para uma resposta do painel Estudo que se pediu em PDF.
#[tauri::command]
pub async fn escolher_destino_da_resposta(app: App<'_>, janela: WebviewWindow, aula: String, pergunta: String) -> R<Option<DestinoDto>> {
    let (pasta, id) = (aula.clone(), pergunta.clone());
    let nome = a_parte(app.clone(), move |a| a.nome_da_resposta(&pasta, &id)).await?;
    let janela = rfd::AsyncFileDialog::new().set_parent(&janela).set_title("Guardar PDF").set_file_name(nome).add_filter("PDF", &["pdf"]);
    let Some(escolhido) = janela.save_file().await else { return Ok(None) };
    a_parte(app, move |a| a.escolhido_para_resposta(&aula, &pergunta, escolhido.path().to_path_buf()).map(Some)).await
}

#[tauri::command]
pub async fn exportar_markdown(app: App<'_>, destino: String) -> R<()> {
    a_parte(app, move |a| a.exportar_markdown(&destino)).await
}

#[tauri::command]
pub async fn exportar_pdf(app: App<'_>, tauri: AppHandle, destino: String) -> R<()> {
    a_parte(app, move |a| a.exportar_pdf(&destino, &|md, base| imprimir(&tauri, md, base))).await
}

#[tauri::command]
pub async fn abrir_exportado(app: App<'_>, destino: String, na_pasta: bool) -> R<()> {
    a_parte(app, move |a| a.abrir_exportado(&destino, na_pasta)).await
}

/// `manual`: a pessoa carregou em "Procurar atualizações", e um erro diz-se. Ao abrir é uma vez por dia, e um erro não se vê.
#[tauri::command]
pub async fn procurar_atualizacao(app: App<'_>, tauri: AppHandle, manual: bool) -> R<Option<AtualizacaoDto>> {
    let a = app.inner().clone();
    if !manual && !a.falta_procurar_hoje() {
        return Ok(None);
    }
    let (aplicacao, janela) = (a.clone(), tauri.clone());
    let antes_de_sair = move || {
        // Parar o motor e o Claude pode levar uns segundos: a janela não fica à vista parada.
        janela.get_webview_window("main").iter().for_each(|j| drop(j.hide()));
        aplicacao.terminar();
        janela.cleanup_before_exit();
    };
    match tauri.state::<Atualizacoes>().procurar(&tauri, antes_de_sair).await {
        Ok(achada) => {
            a.procurou_atualizacoes();
            Ok(achada)
        }
        Err(_) if !manual => Ok(None),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub async fn descarregar_atualizacao(tauri: AppHandle) -> R<()> {
    tauri.state::<Atualizacoes>().descarregar().await
}

/// Devolve porque é que convém perguntar primeiro, sem fazer nada. Sem motivos, ou se já se disse que sim a todos (`aceites`), instala,
/// e o Recap fecha-se.
#[tauri::command]
pub async fn instalar_atualizacao(app: App<'_>, tauri: AppHandle, aceites: Vec<String>) -> R<Vec<String>> {
    a_parte(app, move |a| {
        let motivos = a.falta_aceitar_para_instalar(&aceites);
        if !motivos.is_empty() {
            return Ok(motivos.into_iter().map(String::from).collect());
        }
        a.vai_instalar();
        let falhou = tauri.state::<Atualizacoes>().instalar();
        if a.terminou() {
            // O instalador não arrancou, mas a fila já se largou: abre-se outra vez, e aí diz-se.
            tauri.restart();
        }
        a.nao_instalou();
        falhou.map(|()| Vec::new())
    })
    .await
}
