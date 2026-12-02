// A caixa de escolha, no lugar do `<select>` do browser: um botão com a opção atual e uma lista por baixo. Segue o padrão
// "combobox" da ARIA: o foco fica sempre no botão e a opção onde se está vai em `aria-activedescendant`.

import { h, type No } from "../dom";
import type { Loja } from "../estado";
import { andar } from "./comuns";
import { icone, type NomeIcone } from "./icones";

export interface Opcao {
  valor: string;
  nome: string;
  /** À direita, mais apagado ("2 por rever"). */
  detalhe?: string;
  /** O cabeçalho do grupo; repete-se nas opções seguidas do mesmo. */
  grupo?: string;
}

interface Escolha {
  id: string;
  rotulo: string;
  valor: string;
  opcoes: Opcao[];
  aoEscolher: (valor: string) => void;
  icone?: NomeIcone;
  classe?: string;
  tabindex?: string;
}

export function escolha(loja: Loja, c: Escolha): No {
  const aberta = loja.e.escolha?.id === c.id ? loja.e.escolha : null;
  const atual = c.opcoes.findIndex((o) => o.valor === c.valor);
  const idDe = (i: number) => `${c.id}-opcao-${i}`;
  const abrir = () => loja.mudar({ escolha: { id: c.id, ativa: Math.max(0, atual) } });
  const fechar = () => loja.mudar({ escolha: null });
  const escolher = (i: number) => {
    fechar();
    if (c.opcoes[i] && i !== atual) c.aoEscolher(c.opcoes[i].valor);
  };

  const tecla = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const escolhe = e.key === "Enter" || e.key === " ";
    const letra = e.key.length === 1 && e.key !== " ";
    if (!aberta) {
      if (!escolhe && e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      abrir();
    } else if (escolhe) escolher(aberta.ativa);
    else if (e.key === "Escape") fechar();
    else if (e.key === "Tab") return fechar();
    else {
      const igual = (o: Opcao) => o.nome.toLowerCase().startsWith(e.key.toLowerCase());
      const daLetra = letra ? c.opcoes.findIndex((o, i) => i > aberta.ativa && igual(o)) : -1;
      const para = letra ? (daLetra >= 0 ? daLetra : c.opcoes.findIndex(igual)) : andar(e.key, aberta.ativa, c.opcoes.length);
      if (para === null || para < 0) return;
      loja.mudar({ escolha: { id: c.id, ativa: para } });
    }
    // A folha onde isto está também ouve o Esc e o Enter.
    e.preventDefault();
    e.stopPropagation();
  };

  const opcoes = () =>
    c.opcoes.flatMap((o, i) => [
      o.grupo && o.grupo !== c.opcoes[i - 1]?.grupo && h("div", { chave: `g${i}`, classe: "grupo", role: "presentation" }, o.grupo),
      h(
        "div",
        {
          chave: idDe(i), id: idDe(i), role: "option", "aria-selected": String(i === atual), classe: i === aberta?.ativa ? "opcao ativa" : "opcao",
          ao: { click: () => escolher(i), mousemove: () => aberta?.ativa !== i && loja.mudar({ escolha: { id: c.id, ativa: i } }) },
        },
        h("span", { classe: "nome" }, o.nome), o.detalhe && h("small", {}, o.detalhe), icone("visto", "escolhida"),
      ),
    ]);

  return h(
    "div",
    { classe: `escolha ${c.classe ?? ""}`.trim() },
    h(
      "button",
      {
        type: "button", id: c.id, role: "combobox", classe: "caixa", tabindex: c.tabindex, "aria-haspopup": "listbox", "aria-expanded": String(!!aberta),
        "aria-controls": aberta ? `${c.id}-lista` : undefined, "aria-activedescendant": aberta ? idDe(aberta.ativa) : undefined,
        "aria-label": `${c.rotulo}: ${c.opcoes[atual]?.nome ?? "por escolher"}`,
        ao: { click: () => (aberta ? fechar() : abrir()), keydown: tecla, blur: () => loja.e.escolha?.id === c.id && fechar() },
      },
      c.icone && icone(c.icone), h("span", { classe: "nome" }, c.opcoes[atual]?.nome ?? ""), icone("baixo"),
    ),
    aberta &&
      h(
        "div",
        {
          id: `${c.id}-lista`, role: "listbox", "aria-label": c.rotulo, classe: "lista-de-escolha", montar: encostar, depois: mostrarAtiva,
          // Carregar numa opção não tira o foco ao botão.
          ao: { mousedown: (e: Event) => e.preventDefault() },
        },
        opcoes(),
      ),
  );
}

/** Por baixo do botão ou, se não couber, por cima. Fixa na janela, para nenhuma coluna a cortar. */
export function encostar(el: HTMLElement): void {
  const caixa = el.parentElement!.getBoundingClientRect();
  const margem = 8;
  const porBaixo = innerHeight - caixa.bottom - margem;
  const porCima = caixa.top - margem;
  const emBaixo = porBaixo >= Math.min(el.scrollHeight + 8, 240) || porBaixo >= porCima;
  el.style.left = `${Math.max(margem, Math.min(caixa.left, innerWidth - margem - Math.max(caixa.width, el.offsetWidth)))}px`;
  el.style.minWidth = `${caixa.width}px`;
  el.style.maxHeight = `${Math.max(120, Math.min(360, (emBaixo ? porBaixo : porCima) - 4))}px`;
  if (emBaixo) el.style.top = `${caixa.bottom + 4}px`;
  else el.style.bottom = `${innerHeight - caixa.top + 4}px`;
}

function mostrarAtiva(el: HTMLElement): void {
  el.querySelector(".ativa")?.scrollIntoView?.({ block: "nearest" });
}
