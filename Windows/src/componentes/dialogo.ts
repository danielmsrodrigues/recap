// Uma folha por cima da janela: prende o foco, fecha com Esc, confirma com Enter e devolve o foco a quem a abriu. O resto
// da janela fica `inert` enquanto ela lá está (ver `app.ts`).

import { h, type Filho, type No } from "../dom";

interface Dialogo {
  id: string;
  /** Outra chave é outra folha: o foco volta ao princípio. */
  chave?: string;
  titulo: string;
  aoFechar: () => void;
  /** O Enter, se não estiver num botão nem num texto com linhas. */
  aoConfirmar?: () => void;
  classe?: string;
  /** As folhas por baixo de outra também ficam paradas. */
  parada?: boolean;
  cabeca?: Filho;
  corpo: Filho;
  pe: Filho;
}

const FOCAVEIS = 'button:not([disabled]):not([tabindex="-1"]), input:not([disabled]), textarea:not([disabled]), [tabindex="0"]:not([disabled])';

export function dialogo(d: Dialogo): No {
  const tecla = (e: KeyboardEvent) => {
    const el = e.currentTarget as HTMLElement;
    if (e.key === "Escape") {
      e.preventDefault();
      d.aoFechar();
    } else if (e.key === "Enter" && d.aoConfirmar && !(e.target as Element).closest("button, textarea")) {
      e.preventDefault();
      d.aoConfirmar();
    } else if (e.key === "Tab") {
      const todos = [...el.querySelectorAll<HTMLElement>(FOCAVEIS)];
      const [primeiro, ultimo] = [todos[0], todos.at(-1)];
      if (!primeiro || !ultimo) return;
      const fora = !todos.includes(document.activeElement as HTMLElement);
      if (e.shiftKey ? fora || document.activeElement === primeiro : fora || document.activeElement === ultimo) {
        e.preventDefault();
        (e.shiftKey ? ultimo : primeiro).focus();
      }
    }
  };
  return h(
    "div",
    { classe: "fundo", chave: d.chave ?? d.id, inert: d.parada },
    h(
      "div",
      {
        role: "dialog", "aria-modal": "true", "aria-labelledby": `${d.id}-cabeca`, tabindex: "-1", classe: `folha ${d.classe ?? ""}`.trim(),
        montar: prenderFoco, ao: { keydown: tecla },
      },
      h("header", {}, d.cabeca, h("h2", { id: `${d.id}-cabeca` }, d.titulo)),
      h("div", { classe: "corpo" }, d.corpo),
      h("footer", {}, d.pe),
    ),
  );
}

/** Quem abriu a folha que acabou de sair: se outra entra no mesmo desenho (o vídeo seguinte), é a ela que se devolve o foco. */
let herdado: HTMLElement | null = null;

function prenderFoco(el: HTMLElement): () => void {
  const ativo = document.activeElement as HTMLElement | null;
  const antes = ativo && ativo !== document.body ? ativo : herdado;
  (el.querySelector<HTMLElement>("[data-foco]") ?? el.querySelector<HTMLElement>(FOCAVEIS) ?? el).focus();
  return () => {
    herdado = antes;
    // Só depois de a janela deixar de estar `inert` é que o foco pega.
    queueMicrotask(() => {
      herdado = null;
      if (antes?.isConnected && (!document.activeElement || document.activeElement === document.body)) antes.focus();
    });
  };
}
