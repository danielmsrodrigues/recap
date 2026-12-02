// Um botão que abre um menu de ações. Ao contrário da caixa de escolha, o foco passa para os itens (o padrão "menu button").

import { h, type No } from "../dom";
import type { Loja } from "../estado";
import { andar } from "./comuns";
import { encostar } from "./escolha";
import { icone, type NomeIcone } from "./icones";

interface Menu {
  id: string;
  nome: string;
  title: string;
  icone: NomeIcone;
  itens: { nome: string; ao: () => void; inativo?: boolean }[];
  tabindex?: string;
  /** O nome só se ouve, e vê-se com o rato. */
  soIcone?: boolean;
  inativo?: boolean;
  /** Com contorno, entre outros botões. */
  normal?: boolean;
  classe?: string;
}

export function menu(loja: Loja, m: Menu): No {
  const aberto = loja.e.escolha?.id === m.id ? loja.e.escolha : null;
  const ir = (ativa: number) => loja.mudar({ escolha: { id: m.id, ativa } });
  const fechar = () => loja.e.escolha?.id === m.id && loja.mudar({ escolha: null });
  const devolver = () => {
    fechar();
    document.getElementById(m.id)?.focus();
  };
  const fazer = (i: number) => {
    // Um item parado lê-se, mas não faz nada, e o menu fica.
    if (m.itens[i].inativo) return;
    devolver();
    m.itens[i].ao();
  };
  const noBotao = (e: KeyboardEvent) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    ir(e.key === "ArrowDown" ? 0 : m.itens.length - 1);
  };
  const noMenu = (e: KeyboardEvent) => {
    const para = andar(e.key, aberto!.ativa, m.itens.length);
    if (e.key === "Tab") return void fechar();
    if (e.key === "Escape") devolver();
    else if (e.key === "Enter" || e.key === " ") fazer(aberto!.ativa);
    else if (para !== null) ir(para);
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  return h(
    "div",
    { classe: `com-menu ${m.classe ?? ""}`.trim(), ao: { focusout: (e: FocusEvent) => !(e.currentTarget as Element).contains(e.relatedTarget as Node | null) && fechar() } },
    h(
      "button",
      {
        type: "button", id: m.id, classe: m.normal ? "botao normal" : "botao discreto", disabled: m.inativo, title: m.title, "aria-label": m.soIcone ? m.nome : undefined, tabindex: m.tabindex, "aria-haspopup": "menu", "aria-expanded": String(!!aberto),
        "aria-controls": aberto ? `${m.id}-menu` : undefined, ao: { click: () => (aberto ? devolver() : ir(0)), keydown: noBotao },
      },
      icone(m.icone), !m.soIcone && m.nome, m.icone !== "pontos" && icone("baixo"),
    ),
    aberto &&
      h(
        "div",
        { id: `${m.id}-menu`, role: "menu", "aria-labelledby": m.id, classe: "lista-de-escolha", montar: encostar, depois: focarAtivo, ao: { keydown: noMenu } },
        m.itens.map((x, i) =>
          h(
            "div",
            { role: "menuitem", tabindex: "-1", chave: x.nome, "aria-disabled": x.inativo ? "true" : undefined, classe: i === aberto.ativa ? "opcao ativa" : "opcao", ao: { click: () => fazer(i), mousemove: () => i !== aberto.ativa && ir(i) } },
            h("span", { classe: "nome" }, x.nome),
          ),
        ),
      ),
  );
}

function focarAtivo(el: HTMLElement): void {
  const ativo = el.querySelector<HTMLElement>(".ativa");
  if (ativo && ativo !== document.activeElement) ativo.focus();
}
