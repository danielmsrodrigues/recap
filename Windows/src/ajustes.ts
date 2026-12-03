// O que se faz nas definições, na folha da cadeira e ao exportar. As vistas estão em `vistas/definicoes.ts`, `vistas/cadeira.ts` e
// `vistas/exportar.ts`; o estado, na `Loja`.
//
// A chave da API nunca entra no estado: lê-se do campo no momento de a guardar, e o campo esvazia-se logo.

import { erroUi } from "./api";
import { ativo, lembrar, type Loja } from "./estado";
import type { CadeiraEditavel, Definicoes, Destino, PedidoDefinicoes, PedidoPreferencias, Preferencias } from "./tipos-ajustes";
import type { Aula, Cadeira } from "./tipos";

export type Separador = "geral" | "claude" | "transcricao";
/** Em que parte da folha se mostra um erro. */
export type Sitio = "curso" | "pasta" | "claude" | "chave" | "modelo" | "versao";

export interface FolhaDefinicoes {
  tipo: "definicoes";
  separador: Separador;
  definicoes: Definicoes | null;
  erroAoLer: string | null;
  /** As preferências do curso aberto quando se abriu a folha. */
  curso: string;
  preferencias: Preferencias | null;
  /** O que se está a escrever e ainda não se gravou. */
  contexto: string | null;
  caminho: string | null;
  /** Há alguma coisa escrita no campo da chave. */
  haChave: boolean;
  aVerificar: boolean;
  /** Uma versão nova do Recap: a procurar, ou a última procura não encontrou nenhuma. */
  procura: "aProcurar" | "emDia" | null;
  erro: { sitio: Sitio; texto: string } | null;
}

export interface FolhaCadeira {
  tipo: "cadeira";
  cadeira: Cadeira;
  antes: CadeiraEditavel;
  glossario: string;
  idioma: string;
  cor: number | null;
  aGuardar: boolean;
  erro: string | null;
}

export interface Exportacao {
  aula: Aula;
  pdf: boolean;
  destino: Destino;
  fase: "aCriar" | "feita" | "falhou";
  erro: string | null;
}

// MARK: Abrir e fechar

const folhaDe = (loja: Loja): FolhaDefinicoes | undefined => loja.e.folhas.find((f): f is FolhaDefinicoes => f.tipo === "definicoes");
const mudar = (loja: Loja, m: Partial<FolhaDefinicoes>) => loja.mudarFolha("definicoes", m);

export function abrirDefinicoes(loja: Loja, separador: Separador = "geral"): void {
  if (folhaDe(loja)) return mudar(loja, { separador });
  loja.abrirFolha({
    tipo: "definicoes", separador, definicoes: null, erroAoLer: null, curso: loja.e.curso, preferencias: null, contexto: null, caminho: null, haChave: false,
    aVerificar: false, procura: null, erro: null,
  });
  void lerDefinicoes(loja);
  void lerPreferencias(loja);
  void loja.lerPreparacao();
  void loja.verIcloud();
}

/** Sobe a cada leitura ou mudança: uma resposta atrasada não desfaz a última. */
let vez = 0;

export async function lerDefinicoes(loja: Loja): Promise<void> {
  const esta = ++vez;
  try {
    const definicoes = await loja.api.definicoes();
    if (esta === vez) mudar(loja, { definicoes, erroAoLer: null });
  } catch (e) {
    if (esta === vez) mudar(loja, { erroAoLer: erroUi(e).mensagem });
  }
}

async function lerPreferencias(loja: Loja): Promise<void> {
  // Sem a pasta das aulas não há curso nenhum: a folha mostra só o resto.
  const preferencias = await loja.api.preferencias(folhaDe(loja)?.curso ?? "").catch(() => null);
  mudar(loja, { preferencias });
}

/** Com um texto que não se conseguiu gravar, a folha fica aberta uma vez, com o erro; à segunda fecha-se e perde-se. */
export async function fecharDefinicoes(loja: Loja): Promise<void> {
  const jaSabe = (["curso", "claude"] as (Sitio | undefined)[]).includes(folhaDe(loja)?.erro?.sitio);
  const [curso, caminho] = [await gravarContexto(loja), await gravarCaminho(loja)];
  if ((curso && caminho) || jaSabe) loja.fecharFolha("definicoes");
}

export async function fazer(loja: Loja, sitio: Sitio, f: () => Promise<void>): Promise<boolean> {
  mudar(loja, { erro: null });
  try {
    await f();
    return true;
  } catch (e) {
    const { codigo, mensagem } = erroUi(e);
    mudar(loja, { erro: { sitio, texto: mensagem } });
    if (codigo === "semPasta") void loja.reler();
    return false;
  }
}

// MARK: O Claude e o modelo de transcrição

export function mudarDefinicoes(loja: Loja, sitio: Sitio, pedido: PedidoDefinicoes): Promise<boolean> {
  return fazer(loja, sitio, async () => {
    const esta = ++vez;
    const definicoes = await loja.api.mudarDefinicoes(pedido);
    if (esta === vez) mudar(loja, { definicoes });
    await loja.lerPreparacao();
  });
}

export async function gravarCaminho(loja: Loja): Promise<boolean> {
  const f = folhaDe(loja);
  if (!f?.definicoes || f.caminho === null) return true;
  const caminhoClaude = f.caminho.trim();
  if (caminhoClaude !== f.definicoes.caminhoClaude && !(await mudarDefinicoes(loja, "claude", { caminhoClaude }))) return false;
  // Pode ter-se escrito mais enquanto se gravava.
  if (folhaDe(loja)?.caminho === f.caminho) mudar(loja, { caminho: null });
  return true;
}

export async function verificar(loja: Loja): Promise<void> {
  if (!(await gravarCaminho(loja))) return;
  mudar(loja, { aVerificar: true });
  await loja.verificarClaude();
  mudar(loja, { aVerificar: false });
  await lerDefinicoes(loja);
}

/** O valor sai do campo para o Recap e mais nada: nem o estado nem um erro o veem. */
export async function guardarChave(loja: Loja, campo: HTMLInputElement): Promise<void> {
  const chave = campo.value;
  campo.value = "";
  mudar(loja, { haChave: false });
  if (chave.trim()) await fazer(loja, "chave", () => loja.api.guardarChave(chave));
  await Promise.all([lerDefinicoes(loja), loja.lerPreparacao()]);
}

export async function apagarChave(loja: Loja): Promise<void> {
  await fazer(loja, "chave", () => loja.api.apagarChave());
  await Promise.all([lerDefinicoes(loja), loja.lerPreparacao()]);
}

export async function comOModelo(loja: Loja, f: () => Promise<void>): Promise<void> {
  await fazer(loja, "modelo", f);
  await Promise.all([lerDefinicoes(loja), loja.lerPreparacao()]);
}

// MARK: A pasta das aulas

/** Porque é que agora não se muda de pasta, ou `null`. O Recap volta a ver o mesmo antes de mudar. */
export function porqueNaoMuda(loja: Loja): string | null {
  if (loja.e.fila.jobs.some(ativo)) return "Espera que a aula em curso acabe para mudar de pasta, ou cancela o que está na fila.";
  // Só se veem daqui os pedidos da aula aberta; os das outras recusa-os o Recap.
  if (loja.e.estudo.pedidos?.lista.some((p) => p.estado !== "falhou")) return "Espera que o Claude acabe, no painel Estudo, e que a resposta fique guardada, para mudar de pasta.";
  if (loja.e.edicao) return "Acaba de editar os apontamentos para mudar de pasta.";
  return null;
}

const ICLOUD_NAO = "icloudNao";

/** A pasta do iCloud que o Início propõe, até se dizer que não ou se escolher qualquer pasta. Nas definições está sempre. */
export const pastaAPropor = (loja: Loja): string | null => (loja.e.icloud && lembrar.ler(ICLOUD_NAO) !== loja.e.icloud ? loja.e.icloud : null);

export function naoProporMais(loja: Loja): void {
  if (loja.e.icloud) lembrar.por(ICLOUD_NAO, loja.e.icloud);
  loja.mudar({});
}

/** Pelas definições, que é onde se vê a pasta de agora e o que correr mal. */
export async function usarAPastaDoIcloud(loja: Loja): Promise<void> {
  abrirDefinicoes(loja);
  await lerDefinicoes(loja);
  await escolherPasta(loja, "icloud");
}

export async function escolherPasta(loja: Loja, qual: "outra" | "icloud" | "porDefeito"): Promise<void> {
  const porDefeito = qual === "porDefeito";
  const atual = folhaDe(loja)?.definicoes;
  if (!atual || !(await gravarContexto(loja))) return;
  let nova = atual.pastaPorDefeito;
  let tem: string | null = null;
  if (!porDefeito) {
    const correu = await fazer(loja, "pasta", async () => {
      const p = await (qual === "icloud" ? loja.api.proporPastaDoIcloud() : loja.api.escolherPasta());
      nova = p?.pasta ?? "";
      if (p?.aulas) tem = `Já tem ${p.aulas === 1 ? "1 aula" : `${p.aulas} aulas`} em ${p.cadeiras === 1 ? "1 cadeira" : `${p.cadeiras} cadeiras`}.`;
      else if (p) tem = p.vazia ? "Está vazia: as próximas aulas vão para lá." : "Não tem aulas do Recap. As pastas que lá estão vão aparecer como cadeiras.";
    });
    if (!correu || !nova) return;
  }
  loja.abrirFolha({
    tipo: "confirmar",
    titulo: "Usar esta pasta?",
    paragrafos: [nova, ...(tem ? [tem] : []), `O Recap passa a ler só esta pasta. As aulas atuais ficam em ${atual.pasta}, como estão: nada se move nem se apaga.`],
    sim: "Usar esta pasta",
    nao: "Cancelar",
    aoSim: () => void mudarPasta(loja, porDefeito),
  });
}

async function mudarPasta(loja: Loja, porDefeito: boolean): Promise<void> {
  if (!(await fazer(loja, "pasta", () => loja.api.mudarPasta(porDefeito)))) return;
  naoProporMais(loja);
  mudar(loja, { preferencias: null, contexto: null });
  await loja.mudouDePasta();
  mudar(loja, { curso: loja.e.curso });
  await Promise.all([lerDefinicoes(loja), lerPreferencias(loja)]);
}

// MARK: O curso

export function mudarPreferencias(loja: Loja, pedido: PedidoPreferencias): Promise<boolean> {
  return fazer(loja, "curso", async () => {
    mudar(loja, { preferencias: await loja.api.mudarPreferencias(folhaDe(loja)?.curso ?? loja.e.curso, pedido) });
    // Mudam os grupos da barra e a língua das cadeiras.
    void loja.reler();
  });
}

export async function gravarContexto(loja: Loja): Promise<boolean> {
  const f = folhaDe(loja);
  if (!f?.preferencias || f.contexto === null) return true;
  if (f.contexto !== f.preferencias.contexto && !(await mudarPreferencias(loja, { contexto: f.contexto }))) return false;
  if (folhaDe(loja)?.contexto === f.contexto) mudar(loja, { contexto: null });
  return true;
}

// MARK: A cadeira

export async function editarCadeira(loja: Loja, cadeira: Cadeira): Promise<void> {
  await loja.tentar(async () => {
    const antes = await loja.api.cadeiraEditavel(cadeira.pasta);
    loja.abrirFolha({ tipo: "cadeira", cadeira, antes, glossario: antes.glossario, idioma: antes.idioma, cor: antes.cor, aGuardar: false, erro: null });
  });
}

export async function guardarCadeira(loja: Loja, f: FolhaCadeira): Promise<void> {
  if (f.aGuardar) return;
  loja.mudarFolha("cadeira", { aGuardar: true, erro: null });
  const seMudou = <T>(antes: T, agora: T) => (antes === agora ? null : agora);
  try {
    await loja.api.guardarCadeira({
      pasta: f.cadeira.pasta, glossario: seMudou(f.antes.glossario, f.glossario), idioma: seMudou(f.antes.idioma, f.idioma),
      cor: seMudou(f.antes.cor ?? -1, f.cor ?? -1),
    });
    loja.fecharFolha("cadeira");
    await loja.reler();
  } catch (e) {
    loja.mudarFolha("cadeira", { aGuardar: false, erro: erroUi(e).mensagem });
  }
}

// MARK: Exportar

/** `pergunta`: guardar em PDF a resposta dela, em vez dos apontamentos. */
export async function exportar(loja: Loja, aula: Aula, pdf: boolean, pergunta?: string): Promise<void> {
  if (loja.e.exportacao?.fase === "aCriar") return;
  await loja.tentar(async () => {
    const destino = await (pergunta ? loja.api.escolherDestinoDaResposta(aula.pasta, pergunta) : loja.api.escolherDestino(aula.pasta, pdf));
    if (destino) await criar(loja, { aula, pdf, destino, fase: "aCriar", erro: null });
  });
}

export async function criar(loja: Loja, x: Exportacao): Promise<void> {
  loja.mudar({ exportacao: { ...x, fase: "aCriar", erro: null } });
  try {
    await (x.pdf ? loja.api.exportarPdf(x.destino.id) : loja.api.exportarMarkdown(x.destino.id));
    loja.mudar({ exportacao: { ...x, fase: "feita", erro: null } });
  } catch (e) {
    loja.mudar({ exportacao: { ...x, fase: "falhou", erro: erroUi(e).mensagem } });
  }
}
