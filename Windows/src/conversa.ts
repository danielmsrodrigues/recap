// A conversa do painel Estudo como se dá à página isolada, e os trechos sobre que se pergunta (`PerguntasView` e
// `CitacaoPergunta` do Mac).

import { tempo } from "./datas";
import type { Citacao, PedidoEstudo, Pergunta } from "./tipos";

/** O que se pergunta ao enviar um trecho sem escrever nada (o Recap faz o mesmo). */
export const PERGUNTA_SOBRE_TRECHO = "Explica este trecho";

/** De onde vem um trecho, para mostrar com ele. Na conversa, o `[mm:ss]` fica um link. */
export function legenda(c: Citacao): string {
  if (c.origem !== "transcricao") return "Apontamentos";
  return "Transcrição" + (c.inicio === null ? "" : ` · [${tempo(c.inicio)}]`);
}

const SIMBOLOS: Record<string, string> = {
  alpha: "α", beta: "β", gamma: "γ", delta: "δ", epsilon: "ε", theta: "θ", lambda: "λ", mu: "μ", sigma: "σ", Sigma: "Σ", pi: "π", eta: "η", nabla: "∇", partial: "∂",
  times: "×", cdot: "·", leq: "≤", geq: "≥", neq: "≠", approx: "≈", in: "∈", infty: "∞", to: "→", rightarrow: "→",
};

/** O trecho para ler: sem marcadores de Markdown e com o LaTeX simplificado (`Pesquisa.limparMarkdown`, linha a linha). */
export function textoLimpo(c: Citacao): string {
  const limpar = (l: string) =>
    l.replace(/^[#>\-*+ \t]+/, "").replace(/\*\*|\$/g, "").replace(/\\([A-Za-z]+)/g, (_, n: string) => (Object.hasOwn(SIMBOLOS, n) ? SIMBOLOS[n] : n)).replace(/[{}_\\]/g, "");
  return c.texto.split(/\r\n|[\n\r]/).map(limpar).filter((l) => l.trim()).join("\n");
}

/** Um bloco de código que a página desenha à sua maneira (`src/notas/conversa.js`). Nada lá dentro o pode fechar. */
const bloco = (nome: string, dados = "") => `\`\`\`recap-${nome}\n${dados.replace(/[`~]/g, (c) => `\\u00${c.charCodeAt(0).toString(16)}`)}\n\`\`\``;

const balao = (p: Pick<Pergunta, "pergunta" | "citacao" | "anexos"> & { id?: string }) =>
  bloco("pergunta", JSON.stringify({ id: p.id, pergunta: p.pergunta, anexos: p.anexos, citado: p.citacao && { legenda: legenda(p.citacao), texto: textoLimpo(p.citacao) } }));

/** Uma resposta com o que ela deixou aberto fechado: um ``` por fechar engolia as perguntas seguintes. */
function resposta(texto: string): string {
  let cerca: string | null = null;
  for (const l of texto.split("\n")) {
    const m = /^\s*(?:>\s*)*(`{3,}|~{3,})(.*)$/.exec(l);
    if (!m) continue;
    if (cerca === null) cerca = m[1];
    else if (m[1][0] === cerca[0] && m[1].length >= cerca.length && !m[2].trim()) cerca = null;
  }
  // Os nomes dos blocos daqui não se fazem passar por perguntas.
  const t = texto.replace(/recap-(?=pergunta|a-pensar|guardar-pdf)/g, "recap_");
  return cerca === null ? t : `${t}\n${cerca}`;
}

/** Com isto o Claude começa uma resposta pedida em PDF. */
const eEmPdf = (r: string) => r.trimStart().startsWith("<!-- pdf -->");

/** A conversa toda num só documento, com a pergunta que está a ser respondida no fim. */
export function markdownDaConversa(perguntas: Pergunta[], pedido: PedidoEstudo | undefined): string {
  const partes = perguntas.flatMap((p, i) => [balao(p), resposta(p.resposta), ...(eEmPdf(p.resposta) ? [bloco("guardar-pdf", String(i))] : [])]);
  if (pedido) {
    partes.push(balao({ pergunta: pedido.pergunta ?? "", citacao: pedido.citacao, anexos: [] }));
    if (pedido.texto) partes.push(pedido.estado === "aCorrer" ? pedido.texto : resposta(pedido.texto));
    else if (pedido.estado === "aCorrer") partes.push(bloco("a-pensar"));
  }
  return partes.join("\n\n");
}

/** O trecho de uma seleção na transcrição: só o que foi dito, sem tempos nem etiquetas, e o momento da primeira frase. */
export function citacaoDaSelecao(selecao: Selection | null, lista: HTMLElement, inicios: number[]): Citacao | null {
  if (!selecao || selecao.isCollapsed || !selecao.rangeCount) return null;
  const escolhido = selecao.getRangeAt(0);
  if (!lista.contains(escolhido.startContainer) && !lista.contains(escolhido.endContainer)) return null;
  const linhaDe = (n: Node) => (n instanceof Element ? n : n.parentElement)?.closest("li") ?? null;
  const ditos: string[] = [];
  let inicio: number | null = null;
  const linhas = lista.children;
  const primeira = linhaDe(escolhido.startContainer);
  const ultima = linhaDe(escolhido.endContainer);
  for (let i = primeira ? Array.prototype.indexOf.call(linhas, primeira) : 0; i < linhas.length; i++) {
    const dito = linhas[i].querySelector(".dito");
    if (!dito) continue;
    const parte = document.createRange();
    parte.selectNodeContents(dito);
    // Só o que está dentro da seleção.
    if (parte.compareBoundaryPoints(Range.START_TO_START, escolhido) < 0) parte.setStart(escolhido.startContainer, escolhido.startOffset);
    if (parte.compareBoundaryPoints(Range.END_TO_END, escolhido) > 0) parte.setEnd(escolhido.endContainer, escolhido.endOffset);
    const t = dito.contains(parte.commonAncestorContainer) ? parte.toString().trim() : "";
    if (t) {
      ditos.push(t);
      inicio ??= inicios[i];
    }
    if (linhas[i] === ultima) break;
  }
  return ditos.length ? { texto: ditos.join(" "), origem: "transcricao", inicio } : null;
}
