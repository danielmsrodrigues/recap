// Os títulos dos apontamentos e os links para eles, como no Mac (`Services/Seccoes.swift`): âncoras como as do GitHub, mas sem
// acentos ("Valor não é benefício [03:01]" → `valor-nao-e-beneficio`), e os títulos repetidos com `-2`, `-3`…

import type { Ligacao } from "./ponte";

/** As âncoras dos títulos de topo, pela ordem do documento: a posição é a que a página conta em `irParaSeccao`. */
export function seccoes(markdown: string): string[] {
  const lista: string[] = [];
  const usadas = new Map<string, number>();
  let cerca: string | null = null;
  for (const linha of markdown.split(/\r\n|[\n\r]/)) {
    const m = /^ {0,3}(?=\S)(.*)$/.exec(linha);
    if (!m) continue;
    // Blocos de código (``` ou ~~~): um `#` lá dentro não é título.
    const abre = /^(```|~~~)/.exec(m[1])?.[1] ?? null;
    if (abre) {
      cerca = cerca === null ? abre : cerca === abre ? null : cerca;
      continue;
    }
    const titulo = cerca ? null : /^#{1,6}(?:[ \t]+(.*))?$/.exec(m[1]);
    if (!titulo) continue;
    const texto = (titulo[1] ?? "").trim().replace(/(^|\s)#+$/, "");
    const base = ancora(limpar(texto)) || "seccao";
    const n = (usadas.get(base) ?? 0) + 1;
    usadas.set(base, n);
    lista.push(n === 1 ? base : `${base}-${n}`);
  }
  return lista;
}

/** Comandos de LaTeX que são símbolos: não têm letras nem números que contem para a âncora. */
const SIMBOLOS =
  /^(?:alpha|beta|gamma|delta|epsilon|theta|lambda|mu|sigma|Sigma|pi|eta|nabla|partial|times|cdot|leq|geq|neq|approx|in|infty|to|rightarrow)$/;

/** O título como se lê: sem `[mm:ss]`, sem marcas de Markdown e com o LaTeX simplificado. */
function limpar(texto: string): string {
  return texto
    .replace(/\[(?:\d{1,2}:)?\d{1,3}:\d{2}\]/g, "")
    .replace(/^[#>\-*+ \t]+/, "")
    .replace(/\*|\$|`/g, "")
    .replace(/\\([A-Za-z]+)/g, (_, c: string) => (SIMBOLOS.test(c) ? "·" : c))
    .replace(/[{}_\\]/g, "");
}

/** Minúsculas sem acentos, só letras e números ASCII, separados por `-`. */
export function ancora(texto: string): string {
  return texto.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
}

/**
 * A secção a que um link se refere. Primeiro a âncora exata (com ou sem acentos), depois o texto do link e, por fim, um título
 * que contenha um deles como palavras inteiras (o título pode ter mudado desde que se fez o link).
 */
export function resolver(l: Ligacao, lista: string[]): number | null {
  let bruto = l.ancora.trim().replace(/^#/, "");
  try {
    bruto = decodeURIComponent(bruto);
  } catch {
    // fica como está
  }
  const chaves = [ancora(bruto), ancora(limpar(l.texto))];
  for (const c of chaves) if (c && lista.includes(c)) return lista.indexOf(c);
  for (const c of chaves) {
    if (c.length < 3) continue;
    const candidatos = lista.filter((s) => `-${s}-`.includes(`-${c}-`) || `-${c}-`.includes(`-${s}-`));
    candidatos.sort((a, b) => Math.abs(a.length - c.length) - Math.abs(b.length - c.length));
    if (candidatos.length) return lista.indexOf(candidatos[0]);
  }
  return null;
}
