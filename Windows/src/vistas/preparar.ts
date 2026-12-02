// "Preparar o Recap": o que falta num PC novo, em dois passos. Abre sozinho enquanto faltar alguma coisa; nas Definições há um botão para cá.

import { abrirDefinicoes } from "../ajustes";
import { barraDeProgresso, botao, botaoIcone } from "../componentes/comuns";
import { dialogo } from "../componentes/dialogo";
import { icone, soLeitor } from "../componentes/icones";
import { megas } from "../datas";
import { h, type Filho, type No } from "../dom";
import type { Loja } from "../estado";
import type { Preparacao } from "../tipos";

const INSTALAR = "irm https://claude.ai/install.ps1 | iex";

export function folhaPreparar(loja: Loja, aVerificar: boolean, parada: boolean): No {
  const p = loja.e.preparacao;
  const fechar = () => loja.fecharFolha("preparar");
  return dialogo({
    id: "preparar", titulo: "Preparar o Recap", classe: "larga", parada, aoFechar: fechar,
    cabeca: h("span", { classe: "logotipo", "aria-hidden": "true" }, "R", h("span", { classe: "ponto" }, ".")),
    corpo: p
      ? [h("p", { classe: "nota" }, "Dois passos, só desta vez."), h("ol", { classe: "passos" }, claude(loja, p, aVerificar), modelo(loja, p))]
      : h("p", { classe: "nota", role: "status" }, "A ver o que falta…"),
    pe: [
      h("p", { classe: "nota" }, "Podes voltar aqui pelas Definições (Ctrl+,)."),
      botao(p?.completa ? "Começar" : "Mais tarde", { tipo: p?.completa ? "principal" : "normal", ao: fechar, props: { "data-foco": true } }),
    ],
  });
}

function passo(n: number, titulo: string, feito: boolean, ...corpo: Filho[]): No {
  return h(
    "li",
    { classe: feito ? "passo feito" : "passo", chave: String(n) },
    h("span", { classe: "numero", "aria-hidden": "true" }, feito ? icone("visto") : n),
    h("div", {}, h("h3", {}, titulo, feito && soLeitor(", feito")), corpo),
  );
}

function comando(loja: Loja, texto: string): No {
  const folha = loja.e.folhas.find((f) => f.tipo === "preparar");
  const copia = folha?.tipo === "preparar" && folha.copia?.texto === texto ? folha.copia : null;
  return h(
    "div",
    { classe: "comando" },
    h("code", {}, texto),
    h("small", { role: "status" }, copia && (copia.ok ? "Copiado" : "Não foi possível copiar. Seleciona o texto.")),
    botaoIcone(copia?.ok ? "visto" : "copiar", `Copiar ${texto}`, () => void loja.copiar(texto)),
  );
}

function claude(loja: Loja, { claude: c }: Preparacao, aVerificar: boolean): No {
  const verificar = botao(aVerificar ? "A verificar…" : "Verificar", { ao: () => void loja.verificarClaude(), inativo: aVerificar });
  const erro = c.erro && h("p", { classe: "mensagem mal", role: "alert" }, icone("erro"), h("span", {}, c.erro));
  const porChave = botao("Pôr a chave…", {
    ao: () => {
      loja.fecharFolha("preparar");
      abrirDefinicoes(loja, "claude");
    },
  });
  if (c.pelaApi) return passo(1, "Claude", c.pronto, h("p", {}, c.pronto ? "Com a tua chave da API da Anthropic." : "Falta a chave da API da Anthropic."), erro, !c.pronto && porChave, verificar);
  if (c.pronto) return passo(1, "Claude", true, h("p", {}, "Instalado e com sessão iniciada.", c.versao && ` Versão ${c.versao}.`), verificar);
  if (c.instalado) {
    return passo(
      1, "Claude", false,
      !c.sessao && h("p", {}, "O Claude Code está instalado. Falta iniciar sessão com a tua conta Claude (Pro ou Max)."),
      erro,
      !c.sessao && h("ol", { classe: "instrucoes" }, h("li", {}, "Abre o PowerShell (procura-o no menu Iniciar) e corre:", comando(loja, "claude")), h("li", {}, "Segue o que aparecer: o login faz-se no browser. No fim, escreve /exit e volta aqui.")),
      verificar,
    );
  }
  return passo(
    1, "Claude", false,
    h("p", {}, "Escreve os apontamentos com a tua conta Claude (Pro ou Max), através do Claude Code. Falta instalá-lo."),
    h(
      "ol",
      { classe: "instrucoes" },
      h("li", {}, "Abre o PowerShell (procura-o no menu Iniciar) e corre:", comando(loja, INSTALAR)),
      h("li", {}, "Fecha essa janela, abre outra e corre:", comando(loja, "claude")),
      h("li", {}, "Inicia sessão no browser que se abre. No fim, escreve /exit e volta aqui."),
    ),
    erro, verificar,
  );
}

function modelo(loja: Loja, { modelo: m }: Preparacao): No {
  const tentar = (f: () => Promise<void>) => () =>
    void loja.tentar(async () => {
      await f();
      await loja.lerPreparacao();
    });
  if (m.descarregado) return passo(2, "Modelo de transcrição", true, h("p", {}, `${m.nome}. Descarregado.`));
  const aMeio = m.jaTransferidos > 0;
  return passo(
    2, "Modelo de transcrição", false,
    h("p", {}, "O Whisper transcreve as aulas neste PC: o som nunca sai daqui. Descarrega-se uma vez."),
    h("p", { classe: "modelo" }, h("strong", {}, m.nome), ` · ${megas(m.bytes)}`, m.sugerido && h("small", {}, "Sugerido para a memória e a placa gráfica deste PC.")),
    m.progresso !== null
      ? [
          barraDeProgresso("Descarregar o modelo", m.progresso),
          h(
            "div",
            { classe: "acoes" },
            h("span", { classe: "nota" }, `${megas(m.bytes * m.progresso)} de ${megas(m.bytes)}${m.pelaFila ? ". É para a aula que está na fila." : ""}`),
            !m.pelaFila && botao("Cancelar", { ao: tentar(() => loja.api.modeloCancelar()) }),
          ),
        ]
      : [
          m.erro && h("p", { classe: "mensagem mal", role: "alert" }, icone("erro"), h("span", {}, m.erro)),
          aMeio && !m.erro && h("p", { classe: "nota" }, `O que já veio (${megas(m.jaTransferidos)}) fica guardado.`),
          botao(aMeio ? "Continuar" : "Descarregar", { tipo: "principal", ao: tentar(() => loja.api.modeloDescarregar()) }),
        ],
  );
}
