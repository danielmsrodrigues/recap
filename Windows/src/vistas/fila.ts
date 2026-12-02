// A fila: na barra da esquerda, uma linha por trabalho por acabar; na aula, o cartão com as etapas, o erro e o que se pode
// fazer.

import { barraDeProgresso, botao } from "../componentes/comuns";
import { girador, icone, soLeitor, type NomeIcone } from "../componentes/icones";
import { contar } from "../datas";
import { h, type Filho, type No } from "../dom";
import type { Loja } from "../estado";
import type { Etapa, Fase, Job } from "../tipos";

const PERCENTAGEM = (p: number) => `${Math.round(p * 100)}%`;

/** Os trabalhos por acabar. Os concluídos e os cancelados saem daqui; vê-se deles na aula. */
export function fila(loja: Loja): Filho {
  const porAcabar = loja.e.fila.jobs.filter((j) => j.estado !== "concluido" && j.estado !== "cancelado");
  if (!porAcabar.length) return null;
  // A fila é uma só, mas a vista é de um curso: os outros só se contam.
  const daqui = porAcabar.filter((j) => j.curso === loja.e.curso || j.curso === null);
  const noutros = porAcabar.length - daqui.length;
  return h(
    "section",
    { classe: "fila", chave: "fila", "aria-label": "Fila" },
    h("h2", {}, "Fila"),
    daqui.map((j) =>
      h(
        "button",
        {
          type: "button", classe: "linha trabalho-da-fila", chave: j.id, title: j.titulo, ao: { click: () => loja.abrirAula(j.chave) },
          "aria-current": loja.e.selecao === j.chave ? "true" : undefined,
        },
        sinal(j), h("span", { classe: "nome" }, j.titulo, h("small", {}, resumo(j))),
      ),
    ),
    noutros > 0 && h("p", { classe: "nota" }, noutros === 1 ? "1 aula noutro curso" : `${noutros} aulas noutros cursos`),
  );
}

function sinal(j: Job): No {
  if (j.estado === "aCorrer") return girador();
  const nomes: Record<string, NomeIcone> = { emEspera: "relogio", pausado: "pausa", falhou: "aviso", concluido: "visto" };
  return icone(nomes[j.estado] ?? "circulo", j.estado === "falhou" ? "mal" : "");
}

function resumo(j: Job): string {
  switch (j.estado) {
    case "emEspera": return "Em espera";
    case "pausado": return "À espera do Claude";
    case "concluido": return "Concluído";
    case "cancelado": return "Cancelado";
    case "falhou": return "Falhou";
  }
  const etapa = j.etapas.find((x) => x.fase === "emCurso");
  if (!etapa) return "A começar…";
  return etapa.progresso === null ? etapa.nome : `${etapa.nome} · ${PERCENTAGEM(etapa.progresso)}`;
}

/** O trabalho da aula aberta. */
export function cartaoDoTrabalho(loja: Loja, j: Job): No {
  const { api } = loja;
  const fazer = (f: () => Promise<unknown>) => () => void loja.tentar(f);
  const cancelar = botao("Cancelar", { ao: fazer(() => api.filaCancelar(j.id)) });
  const fechar = botao("Fechar", { ao: () => loja.fecharTrabalho(j) });
  const emCurso = j.etapas.find((x) => x.fase === "emCurso");
  const estado: Record<Job["estado"], string> = {
    emEspera: "Em espera na fila", aCorrer: "", pausado: "À espera de que o Claude volte a estar disponível",
    concluido: j.avisos.length ? "Concluído, com avisos" : "Concluído", cancelado: "Cancelado", falhou: "",
  };
  return h(
    "section",
    { classe: `trabalho ${j.estado}`, "aria-label": "Progresso desta aula", chave: `trabalho-${j.id}` },
    h("ol", { classe: "etapas" }, j.etapas.map(linhaDaEtapa)),
    // Diz-se a mudança de etapa, não cada ponto percentual.
    h("p", { classe: "so-leitor", role: "status" }, emCurso ? emCurso.nome : estado[j.estado]),
    j.avisos.length > 0 &&
      h("ul", { classe: "avisos", "aria-label": "Avisos" }, j.avisos.map((a) => h("li", {}, icone("aviso"), h("span", {}, a)))),
    j.erro && h("p", { classe: "mensagem mal", role: "alert" }, icone("erro"), h("span", {}, j.erro)),
    h(
      "div",
      { classe: "acoes" },
      estado[j.estado] && h("span", { classe: "nota" }, estado[j.estado]),
      j.estado === "emEspera" || j.estado === "aCorrer"
        ? cancelar
        : j.estado === "pausado"
          ? [cancelar, botao("Tentar de novo", { tipo: "principal", ao: fazer(() => api.filaRetomar()) })]
          : j.estado === "concluido"
            ? fechar
            : [fechar, botao("Tentar de novo", { tipo: "principal", ao: fazer(() => api.filaRepetir(j.id)) })],
    ),
  );
}

const FASES: Record<Fase, { icone: NomeIcone; diz: string }> = {
  pendente: { icone: "circulo", diz: "por fazer" },
  emCurso: { icone: "circulo", diz: "em curso" },
  concluida: { icone: "visto", diz: "feita" },
  saltada: { icone: "saltar", diz: "não é precisa" },
  falhou: { icone: "erro", diz: "falhou" },
};

function linhaDaEtapa(x: Etapa): No {
  const emCurso = x.fase === "emCurso";
  return h(
    "li",
    { classe: `etapa ${x.fase}`, chave: x.etapa },
    emCurso ? girador() : icone(FASES[x.fase].icone),
    h("span", { classe: "nome" }, x.nome, soLeitor(`, ${FASES[x.fase].diz}`)),
    emCurso && x.progresso !== null && h("span", { classe: "percentagem" }, PERCENTAGEM(x.progresso)),
    emCurso && barraDeProgresso(x.nome, x.progresso),
    x.detalhe && h("small", {}, x.detalhe),
  );
}

/** As faixas por cima das aulas: o que afeta mais do que uma, e o que não se leu. */
export function faixas(loja: Loja): Filho {
  const { e, api } = loja;
  const faixa = (chave: string, texto: string, ...acoes: Filho[]) =>
    h("div", { classe: "faixa", chave }, icone("aviso"), h("p", {}, texto), h("div", { classe: "acoes" }, acoes));
  const lista: No[] = [];
  if (e.fila.pausa) {
    lista.push(
      faixa(
        "pausa", e.fila.pausa, botao("Preparar o Recap", { ao: () => loja.abrirPreparar() }),
        botao("Tentar de novo", { ao: () => void loja.tentar(() => api.filaRetomar()) }),
      ),
    );
  }
  if (e.fila.avisos.length) {
    lista.push(faixa("fila", e.fila.avisos.join(" "), botao("Fechar", { ao: () => void loja.tentar(() => api.filaEsquecerAvisos()) })));
  }
  for (const aviso of e.arranque?.avisos ?? []) {
    lista.push(faixa(aviso, aviso, botao("Fechar", { ao: () => loja.mudar({ arranque: { ...e.arranque!, avisos: e.arranque!.avisos.filter((a) => a !== aviso) } }) })));
  }
  if (e.cadeiras?.preferenciasPorLer) {
    lista.push(faixa("preferencias", `As definições deste curso ainda não se leram: estão a chegar da nuvem, ou não se consegue ler o ficheiro _recap/definicoes.json (${e.cadeiras.preferenciasPorLer}). Até lá não se transcreve nada, para não sair na língua errada.`, botao("Tentar de novo", { ao: () => void loja.atualizar() })));
  }
  const curso = e.cursos.find((c) => c.id === e.curso);
  if (curso?.porLer) lista.push(faixa("curso", `O nome e o estado deste curso ainda não se leram (${curso.porLer}).`, botao("Tentar de novo", { ao: () => void loja.atualizar() })));
  const porLer = loja.todas().reduce((n, c) => n + c.aulasPorLer.length, 0);
  if (porLer && e.filtro.tipo !== "cadeira") lista.push(faixa("aulas", `${contar(porLer, "aula ainda não se consegue", "aulas ainda não se conseguem")} ler. ${porLer === 1 ? "Está na cadeira dela" : "Estão na cadeira delas"}, ao fundo da lista.`));
  return lista.length > 0 && h("section", { classe: "faixas", "aria-label": "Avisos", role: "status" }, lista);
}
