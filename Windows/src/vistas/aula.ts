// A coluna da direita: a aula aberta. O cabeçalho e o que se pode fazer com ela, o trabalho da fila, e o conteúdo.
//
// O conteúdo está em separadores, cada um no seu ficheiro. A página dos apontamentos fica fora daqui (ver `apontamentos.ts`).

import { botao, botaoIcone, vazio } from "../componentes/comuns";
import { icone, pilulaPdf } from "../componentes/icones";
import { menu } from "../componentes/menu";
import { separadores } from "../componentes/separadores";
import { dataComAno, duracao } from "../datas";
import { h, type Filho, type No } from "../dom";
import { ativo, type Loja, type Separador } from "../estado";
import type { Aula, AulaAberta, Job } from "../tipos";
import { barrasDasNotas, semNotas } from "./apontamentos";
import { botaoDoEstudo } from "./estudo";
import { itensDeExportar, menuExportar } from "./exportar";
import { cartaoDoTrabalho } from "./fila";
import { materiais } from "./materiais";
import { transcricao } from "./transcricao";

export function vistaDaAula(loja: Loja, aula: Aula): No {
  const { aberta, erroDaAberta } = loja.e;
  const job = loja.jobDe(aula.chave);
  const atual = loja.separador();
  return h(
    "article",
    { classe: ["detalhe da-aula", loja.notasAVista() && "com-notas", loja.e.edicao && "a-editar"].filter(Boolean).join(" "), chave: aula.chave, "aria-labelledby": "titulo-da-aula" },
    h("div", { classe: "topo", chave: "topo" }, cabecalho(loja, aula, aberta, job), job && cartaoDoTrabalho(loja, job)),
    separadores({ nome: "Conteúdo da aula", lista: SEPARADORES, atual, aoEscolher: (s) => loja.escolherSeparador(s) }),
    barrasDasNotas(loja),
    erroDaAberta && vazio("aviso", "Não foi possível abrir esta aula", h("p", {}, erroDaAberta), botao("Tentar de novo", { ao: () => void loja.atualizar() })),
    painel(loja, aula, aberta, job, atual),
  );
}

/** Um trabalho da fila cuja aula não se lê, ou já lá não está: sem isto não havia como o cancelar ou fechar. */
export function vistaSoDoTrabalho(loja: Loja, job: Job): No {
  return h(
    "article",
    { classe: "detalhe da-aula", chave: job.chave, "aria-labelledby": "titulo-da-aula" },
    h(
      "div",
      { classe: "painel" },
      h("header", { classe: "cabecalho" }, h("h1", { id: "titulo-da-aula" }, job.titulo), h("p", { classe: "subtitulo" }, "Esta aula agora não se consegue ler, mas o trabalho dela está na fila.")),
      cartaoDoTrabalho(loja, job),
    ),
  );
}

const SEPARADORES: { id: Separador; nome: string }[] = [{ id: "apontamentos", nome: "Apontamentos" }, { id: "transcricao", nome: "Transcrição" }, { id: "materiais", nome: "Materiais" }];

/** O que está no separador, se não for a página dos apontamentos (que é da janela: ver `paginaDasNotas`). */
function painel(loja: Loja, aula: Aula, aberta: AulaAberta | null, job: Job | undefined, atual: Separador): Filho {
  if (!aberta || (atual === "apontamentos" && loja.notasAMostrar())) return null;
  return h(
    "div",
    { classe: "painel", role: "tabpanel", id: `painel-${atual}`, "aria-labelledby": `separador-${atual}`, chave: `painel-${atual}`, tabindex: "0" },
    atual === "apontamentos" ? semNotas(loja, aula, aberta, job) : atual === "transcricao" ? transcricao(loja, aula, aberta, job) : materiais(loja, aula),
  );
}

function cabecalho(loja: Loja, aula: Aula, aberta: AulaAberta | null, job: Job | undefined): No {
  const ocupada = !!job && ativo(job);
  const { edicao } = loja.e;
  const naoEdita = loja.porqueNaoEdita();
  const gerado = aberta?.geradaEm ? `Apontamentos de\u00a0${dataComAno(aberta.geradaEm)}` : null;
  const estado = aula.temApontamentos ? null : aula.temTranscricao ? "Sem apontamentos" : "Por transcrever";
  const subtitulo = [aula.cadeira, dataComAno(aula.data), aula.duracao !== null && duracao(aula.duracao), estado, gerado].filter(Boolean).join(" · ");
  const pede = aula.temApontamentos || !!aberta?.gerar.aviso;
  const gerar = (aula.temApontamentos ? "Gerar de novo" : "Gerar apontamentos") + (pede ? "…" : "");
  const naoPode = aberta !== null && !aberta.gerar.pode;
  const naoGera = ocupada || !!edicao || !aberta?.transcricao || naoPode;
  const abrirPasta = () => void loja.tentar(() => loja.api.mostrarPasta(aula.pasta));
  // Com apontamentos são seis botões: numa coluna estreita, os que se usam menos passam para um menu (ver `.so-com-largura`).
  const recolhe = aula.temApontamentos;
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
          tipo: aula.temApontamentos ? "normal" : "principal", icone: "centelha", inativo: naoGera, classe: recolhe ? "so-com-largura" : "", ao: () => loja.gerar(aula),
          props: { "aria-describedby": naoPode ? "porque-nao" : undefined },
        }),
      aberta?.apontamentos && !edicao &&
        botao("Editar", {
          icone: "lapis", inativo: !!naoEdita, ao: () => void loja.comecarEdicao(),
          props: { id: "editar", title: "Editar os apontamentos (Ctrl+E)", "aria-describedby": naoEdita ? "porque-nao-edita" : undefined },
        }),
      aula.temApontamentos &&
        botao(aula.revista ? "Revista" : "Marcar como revista", {
          icone: "visto", classe: aula.revista ? "revista" : "", ao: () => void loja.marcarRevista(aula, !aula.revista),
          props: { "aria-pressed": String(aula.revista), title: aula.revista ? "Revista: carregar volta a pô-la por rever" : undefined },
        }),
      // Juntos, para nunca ficar um sozinho numa linha.
      h(
        "div",
        { classe: "par" },
        botaoDoEstudo(loja),
        menuExportar(loja, aula),
        botaoIcone("pasta", "Abrir pasta", abrirPasta, recolhe ? { classe: "botao so-icone so-com-largura" } : {}),
        recolhe &&
          menu(loja, {
            id: "mais-acoes", nome: "Mais ações", title: "Mais ações", icone: "pontos", soIcone: true, normal: true, classe: "so-sem-largura",
            itens: [{ nome: gerar, inativo: naoGera, ao: () => loja.gerar(aula) }, ...itensDeExportar(loja, aula), { nome: "Abrir pasta", ao: abrirPasta }],
          }),
      ),
    ),
    naoEdita && aberta?.apontamentos && h("p", { classe: "nota", id: "porque-nao-edita" }, naoEdita),
    naoPode && h("p", { classe: "mensagem", id: "porque-nao" }, icone("livro"), h("span", {}, aberta!.gerar.aviso)),
    // Já transcrita, o vídeo não faz falta nenhuma (e os das aulas do Mac nunca estão neste PC).
    !aula.temTranscricao && aberta?.video && !aberta.video.existe &&
      h(
        "div",
        { classe: "mensagem atencao video-em-falta" },
        icone("video"),
        h("span", {}, "O vídeo original foi movido ou apagado: ", h("span", { classe: "caminho" }, aberta.video.caminho)),
        botao("Localizar vídeo…", { ao: () => void loja.localizarVideo(aula) }),
      ),
  );
}
