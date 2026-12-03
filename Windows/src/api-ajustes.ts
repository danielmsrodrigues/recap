// Os comandos das definições, da cadeira e de exportar (`src-tauri/src/comandos_ajustes.rs`). Juntam-se aos outros em `api.ts`.

import type { Atualizacao, CadeiraEditavel, Definicoes, Destino, PastaProposta, PedidoCadeira, PedidoDefinicoes, PedidoPreferencias, Preferencias } from "./tipos-ajustes";
import type { Caminho } from "./tipos";

export interface ApiAjustes {
  definicoes(): Promise<Definicoes>;
  mudarDefinicoes(pedido: PedidoDefinicoes): Promise<Definicoes>;
  /** A chave vai uma vez e nunca volta. */
  guardarChave(chave: string): Promise<void>;
  apagarChave(): Promise<void>;
  modeloDescarregarEste(modelo: string): Promise<void>;
  modeloApagar(modelo: string): Promise<void>;
  /** Abre a janela do sistema; `null` se a pessoa desistiu, ou se escolheu a de agora. */
  escolherPasta(): Promise<PastaProposta | null>;
  /** A pasta das aulas no iCloud Drive deste PC, se lá está e não é a de agora. */
  pastaDoIcloud(): Promise<string | null>;
  /** Como `escolherPasta`, mas com essa. */
  proporPastaDoIcloud(): Promise<PastaProposta | null>;
  /** Passa para a pasta escolhida, ou para a de origem. Não move nada. */
  mudarPasta(porDefeito: boolean): Promise<void>;
  preferencias(curso: string): Promise<Preferencias>;
  mudarPreferencias(curso: string, pedido: PedidoPreferencias): Promise<Preferencias>;
  cadeiraEditavel(pasta: Caminho): Promise<CadeiraEditavel>;
  guardarCadeira(pedido: PedidoCadeira): Promise<void>;
  /** Abre a janela do sistema; `null` se a pessoa desistiu. */
  escolherDestino(aula: Caminho, pdf: boolean): Promise<Destino | null>;
  /** Para o documento de uma resposta pedida em PDF; depois, `exportarPdf`. */
  escolherDestinoDaResposta(aula: Caminho, pergunta: string): Promise<Destino | null>;
  exportarMarkdown(destino: string): Promise<void>;
  /** Pode levar um minuto. */
  exportarPdf(destino: string): Promise<void>;
  abrirExportado(destino: string, naPasta: boolean): Promise<void>;
  /** Sem `manual` só se procura uma vez por dia, e um erro não se vê: `null`, como se não houvesse nada. */
  procurarAtualizacao(manual: boolean): Promise<Atualizacao | null>;
  descarregarAtualizacao(): Promise<void>;
  /** Devolve porque é que convém perguntar primeiro, sem fazer nada (ver `Loja.antesDeSair`). Sem motivos, ou só com os `aceites`, instala e o Recap fecha-se. */
  instalarAtualizacao(aceites: string[]): Promise<string[]>;
}

export function ajustesTauri(invoke: <T>(comando: string, argumentos?: Record<string, unknown>) => Promise<T>): ApiAjustes {
  return {
    definicoes: () => invoke("definicoes"),
    mudarDefinicoes: (pedido) => invoke("mudar_definicoes", { pedido }),
    guardarChave: (chave) => invoke("guardar_chave", { chave }),
    apagarChave: () => invoke("apagar_chave"),
    modeloDescarregarEste: (modelo) => invoke("modelo_descarregar_este", { modelo }),
    modeloApagar: (modelo) => invoke("modelo_apagar", { modelo }),
    escolherPasta: () => invoke("escolher_pasta"),
    pastaDoIcloud: () => invoke("pasta_do_icloud"),
    proporPastaDoIcloud: () => invoke("propor_pasta_do_icloud"),
    mudarPasta: (porDefeito) => invoke("mudar_pasta", { porDefeito }),
    preferencias: (curso) => invoke("preferencias", { curso }),
    mudarPreferencias: (curso, pedido) => invoke("mudar_preferencias", { curso, pedido }),
    cadeiraEditavel: (pasta) => invoke("cadeira_editavel", { pasta }),
    guardarCadeira: (pedido) => invoke("guardar_cadeira", { pedido }),
    escolherDestino: (aula, pdf) => invoke("escolher_destino", { aula, pdf }),
    escolherDestinoDaResposta: (aula, pergunta) => invoke("escolher_destino_da_resposta", { aula, pergunta }),
    exportarMarkdown: (destino) => invoke("exportar_markdown", { destino }),
    exportarPdf: (destino) => invoke("exportar_pdf", { destino }),
    abrirExportado: (destino, naPasta) => invoke("abrir_exportado", { destino, naPasta }),
    procurarAtualizacao: (manual) => invoke("procurar_atualizacao", { manual }),
    descarregarAtualizacao: () => invoke("descarregar_atualizacao"),
    instalarAtualizacao: (aceites) => invoke("instalar_atualizacao", { aceites }),
  };
}
