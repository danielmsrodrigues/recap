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
        if (nome === "perguntar" && typeof valor === "string") valor = htmlDasNotas.depois(valor);
        mandar({ tipo: "mensagem", nome, valor });
      },
    };
  }
  fixa("webkit", Object.freeze({ messageHandlers: Object.freeze(messageHandlers) }));
  // A mesma página serve os apontamentos e, no painel Estudo, a conversa e os exercícios (ver `conversa.js`). O botão "Perguntar"
  // sobre o que se seleciona é só dos apontamentos. Diz-se sempre: um elemento com este `id` valia por um "sim".
  const conversa = location.search === "?conversa";
  if (conversa) document.documentElement.classList.add("conversa");
  window.podePerguntar = !conversa;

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
      const temPerguntas = () => conversa && !!raiz().querySelector(".pergunta");
      // Uma pergunta nova junta-se à conversa que já lá está.
      const novo = outro !== documento || (emStreaming && !aChegar && !temPerguntas());
      const lugar = novo || emStreaming ? null : guardarLugar();
      // Uma edição é de um documento: outro nunca fica aberto à escrita, sem ninguém que o grave.
      if (outro !== documento && aEditar()) definirEdicao(false);
      if (novo) limpar();
      documento = outro;
      aChegar = emStreaming;
      blocosDasNotas.mostrar(md, emStreaming, endereco(base));
      // Uma conversa abre-se no fim.
      if (novo && temPerguntas()) window.scrollTo(0, document.body.scrollHeight);
      else if (novo && !emStreaming) window.scrollTo(0, 0);
      if (lugar) voltarAoLugar(lugar);
    },
    /**
     * `outro`: o documento que se pensa que está aqui. Com outro na página, recusa-se. `porBlocos`: o que não se mexer volta como
     * estava na fonte (ver `blocos.js`).
     */
    editar(ligar, outro) {
      soDe(outro);
      const porBlocos = ligar ? blocosDasNotas.comecar() : true;
      definirEdicao(!!ligar);
      return { porBlocos };
    },
    markdown(outro) {
      soDe(outro);
      return blocosDasNotas.markdown();
    },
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

  function soDe(outro) {
    if (outro != null && outro !== documento) throw new Error("A página já mostra outros apontamentos.");
  }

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

  // MARK: O PDF

  // Só na janela escondida em que o Recap faz o PDF (`src-tauri/src/exportar.rs`): chama isto e vai perguntando pelo estado.
  let estadoDoPDF = "";
  Object.defineProperty(window, "estadoDoPDF", { get: () => estadoDoPDF, configurable: false });
  fixa("prepararPDF", (md, base) => {
    estadoDoPDF = "a preparar";
    preparar(md, base).then(
      () => (estadoDoPDF = "pronto"),
      (e) => (estadoDoPDF = "erro: " + String((e && e.message) || e)),
    );
  });

  async function preparar(md, base) {
    // Tema claro, letra e medidas de folha (`notes.css`), antes de se desenhar: os esquemas escolhem as cores por aqui.
    document.documentElement.classList.add("impressao");
    blocosDasNotas.mostrar(md, false, endereco(base));
    // Num papel não se abre nada. As resoluções dos exercícios ficam escondidas, como no Mac.
    for (const d of raiz().querySelectorAll("details:not(.resolucao)")) d.open = true;
    // Uma janela escondida não desenha: nada daqui pode esperar por um desenho (`decode`, `requestAnimationFrame`).
    const chegou = (img) => img.complete || new Promise((r) => ["load", "error"].forEach((ev) => img.addEventListener(ev, r, { once: true })));
    await Promise.all([...document.images].map(chegou));
    await window.esquemasProntos();
    // Medir a página faz pedir as letras que faltam; com elas pode mudar e pedir outras.
    for (let voltas = 0; voltas < 5; voltas++) {
      void document.body.offsetHeight;
      const faltam = [...(document.fonts || [])].filter((f) => f.status === "loading");
      if (!faltam.length) return;
      await Promise.all(faltam.map((f) => f.loaded.catch(() => undefined)));
    }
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
  window.addEventListener("click", (e) => {
    const b = e.target.closest?.("button[data-apagar]");
    if (b) mandar({ tipo: "apagar", id: b.dataset.apagar });
  });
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
