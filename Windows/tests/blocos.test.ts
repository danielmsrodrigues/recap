// @vitest-environment jsdom
// Gravar por blocos: o que não se mexeu volta ao ficheiro com os mesmos bytes, seja o que for.
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { DERIVADAS, HTML_MAU, HTML_NO_TEXTO, SERIES } from "../src/simulado-notas";
import { abrirPagina, type Pagina } from "./apoio/pagina";

let p: Pagina;
let id = 0;
let documentos = 0;
const pedir = (nome: string, ...args: unknown[]) => {
  p.receber({ recap: "notas", tipo: "pedido", id: ++id, nome, args });
  const r = p.mandadas.at(-1);
  p.mandadas.length = 0;
  if (r.erro) throw new Error(r.erro);
  return r.valor;
};
const raiz = () => p.documento.getElementById("conteudo")!;
const abrir = (md: string) => {
  pedir("mostrar", md, "recap-aula://x/", false, `d${documentos++}`);
  return raiz();
};
const mexeu = () => raiz().dispatchEvent(new p.janela.Event("input", { bubbles: true }));
const gravar = (): string => pedir("markdown");
/** O bloco de fonte de que vem cada elemento. */
const blocoDe = (e: Element) => Number(e.getAttribute("data-b"));
const escreverEm = (e: Element, t: string) => {
  const alvo = [...e.querySelectorAll("p, li, td, summary")].find((x) => !x.closest("[contenteditable=false], .html-cru, .resolucao > summary")) ?? (e.matches("pre") ? e.querySelector("code") : null) ?? e;
  alvo.append(t);
  mexeu();
};

beforeEach(() => {
  p = abrirPagina();
  p.receber({ recap: "notas", tipo: "ola" });
  p.mandadas.length = 0;
});
afterEach(() => p.fechar());

/** O que a revisão encontrou a estragar-se, e mais do mesmo género. */
const ENTRADAS = [
  "<!-- \\(x\\) -->", "<!-- TODO: rever `ls -l` e o preço $a$ com $b$ -->", "Texto <!-- \\(x\\) e `y` --> e mais.",
  "<!--\nvárias linhas com $x^2$\n\ne `código` e mais $y$\n\nfim do comentário\n-->", "![Intervalo [0, 1] de $f$ no slide](slides/a.png)", "![A função `f` e $x^2$](slides/a.png)",
  "![Gráfico de \\(f\\)](slides/a.png)", "![$f$ em [0,1]](slide:3)", '<span title="\\(x\\)">b</span>', '<kbd title="`z` $a$ b">b</kbd>',
  "<script>\nconst a = `x ${b} $c$`;\n\nif (a < b) { $(\"#x\") }\n</script>", 'a <foo t="[12:34]"> b', "Custa $5 ![Curva $f$](a.png) ou 6$ hoje.", 'Custa $5 <kbd title="$">x</kbd> ou 6$ hoje.',
  "- um\n\n  <details>\n  <summary>A</summary>\n\n  B\n\n  </details>\n- dois", "Ver [isto $x$](https://x.pt/$a$b$ \"t $c$\") e https://x.pt/?a=$b$c$.", "Literal @@MATH0@@ e @@MATH999@@.",
];
const NORMAIS = [
  "# Título", "## Secção [04:12] ##", "Setext\n===", "Outro\n---", "Um parágrafo\ncom duas linhas  \ne _itálico_, __negrito__, *isto* e https://x.pt/a_b.", "* um\n* dois\n\n  com parágrafo\n\n+ outra lista",
  "1) um\n2) dois\n   - dentro\n   - mais", "- [ ] por fazer\n- [x] feito", "> 💡 **Ext.:** uma nota\ncontinuada\n>\n> - lista", "> **Resolução**\n>\n> a) $x$\n> b) $y$", "Deriva:\na) $f(x)$\nb) $g(x)$\n\nc) sozinha",
  "|a|b|\n|-|:-:|\n|1|`x\\|y`|\n|<br>|$|z|$|", "```python\n# isto não é um título\n\n\n\nprint(`a`, \"$x$\")\n```", "~~~\n```\n~~~", "    código indentado\n\n    com linha em branco", "````md\n```js\nx\n```\n````",
  "```mermaid\nflowchart TD\n  A[$x$] --> B\n```", "$$\n\\int_0^1 x\\,dx\n\n- 1\n$$", "\\[\na = b\n\\]", "$$x$$ no meio de $a_b$ e \\(c\\).", "***", "- - -", "Ver [um][ref] e [outro].\n\n[ref]: https://x.pt/a_b 'título'\n[outro]: <https://y.pt>",
  "Linha com &nbsp;entidades &lt;b&gt; e \\* escapes \\_.", "<div align=\"center\">\n\nAo **centro**\n\n</div>", "<details><summary>Mais</summary>Texto</details>", "Uma etiqueta <title> e List<Object>.", "Preço: 5$ e 10$, e $x$.",
  "![legenda](<slides/a b.png> \"título\")", "Termina com barra\\\ne continua", "a\u00a0b \u200b c \u{F0001} d \u{100185}", "com \u{10FF24} dentro", "\tcom tabulação", "Texto com ` acento solto e ~~riscado~~",
];

describe("partir e juntar", () => {
  it.each([DERIVADAS, SERIES, HTML_NO_TEXTO, HTML_MAU, "", "\n", "sem linha no fim", "\n\n\n# a\n\n\n\nb\n\n\n", "# a\nb\n## c\n- d\n", "a\r\n\r\nb\r\nc\r\n\r\n- d\r\n", "a\r\n\nb\n\r\nc\rd", ...ENTRADAS, ...NORMAIS])(
    "sem mexer em nada sai o mesmo (%#)",
    (md) => {
      abrir(md);
      expect(gravar()).toBe(md);
      expect(pedir("editar", true)).toEqual({ porBlocos: true });
      expect(gravar()).toBe(md);
      mexeu();
      pedir("editar", false);
      expect(gravar()).toBe(md);
    },
  );

  it.each([["DERIVADAS", DERIVADAS], ["SERIES", SERIES], ["HTML_NO_TEXTO", HTML_NO_TEXTO], ["HTML_MAU", HTML_MAU]])("mudar cada bloco de %s deixa os outros iguais", (_, md) => {
    const quantos = abrir(md).children.length;
    for (let i = 0; i < quantos; i++) {
      const e = abrir(md).children[i];
      pedir("editar", true);
      if (e.matches(".esquema, .html-cru, hr, .figura") || e.querySelector(":scope > .math-bloco")) continue;
      escreverEm(e, " MUDADO");
      const saida = gravar();
      expect(saida).toContain("MUDADO");
      soMudou(md, saida, e);
    }
  });
});

/** Só mudou a fonte do bloco de `e`: tudo o que está antes e depois dele tem os mesmos bytes. */
function soMudou(md: string, saida: string, e: Element): void {
  const partes = p.janela.blocosDasNotas.partir(md).blocos as { inicio: number; fim: number }[];
  const b = partes[blocoDe(e)];
  // As linhas em branco à volta do bloco mudado podem ter de crescer, para ele não se colar ao vizinho.
  const antes = md.slice(0, b.inicio).trimEnd();
  const depois = md.slice(b.fim).trimStart();
  expect(saida.startsWith(antes), `antes de ${JSON.stringify(md.slice(b.inicio, b.fim))}\n${JSON.stringify(saida)}`).toBe(true);
  expect(saida.endsWith(depois), `depois de ${JSON.stringify(md.slice(b.inicio, b.fim))}\n${JSON.stringify(saida)}`).toBe(true);
}

describe("o que conta como mexido", () => {
  const MD = "# _Um_\n\nDois com __negrito__ e $x$.\n\n```mermaid\nflowchart TD\n  A --> B\n```\n\n* a\n* b\n\nFim  \ndo texto\n";
  const editar = (md = MD) => {
    const r = abrir(md);
    pedir("editar", true);
    return r;
  };

  it("um_esquema_que_acaba_de_se_desenhar_nao", () => {
    const r = editar();
    const d = r.querySelector(".esquema")!;
    d.innerHTML = "<svg><text>A</text></svg>";
    d.classList.add("desenhado");
    r.querySelector("h1")!.classList.add("seccao-realcada");
    mexeu();
    expect(gravar()).toBe(MD);
  });

  it("uma_formula_sim_e_so_esse_bloco", () => {
    const r = editar();
    r.querySelector<HTMLElement>(".math")!.dataset.tex = "y^2";
    mexeu();
    expect(gravar()).toBe(MD.replace("Dois com __negrito__ e $x$.", "Dois com **negrito** e $y^2$."));
  });

  it("desfazer_ate_ao_principio_volta_ao_original", () => {
    const r = editar();
    r.querySelector("p")!.append(" mais");
    mexeu();
    p.janela.comando("undo");
    expect(gravar()).toBe(MD);
    p.janela.comando("redo");
    expect(gravar()).toContain("**negrito** e $x$. mais");
    expect(gravar().endsWith("* a\n* b\n\nFim  \ndo texto\n")).toBe(true);
  });

  it("apagar_mudar_de_sitio_repetir_juntar_e_acrescentar", () => {
    let r = editar();
    r.querySelector("ul")!.remove();
    expect(gravar()).toBe(MD.replace("* a\n* b\n\n", ""));
    r = editar();
    r.prepend(r.querySelector("ul")!);
    expect(gravar()).toBe(`* a\n* b\n\n${MD.replace("* a\n* b\n\n", "")}`);
    r = editar();
    r.querySelector("h1")!.after(r.querySelector("h1")!.cloneNode(true));
    expect(gravar()).toBe(MD.replace("# _Um_", "# _Um_\n\n# _Um_"));
    // O Enter no fim de um parágrafo faz outro com os mesmos atributos.
    r = editar();
    const copia = r.querySelector("p")!.cloneNode() as Element;
    copia.innerHTML = "<br>";
    r.querySelector("p")!.after(copia);
    expect(gravar()).toBe(MD);
    copia.textContent = "novo";
    expect(gravar()).toBe(MD.replace("$x$.\n\n", "$x$.\n\nnovo\n\n"));
    // Apagar a mudança de parágrafo junta dois.
    r = editar("# A\n\num _a_\n\ndois _b_\n\ntrês _c_\n");
    const [a, b] = r.querySelectorAll("p");
    a.append(" ", ...b.childNodes);
    b.remove();
    expect(gravar()).toBe("# A\n\num *a* dois *b*\n\ntrês _c_\n");
    // Texto solto, sem parágrafo nenhum à volta.
    r = editar("a _b_\n");
    r.append("solto ", p.documento.createElement("br"));
    expect(gravar()).toBe("a _b_\n\nsolto\n");
  });

  it("as_definicoes_dos_links_ficam_mesmo_que_o_texto_a_volta_saia", () => {
    const md = "Ver [um][a].\n\n[a]: https://x.pt/a_b\n[b]: https://y.pt\n\nOutro [b].\n";
    let r = editar(md);
    r.querySelectorAll("p")[0].append(" mais");
    expect(gravar()).toMatch(/ mais\n\n\[a\]: https:\/\/x\.pt\/a_b\n\[b\]: https:\/\/y\.pt\n\nOutro \[b\]\.\n$/);
    r = editar(md);
    r.querySelectorAll("p")[0].remove();
    expect(gravar()).toContain("[a]: https://x.pt/a_b\n[b]: https://y.pt\n\nOutro [b].\n");
    r = editar(md);
    r.replaceChildren();
    expect(gravar()).toContain("[b]: https://y.pt");
  });

  it("um_bloco_mudado_nao_se_cola_ao_vizinho", () => {
    const r = editar("# Título\nparágrafo _a_\n## Outro\nfim _b_\n");
    const novo = p.documento.createElement("p");
    novo.setAttribute("data-b", "0");
    novo.textContent = "já não é título";
    r.querySelector("h1")!.replaceWith(novo);
    expect(gravar()).toBe("já não é título\n\nparágrafo _a_\n## Outro\nfim _b_\n");
  });

  it("com_crlf_o_resto_fica_com_crlf_e_o_novo_tambem", () => {
    const r = editar("# _a_\r\n\r\nb\r\n\r\n* c\r\n* d\r\n");
    r.querySelector("p")!.append(" mais");
    expect(gravar()).toBe("# _a_\r\n\r\nb mais\r\n\r\n* c\r\n* d\r\n");
  });

  it("as_alineas_de_um_so_bloco_da_fonte_voltam_juntas", () => {
    const md = "Deriva:\na) _f_\nb) _g_\n\nFim _x_.\n";
    let r = editar(md);
    expect(r.querySelectorAll("p").length).toBe(4);
    r.lastElementChild!.append("!");
    expect(gravar()).toBe("Deriva:\na) _f_\nb) _g_\n\nFim *x*.!\n");
    r = editar(md);
    r.querySelectorAll("p")[1].append("!");
    expect(gravar().endsWith("\n\nFim _x_.\n")).toBe(true);
    expect(gravar()).toContain("a) *f*!");
  });
});

describe("quando não se sabe de que bloco é cada coisa", () => {
  it("um_sinal_que_tenha_ficado_na_pagina_por_engano_nao_se_grava", () => {
    abrir("um\n\ndois\n").querySelector("p")!.append(" \u{F0003}");
    pedir("editar", true);
    raiz().querySelector("p")!.append(" mais");
    expect(() => gravar()).toThrow("marcas internas");
    // Escrito pela pessoa é texto: há programas do Mac que copiam símbolos destes.
    abrir("um\n\ndois\n");
    pedir("editar", true);
    raiz().querySelector("p")!.append(" \u{100185}");
    expect(gravar()).toBe("um \u{100185}\n\ndois\n");
  });

  it("usa_o_documento_todo_e_diz_no", () => {
    abrir("# _a_\n\nb\n");
    raiz().append(p.documento.createElement("hr"));
    expect(pedir("editar", true)).toEqual({ porBlocos: false });
    expect(gravar()).toBe("# *a*\n\nb\n\n* * *\n");
  });
});

describe("ao acaso", () => {
  let s = Number(process.env.RECAP_SEMENTE ?? 20261202);
  const acaso = (n: number) => ((s ^= s << 13), (s ^= s >>> 17), (s ^= s << 5), s >>> 0) % n;
  const SEPARADORES = ["\n\n", "\n\n", "\n\n", "\n", "\n\n\n", "\n \n", "\r\n\r\n"];

  it("mudar_um_bloco_nunca_muda_os_outros_nem_ao_fim_de_varias_gravacoes", () => {
    // Com um dos sinais de dentro escrito no bloco que se muda, não se grava: tem os seus testes.
    const todas = [...ENTRADAS, ...NORMAIS].filter((x) => !/[\u{10FF24}-\u{10FF2D}]/u.test(x));
    for (let i = 0; i < Number(process.env.RECAP_VOLTAS ?? 150); i++) {
      let md = "";
      for (let k = 2 + acaso(7); k > 0; k--) md += todas[acaso(todas.length)] + SEPARADORES[acaso(SEPARADORES.length)];
      for (let volta = 0; volta < 3; volta++) {
        const r = abrir(md);
        expect(pedir("editar", true), JSON.stringify(md)).toEqual({ porBlocos: true });
        expect(gravar()).toBe(md);
        const editaveis = [...r.children].filter((e) => !e.matches(".esquema, .html-cru, hr") && !/[\u{10FF24}-\u{10FF2D}]/u.test(e.textContent!) && !e.querySelector(":scope > .math-bloco, :scope > .html-cru.oculto:only-child"));
        if (!editaveis.length) break;
        const e = editaveis[acaso(editaveis.length)];
        escreverEm(e, ` mudado${volta}`);
        let saida = "";
        expect(() => (saida = gravar()), `${e.outerHTML.slice(0, 400)}\n${JSON.stringify(md)}`).not.toThrow();
        soMudou(md, saida, e);
        expect(saida, JSON.stringify(md)).toContain(`mudado${volta}`);
        md = saida;
      }
    }
  }, 120_000);

  it("nenhuma_marca_de_dentro_chega_ao_ficheiro_por_mais_que_se_refaca", () => {
    for (const md of [...ENTRADAS, ...NORMAIS.filter((x) => !/[\u{F0000}-\u{10FFFF}]/u.test(x))]) {
      abrir(`${md}\n\nÚltima.\n`);
      pedir("editar", true);
      for (const e of p.documento.querySelectorAll("[data-b]")) e.removeAttribute("data-b");
      const um = gravar();
      expect(um, md).not.toMatch(/[\u{F0000}-\u{10FFFF}]/u);
      expect(um, md).toContain("Última.");
      abrir(um);
      pedir("editar", true);
      for (const e of p.documento.querySelectorAll("[data-b]")) e.removeAttribute("data-b");
      // Refeito duas vezes, é o mesmo: nada cresce de gravação para gravação.
      expect(gravar(), md).toBe(um);
    }
  });
});

describe("refazer um bloco com HTML, legendas e código", () => {
  it.each(ENTRADAS.filter((x) => !/@@MATH|^- um/.test(x)).map((x) => [x]))("%s", (md) => {
    abrir(`${md}\n`);
    expect(raiz().querySelector("script, kbd .katex, span:not(.math):not(.katex *) > .katex")).toBeNull();
    pedir("editar", true);
    for (const e of p.documento.querySelectorAll("[data-b]")) e.removeAttribute("data-b");
    expect(gravar()).toBe(`${md.replace("https://x.pt/$a$b$ \"t $c$\"", "https://x.pt/$a$b$ \"t $c$\"")}\n`);
  });
});

describe("Markdown partido aos bocados", () => {
  it("o_caminho_do_documento_inteiro_e_raro_e_o_resto_fica_igual_na_mesma", () => {
    const BOCADOS = [
      "<title>", "<b>", "</b>", "<!-- c -->", "<!--", "-->", "<script>", "</script>", "<pre>", "</pre>", "<details>", "</details>", "<summary>", "</summary>", "<div>", "</div>", "<img src='a b.png'>",
      "$$", "$", "$x$", "\\(", "\\)", "\\[", "\\]", "`", "``", "```", "```\n", "~~~\n", "**", "*", "_", "\n", "\n", "\n\n", "\n\n", "\n\n", "\r\n\r\n", "- ", "  - ", "1. ", "> ", "# ", "    ", "\t", "===\n", "---\n",
      "| a | b |\n| --- | --- |\n| c | d |\n", "[a]: x\n", "[a]", "![", "](", ")", "![x](a.png)", "a) ", "b) ", "<", ">", "&lt;", "\\", "|", "@@MATH0@@", "https://x.pt/$a$",
    ];
    let s = Number(process.env.RECAP_SEMENTE ?? 42);
    const acaso = (n: number) => ((s ^= s << 13), (s ^= s >>> 17), (s ^= s << 5), s >>> 0) % n;
    const voltas = Number(process.env.RECAP_VOLTAS ?? 250);
    const inteiros: string[] = [];
    for (let i = 0; i < voltas; i++) {
      let md = "";
      for (let k = 4 + acaso(14); k > 0; k--) md += BOCADOS[acaso(BOCADOS.length)] + (acaso(2) ? "palavra" : "");
      md += "\n\nUltimalinha\n";
      let r!: HTMLElement;
      expect(() => (r = abrir(md)), JSON.stringify(md)).not.toThrow();
      const { porBlocos } = pedir("editar", true);
      if (!porBlocos) {
        inteiros.push(JSON.stringify(md));
        continue;
      }
      expect(gravar()).toBe(md);
      const antes = r.children.length;
      const e = r.lastElementChild!;
      // A última linha pode estar dentro de código por fechar: então acrescenta-se depois.
      const novo = p.documento.createElement("p");
      novo.textContent = "ACRESCENTADO";
      e.after(novo);
      const saida = gravar();
      expect(saida.startsWith(md.trimEnd()), `${JSON.stringify(md)}\n${JSON.stringify(saida)}`).toBe(true);
      expect(saida).toContain("ACRESCENTADO");
      novo.remove();
      const alvo = r.children[acaso(antes)];
      if (alvo.matches(".esquema, .html-cru, hr") || alvo.querySelector(":scope > .math-bloco, .html-cru, .math")) continue;
      escreverEm(alvo, " MUDADO");
      soMudou(md, gravar(), alvo);
    }
    if (process.env.RECAP_VOLTAS) console.log(`documento inteiro: ${inteiros.length} de ${voltas}\n${inteiros.sort((a, b) => a.length - b.length).slice(0, 8).join("\n")}`);
    expect(inteiros.length).toBeLessThan(voltas * 0.02);
  }, 120_000);
});
