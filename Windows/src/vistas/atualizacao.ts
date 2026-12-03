// Uma versão nova: o botão na barra, a linha nas definições e a folha que a instala.

import type { FolhaDefinicoes } from "../ajustes";
import { abrirAtualizacao, instalar, procurar, type FolhaAtualizacao } from "../atualizacoes";
import { barraDeProgresso, botao } from "../componentes/comuns";
import { dialogo } from "../componentes/dialogo";
import { icone } from "../componentes/icones";
import { h, type Filho, type No } from "../dom";
import type { Loja } from "../estado";

export function botaoDaAtualizacao(loja: Loja): Filho {
  const { atualizacao } = loja.e;
  return atualizacao && botao(`Versão nova: ${atualizacao.versao}`, { icone: "descarregar", classe: "ha-atualizacao", ao: () => void abrirAtualizacao(loja), props: { title: "Ver o que muda e instalar" } });
}

/** O que vai no cartão "Versão" das definições. */
export function linhaDaVersao(loja: Loja, f: FolhaDefinicoes): Filho[] {
  const { atualizacao, arranque } = loja.e;
  const aProcurar = f.procura === "aProcurar";
  return [
    h("p", { classe: "rotulo" }, `Recap ${arranque?.versao}`),
    h(
      "div",
      { classe: "acoes" },
      atualizacao
        ? botao(`Instalar a versão ${atualizacao.versao}…`, { tipo: "principal", ao: () => void abrirAtualizacao(loja) })
        : botao("Procurar atualizações", { inativo: aProcurar, ao: () => void procurar(loja) }),
      h("span", { classe: "nota", role: "status" }, aProcurar ? "A procurar…" : f.procura === "emDia" ? "Tens a versão mais recente." : ""),
    ),
  ];
}

export function folhaAtualizacao(loja: Loja, f: FolhaAtualizacao, parada: boolean): No {
  const { versao, notas } = f.atualizacao;
  const aInstalar = f.fase === "aInstalar";
  const fechar = () => {
    if (!aInstalar) loja.fecharFolha("atualizacao");
  };
  const porEnviar = Object.values(loja.e.estudo.rascunhos).some((t) => t.trim());
  return dialogo({
    id: "atualizacao", titulo: `Recap ${versao}`, classe: "pergunta", parada, aoFechar: fechar,
    corpo: [
      h("p", { classe: "nota" }, `Tens a ${loja.e.arranque?.versao}.`),
      notas.trim() && h("p", { classe: "notas-da-versao" }, notas.trim()),
      h("p", {}, "Para instalar, o Recap fecha-se e volta a abrir sozinho. As aulas e as definições ficam como estão."),
      porEnviar && h("p", { classe: "mensagem atencao" }, icone("aviso"), h("span", {}, "Tens uma pergunta por enviar no painel Estudo. Se instalares agora, o que escreveste nela perde-se.")),
      f.fase !== "parada" && h("div", { chave: "progresso" }, h("p", { role: "status" }, aInstalar ? "O Recap vai fechar-se para instalar…" : "A descarregar…"), barraDeProgresso("Atualização", null)),
      f.erro && h("p", { classe: "mensagem mal", role: "alert", chave: "erro" }, icone("erro"), h("span", {}, f.erro)),
    ],
    pe: [botao("Agora não", { inativo: aInstalar, ao: fechar }), botao("Instalar e reabrir", { tipo: "principal", inativo: f.fase !== "parada", ao: () => void instalar(loja, f), props: { "data-foco": true } })],
  });
}
