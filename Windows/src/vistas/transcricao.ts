// O separador "Transcrição": o que se disse, com o momento de cada frase.

import { botao, vazio } from "../componentes/comuns";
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
    { classe: "transcricao", "aria-label": "Transcrição", chave: "transcricao" },
    t.segmentos.length === 0 && h("p", { classe: "nota" }, "Não se ouviu ninguém a falar neste vídeo."),
    // Uma aula tem milhares de linhas: só se refazem quando ela muda.
    h("ol", { memo: [t, alvo], depois: mostrarAlvo(destino?.vez) }, () =>
      t.segmentos.map((s, i) =>
        h(
          "li",
          { classe: [s.aluno && "aluno", i === alvo && "alvo"].filter(Boolean).join(" ") },
          h("time", {}, tempo(s.inicio)), h("p", {}, s.aluno && h("span", { classe: "quem" }, "Aluno"), s.aluno && " ", s.texto),
        ),
      ),
    ),
  );
}

/** Vai ao momento pedido, uma vez por pedido. */
const mostrarAlvo = (vez: number | undefined) => (el: HTMLElement & { vez?: number }): void => {
  if (vez !== undefined && vez !== el.vez) el.querySelector(".alvo")?.scrollIntoView?.({ block: "center" });
  el.vez = vez;
};
