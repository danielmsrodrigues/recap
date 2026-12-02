// O HTML dentro dos apontamentos. Corre entre a ponte e o `Web/notes.js` (que não se altera), pelas extensões do marked e do
// Turndown. `scripts/partilhados.mjs` copia-o para `public/web/html.js`.
//
// Nenhum HTML escrito nos apontamentos chega em bruto a quem o lê: um `<title>` no meio de uma frase, por fechar, levava o
// resto do documento com ele, e a gravação seguinte escrevia isso no disco. Aqui cada etiqueta é uma peça do Markdown:
//
// - as de uma lista curta, e só aos pares, desenham-se (com os atributos que se conhecem) e guardam como estavam escritas;
// - os comentários ficam escondidos, com o texto deles guardado;
// - tudo o resto é texto: lê-se `<title>`, não se edita por dentro, e volta ao ficheiro igual.
//
// O que não se mexe nem passa por aqui ao gravar (ver `blocos.js`); isto é para os blocos que se mudam.
(function () {
  "use strict";

  const INLINE = new Set(["a", "abbr", "b", "cite", "del", "em", "i", "ins", "kbd", "mark", "q", "s", "samp", "small", "span", "strong", "sub", "sup", "u", "var"]);
  const BLOCOS = new Set(["details", "div", "p"]);
  /** Os que o Markdown leva inteiros até ao fecho, com o que tiverem dentro. */
  const CRUS = /^ {0,3}<(script|style|pre|textarea)(?=[\s>])[^>]*>[\s\S]*?<\/\1\s*>[ \t]*(?:\n+|$)/i;
  const ATRIBUTOS = { align: /^(?:left|right|center|justify)$/i, title: /./, lang: /^[\w-]+$/, dir: /^(?:ltr|rtl|auto)$/i, open: /^/, alt: /^/, width: /^\d+%?$/, height: /^\d+%?$/ };

  // Sinais que não aparecem em texto nenhum (uso privado do Unicode).
  /** Entre duas mudanças de linha de algo que se guarda como está: o `notes.js` junta as linhas em branco seguidas. */
  const LINHA = "\u{10FF25}";
  /** À volta do `<summary>`, para o `<details>` saber onde ele acaba. */
  const RESUMO = "\u{10FF26}";
  /** A seguir a HTML no meio de uma linha: o Turndown toma o texto seguinte por um princípio de linha e punha `\\` num `-`. */
  const SEGUE = "\u{10FF27}";
  /** Sem largura: o que está vazio, ou começa por um espaço, não se arruma nem desaparece ao voltar a Markdown. */
  const NADA = "\u200B";

  /** Os sinais de que aqui se precisa. Se alguém os escrever mesmo, não se adivinha o que são: não se grava, e diz-se. */
  const RESERVADOS = /[\u{10FF24}-\u{10FF2D}]/u;
  const MARCAS = "a página devolveu o texto com marcas internas do Recap, e assim não se grava. O que escreveste continua à vista.";

  const VALOR = `"[^"]*"|'[^']*'|[^\\s"'=<>\`]+`;
  const ETIQUETA = `<\\/?[a-zA-Z][\\w:-]*(?:\\s+[a-zA-Z_:][\\w.:-]*(?:\\s*=\\s*(?:${VALOR}))?)*\\s*\\/?>`;
  const texto = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const atributo = (s) => texto(s).replace(/"/g, "&quot;");

  // MARK: Markdown → HTML

  function lerEtiqueta(cru) {
    const m = /^<(\/?)([a-zA-Z][\w:-]*)([\s\S]*?)\/?>$/.exec(cru);
    if (!m) return null;
    const atributos = new Map();
    for (const a of m[3].matchAll(new RegExp(`([a-zA-Z_:][\\w.:-]*)(?:\\s*=\\s*(${VALOR}))?`, "g"))) {
      const nome = a[1].toLowerCase();
      if (!atributos.has(nome)) atributos.set(nome, (a[2] || "").replace(/^(["'])([\s\S]*)\1$/, "$2"));
    }
    return { fecha: m[1] === "/", nome: m[2].toLowerCase(), atributos };
  }

  /** Os atributos que se deixam passar, ou `null` se sem um deles o elemento já não é o que se escreveu. */
  function atributosDe({ nome, atributos }) {
    const ficam = [];
    for (const [a, v] of atributos) if (Object.hasOwn(ATRIBUTOS, a) && ATRIBUTOS[a].test(v)) ficam.push([a, v]);
    if (nome === "a") {
      const href = atributos.get("href") || "";
      if (!/^https?:\/\/[^\s]+$/i.test(href)) return null;
      ficam.push(["href", href]);
    } else if (nome === "img") {
      const src = atributos.get("src") || "";
      // Só as da aula: uma imagem de fora dizia a alguém quem está a ler.
      if (!src || src.includes("&") || /^(?:[a-z][a-z0-9+.-]*:|[\\/])/i.test(src)) return null;
      ficam.push(["src", encodeURI(decodificar(src))]);
    }
    // As entidades do valor ficam como vinham; as aspas e as etiquetas, não.
    return ficam.map(([a, v]) => ` ${a}="${v.replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;")}"`).join("");
  }
  function decodificar(s) {
    try {
      return decodeURIComponent(s);
    } catch (e) {
      return s;
    }
  }

  // `code`, para o `notes.js` não procurar lá momentos (`[12:34]`).
  const comoTexto = (cru) => `<code class="html-cru" contenteditable="false" data-cru="${atributo(cru)}">${texto(cru)}</code>`;
  const escondido = (cru) => `<span class="html-cru oculto" contenteditable="false" data-cru="${atributo(cru)}">${NADA}</span>`;

  /** Junta cada etiqueta que abre à que a fecha, na mesma lista de peças. As que ficam sozinhas são texto. */
  function emparelhar(pecas) {
    const abertas = [];
    pecas.forEach((t, i) => {
      if (t.type !== "html" || t.bloco || t.cru !== undefined) return;
      const e = lerEtiqueta(t.raw);
      if (!e || !INLINE.has(e.nome)) return;
      if (!e.fecha) {
        const ficam = atributosDe(e);
        if (ficam !== null) abertas.push({ t, i, nome: e.nome, ficam });
        return;
      }
      const j = abertas.findLastIndex((a) => a.nome === e.nome);
      if (j < 0) return;
      const { t: abre, i: desde, ficam } = abertas[j];
      abertas.length = j;
      const dentro = pecas.slice(desde + 1, i);
      const espaco = !dentro.length || /^\s/.test(dentro[0].raw) || /\s$/.test(dentro.at(-1).raw);
      const z = espaco ? NADA : "";
      abre.desenho = `<${e.nome}${ficam} data-abre="${atributo(abre.raw)}" data-fecha="${atributo(t.raw)}">${z}`;
      t.desenho = `${z}</${e.nome}>`;
    });
  }

  function percorrer(pecas) {
    emparelhar(pecas);
    for (const t of pecas) {
      if (t.tokens) percorrer(t.tokens);
      if (t.resumo) percorrer(t.resumo.tokens);
      if (t.type === "list") t.items.forEach((x) => percorrer(x.tokens));
      if (t.type === "table") [t.header, ...t.rows].flat().forEach((c) => percorrer(c.tokens));
    }
    return pecas;
  }

  /** Onde acaba o bloco que começa em `fonte` (a seguir ao fecho dele), ou -1 se não fecha. O código não conta. */
  function fimDoBloco(fonte, nome) {
    const semCodigo = fonte.replace(/(`{3,}|~{3,})[\s\S]*?(?:\1|$)|`[^`\n]*`/g, (c) => c.replace(/[^\n]/g, " "));
    let abertos = 0;
    for (const m of semCodigo.matchAll(new RegExp(`<(/?)${nome}(?=[\\s>])[^>]*>`, "gi"))) {
      abertos += m[1] ? -1 : 1;
      if (abertos === 0) return m.index + m[0].length;
    }
    return -1;
  }

  /** Blocos uns dentro dos outros: daqui para baixo são texto, para uns apontamentos estragados não pararem a página. */
  const MAIS_FUNDO = 20;
  let fundo = 0;

  const ate = (t, re) => re.exec(t)[0];

  /** `<details>`, `<div>` e `<p>` com o que têm dentro, que é Markdown; ou nada, e a etiqueta lê-se como texto. */
  function lerBloco(fonte, lexer) {
    const abertura = new RegExp(`^ {0,3}(${ETIQUETA})`).exec(fonte);
    const e = abertura && lerEtiqueta(abertura[1]);
    if (!e || e.fecha || !BLOCOS.has(e.nome) || fundo >= MAIS_FUNDO) return undefined;
    const fim = fimDoBloco(fonte, e.nome);
    const resto = fim < 0 ? null : /^[ \t]*(?:\n+|$)/.exec(fonte.slice(fim));
    if (!resto) return undefined;
    const inteiro = fonte.slice(0, fim);
    const fecha = /<\/[^<]*$/.exec(inteiro)[0];
    let dentro = inteiro.slice(abertura[0].length, inteiro.length - fecha.length);
    const t = { type: "html", block: true, raw: inteiro + resto[0], text: inteiro, bloco: e, abre: abertura[1], fecha, antes: ate(dentro, /^\s*/) };
    dentro = dentro.slice(t.antes.length);
    const resumo = e.nome === "details" && new RegExp(`^(<summary(?=[\\s>])[^>]*>)([\\s\\S]*?)(</summary\\s*>)(\\s*)`, "i").exec(dentro);
    if (resumo) {
      t.resumo = { abre: resumo[1], fecha: resumo[3], tokens: lexer.inlineTokens(resumo[2]) };
      t.meio = resumo[4];
      dentro = dentro.slice(resumo[0].length);
    }
    t.depois = ate(dentro, /\s*$/);
    const { top } = lexer.state;
    lexer.state.top = true;
    fundo++;
    t.tokens = lexer.blockTokens(dentro.slice(0, dentro.length - t.depois.length), []);
    fundo--;
    lexer.state.top = top;
    return t;
  }

  function desenharBloco(t, parser) {
    const { nome } = t.bloco;
    const r = t.resumo;
    const cabeca = r ? `<summary data-abre="${atributo(r.abre)}" data-fecha="${atributo(r.fecha)}">${parser.parseInline(r.tokens) || NADA}</summary>` : "";
    const guardado = `data-abre="${atributo(t.abre)}" data-fecha="${atributo(t.fecha)}" data-espacos="${atributo(JSON.stringify([t.antes, t.meio || "", t.depois]))}"`;
    // Um <p> não pode ter parágrafos dentro.
    const elemento = nome === "p" ? "div" : nome;
    return `<${elemento}${atributosDe(t.bloco)} ${guardado}>${cabeca}${parser.parse(t.tokens)}</${elemento}>\n`;
  }

  const extensao = {
    tokenizer: {
      html(fonte) {
        const comentario = /^ {0,3}<!--[\s\S]*?-->/.exec(fonte);
        if (comentario) {
          const resto = /^[ \t]*(?:\n+|$)/.exec(fonte.slice(comentario[0].length));
          // Com texto a seguir, na mesma linha, é uma peça do parágrafo; a não ser que tenha linhas em branco, que o partiam.
          if (!resto && !/\n[ \t]*\n/.test(comentario[0])) return undefined;
          return { type: "html", block: true, raw: comentario[0] + (resto ? resto[0] : ""), text: comentario[0], cru: comentario[0].trim(), oculto: true };
        }
        const cru = CRUS.exec(fonte);
        if (cru) return { type: "html", block: true, raw: cru[0], text: cru[0], cru: cru[0].trim() };
        const risco = /^ {0,3}(<hr\s*\/?>)[ \t]*(?:\n+|$)/i.exec(fonte);
        if (risco) return { type: "html", block: true, raw: risco[0], text: risco[0], cru: risco[1], risco: true };
        return lerBloco(fonte, this.lexer);
      },
      // O do marked, depois de um `<script>` ou de um `<kbd>`, deixava passar o texto seguinte sem o escapar.
      tag(fonte) {
        const m = this.rules.inline.tag.exec(fonte);
        return m ? { type: "html", block: false, raw: m[0], text: m[0] } : undefined;
      },
    },
    renderer: {
      html(t) {
        if (t.desenho) return t.desenho;
        if (t.bloco) return desenharBloco(t, this.parser);
        if (t.risco) return `<hr data-cru="${atributo(t.cru)}">`;
        if (t.cru !== undefined) return t.oculto ? `<div class="html-cru oculto" contenteditable="false" data-cru="${atributo(t.cru)}">${NADA}</div>` : `<pre class="html-cru" contenteditable="false" data-cru="${atributo(t.cru)}">${texto(t.cru)}</pre>`;
        if (/^<!--[\s\S]*-->$/.test(t.raw)) return escondido(t.raw);
        const e = lerEtiqueta(t.raw);
        if (e && !e.fecha && e.nome === "br") return `<br data-cru="${atributo(t.raw)}">`;
        const daAula = e && !e.fecha && e.nome === "img" ? atributosDe(e) : null;
        return daAula === null ? comoTexto(t.raw) : `<img${daAula} data-cru="${atributo(t.raw)}">`;
      },
      text(t) {
        // Um `\\$` não é o princípio de uma fórmula, nem agora nem depois de gravar.
        return t.type === "escape" && t.raw === "\\$" ? '<span data-cru="\\$">$</span>' : marked.Renderer.prototype.text.call(this, t);
      },
      image(t) {
        const html = marked.Renderer.prototype.image.call(this, t);
        // Pela referência (`![a][b]`) não se guarda: a definição dela não volta ao ficheiro.
        return /\]\(/.test(t.raw) ? html.replace(/^<img /, () => `<img data-cru="${atributo(t.raw)}" `) : html;
      },
    },
    hooks: { processAllTokens: percorrer },
  };

  // MARK: HTML → Markdown

  const guardar = (s) => s.replace(/\n(?=[ \t]*\n)/g, "\n" + LINHA);
  const temCru = (no) => no.hasAttribute("data-cru");
  const eBloco = (no) => ["DIV", "PRE", "DETAILS", "HR"].includes(no.nodeName);
  /** O link diz o seu próprio endereço (o marked codifica alguns caracteres só no `href`). */
  const eOEndereco = (no) => [no.textContent, encodeURI(no.textContent).replace(/%25/g, "%")].includes(no.getAttribute("href"));
  const numaCelula = (no) => no.closest("td, th");

  /** Pela ordem em que se tentam, à frente das do `notes.js`. */
  const REGRAS = [
    {
      // O que se guardou tal e qual: comentários, etiquetas em texto, `<br>` e imagens.
      filter: temCru,
      replacement(_, no) {
        const cru = guardar(no.getAttribute("data-cru"));
        return eBloco(no) ? `\n\n${cru}\n\n` : cru + SEGUE;
      },
    },
    {
      filter: (no) => no.hasAttribute("data-abre"),
      replacement(conteudo, no) {
        const [abre, fecha] = [no.getAttribute("data-abre"), no.getAttribute("data-fecha")];
        if (no.nodeName === "SUMMARY") return RESUMO + abre + SEGUE + conteudo.trim().replaceAll(NADA, "") + fecha + RESUMO;
        if (!no.hasAttribute("data-espacos")) return abre + SEGUE + conteudo.replaceAll(NADA, "") + fecha + SEGUE;
        const [antes, meio, depois] = JSON.parse(no.getAttribute("data-espacos")).map(guardar);
        const partes = conteudo.split(RESUMO);
        const cabeca = partes.length === 3 ? partes[1] + meio : "";
        const resto = (partes.length === 3 ? partes[0] + partes[2] : conteudo).replace(/^\n+|\n+$/g, "");
        return `\n\n${abre}${antes}${cabeca}${resto}${depois}${fecha}\n\n`;
      },
    },
    {
      // Uma fórmula em destaque no meio de um parágrafo continua lá: a do `notes.js` partia-o em três.
      filter: (no) => no.nodeName === "SPAN" && no.classList.contains("math") && no.dataset.display === "1" && no.parentNode.nodeName === "P" && no.parentNode.textContent.trim() !== no.textContent.trim(),
      replacement: (_, no) => "$$" + no.dataset.tex + "$$" + SEGUE,
    },
    {
      // A do `notes.js` recuava sempre três espaços, e a lista de pontos só tem dois: o HTML de dentro ganhava um por gravação.
      filter: (no) => no.nodeName === "LI",
      replacement(conteudo, no, opcoes) {
        const lista = no.parentNode;
        const numero = Number(lista.getAttribute("start") || 1) + Array.prototype.indexOf.call(lista.children, no);
        const marca = lista.nodeName === "OL" ? `${numero}. ` : `${opcoes.bulletListMarker} `;
        const dentro = conteudo.replace(/^\n+|\n+$/g, "").replace(new RegExp(`\\n(?!\\n|${LINHA})`, "gu"), "\n" + " ".repeat(marca.length));
        const folgada = Array.from(lista.children).some((x) => Array.from(x.children).some((y) => y.nodeName === "P"));
        return marca + dentro + (no.nextSibling ? (folgada ? "\n\n" : "\n") : "");
      },
    },
    {
      // Um endereço escrito sem mais nada fica assim.
      filter: (no) => no.nodeName === "A" && !no.classList.contains("ts") && eOEndereco(no) && sozinho(no.textContent) && !/^[^\s.,;:!?)]/.test(no.nextSibling?.textContent || ""),
      replacement: (_, no) => no.textContent + SEGUE,
    },
    // Uma linha nova numa célula: em Markdown, uma linha de tabela não se parte.
    { filter: (no) => no.nodeName === "BR" && numaCelula(no), replacement: () => "<br>" },
    {
      filter: (no) => ["DIV", "P"].includes(no.nodeName) && numaCelula(no),
      replacement: (conteudo, no) => (no.previousSibling ? "<br>" : "") + conteudo.trim(),
    },
    {
      // Uma imagem posta no editor: um espaço ou um parêntese no nome partia o link.
      filter: (no) => no.nodeName === "IMG" && /[\s()<>]/.test(no.dataset.src || no.getAttribute("src") || ""),
      replacement(_, no) {
        const src = (no.dataset.src || no.getAttribute("src")).replace(/[\s()<>%]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase().padStart(2, "0"));
        return `![${no.getAttribute("alt") || ""}](${src})`;
      },
    },
  ];

  /** O endereço com que o texto começa, se o marked fizer dele um link, ou "". */
  function enderecoEm(t) {
    const [p] = marked.lexer(t.replaceAll("\n", " "));
    const primeira = p && p.tokens && p.tokens[0];
    return primeira && primeira.type === "link" && t.startsWith(primeira.raw) && primeira.raw === primeira.text ? primeira.raw : "";
  }
  const sozinho = (t) => /^https?:\/\/\S+$/.test(t) && enderecoEm(t) === t;

  /** Um `[` de texto que, sem mais nada, era um link ou uma caixa de escolha. */
  const ERA_LINK = /\[(?=[^[\]]*\](?:\((?:<[^>\n]*>|[^\s()]*)(?:\s+["'(][^\n]*)?\)|\[|:))|^\[(?=[ xX]\]\s)|\[(?=[^[\]]*\]\($)/g;

  /**
   * O que se escreveu como texto não passa a HTML, a link nem a fórmula quando se voltar a abrir. O Turndown escrevia `a[i]`
   * como `a\[i\]`, e para o `notes.js` isso é uma fórmula: aqui os parênteses retos só se trocam (por `&#91;`) onde fazem falta,
   * e a barra antes de um parêntese é `&#92;`. Um endereço fica inteiro: um `\_` lá dentro era outro endereço.
   */
  function escaparTexto(original, t) {
    let saida = "";
    for (let onde = t.search(/https?:\/\//); onde >= 0; onde = t.search(/https?:\/\//)) {
      const url = enderecoEm(t.slice(onde)) || t.slice(onde, onde + 8);
      saida += escaparPalavras(original, t.slice(0, onde)) + url;
      t = t.slice(onde + url.length);
      // O resto já não é um princípio de linha.
      if (t) return saida + SEGUE + escaparTexto(original, t);
    }
    return saida + escaparPalavras(original, t);
  }

  function escaparPalavras(original, t) {
    const [ABRE, FECHA, ABRE_FORTE, BARRA] = ["\u{10FF28}", "\u{10FF29}", "\u{10FF2A}", "\u{10FF2B}"];
    const marcado = t
      .replace(ERA_LINK, ABRE_FORTE).replace(/\\(?=[()[\]]|\u{10FF2A})/gu, BARRA)
      .replaceAll("[", ABRE).replaceAll("]", FECHA);
    return original(marcado)
      .replace(/<(?=\/?[a-zA-Z][^<>]*>|!|\?)/g, "\\<").replace(/&(?=#?\w+;)/g, "\\&")
      .replaceAll(ABRE, "[").replaceAll(FECHA, "]").replaceAll(ABRE_FORTE, "&#91;").replaceAll(BARRA, "&#92;");
  }

  /** A das tabelas não escapa os `|` do texto, e a linha ficava com colunas a mais. Os das fórmulas não contam. */
  function celula(servico) {
    const original = servico.rules.array.find((r) => Array.isArray(r.filter) && r.filter.includes("td"));
    const escapar = (c) => c.replace(/(\$[^$]*\$)|\\?\|/g, (_, formula) => formula || "\\|");
    return { filter: original.filter, replacement: (conteudo, no, opcoes) => original.replacement(escapar(conteudo), no, opcoes) };
  }

  function conversorDoWindows(Original) {
    return function (opcoes) {
      const vazio = (_, no) => {
        const regra = no.hasAttribute("data-abre") && REGRAS[1];
        return regra ? regra.replacement("", no) : no.isBlock ? "\n\n" : "";
      };
      const s = new Original({ ...opcoes, blankReplacement: vazio });
      const { escape, turndown } = s;
      s.escape = (t) => escaparTexto((x) => escape.call(s, x), t);
      let postas = false;
      s.turndown = (html) => {
        if (!postas) [...REGRAS, celula(s)].reverse().forEach((r, i) => s.addRule("windows-" + i, r));
        postas = true;
        return turndown.call(s, html);
      };
      servico = s;
      return s;
    };
  }

  let servico = null;
  const depois = (md) => md.replace(new RegExp(`${SEGUE}+(?:\\\\(?=[-+=#>~]))?`, "gu"), "").replaceAll(LINHA, "").replaceAll(RESUMO, "");

  /** Um bocado da página em Markdown, com o conversor do `notes.js` (que ele só faz quando precisa) e as regras daqui. */
  function paraMarkdown(html) {
    if (!servico) obterMarkdown();
    return depois(servico.turndown(html));
  }

  document.addEventListener("DOMContentLoaded", () => {
    marked.use(extensao);
    window.TurndownService = conversorDoWindows(window.TurndownService);
  }, { once: true });

  Object.defineProperty(window, "htmlDasNotas", { value: Object.freeze({ ETIQUETA, RESERVADOS, MARCAS, texto, depois, paraMarkdown }) });
})();
