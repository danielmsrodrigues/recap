// Um grupo de opções em que se escolhe uma: uma só paragem do Tab, e as setas escolhem.

import { h, type Filho, type No } from "../dom";

interface Opcao {
  valor: string;
  /** O que se vê. */
  corpo: Filho;
  /** O nome, se o que se vê não chegar. */
  nome?: string;
  dica?: string;
}

interface Radios {
  classe: string;
  rotulo?: string;
  rotuladoPor?: string;
  valor: string;
  opcoes: Opcao[];
  inativo?: boolean;
  aoEscolher: (valor: string) => void;
}

export function radios(r: Radios): No {
  const atual = Math.max(0, r.opcoes.findIndex((o) => o.valor === r.valor));
  const escolher = (i: number) => r.opcoes[i].valor !== r.valor && r.aoEscolher(r.opcoes[i].valor);
  const tecla = (e: KeyboardEvent) => {
    const passo = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!passo || r.inativo) return;
    e.preventDefault();
    const i = (atual + passo + r.opcoes.length) % r.opcoes.length;
    (e.currentTarget as Element).querySelectorAll<HTMLElement>('[role="radio"]')[i].focus();
    escolher(i);
  };
  return h(
    "div",
    { classe: r.classe, role: "radiogroup", "aria-label": r.rotulo, "aria-labelledby": r.rotuladoPor, ao: { keydown: tecla } },
    r.opcoes.map((o, i) =>
      h(
        "button",
        {
          type: "button", role: "radio", chave: o.valor, title: o.dica, "aria-label": o.nome, "aria-checked": String(o.valor === r.valor), tabindex: i === atual ? "0" : "-1",
          disabled: r.inativo, ao: { click: () => escolher(i) },
        },
        o.corpo,
      ),
    ),
  );
}
