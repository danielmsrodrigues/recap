// O separador "Transcrição": o que se disse, com o momento de cada frase.

import { botao, vazio } from "../componentes/comuns";
import { icone } from "../componentes/icones";
import { citacaoDaSelecao } from "../conversa";
import { tempo } from "../datas";
import { h, type Filho, type No } from "../dom";
import { ativo, type Loja } from "../estado";
import type { Aula, AulaAberta, Chave, Job, Transcricao } from "../tipos";

export function transcricao(loja: Loja, aula: Aula, aberta: AulaAberta, job: Job | undefined): Filho {
  if (aberta.transcricaoPorLer) {
    return vazio("aviso", "A transcrição não se lê", h("p", {}, aberta.transcricaoPorLer), botao("Tentar de novo", { ao: () => void loja.atualizar() }));
  }
  if (aberta.transcricao) return listaDaTranscricao(loja, aula.chave, aberta.transcricao);
  if (job && ativo(job)) return vazio("onda", "Ainda sem transcrição", h("p", {}, "A transcrição aparece aqui quando estiver pronta."));
  return vazio(
    "onda", "Ainda sem transcrição", h("p", {}, "Esta aula ainda não foi transcrita."),
    aberta.video?.existe && !job && botao("Transcrever", { tipo: "principal", ao: () => void loja.tentar(() => loja.api.transcrever(aula.pasta, true)) }),
  );
}

function listaDaTranscricao(loja: Loja, chave: Chave, t: Transcricao): No {
  const destino = loja.e.destino?.chave === chave ? loja.e.destino : null;
  // O que está a ser dito nesse momento: o último que já tinha começado.
  const alvo = destino === null ? -1 : t.segmentos.findLastIndex((s) => s.inicio <= destino.tempo + 0.5);
  return h(
    "section",
    { classe: "transcricao", "aria-label": "Transcrição", chave: "transcricao", montar: verSelecao(loja) },
    t.segmentos.length === 0 && h("p", { classe: "nota" }, "Não se ouviu ninguém a falar neste vídeo."),
    // Uma aula tem milhares de linhas: só se refazem quando ela muda.
    h("ol", { memo: [t, alvo], depois: mostrarAlvo(destino?.vez) }, () =>
      t.segmentos.map((s, i) =>
        h(
          "li",
          { classe: [s.aluno && "aluno", i === alvo && "alvo"].filter(Boolean).join(" ") },
          h("time", {}, tempo(s.inicio)), h("p", {}, s.aluno && h("span", { classe: "quem" }, "Aluno"), s.aluno && " ", h("span", { classe: "dito" }, s.texto)),
        ),
      ),
    ),
    perguntarSobreASelecao(loja),
  );
}

/** Como nos apontamentos: o texto selecionado ganha um botão "Perguntar". */
function perguntarSobreASelecao(loja: Loja): Filho {
  const { selecao } = loja.e.estudo;
  if (!selecao) return null;
  const perguntar = () => {
    getSelection()?.removeAllRanges();
    loja.estudo.citar(selecao.citacao);
  };
  return h(
    "button",
    {
      type: "button", classe: "botao principal perguntar", chave: "perguntar", "aria-label": "Perguntar sobre o texto selecionado", estilo: { left: `${selecao.x}px`, top: `${selecao.y}px` },
      // Sem isto o clique tirava a seleção antes de chegar ao botão.
      ao: { mousedown: (e: MouseEvent) => e.preventDefault(), click: perguntar },
    },
    icone("balao"), "Perguntar",
  );
}

const verSelecao = (loja: Loja) => (el: HTMLElement): (() => void) => {
  let relogio: ReturnType<typeof setTimeout>;
  let aPremir = false;
  const ver = () => {
    const lista = el.querySelector("ol");
    const citacao = lista && !aPremir ? citacaoDaSelecao(getSelection(), lista, (loja.e.aberta?.transcricao?.segmentos ?? []).map((s) => s.inicio)) : null;
    if (!citacao) return loja.estudo.selecionar(null);
    // Por baixo do fim da seleção, sem sair da janela.
    const fim = [...(getSelection()!.getRangeAt(0).getClientRects?.() ?? [])].at(-1);
    const [x, y] = [fim?.right ?? 0, fim?.bottom ?? 0];
    loja.estudo.selecionar({ citacao, x: Math.max(8, Math.min(innerWidth - 136, x - 64)), y: Math.max(8, Math.min(innerHeight - 40, y + 6)) });
  };
  const mudou = () => {
    clearTimeout(relogio);
    relogio = setTimeout(ver, 200);
  };
  // Enquanto se arrasta a seleção o botão não aparece.
  const premir = (e: Event) => {
    if ((e.target as Element).closest?.(".perguntar")) return;
    aPremir = true;
    loja.estudo.selecionar(null);
  };
  const largar = () => {
    if (!aPremir) return;
    aPremir = false;
    mudou();
  };
  const ouvintes: [string, (e: Event) => void][] = [["selectionchange", mudou], ["mousedown", premir], ["mouseup", largar], ["scroll", mudou]];
  ouvintes.forEach(([n, f]) => document.addEventListener(n, f, true));
  return () => {
    clearTimeout(relogio);
    ouvintes.forEach(([n, f]) => document.removeEventListener(n, f, true));
    // Já fora do desenho que o tirou.
    queueMicrotask(() => loja.estudo.selecionar(null));
  };
};

/** Vai ao momento pedido, uma vez por pedido. */
const mostrarAlvo = (vez: number | undefined) => (el: HTMLElement & { vez?: number }): void => {
  if (vez !== undefined && vez !== el.vez) el.querySelector(".alvo")?.scrollIntoView?.({ block: "center" });
  el.vez = vez;
};
