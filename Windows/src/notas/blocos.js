// Gravar por blocos. Corre depois do `html.js` e antes do `Web/notes.js` (que não se altera); `scripts/partilhados.mjs` copia-o
// para `public/web/blocos.js`.
//
// A página edita-se em HTML, e voltar a Markdown nunca dá os mesmos bytes: muda o estilo, os endereços, as entidades, e o que
// não se previu. Por isso só volta o que se mexeu. Ao mostrar uns apontamentos, partem-se nos blocos do Markdown (parágrafos,
// títulos, listas, tabelas…), cada um com o seu bocado da fonte, e cada um desenha-se sozinho, para se saber que elementos são
// de qual. Ao começar a editar tira-se um retrato de cada elemento; ao gravar, um bloco cujos elementos dão o mesmo Markdown
// que no retrato devolve o seu bocado da fonte, tal e qual. Os outros passam pelo Turndown.
//
// Se não se tiver a certeza de que elementos são de que bloco, não se adivinha: volta o documento todo pelo Turndown e a app
// guarda antes uma cópia do ficheiro (`porBlocos: false`, na resposta a `editar`).
(function () {
  "use strict";

  const html = window.htmlDasNotas;

  // MARK: O que não é Markdown para interpretar

  // Os sinais são caracteres de uso privado (planos 15 e 16): um para cada bocado que se guarda à parte.
  const PRIMEIRO = 0xf0000;
  const SINAIS = /[\u{F0000}-\u{10FFFF}]/gu;
  /** Separa os blocos no texto que se dá a desenhar. */
  const FRONTEIRA = "\u{10FF2C}";
  /** Um `@@` que está escrito nos apontamentos: o `notes.js` usa `@@MATH0@@` no lugar das fórmulas. */
  const ARROBAS = "\u{10FF2D}";
  /** No lugar do que já se reconheceu, com o mesmo tamanho: nenhuma fórmula passa por cima. */
  const OCUPADO = "\uFFFF";

  const NO_INICIO = /(?:^|\n)(?:[ \t]{0,3}>|[ \t]*(?:[-*+]|\d{1,9}[.)])(?=[ \t])|[ \t])*$/;
  const COM_ASPAS = new RegExp(`(?=[^>]*["'])${html.ETIQUETA}`, "y");
  const PEGADOS = {
    vazia: /\n[ \t>]*\n/,
    cerca: /(`{3,}|~{3,})([^\n]*)(?:\n|$)/y,
    acentos: /`+/y,
    cru: /<(script|style|pre|textarea)(?=[\s>])[^>]*>[\s\S]*?<\/\1\s*>/iy,
    instrucao: /<\?[\s\S]*?\?>|<!\[CDATA\[[\s\S]*?\]\]>|<![a-zA-Z][^>]*>/y,
    endereco: /https?:\/\/[^\s<>]+/y,
  };
  const noSitio = (re, s, i) => {
    re.lastIndex = i;
    return re.exec(s);
  };

  /** O fim de `(destino "título")` que começa em `i`, ou -1. */
  function fimDoDestino(s, i) {
    const m = noSitio(/\([ \t\n]*/y, s, i);
    if (!m) return -1;
    i += m[0].length;
    if (s[i] === "<") {
      const d = noSitio(/<(?:\\.|[^<>\n\\])*>/y, s, i);
      if (!d) return -1;
      i += d[0].length;
    } else {
      for (let abertos = 0; i < s.length && !/\s/.test(s[i]); i++) {
        if (s[i] === "\\") i++;
        else if (s[i] === "(") abertos++;
        else if (s[i] === ")" && abertos-- === 0) break;
      }
    }
    const resto = noSitio(/(?:[ \t\n]+(?:"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\((?:\\.|[^()\\])*\)))?[ \t\n]*\)/y, s, i);
    return resto ? i + resto[0].length : -1;
  }

  /** O fim de uma imagem (`![legenda](…)` ou `![legenda][ref]`), com os parênteses da legenda aos pares, ou -1. */
  function fimDaImagem(s, i) {
    let abertos = 0;
    for (let k = i + 1; k < s.length; k++) {
      if (s[k] === "\\") k++;
      else if (s[k] === "\n" && /^\n[ \t>]*\n/.test(s.slice(k, k + 80))) return -1;
      else if (s[k] === "[") abertos++;
      else if (s[k] === "]" && --abertos === 0) {
        const ref = noSitio(/\[[^[\]\n]+\]/y, s, k + 1);
        return s[k + 1] === "(" ? fimDoDestino(s, k + 1) : ref ? k + 1 + ref[0].length : -1;
      }
    }
    return -1;
  }

  function fimDaCerca(s, i, m) {
    const citacao = /(?:^|\n)[ \t]*>[^\n]*$/.test(s.slice(Math.max(0, i - 200), i));
    const fecha = new RegExp(`^[ \\t>]*${m[1][0]}{${m[1].length},}[ \\t]*$`);
    for (let k = i + m[0].length; k < s.length; ) {
      const fim = s.indexOf("\n", k) < 0 ? s.length : s.indexOf("\n", k);
      const linha = s.slice(k, fim);
      if (citacao && !/^[ \t]*>/.test(linha)) return k;
      if (fecha.test(linha)) return fim;
      k = fim + 1;
    }
    return s.length;
  }

  /**
   * O que há num texto que se lê inteiro: código, comentários, etiquetas com aspas, HTML que vai até ao fecho, imagens, destinos
   * de links (`cru`) e, no que sobra, as fórmulas, com as regras do `notes.js`. Tudo de uma passagem, da esquerda para a direita:
   * o que começa primeiro ganha.
   */
  function reconhecer(s) {
    const achados = [];
    const cru = (i, f) => {
      achados.push({ i, f });
      return f;
    };
    let i = 0;
    while (i < s.length) {
      const c = s[i];
      if (c === "\\") {
        i += /[()[\]$]/.test(s[i + 1] || "") ? 1 : 2;
        continue;
      }
      if (!"`~<![]h".includes(c)) {
        i++;
        continue;
      }
      const noInicio = () => NO_INICIO.test(s.slice(s.lastIndexOf("\n", i - 1) < 0 ? 0 : s.lastIndexOf("\n", i - 1), i));
      let f = -1;
      if (c === "`" || c === "~") {
        const cerca = noSitio(PEGADOS.cerca, s, i);
        if (cerca && !(c === "`" && cerca[2].includes("`")) && noInicio()) f = fimDaCerca(s, i, cerca);
        else if (c === "`") {
          const abre = noSitio(PEGADOS.acentos, s, i)[0];
          const resto = s.slice(i + abre.length);
          const limite = PEGADOS.vazia.exec(resto);
          const fecha = new RegExp(`(?<!\`)${abre}(?!\`)`).exec(limite ? resto.slice(0, limite.index) : resto);
          if (!fecha) {
            i += abre.length;
            continue;
          }
          f = i + abre.length + fecha.index + abre.length;
        }
      } else if (c === "<") {
        const comentario = s.startsWith("<!--", i) ? s.indexOf("-->", i + 4) : -1;
        if (comentario >= 0) f = !PEGADOS.vazia.test(s.slice(i, comentario)) || noInicio() ? comentario + 3 : -1;
        else {
          const m = (/^<(?:script|style|pre|textarea)/i.test(s.slice(i, i + 10)) && noInicio() && noSitio(PEGADOS.cru, s, i)) || noSitio(COM_ASPAS, s, i) || noSitio(PEGADOS.instrucao, s, i);
          if (m) f = i + m[0].length;
        }
      } else if (c === "!") f = s[i + 1] === "[" ? fimDaImagem(s, i) : -1;
      else if (c === "]") {
        const fim = s[i + 1] === "(" ? fimDoDestino(s, i + 1) : -1;
        if (fim >= 0) cru(i + 1, (f = fim));
        i = fim >= 0 ? f : i + 1;
        continue;
      } else if (c === "h") {
        const m = noSitio(PEGADOS.endereco, s, i);
        if (m && /\$|\\[()[\]]/.test(m[0])) f = i + m[0].length;
      }
      i = f > i ? cru(i, f) : i + 1;
    }

    let resto = "";
    let k = 0;
    for (const a of achados) {
      resto += s.slice(k, a.i) + OCUPADO.repeat(a.f - a.i);
      k = a.f;
    }
    resto += s.slice(k);
    const formulas = [
      [/\$\$([^\uFFFF]+?)\$\$/g, true], [/(?<!\\)\\\[([^\uFFFF]+?)\\\]/g, true], [/(?<!\\)\\\(([^\uFFFF]+?)\\\)/g, false],
      [/(?<=^|[^\\$])\$(?=\S)((?:\\\$|[^$\n\uFFFF])+?)\$(?!\d)/g, false],
    ];
    for (const [re, bloco] of formulas) {
      resto = resto.replace(re, (m, tex, onde) => {
        // O `notes.js` parte o texto por estes sinais antes de procurar fórmulas: para ele isto também não é uma.
        if (/`|~~~|@@/.test(tex)) return m;
        achados.push({ i: onde, f: onde + m.length, tex, bloco });
        return OCUPADO.repeat(m.length);
      });
    }
    return achados.sort((a, b) => a.i - b.i);
  }

  /** Bocados de texto trocados por um só carácter, que depois voltam ao lugar. */
  class Guarda {
    constructor() {
      this.lista = [];
      this.sinais = new Map();
    }
    por(texto) {
      let sinal = this.sinais.get(texto);
      if (!sinal) {
        sinal = String.fromCodePoint(PRIMEIRO + this.lista.length);
        this.lista.push(texto);
        this.sinais.set(texto, sinal);
      }
      return sinal;
    }
    tirar(texto) {
      return texto.replace(SINAIS, (c) => this.lista[c.codePointAt(0) - PRIMEIRO] ?? c);
    }
  }

  // MARK: Partir a fonte

  const VAZIAS = new Set(["space", "def"]);

  /**
   * Os blocos de topo da fonte, com o sítio de cada um (sem as mudanças de linha à volta). O que está entre eles (linhas em
   * branco e definições de links) fica de fora: `fonte.slice(fim de um, inicio do seguinte)`. `certo`: os bocados, juntos, são
   * mesmo a fonte.
   */
  function partir(fonte) {
    const linhas = fonte.replace(/\r\n|\r/g, "\n");
    // De uma posição em `linhas` para a posição na fonte, que tem mais um carácter em cada CRLF.
    const crlf = [];
    if (linhas.length !== fonte.length) for (const m of fonte.matchAll(/\r\n/g)) crlf.push(m.index - crlf.length);
    let visto = 0;
    const naFonte = (pos) => {
      while (visto < crlf.length && crlf[visto] < pos) visto++;
      return pos + visto;
    };

    const guarda = new Guarda();
    let texto = "";
    let k = 0;
    for (const a of reconhecer(linhas).filter((x) => x.tex !== undefined)) {
      texto += linhas.slice(k, a.i).replace(SINAIS, (c) => guarda.por(c)) + guarda.por(linhas.slice(a.i, a.f));
      k = a.f;
    }
    texto += linhas.slice(k).replace(SINAIS, (c) => guarda.por(c));

    // Sem opções: com elas o marked punha as suas no lugar das que o `html.js` lhe deu.
    const pecas = marked.lexer(texto);
    const blocos = [];
    let pos = 0;
    let definicoes = 0;
    let onde = 0;
    let certo = true;
    for (const t of pecas) {
      // O marked avança pelo tamanho do `raw`, mas numa citação com linhas soltas o que lá põe não é bem o que leu.
      const lido = texto.slice(onde, (onde += t.raw.length));
      certo &&= lido === t.raw || (t.type === "blockquote" && lido.length === t.raw.length);
      const cru = guarda.tirar(lido);
      if (t.type === "def") definicoes++;
      if (!VAZIAS.has(t.type)) {
        const antes = /^(?:[ \t]*\n)*/.exec(cru)[0].length;
        const depois = /(?:\n[ \t]*)*$/.exec(cru)[0].length;
        if (antes + depois < cru.length) {
          const [i, f] = [pos + antes, pos + cru.length - depois];
          blocos.push({ inicio: naFonte(i), fim: naFonte(f), texto: linhas.slice(i, f), tipo: t.type, cru: t.type === "code" || t.cru !== undefined });
        }
      }
      pos += cru.length;
    }
    return { blocos, definicoes, certo: certo && onde === texto.length };
  }

  // MARK: Desenhar

  let guardados = new Guarda();
  /** Quantos elementos de topo deu cada bocado entre fronteiras, da última vez que se desenhou. */
  let contados = [];

  /** Um bloco da fonte como se dá ao `notes.js`: só lá ficam as fórmulas que são mesmo fórmulas; o resto vai guardado. */
  function preparar(texto, inteiro) {
    const guardar = (t) => guardados.por(t.replaceAll("@@", ARROBAS));
    if (inteiro) return guardar(texto);
    const solto = (t) => t.replace(/[\u{F0000}-\u{10FFFF}]|\$|`|~~~|@@|\\(?=[()[\]])/gu, guardar);
    let saida = "";
    let k = 0;
    for (const a of reconhecer(texto)) {
      saida += solto(texto.slice(k, a.i));
      if (a.tex === undefined) saida += guardar(texto.slice(a.i, a.f));
      // Sem depender do que está à volta, como o `$…$` dependia.
      else saida += a.bloco ? `$$${a.tex}$$` : `\\(${a.tex}\\)`;
      k = a.f;
    }
    return saida + solto(texto.slice(k));
  }

  function contarElementos(pecas) {
    const grupos = [0];
    let anterior = "";
    for (const t of pecas) {
      if (t.type === "fronteira") grupos.push(0);
      else if (!VAZIAS.has(t.type) && !(t.type === "text" && anterior === "text")) grupos[grupos.length - 1]++;
      anterior = t.type;
    }
    contados = grupos;
    return pecas;
  }

  let repetidas = 0;
  document.addEventListener("DOMContentLoaded", () => {
    marked.use({
      extensions: [{
        name: "fronteira",
        level: "block",
        start: (s) => s.indexOf(FRONTEIRA),
        tokenizer: (s) => (s.startsWith(FRONTEIRA) ? { type: "fronteira", raw: /^.\n*/u.exec(s)[0] } : undefined),
        renderer: () => "",
      }],
      tokenizer: {
        // O marked deita fora uma definição de link repetida (vale a primeira), e faltava um bocado à fonte.
        def(fonte) {
          const t = marked.Tokenizer.prototype.def.call(this, fonte);
          if (t && this.lexer.tokens.links[t.tag]) t.tag += ` repetida ${++repetidas}`;
          return t;
        },
      },
      hooks: {
        preprocess: (s) => guardados.tirar(s),
        processAllTokens: contarElementos,
        postprocess: (s) => s.replaceAll(ARROBAS, "&#64;&#64;"),
      },
    });
  }, { once: true });

  let atual = { fonte: "", blocos: [], certo: true };
  /** Cada elemento de topo como estava ao começar a editar, pela ordem; `null` sem se ter editado desde que se desenhou. */
  let retratos = null;
  /** A página toda nessa altura: um sinal que lá esteja, e não na fonte, é um engano daqui. */
  let aoComecar = "";
  const raiz = () => document.getElementById("conteudo");

  function mostrar(md, emStreaming, base) {
    const { blocos, certo } = partir(md);
    guardados = new Guarda();
    // Tudo o que está entre os blocos e não é branco são definições de links: vão à frente, que é onde nada as apanha.
    const entre = [...intervalos(md, blocos)].map((x) => x.replace(/\r\n|\r/g, "\n").trim()).filter(Boolean);
    const partes = [entre.length ? guardados.por(entre.join("\n\n")) : "", ...blocos.map((b) => preparar(b.texto, b.cru))];
    atual = { fonte: md, blocos, certo };
    retratos = null;
    renderMarkdown(partes.join(`\n\n${FRONTEIRA}\n\n`), emStreaming, base);
    atual.contados = contados;
  }

  function* intervalos(fonte, blocos) {
    let k = 0;
    for (const b of blocos) {
      yield fonte.slice(k, b.inicio);
      k = b.fim;
    }
    yield fonte.slice(k);
  }

  // MARK: Voltar a juntar

  const ETIQUETAS = { heading: /^H\d$/, paragraph: /^P$/, list: /^[UO]L$/, table: /^TABLE$/, code: /^(?:PRE|DIV)$/, blockquote: /^(?:BLOCKQUOTE|DETAILS)$/, hr: /^HR$/ };

  /** De que bloco é cada elemento de topo, ou `null` se não bater tudo certo. */
  function emparelhar() {
    const { blocos, certo, contados: grupos } = atual;
    const elementos = Array.from(raiz().children);
    if (!certo || grupos.length !== blocos.length + 1 || grupos[0] !== 0) return null;
    if (grupos.reduce((a, b) => a + b, 0) !== elementos.length || grupos.slice(1).includes(0)) return null;
    if (Array.from(raiz().childNodes).some((n) => n.nodeType === 3 && n.nodeValue.trim())) return null;
    const pares = [];
    blocos.forEach((b, n) => {
      for (let k = 0; k < grupos[n + 1]; k++) pares.push({ n, k });
    });
    // Só o primeiro de cada bloco: as alíneas que o `notes.js` separa são parágrafos, venham de onde vierem.
    const bate = ({ n, k }, i) => k > 0 || !ETIQUETAS[blocos[n].tipo] || ETIQUETAS[blocos[n].tipo].test(elementos[i].tagName);
    return pares.every(bate) ? pares.map((x, i) => ({ ...x, el: elementos[i] })) : null;
  }

  /** Antes de se poder escrever. Com uma edição já começada sobre o mesmo desenho, o retrato é o dela. */
  function comecar() {
    if (retratos) return retratos.length > 0 || !atual.blocos.length;
    const pares = emparelhar();
    retratos = [];
    aoComecar = raiz().innerHTML;
    if (!pares) {
      atual.certo = false;
      return false;
    }
    for (const { n, k, el } of pares) {
      (retratos[n] ??= [])[k] = { html: el.outerHTML, md: html.paraMarkdown(el.outerHTML) };
      el.setAttribute("data-b", n);
      el.setAttribute("data-k", k);
    }
    return true;
  }

  function igualAoRetrato(el, n, k) {
    const r = retratos[n] && retratos[n][k];
    if (!r || el.nodeType !== 1 || el.getAttribute("data-b") !== String(n) || el.getAttribute("data-k") !== String(k)) return false;
    const copia = el.cloneNode(true);
    copia.removeAttribute("data-b");
    copia.removeAttribute("data-k");
    // O desenho de um esquema, uma caixa aberta ou um realce mudam o HTML e não o que está escrito.
    return copia.outerHTML === r.html || html.paraMarkdown(copia.outerHTML) === r.md;
  }

  /** O que está na página, por ordem: blocos inteiros por mexer, e os bocados mexidos (os que se seguem vão juntos). */
  function ler() {
    const nos = Array.from(raiz().childNodes).filter((n) => n.nodeType === 1 || (n.nodeType === 3 && n.nodeValue.trim()));
    const pedacos = [];
    for (let i = 0; i < nos.length; ) {
      const b = nos[i].nodeType === 1 && nos[i].hasAttribute("data-b") ? Number(nos[i].getAttribute("data-b")) : null;
      const quantos = b !== null && retratos[b] ? retratos[b].length : 0;
      if (quantos && retratos[b].every((_, k) => nos[i + k] && igualAoRetrato(nos[i + k], b, k))) {
        pedacos.push({ de: b, ate: b, intacto: true });
        i += quantos;
        continue;
      }
      let ultimo = pedacos.at(-1);
      if (!ultimo || ultimo.intacto) pedacos.push((ultimo = { de: null, ate: null, intacto: false, html: "" }));
      ultimo.html += nos[i].nodeType === 1 ? nos[i].outerHTML : html.texto(nos[i].nodeValue);
      if (b !== null && (ultimo.ate === null || b >= ultimo.ate)) {
        ultimo.de ??= b;
        ultimo.ate = b;
      }
      i++;
    }
    return pedacos;
  }

  const conta = (t) => {
    const { blocos, definicoes } = partir(t);
    return { blocos: blocos.length, definicoes, tipos: blocos.map((b) => b.tipo) };
  };

  /** O que se põe entre dois pedaços, quando um deles é novo ou não estavam seguidos: `preferido`, se não os colar um ao outro. */
  function emendar(antes, preferido, depois, fim) {
    const [a, b] = [conta(antes), conta(depois)];
    const separa = (meio) => {
      const c = conta(antes + meio + depois);
      return c.blocos === a.blocos + b.blocos && c.definicoes === a.definicoes + b.definicoes + conta(meio).definicoes;
    };
    if (preferido && separa(preferido)) return preferido;
    const dentro = preferido.trim();
    const largo = dentro ? fim + fim + dentro + fim + fim : fim + fim;
    // Duas listas seguidas são uma lista, e não faz mal. Outra coisa (código a seguir a uma lista) mudava de sentido.
    const listas = a.tipos.at(-1) === "list" && b.tipos[0] === "list";
    return listas || separa(largo) ? largo : `${largo}<!-- -->${fim}${fim}`;
  }

  function juntar() {
    const { fonte, blocos } = atual;
    const entre = [...intervalos(fonte, blocos)];
    const fim = (fonte.match(/\r\n/g) || []).length * 2 > (fonte.match(/\n/g) || []).length ? "\r\n" : "\n";
    const pedacos = [];
    for (const p of ler()) {
      // Um dos sinais de que o conversor precisa, escrito por alguém: perdia-se.
      if (!p.intacto && html.RESERVADOS.test(p.html)) throw new Error(html.MARCAS);
      const texto = p.intacto ? fonte.slice(blocos[p.de].inicio, blocos[p.de].fim) : html.paraMarkdown(p.html).replace(/\n/g, fim);
      if (texto) pedacos.push({ ...p, texto });
    }
    if (pedacos.length === blocos.length && pedacos.every((p, i) => p.intacto && p.de === i)) return fonte;

    /** As definições de links do que se apagou não se perdem: outro bloco pode usá-las. */
    const postos = new Set();
    const tirarEntre = (de, ate) => {
      const cheios = [];
      for (let g = de; g <= ate; g++) {
        if (postos.has(g)) continue;
        postos.add(g);
        if (entre[g].trim()) cheios.push(entre[g].trim());
      }
      return cheios.join(fim + fim);
    };
    let saida = "";
    let ultimo = -1;
    let anterior = null;
    for (const p of pedacos) {
      const seguido = p.de !== null && p.de === ultimo + 1 && (!anterior || anterior.ate === ultimo);
      let meio;
      if (seguido) {
        meio = entre[p.de];
        postos.add(p.de);
      } else {
        const defs = p.de !== null && p.de > ultimo ? tirarEntre(ultimo + 1, p.de) : "";
        meio = defs ? fim + fim + defs + fim + fim : fim + fim;
        if (!anterior) meio = meio.trimStart();
      }
      if (anterior && !(seguido && p.intacto && anterior.intacto)) meio = emendar(anterior.texto, meio, p.texto, fim);
      saida += meio + p.texto;
      anterior = p;
      if (p.ate !== null) ultimo = p.ate;
    }
    const remate = entre[blocos.length];
    if (anterior && blocos.length && anterior.ate === blocos.length - 1) {
      postos.add(blocos.length);
      const sobras = tirarEntre(0, blocos.length - 1);
      // O remate da fonte, a não ser que falte lá alguma definição.
      return sobras ? `${saida}${fim}${fim}${sobras}${remate.trim() ? fim + fim + remate.trimStart() : remate || fim}` : saida + remate;
    }
    const sobras = tirarEntre(0, blocos.length);
    const final = /(?:\r?\n)*$/.exec(remate)[0] || fim;
    return (saida && sobras ? saida + fim + fim + sobras : saida + sobras) + final;
  }

  /** O Markdown do que está na página. Sem se ter editado, é a fonte. */
  function markdown() {
    if (!retratos) return atual.fonte;
    const md = atual.certo ? juntar() : html.depois(obterMarkdown());
    const daqui = (c) => !atual.fonte.includes(c) && (html.RESERVADOS.test(c) || aoComecar.includes(c));
    if ((md.match(SINAIS) || []).some(daqui)) throw new Error(html.MARCAS);
    return md;
  }

  Object.defineProperty(window, "blocosDasNotas", { value: Object.freeze({ mostrar, comecar, markdown, partir }) });
})();
