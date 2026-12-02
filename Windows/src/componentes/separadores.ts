// Uma fila de separadores: uma só paragem do Tab, e as setas, Home e End andam nela.

import { h, type No } from "../dom";

interface Separadores<S extends string> {
  nome: string;
  /** Antes do `id` de cada um e do painel dele ("separador-" e "painel-"). */
  prefixo?: string;
  lista: { id: S; nome: string }[];
  atual: S;
  aoEscolher: (id: S) => void;
}

export function separadores<S extends string>({ nome, prefixo = "", lista, atual, aoEscolher }: Separadores<S>): No {
  const id = (s: S) => `separador-${prefixo}${s}`;
  const tecla = (e: KeyboardEvent) => {
    const i = lista.findIndex((s) => s.id === atual);
    const n = lista.length;
    const para = { ArrowRight: (i + 1) % n, ArrowLeft: (i - 1 + n) % n, Home: 0, End: n - 1 }[e.key];
    if (para === undefined) return;
    e.preventDefault();
    aoEscolher(lista[para].id);
    document.getElementById(id(lista[para].id))?.focus();
  };
  return h(
    "div",
    { classe: "separadores", role: "tablist", "aria-label": nome, chave: "separadores", ao: { keydown: tecla } },
    lista.map((s) =>
      h(
        "button",
        {
          type: "button", role: "tab", id: id(s.id), "aria-selected": String(s.id === atual), "aria-controls": s.id === atual ? `painel-${prefixo}${s.id}` : undefined,
          tabindex: s.id === atual ? "0" : "-1", ao: { click: () => aoEscolher(s.id) },
        },
        s.nome,
      ),
    ),
  );
}
