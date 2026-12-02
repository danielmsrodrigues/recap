// A coluna da direita: a aula aberta. O cabeçalho e o que se pode fazer com ela, o trabalho da fila, e o conteúdo.
//
// O conteúdo é a lista de `secoes`: por agora só a transcrição (e o texto a chegar do Claude). Os apontamentos e o painel
// Estudo entram aí, cada um no seu ficheiro.

import { botao, botaoIcone, vazio } from "../componentes/comuns";
import { icone, pilulaPdf } from "../componentes/icones";
import { dataLonga, duracao, tempo } from "../datas";
import { h, type Filho, type No } from "../dom";
import { ativo, type Loja } from "../estado";
import type { Aula, AulaAberta, Job, Transcricao } from "../tipos";
import { cartaoDoTrabalho } from "./fila";

export function vistaDaAula(loja: Loja, aula: Aula): No {
  const { aberta, erroDaAberta } = loja.e;
  const job = loja.jobDe(aula.pasta);
  return h(
    "article",
    { classe: "detalhe da-aula", chave: aula.pasta, "aria-labelledby": "titulo-da-aula" },
    cabecalho(loja, aula, aberta, job),
    job && cartaoDoTrabalho(loja, job),
    erroDaAberta && vazio("aviso", "Não foi possível abrir esta aula", h("p", {}, erroDaAberta), botao("Tentar de novo", { ao: () => void loja.atualizar() })),
    secoes(loja, aula, aberta, job),
  );
}

/** Um trabalho da fila cuja aula não se lê, ou já lá não está: sem isto não havia como o cancelar ou fechar. */
export function vistaSoDoTrabalho(loja: Loja, job: Job): No {
  return h(
    "article",
    { classe: "detalhe da-aula", chave: job.pasta, "aria-labelledby": "titulo-da-aula" },
    h("header", { classe: "cabecalho" }, h("h1", { id: "titulo-da-aula" }, job.titulo), h("p", { classe: "subtitulo" }, "Esta aula agora não se consegue ler, mas o trabalho dela está na fila.")),
    cartaoDoTrabalho(loja, job),
  );
}

function secoes(loja: Loja, aula: Aula, aberta: AulaAberta | null, job: Job | undefined): Filho[] {
  return [textoAChegar(job), aberta && transcricao(loja, aula, aberta, job)];
}

function cabecalho(loja: Loja, aula: Aula, aberta: AulaAberta | null, job: Job | undefined): No {
  const ocupada = !!job && ativo(job);
  const gerado = aberta?.geradaEm ? `Apontamentos de ${dataLonga(aberta.geradaEm)}` : null;
  const estado = aula.temApontamentos ? null : aula.temTranscricao ? "Sem apontamentos" : "Por transcrever";
  const subtitulo = [aula.cadeira, dataLonga(aula.data), aula.duracao !== null && duracao(aula.duracao), estado, gerado].filter(Boolean).join(" · ");
  const pede = aula.temApontamentos || !!aberta?.gerar.aviso;
  const gerar = (aula.temApontamentos ? "Gerar de novo" : "Gerar apontamentos") + (pede ? "…" : "");
  const naoPode = aberta !== null && !aberta.gerar.pode;
  return h(
    "header",
    { classe: "cabecalho" },
    h("div", { classe: "titulo" }, h("h1", { id: "titulo-da-aula" }, aula.titulo), aula.temPdfs && pilulaPdf()),
    h("p", { classe: "subtitulo", title: aberta?.ultimaGeracao ? `Última geração: ${aberta.ultimaGeracao}` : undefined }, subtitulo),
    h(
      "div",
      { classe: "acoes" },
      (aberta?.transcricao || aula.temApontamentos) &&
        botao(gerar, {
          tipo: aula.temApontamentos ? "normal" : "principal", icone: "centelha", inativo: ocupada || !aberta?.transcricao || naoPode, ao: () => loja.gerar(aula),
          props: { "aria-describedby": naoPode ? "porque-nao" : undefined },
        }),
      aula.temApontamentos &&
        botao(aula.revista ? "Revista" : "Marcar como revista", {
          icone: "visto", classe: aula.revista ? "revista" : "", ao: () => void loja.marcarRevista(aula, !aula.revista),
          props: { "aria-pressed": String(aula.revista), title: aula.revista ? "Revista: carregar volta a pô-la por rever" : undefined },
        }),
      botaoIcone("pasta", "Abrir pasta", () => void loja.tentar(() => loja.api.mostrarPasta(aula.pasta))),
    ),
    naoPode && h("p", { classe: "mensagem", id: "porque-nao" }, icone("livro"), h("span", {}, aberta!.gerar.aviso)),
    // Já transcrita, o vídeo não faz falta nenhuma (e os das aulas do Mac nunca estão neste PC).
    !aula.temTranscricao && aberta?.video && !aberta.video.existe &&
      h(
        "div",
        { classe: "mensagem atencao video-em-falta" },
        icone("video"),
        h("span", {}, "O vídeo original foi movido ou apagado: ", h("span", { classe: "caminho" }, aberta.video.caminho)),
        botao("Localizar vídeo…", { ao: () => void loja.localizarVideo(aula.pasta) }),
      ),
  );
}

/** Os apontamentos enquanto chegam do Claude, ainda em Markdown. */
function textoAChegar(job: Job | undefined): Filho {
  if (!job || job.estado !== "aCorrer" || !job.texto) return null;
  return h(
    "section",
    { classe: "a-chegar", chave: "a-chegar" },
    h("h2", { id: "titulo-a-chegar" }, "A escrever os apontamentos…"),
    h("div", { classe: "texto-a-chegar", role: "region", "aria-labelledby": "titulo-a-chegar", tabindex: "0", depois: seguirOFim }, job.texto),
  );
}

/** O texto que chega puxa a vista para baixo, a não ser que se tenha subido para ler. */
function seguirOFim(el: HTMLElement & { ultimo?: number }): void {
  const estavaNoFim = el.ultimo === undefined || el.scrollTop + el.clientHeight >= el.ultimo - 24;
  if (estavaNoFim) el.scrollTop = el.scrollHeight;
  el.ultimo = el.scrollHeight;
}

// ---------------------------------------------------------------------------
// A transcrição
// ---------------------------------------------------------------------------

function transcricao(loja: Loja, aula: Aula, aberta: AulaAberta, job: Job | undefined): Filho {
  if (aberta.transcricaoPorLer) {
    return vazio("aviso", "A transcrição não se lê", h("p", {}, aberta.transcricaoPorLer), botao("Tentar de novo", { ao: () => void loja.atualizar() }));
  }
  if (aberta.transcricao) return listaDaTranscricao(loja, aula.pasta, aberta.transcricao);
  if (job && ativo(job)) return vazio("texto", "Ainda sem transcrição", h("p", {}, "A transcrição aparece aqui quando estiver pronta."));
  return vazio(
    "texto", "Ainda sem transcrição", h("p", {}, "Esta aula ainda não foi transcrita."),
    aberta.video?.existe && !job && botao("Transcrever", { tipo: "principal", ao: () => void loja.tentar(() => loja.api.transcrever(aula.pasta, true)) }),
  );
}

function listaDaTranscricao(loja: Loja, pasta: string, t: Transcricao): No {
  const destino = loja.e.destino?.pasta === pasta ? loja.e.destino.tempo : null;
  // O que está a ser dito nesse momento: o último que já tinha começado.
  const alvo = destino === null ? -1 : t.segmentos.findLastIndex((s) => s.inicio <= destino + 0.01);
  return h(
    "section",
    { classe: "transcricao", "aria-labelledby": "titulo-da-transcricao", chave: "transcricao" },
    h("h2", { id: "titulo-da-transcricao" }, "Transcrição"),
    t.segmentos.length === 0 && h("p", { classe: "nota" }, "Não se ouviu ninguém a falar neste vídeo."),
    // Uma aula tem milhares de linhas: só se refazem quando ela muda.
    h("ol", { memo: [t, alvo], depois: mostrarAlvo }, () =>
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
function mostrarAlvo(el: HTMLElement & { mostrado?: Element | null }): void {
  const alvo = el.querySelector(".alvo");
  if (alvo && alvo !== el.mostrado) alvo.scrollIntoView?.({ block: "center" });
  el.mostrado = alvo;
}
