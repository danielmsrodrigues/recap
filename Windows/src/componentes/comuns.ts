// Peças pequenas que várias vistas usam: botões, barras de progresso, o quadrado da cadeira.

import { h, type Filho, type No, type Props } from "../dom";
import { sigla } from "../revisao";
import { icone, type NomeIcone } from "./icones";

interface Botao {
  ao: () => void;
  tipo?: "principal" | "normal" | "discreto";
  icone?: NomeIcone;
  inativo?: boolean;
  classe?: string;
  props?: Props;
}

export function botao(texto: string, b: Botao): No {
  return h(
    "button",
    { type: "button", classe: `botao ${b.tipo ?? "normal"} ${b.classe ?? ""}`.trim(), disabled: b.inativo, ao: { click: b.ao }, ...b.props },
    b.icone && icone(b.icone), texto,
  );
}

/** Só o ícone à vista; o nome no rato e no leitor de ecrã. */
export function botaoIcone(nome: NomeIcone, diz: string, ao: () => void, props: Props = {}): No {
  return h("button", { type: "button", classe: "botao so-icone", title: diz, "aria-label": diz, ao: { click: ao }, ...props }, icone(nome));
}

/** `progresso` de 0 a 1; `null` quando não se sabe quanto falta. */
export function barraDeProgresso(nome: string, progresso: number | null): No {
  const pct = progresso === null ? null : Math.round(Math.min(1, Math.max(0, progresso)) * 100);
  return h(
    "div",
    {
      classe: pct === null ? "progresso sem-fim" : "progresso", role: "progressbar", "aria-label": nome,
      "aria-valuemin": 0, "aria-valuemax": 100, "aria-valuenow": pct,
    },
    h("span", { estilo: pct === null ? {} : { width: `${pct}%` } }),
  );
}

/** O quadrado com a cor e a sigla da cadeira. Ao lado está sempre o nome, por isso não se lê. */
export function quadrado(nome: string, matiz: number, grande = false): No {
  return h("span", { classe: grande ? "sigla grande" : "sigla", "aria-hidden": "true", estilo: { "--matiz": String(matiz) } }, sigla(nome));
}

export function cor(matiz: number): No {
  return h("span", { classe: "cor", "aria-hidden": "true", estilo: { "--matiz": String(matiz) } });
}

export function vazio(nome: NomeIcone, titulo: string, ...resto: Filho[]): No {
  return h("div", { classe: "vazio" }, icone(nome), h("p", { classe: "forte" }, titulo), resto);
}

/** As setas, Home e End dentro de uma lista: qual é o próximo, ou `null` se a tecla não é dessas. */
export function andar(tecla: string, atual: number, total: number): number | null {
  if (!total) return null;
  const para = { ArrowDown: atual + 1, ArrowUp: atual < 0 ? total - 1 : atual - 1, Home: 0, End: total - 1 }[tecla];
  return para === undefined ? null : Math.min(total - 1, Math.max(0, para));
}
