// O lado de dentro da iframe dos apontamentos: corre antes do `Web/notes.js` (que não se altera) e faz de WebKit para ele.
// `scripts/partilhados.mjs` copia isto para `public/web/ponte.js`; o outro lado é `ponte.ts`, onde está o protocolo.
//
// Os apontamentos são Markdown que pode trazer HTML de qualquer pessoa. Nada do que aqui chega corre (a CSP da página só
// deixa correr os ficheiros dela), e esta página só sabe pedir à app o que está neste ficheiro.
(function () {
  "use strict";

  const MENSAGENS = ["timestamp", "alterado", "formato", "selecao", "perguntar", "procura", "seccao", "guardarPDF", "altura"];
  const fixa = (nome, value) => Object.defineProperty(window, nome, { value, configurable: false, writable: false });

  // O WebView2 põe em todas as páginas o caminho dos comandos do Tauri. Esta nunca o usa (e o Recap recusa-os: ver
  // `esquema.rs`).
  try {
    window.chrome = undefined;
  } catch (e) {}

  // MARK: A app

  const naApp = location.protocol === "recap-notas:" || location.hostname === "recap-notas.pagina.localhost";
  const ORIGENS = naApp ? ["http://tauri.localhost", "tauri://localhost", "http://localhost:1440"] : [location.origin];
  const app = window.parent;
  let origem = null;
  const porMandar = [];

  function mandar(m) {
    const dados = { recap: "notas", ...m };
    if (origem) app.postMessage(dados, origem);
    else porMandar.push(dados);
  }

  let ultimaProcura = { total: 0, atual: -1 };
  const messageHandlers = {};
  for (const nome of MENSAGENS) {
    messageHandlers[nome] = {
      postMessage(valor) {
        if (nome === "procura") ultimaProcura = valor;
        mandar({ tipo: "mensagem", nome, valor });
      },
    };
  }
  fixa("webkit", Object.freeze({ messageHandlers: Object.freeze(messageHandlers) }));
  // O botão "Perguntar" é do painel Estudo, que ainda não existe. Sem isto, um elemento dos apontamentos com este `id`
  // valia por um "sim".
  window.podePerguntar = false;

  window.addEventListener("message", (ev) => {
    if (ev.source !== app || !ORIGENS.includes(ev.origin)) return;
    const m = ev.data;
    if (!m || m.recap !== "notas") return;
    if (m.tipo === "ola") {
      origem = ev.origin;
      mandar({ tipo: "pronta" });
      porMandar.splice(0).forEach((x) => app.postMessage(x, origem));
      return;
    }
    if (m.tipo !== "pedido" || !origem) return;
    const r = { tipo: "resposta", id: m.id };
    try {
      if (!Object.hasOwn(PEDIDOS, m.nome)) throw new Error("pedido desconhecido");
      mandar({ ...r, valor: PEDIDOS[m.nome](...(m.args || [])) });
    } catch (e) {
      mandar({ ...r, erro: String((e && e.message) || e) });
    }
  });

  // MARK: O que a app pede

  const raiz = () => document.getElementById("conteudo");
  const aEditar = () => raiz().contentEditable === "true";
  let documento = null;
  let aChegar = false;

  const PEDIDOS = {
    /** `outro`: que documento é este. O mesmo, com outro texto, fica no sítio onde se estava a ler. */
    mostrar(md, base, emStreaming, outro) {
      const novo = outro !== documento || (emStreaming && !aChegar);
      const lugar = novo || emStreaming ? null : guardarLugar();
      if (novo) limpar();
      documento = outro;
      aChegar = emStreaming;
      renderMarkdown(md, emStreaming, endereco(base));
      if (novo && !emStreaming) window.scrollTo(0, 0);
      if (lugar) voltarAoLugar(lugar);
    },
    editar: (ligar) => definirEdicao(!!ligar),
    markdown: () => obterMarkdown(),
    comando: (nome, valor) => comando(nome, valor),
    /** Procura o primeiro destes textos que exista na página. */
    procurar(termos) {
      for (const termo of termos) {
        procurarTexto(termo, false);
        if (ultimaProcura.total) return { termo, ...ultimaProcura };
      }
      return { termo: termos.at(-1), total: 0, atual: -1 };
    },
    andarProcura: (passo) => andarProcura(passo),
    limparProcura: () => limparProcura(),
    irParaSeccao: (indice) => irParaSeccao(indice),
    /** A cor de destaque do Windows, em cada tema. */
    cores(c) {
      for (const tema of ["claro", "escuro"]) {
        if (/^#[0-9a-f]{6}$/i.test(c[tema])) document.documentElement.style.setProperty("--acento-" + tema, c[tema]);
      }
    },
  };

  /** O `notes.js` escreve `recap-aula://<aula>/…`; o WebView2 só conhece isso como `http://recap-aula.localhost/<aula>/…`. */
  function endereco(base) {
    return location.protocol === "http:" ? base.replace(/^recap-aula:\/\/([^/]+)\//, "http://recap-aula.localhost/$1/") : base;
  }

  /** Antes de outro documento: a página é a mesma, e o `notes.js` lembra-se do que estava procurado e aberto. */
  function limpar() {
    limparProcura();
    for (const d of raiz().querySelectorAll("details[open]")) {
      d.open = false;
      d.dispatchEvent(new Event("toggle"));
    }
    raiz().replaceChildren();
  }

  // MARK: Ficar no mesmo sítio quando o texto muda por fora

  function guardarLugar() {
    if (window.scrollY <= 0) return null;
    const blocos = Array.from(raiz().children);
    const indice = blocos.findIndex((b) => b.getBoundingClientRect().bottom > 0);
    const no = blocos[indice];
    return no ? { no, indice, texto: no.textContent, topo: no.getBoundingClientRect().top } : null;
  }

  function voltarAoLugar({ no, indice, texto, topo }) {
    const blocos = Array.from(raiz().children);
    const iguais = blocos.filter((b) => b.textContent === texto);
    iguais.sort((a, b) => Math.abs(blocos.indexOf(a) - indice) - Math.abs(blocos.indexOf(b) - indice));
    const alvo = no.isConnected ? no : iguais[0] || blocos[Math.min(indice, blocos.length - 1)];
    if (!alvo) return;
    const acertar = () => window.scrollBy(0, alvo.getBoundingClientRect().top - topo);
    acertar();
    // As imagens por cima, ao carregar, empurravam o texto; deixa de se acertar assim que se mexer na página.
    const fim = new AbortController();
    raiz().addEventListener("load", acertar, { capture: true, signal: fim.signal });
    for (const ev of ["wheel", "keydown", "pointerdown"]) window.addEventListener(ev, () => fim.abort(), { signal: fim.signal, passive: true });
    setTimeout(() => fim.abort(), 2000);
  }

  // MARK: HTML dos apontamentos

  // A CSP já não deixa correr nem carregar nada. Isto tira o que ainda podia estragar a página: trocar de endereço, esconder
  // o texto, tapar a janela, ou passar à frente de uma função dela com um `id` ou um `name`.
  const PROIBIDAS = "script, style, link, meta, base, iframe, frame, frameset, object, embed, portal, template, noscript, title";
  const SUSPEITO = /<\/?(?:script|style|link|meta|base|i?frame|frameset|object|embed|portal|template|noscript|title|svg|math)\b|[\s/"'](?:id|name|style|on\w+|autofocus|contenteditable|srcdoc)\b/i;

  function limparHTML(html) {
    if (!SUSPEITO.test(html)) return html;
    const corpo = new DOMParser().parseFromString("<body>" + html, "text/html").body;
    corpo.querySelectorAll(PROIBIDAS).forEach((e) => e.remove());
    for (const e of corpo.querySelectorAll("*")) {
      for (const a of Array.from(e.attributes)) {
        if (/^(?:id|name|on.*|autofocus|contenteditable|srcdoc)$/i.test(a.name)) e.removeAttribute(a.name);
      }
      if (e.style) {
        e.style.removeProperty("position");
        e.style.removeProperty("z-index");
      }
    }
    return corpo.innerHTML;
  }
  document.addEventListener("DOMContentLoaded", () => marked.use({ hooks: { postprocess: limparHTML } }), { once: true });

  // MARK: Teclas

  const simples = (e) => !e.ctrlKey && !e.altKey && !e.metaKey;
  const comCtrl = (e) => e.ctrlKey && !e.altKey && !e.metaKey;

  /** As que são da app, esteja o foco onde estiver. */
  function daApp(e, k) {
    if (simples(e)) return k === "f5" || k === "f3" || k === "escape";
    if (!comCtrl(e)) return false;
    return k === "f" || k === "g" || (!e.shiftKey && ["r", "o", ",", "e"].includes(k));
  }

  function passarTecla(e) {
    e.preventDefault();
    e.stopImmediatePropagation();
    mandar({ tipo: "tecla", tecla: { key: e.key, ctrlKey: e.ctrlKey, shiftKey: e.shiftKey } });
  }

  // Na captura, antes do `notes.js` e do próprio browser. Do `notes.js` só serve o ⌘; aqui o Ctrl faz o mesmo, uma vez.
  window.addEventListener("keydown", (e) => {
    if (e.isComposing) return;
    const k = e.key.toLowerCase();
    const formula = document.getElementById("editor-formula");
    const parar = () => {
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    if (formula && k === "escape") {
      parar();
      return formula.querySelector(".ef-cancelar").click();
    }
    if (comCtrl(e) && k === "enter" && (formula || aEditar())) {
      if (!formula) return passarTecla(e);
      parar();
      return formula.querySelector(".ef-aplicar").click();
    }
    if (daApp(e, k)) return passarTecla(e);
    // Imprimir, guardar a página e andar para trás são do browser, não dos apontamentos.
    if ((comCtrl(e) && (k === "p" || k === "s")) || (e.altKey && !e.ctrlKey && (k === "arrowleft" || k === "arrowright"))) return parar();
    // No campo de uma fórmula, desfazer é o desse campo.
    if (!comCtrl(e) || !aEditar() || e.target.closest?.("textarea, input")) return;
    const nome = { b: "bold", i: "italic", z: e.shiftKey ? "redo" : "undo", y: "redo" }[k];
    if (nome) {
      parar();
      comando(nome);
    } else if (k === "u") parar(); // o sublinhado não existe em Markdown: perdia-se ao gravar
  }, true);

  // "Anular" no menu do botão direito: o histórico do browser não vê as mudanças que o `notes.js` faz.
  window.addEventListener("beforeinput", (e) => {
    const nome = { historyUndo: "undo", historyRedo: "redo" }[e.inputType];
    if (!nome || !aEditar() || e.target.closest?.("textarea, input")) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    comando(nome);
  }, true);

  // MARK: Nada navega

  function noLink(e) {
    const a = e.target.closest?.("a, area");
    if (!a) return;
    // Os `[mm:ss]` e as secções são do `notes.js`, que ainda vai ver este clique.
    e.preventDefault();
    const url = (a.getAttribute("href") || a.getAttribute("xlink:href") || "").trim();
    if (!aEditar() && e.button !== 2 && /^https?:\/\//i.test(url)) mandar({ tipo: "ligacao", url });
  }
  window.addEventListener("click", noLink, true);
  window.addEventListener("auxclick", noLink, true);
  window.addEventListener("submit", (e) => e.preventDefault(), true);
  for (const ev of ["dragover", "drop"]) {
    window.addEventListener(ev, (e) => {
      if (Array.from(e.dataTransfer?.types || []).includes("Files")) e.preventDefault();
    }, true);
  }
  // O menu do WebView2 (Voltar, Atualizar, Imprimir) só serve para copiar e colar.
  window.addEventListener("contextmenu", (e) => {
    if (!aEditar() && !String(getSelection() || "") && !e.target.closest?.("textarea, input")) e.preventDefault();
  }, true);

  // A app grava logo o que faltar.
  window.addEventListener("blur", () => mandar({ tipo: "saiu" }));
})();
