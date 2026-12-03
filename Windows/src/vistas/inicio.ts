// Sem aula aberta: o dia, o que falta rever, e por onde entra uma aula nova (largar o vídeo em qualquer sítio da janela).

import { naoProporMais, pastaAPropor, usarAPastaDoIcloud } from "../ajustes";
import { botao, cor } from "../componentes/comuns";
import { icone } from "../componentes/icones";
import { dataCurta, diaPorExtenso } from "../datas";
import { h, type No } from "../dom";
import type { Loja } from "../estado";
import { matizes, porRever } from "../revisao";

const A_VISTA = 5;

export function inicio(loja: Loja): No {
  const cadeiras = loja.cadeiras();
  const faltam = porRever(cadeiras);
  const cores = matizes(cadeiras);
  const semNada = loja.e.pronto && loja.todas().every((c) => !c.aulas.length && !c.aulasPorLer.length);
  const frase = semNada
    ? "Começa pela primeira aula"
    : faltam.length === 0 ? "Está tudo revisto" : faltam.length === 1 ? "Tens 1 aula por rever" : `Tens ${faltam.length} aulas por rever`;
  return h(
    "div",
    { classe: "detalhe inicio", chave: "inicio" },
    h("p", { classe: "dia" }, diaPorExtenso(loja.agora())),
    // O ponto vermelho do ícone do Recap.
    h("h1", {}, frase, h("span", { classe: "ponto" }, ".")),
    h(
      "section",
      { classe: "largar-aqui", "aria-labelledby": "titulo-largar" },
      icone("video"),
      h("div", {}, h("h2", { id: "titulo-largar" }, "Tens o vídeo da aula?"), h("p", {}, "Larga-o em qualquer sítio desta janela. O Recap transcreve-o neste PC e escreve os apontamentos.")),
      botao("Escolher um vídeo…", { tipo: semNada ? "principal" : "normal", ao: () => void loja.escolherVideos() }),
    ),
    pastaAPropor(loja) &&
      h(
        "section",
        { classe: "largar-aqui icloud", "aria-labelledby": "titulo-icloud" },
        icone("pasta"),
        h("div", {}, h("h2", { id: "titulo-icloud" }, "As tuas aulas estão no iCloud"), h("p", {}, "O Recap encontrou a pasta do Mac neste PC. Antes de mudar, mostra-te o que lá está.")),
        h("div", { classe: "acoes" }, botao("Agora não", { tipo: "discreto", ao: () => naoProporMais(loja) }), botao("Usar esta pasta…", { ao: () => void usarAPastaDoIcloud(loja) })),
      ),
    faltam.length > 0 &&
      h(
        "section",
        { classe: "por-rever", "aria-labelledby": "titulo-por-rever" },
        h("header", {}, h("h2", { id: "titulo-por-rever" }, "Por rever"), botao("Ver todas", { tipo: "discreto", ao: () => loja.filtrar({ tipo: "porRever" }) })),
        h(
          "ul",
          {},
          faltam.slice(0, A_VISTA).map((a) =>
            h(
              "li",
              { chave: a.chave },
              h(
                "button",
                { type: "button", ao: { click: () => loja.abrirAula(a.chave) } },
                cor(cores.get(a.cadeira) ?? 215), h("span", { classe: "nome" }, a.titulo, h("small", {}, `${a.cadeira} · Aula ${a.numero} · ${dataCurta(a.data)}`)), icone("seguir"),
              ),
            ),
          ),
        ),
      ),
  );
}
