// Tudo o que a interface pede ao Recap: uma função por comando. Na app é o Tauri; num browser (`npm run dev`), o simulado.

import { ajustesTauri, type ApiAjustes } from "./api-ajustes";
import type {
  Arranque, AulaAberta, Cadeiras, Caminho, Curso, ErroUi, EstadoFila, Estudo, Guardados, Importada, Juntados, MotivoFecho, PedidoAula, PedidoEstudo, PedidoGuardar,
  PedidoImportar, PedidoPergunta, Preparacao, Resultado, TipoDePedido, Videos,
} from "./tipos";

/** O que o Recap manda sem se pedir. Os quatro primeiros só dizem "volta a perguntar". */
export interface Eventos {
  fila: null;
  modelo: null;
  "pasta-mudou": null;
  estudo: null;
  /** O que se largou na janela: vídeos e, com `materiais`, outros ficheiros. */
  videos: Videos;
  /** O que está a ser arrastado por cima da janela. */
  arrasto: "videos" | "materiais" | null;
  "fecho-pedido": MotivoFecho;
}

export interface Api extends ApiAjustes {
  ouvir<E extends keyof Eventos>(evento: E, f: (dados: Eventos[E]) => void): Promise<() => void>;

  arranque(): Promise<Arranque>;
  cursos(): Promise<Curso[]>;
  cadeiras(curso: string): Promise<Cadeiras>;
  atualizar(): Promise<void>;
  aula(pasta: Caminho): Promise<AulaAberta>;
  marcarRevista(aula: Caminho, revista: boolean): Promise<void>;
  guardarApontamentos(pedido: PedidoGuardar): Promise<Guardados>;
  /** Enquanto se edita, fechar a janela passa primeiro pela página (`fecho-pedido`), para ela gravar. */
  aEditar(sim: boolean): Promise<void>;
  /** Abre um endereço http(s) no browser. */
  abrirLigacao(url: string): Promise<void>;
  mostrarPasta(pasta: Caminho): Promise<void>;
  procurar(curso: string, termo: string): Promise<Resultado[]>;

  criarAula(pedido: PedidoAula): Promise<Caminho>;
  /** Abre a janela do sistema; `null` se a pessoa desistiu. */
  escolherVideos(): Promise<Videos | null>;
  importarVideo(pedido: PedidoImportar): Promise<Importada>;
  /** Abre a janela do sistema; `false` se a pessoa desistiu. */
  localizarVideo(aula: Caminho): Promise<boolean>;

  gerarApontamentos(aula: Caminho): Promise<void>;
  transcrever(aula: Caminho, gerar: boolean): Promise<void>;
  /** `aula`: a que está aberta, para vir o texto que lhe está a chegar. */
  filaEstado(aula: Caminho | null): Promise<EstadoFila>;
  filaCancelar(id: string): Promise<void>;
  filaRepetir(id: string): Promise<void>;
  filaRemover(id: string): Promise<void>;
  filaRetomar(): Promise<void>;
  filaEsquecerAvisos(): Promise<void>;

  /** O que o painel Estudo e os materiais têm na pasta da aula. */
  estudo(aula: Caminho): Promise<Estudo>;
  /** Os pedidos ao Claude desta aula, com o texto a chegar. */
  estudoPedidos(aula: Caminho): Promise<PedidoEstudo[]>;
  perguntar(pedido: PedidoPergunta): Promise<void>;
  gerarExercicios(aula: Caminho): Promise<void>;
  /** `false` se a resposta já tinha chegado: essa guarda-se. */
  cancelarEstudo(aula: Caminho, tipo: TipoDePedido): Promise<boolean>;
  /** Um falhado pede-se outra vez; um por guardar só se volta a guardar. */
  repetirEstudo(aula: Caminho, tipo: TipoDePedido): Promise<void>;
  esquecerEstudo(aula: Caminho, tipo: TipoDePedido): Promise<void>;
  apagarPergunta(aula: Caminho, id: string): Promise<void>;
  /** Abre a janela do sistema; `null` se a pessoa desistiu. */
  juntarMateriais(aula: Caminho): Promise<Juntados | null>;
  /** `id`: o de `Videos.materiais`. */
  juntarLargados(aula: Caminho, id: string): Promise<Juntados>;
  abrirMaterial(aula: Caminho, id: string): Promise<void>;
  /** Para a Reciclagem. */
  removerMaterial(aula: Caminho, id: string): Promise<void>;

  /** Com `verificar`, corre também o Claude Code para confirmar que responde (pode levar uns segundos). */
  preparacao(verificar: boolean): Promise<Preparacao>;
  modeloDescarregar(): Promise<void>;
  modeloCancelar(): Promise<void>;

  /** A pergunta de `fecho-pedido` está à vista: sem isto, o Recap dá a página por parada e fecha ao segundo X. */
  fechoVisto(): Promise<void>;
  /** A resposta a `fecho-pedido`. */
  /** A resposta à pergunta de fechar, com os motivos que ela mostrou. Se entretanto há outro, devolve-o e não fecha. */
  fechar(sim: boolean, aceites: string[]): Promise<MotivoFecho | null>;
}

/** Qualquer erro, na forma que se mostra. Os do próprio Tauri vêm em texto e em inglês: ficam para o detalhe. */
export function erroUi(e: unknown): ErroUi {
  if (e && typeof e === "object" && "mensagem" in e && "codigo" in e) return e as ErroUi;
  const detalhe = e instanceof Error ? e.message : String(e);
  return { codigo: "inesperado", mensagem: `Erro inesperado no Recap. Tenta de novo. (${detalhe})` };
}

async function apiTauri(): Promise<Api> {
  const [{ invoke }, { listen }] = await Promise.all([import("@tauri-apps/api/core"), import("@tauri-apps/api/event")]);
  return {
    ouvir: (evento, f) => listen(evento, (e) => f(e.payload as never)),
    arranque: () => invoke("arranque"),
    cursos: () => invoke("cursos"),
    cadeiras: (curso) => invoke("cadeiras", { curso }),
    atualizar: () => invoke("atualizar"),
    aula: (pasta) => invoke("aula", { pasta }),
    marcarRevista: (aula, revista) => invoke("marcar_revista", { aula, revista }),
    guardarApontamentos: (pedido) => invoke("guardar_apontamentos", { pedido }),
    aEditar: (sim) => invoke("a_editar", { sim }),
    abrirLigacao: (url) => invoke("abrir_ligacao", { url }),
    mostrarPasta: (pasta) => invoke("mostrar_pasta", { pasta }),
    procurar: (curso, termo) => invoke("procurar", { curso, termo }),
    criarAula: (pedido) => invoke("criar_aula", { pedido }),
    escolherVideos: () => invoke("escolher_videos"),
    importarVideo: (pedido) => invoke("importar_video", { pedido }),
    localizarVideo: (aula) => invoke("localizar_video", { aula }),
    gerarApontamentos: (aula) => invoke("gerar_apontamentos", { aula }),
    transcrever: (aula, gerar) => invoke("transcrever", { aula, gerar }),
    filaEstado: (aula) => invoke("fila_estado", { aula }),
    filaCancelar: (id) => invoke("fila_cancelar", { id }),
    filaRepetir: (id) => invoke("fila_repetir", { id }),
    filaRemover: (id) => invoke("fila_remover", { id }),
    filaRetomar: () => invoke("fila_retomar"),
    filaEsquecerAvisos: () => invoke("fila_esquecer_avisos"),
    estudo: (aula) => invoke("estudo", { aula }),
    estudoPedidos: (aula) => invoke("estudo_pedidos", { aula }),
    perguntar: (pedido) => invoke("perguntar", { pedido }),
    gerarExercicios: (aula) => invoke("gerar_exercicios", { aula }),
    cancelarEstudo: (aula, tipo) => invoke("cancelar_estudo", { aula, tipo }),
    repetirEstudo: (aula, tipo) => invoke("repetir_estudo", { aula, tipo }),
    esquecerEstudo: (aula, tipo) => invoke("esquecer_estudo", { aula, tipo }),
    apagarPergunta: (aula, id) => invoke("apagar_pergunta", { aula, id }),
    juntarMateriais: (aula) => invoke("juntar_materiais", { aula }),
    juntarLargados: (aula, id) => invoke("juntar_largados", { aula, id }),
    abrirMaterial: (aula, id) => invoke("abrir_material", { aula, id }),
    removerMaterial: (aula, id) => invoke("remover_material", { aula, id }),
    preparacao: (verificar) => invoke("preparacao", { verificar }),
    modeloDescarregar: () => invoke("modelo_descarregar"),
    modeloCancelar: () => invoke("modelo_cancelar"),
    fechoVisto: () => invoke("fecho_visto"),
    fechar: (sim, aceites) => invoke("fechar", { sim, aceites }),
    ...ajustesTauri(invoke),
  };
}

export async function escolherApi(): Promise<Api> {
  if ("__TAURI_INTERNALS__" in window) return apiTauri();
  // Só a desenvolver: `?caso=…` escolhe o que se vê (ver `CASOS` em simulado.ts). Na app a sério nem vai no pacote.
  if (import.meta.env.DEV) {
    const { criarSimulado } = await import("./simulado");
    return criarSimulado(new URLSearchParams(location.search).get("caso") ?? "normal", { vivo: true });
  }
  throw new Error("Esta página só funciona dentro do Recap. Se a vês na app, volta a instalá-la.");
}
