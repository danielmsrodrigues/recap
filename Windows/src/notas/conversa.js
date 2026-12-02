// As perguntas do painel Estudo, dentro da página isolada: corre depois de `html.js` e `blocos.js`, só com `?conversa` no
// endereço. `scripts/partilhados.mjs` copia-o para `public/web/conversa.js`.
//
// No Mac cada pergunta é um `<div class="pergunta">` no meio do Markdown; aqui o HTML escrito não chega a desenhar-se. A app
// (`src/conversa.ts`) põe cada uma num bloco de código "recap-pergunta", em JSON, e é esta página que faz o balão: nada do que lá
// está se lê como HTML nem como Markdown.
(function () {
  "use strict";

  if (location.search !== "?conversa") return;

  const texto = (s) => htmlDasNotas.texto(String(s)).replace(/"/g, "&quot;").replace(/\r?\n/g, "<br>");

  /** A pergunta com as fórmulas desenhadas, como no Mac. */
  function comFormulas(s) {
    return String(s).split(/\$([^$\n]+)\$/).map((x, i) => (i % 2 ? katex.renderToString(x, { throwOnError: false }) : texto(x))).join("");
  }

  const citacao = (origem, dentro) => `<div class="citacao"><span class="origem">${texto(origem)}</span>${texto(dentro)}</div>`;

  function balao({ id, pergunta, citado, anexos }) {
    const apagar = id ? `<button type="button" class="apagar" data-apagar="${texto(id)}" title="Apagar esta pergunta" aria-label="Apagar esta pergunta">×</button>` : "";
    const ficheiros = anexos && anexos.length ? citacao(`📎 ${anexos.length === 1 ? "Ficheiro" : "Ficheiros"}`, anexos.join(" · ")) : "";
    return `<div class="pergunta">${citado ? citacao(citado.legenda, citado.texto) : ""}${ficheiros}<span class="dita">${comFormulas(pergunta)}</span>${apagar}</div>\n`;
  }

  document.addEventListener("DOMContentLoaded", () => {
    marked.use({
      renderer: {
        // `false`: o código normal desenha-se como sempre.
        code(t) {
          if (t.lang === "recap-a-pensar") return '<div class="a-pensar"><span></span><span></span><span></span></div>\n';
          if (t.lang === "recap-guardar-pdf") return `<div class="guardar-pdf"><button type="button" data-resposta="${Number(t.text) || 0}">Guardar PDF…</button></div>\n`;
          if (t.lang !== "recap-pergunta") return false;
          try {
            return balao(JSON.parse(t.text));
          } catch (e) {
            return false;
          }
        },
      },
    });
  }, { once: true });
})();
