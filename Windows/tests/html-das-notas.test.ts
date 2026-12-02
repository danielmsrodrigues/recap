// @vitest-environment jsdom
// O HTML dentro dos apontamentos: nunca se perde texto, nada corre, e o que não se mexeu volta ao ficheiro como estava.
import { afterEach, describe, expect, it } from "vitest";
import { abrirPagina, type Pagina } from "./apoio/pagina";

let p: Pagina;
let id = 0;
const pedir = (nome: string, ...args: unknown[]) => {
  p.receber({ recap: "notas", tipo: "pedido", id: ++id, nome, args });
  const r = p.mandadas.find((m) => m.tipo === "resposta" && m.id === id);
  if (r.erro) throw new Error(r.erro);
  return r.valor;
};
const abrir = (md: string) => {
  p?.fechar();
  p = abrirPagina();
  p.receber({ recap: "notas", tipo: "ola" });
  pedir("mostrar", md, "recap-aula://x/", false, "a");
  return p.documento.getElementById("conteudo")!;
};
const escrever = (t: string) => {
  const r = p.documento.getElementById("conteudo")!;
  const novo = p.documento.createElement("p");
  novo.textContent = t;
  r.append(novo);
  novo.dispatchEvent(new p.janela.Event("input", { bubbles: true }));
};
/** O que fica dos apontamentos se todos os blocos forem refeitos a partir da página, como os que se mudam. */
const refazer = (md: string): string => {
  abrir(md);
  pedir("editar", true);
  for (const e of p.documento.querySelectorAll("[data-b]")) e.removeAttribute("data-b");
  return pedir("markdown", "a");
};
/** Abre, escreve noutro sítio e devolve o que se gravava, sem o que se escreveu. */
const editar = (md: string) => {
  abrir(md);
  pedir("editar", true);
  escrever("ACRESCENTADO");
  const saida: string = pedir("markdown", "a");
  expect(saida).toMatch(/\n\nACRESCENTADO\n$/);
  return saida.replace(/\n\nACRESCENTADO\n$/, "\n");
};
afterEach(() => p?.fechar());

const PERIGOSAS = "script, style, link, meta, base, iframe, object, embed, template, noscript, title, form, input, svg, textarea, plaintext, xmp, [id], [onerror], [onload], [onclick], [style]";

describe("uma etiqueta no meio do texto não leva nada com ela", () => {
  const tags = ["title", "script", "style", "iframe", "template", "object", "textarea", "noscript", "xmp", "plaintext", "svg", "math", "select", "table", "noembed", "head", "body", "html", "frameset"];
  it.each(tags)("<%s> em prosa, sem fecho", (t) => {
    for (const md of [
      `# Antes\n\nUsa-se a etiqueta <${t}> no topo da página.\n\nDepois, com **negrito** e $x^2$.\n\n## Fim\n\nÚltima linha.\n`,
      `# Antes\n\n<${t}>\n\nDepois.\n\n## Fim\n\nÚltima linha.\n`,
      `# Antes\n\n<${t}> começa o parágrafo.\n\n- um <${t}>\n- dois\n\n> citação <${t}>\n\nÚltima linha.\n`,
      `| a | b |\n| --- | --- |\n| <${t}> | dois |\n\nÚltima linha.\n`,
      `Com atributos <${t} id="x" class='y' data-z=3> e fecho solto </${t}> aqui.\n\nÚltima linha.\n`,
    ]) {
      const r = abrir(md);
      expect(r.textContent, md).toContain(`<${t}`);
      expect(r.textContent, md).toContain("Última linha.");
      expect(r.querySelector(t === "table" ? "nada" : t)).toBeNull();
      expect(editar(md)).toBe(md.replace(/^- /gm, "- "));
    }
  });

  it("os_tipos_genericos_das_aulas_de_programacao", () => {
    const md = "Uma `List<Object>` ou List<Object>, vector<int>, Map<String, List<Integer>> e a < b > c.\n\n## vector<int>\n\nFim.\n";
    expect(abrir(md).textContent).toContain("List<Object>, vector<int>, Map<String, List<Integer>> e a < b > c.");
    expect(editar(md)).toBe(md);
  });

  it("dentro_de_codigo_e_de_formulas_nao_se_mexe", () => {
    const md = "Em linha `<title>` e `<b>x</b>`.\n\n```html\n<title>Olá</title>\n<!-- c -->\n<script>a < b</script>\n```\n\nE $a <b$ com $c> d$.\n";
    const r = abrir(md);
    expect(r.querySelector("pre code")!.textContent).toContain("<title>Olá</title>\n<!-- c -->");
    expect([...r.querySelectorAll<HTMLElement>(".math")].map((m) => m.dataset.tex)).toEqual(["a <b", "c> d"]);
    expect(editar(md)).toBe(md);
  });

  it.each(["<title>", "</title>", "List<Object> e vector<int>", "<b>não é negrito</b>", "<!-- não é um comentário -->", "<br>", "<script>alert(1)</script>", "<?php echo 1 ?>", "a < b e c > d", "&lt;b&gt; e &amp;", "a[i] e [ver slide]", "[x](y) e ![x](y) e [x][y]", "\\\\[x\\\\]", "\\\\(x\\\\)", "regex \\\\(a\\\\) ou \\\\(b\\\\)", "ver https://x.pt/a_b e https://x.pt/c*d*e?f=[1]", "@@MATH0@@"])(
    "o que se escreve no editor fica: %s",
    (t) => {
      abrir("# A\n");
      pedir("editar", true);
      escrever(`Antes ${t} depois`);
      escrever("Última linha.");
      const gravado: string = pedir("markdown", "a");
      const r = abrir(gravado);
      expect(r.textContent).toContain(`Antes ${t} depois`);
      expect(r.textContent).toContain("Última linha.");
      // E gravar outra vez já não muda nada.
      expect(editar(gravado)).toBe(gravado);
      expect(refazer(gravado)).toBe(gravado);
      expect(abrir(refazer(refazer(gravado))).textContent).toContain(`Antes ${t} depois`);
    },
  );

  it("um_comentario_por_fechar_fica_a_vista", () => {
    const md = "Antes.\n\n<!-- por fechar\n\nDepois.\n";
    const r = abrir(md);
    expect(r.textContent).toContain("<!-- por fechar");
    expect(r.textContent).toContain("Depois.");
    expect(abrir(editar(md)).textContent).toContain("Depois.");
  });
});

describe("o HTML que se aceita volta ao ficheiro como estava", () => {
  it.each([
    ["sub e sup", "Água H<sub>2</sub>O e x<sup>2</sup>.\n"],
    ["sinais a seguir a uma etiqueta", "x<sup>-1</sup>-y, <sub>+ 1</sub>= 2 e <b>a</b># b\\\\c.\n"],
    ["sublinhado, marcado e tecla", "Um <u>sublinhado</u>, um <mark>marcado</mark> e a tecla <kbd>Ctrl</kbd>.\n"],
    ["espaços por dentro e etiquetas vazias", "Um <u> com espaços </u> e <span></span> nada.\n"],
    ["negrito e itálico em HTML", "Um <b>negrito</b>, <strong>outro</strong>, <i>itálico</i> e <em>outro</em>, com *este* e **este**.\n"],
    ["maiúsculas e atributos", 'Um <MARK>marcado</MARK> e <span title="custa $5 ou $6" lang="en">x</span>.\n'],
    ["uns dentro dos outros, com Markdown e fórmulas", "<u>Um **negrito** com <sub>a $x_1$ b</sub></u> e mais.\n"],
    ["mudanças de linha numa tabela", "| a | b |\n| --- | --- |\n| um<br>dois | três<br/>quatro<BR />cinco |\n"],
    ["barras dentro das células", "| a | b |\n| --- | --- |\n| um \\| dois | `x\\|y` |\n| $|x|$ | três |\n"],
    ["mudanças de linha num parágrafo", "Um<br>dois.\n"],
    ["um comentário num parágrafo", "Um <!-- nota --> dois.\n"],
    ["um comentário sozinho", "Um.\n\n<!-- nota\n\n\n\ncom linhas e $x$ e -- -->\n\nDois.\n"],
    ["um comentário colado a texto", "<!-- pdf -->\n\n# Título\n\nTexto.\n"],
    ["detalhes", "Um.\n\n<details>\n<summary>Ver <b>mais</b></summary>\n\nTexto com **negrito** e $x^2$.\n\n- um\n- dois\n\n</details>\n\nDois.\n"],
    ["detalhes numa linha", "<details><summary>Mais</summary>Escondido</details>\n"],
    ["detalhes abertos, e uns dentro dos outros", "<details open>\n<summary>A</summary>\n\n<details>\n<summary>B</summary>\n\nC\n\n</details>\n\n</details>\n"],
    ["detalhes numa citação", "> Um.\n> \n> <details>\n> <summary>A</summary>\n> \n> B\n> \n> </details>\n"],
    ["um bloco centrado", '<div align="center">\n\nAo **centro**.\n\n</div>\n\nFim.\n'],
    ["um bloco que não se desenha", "Um.\n\n<style>\n* { a_b: 1 }\n\n\n.c { d: $x$ }\n</style>\n\nDois.\n"],
    ["um link em HTML", 'Ver <a href="https://exemplo.pt/a?b=1&amp;c=2" target="_blank">isto</a>.\n'],
    ["uma imagem em HTML", 'Ver <img src="slides/a b.png" width="300" alt="Um *a*"> aqui.\n'],
    ["imagens com espaços no nome", "![Um](<slides/a b.png>)\n\n![Dois](slides/a%20b.png)\n\n![Três](slides/a.png \"Um título\")\n"],
    ["uma fórmula na legenda", "![Gráfico de $f(x)$ e $g$](slides/a.png)\n"],
    ["instruções e declarações", "Um <?php $a = 1; $b = 2; ?> e <!DOCTYPE html> e <![CDATA[ $x$ ]]> dois.\n"],
  ])("%s", (_, md) => {
    expect(editar(md)).toBe(md);
    // E também quando o próprio bloco se muda.
    expect(refazer(md)).toBe(md);
  });

  it("desenha_se_o_que_se_aceita_e_so_com_os_atributos_que_se_conhecem", () => {
    const r = abrir('<details open>\n<summary>Mais</summary>\n\nTexto\n\n</details>\n\nH<sub onclick="x()" id="conteudo" class="math" data-tex="y" style="position:fixed">2</sub> <mark>m</mark> <a href="javascript:x()">mau</a> <a href="java&#115;cript:x()">pior</a> <img src="https://mau.example/a.png"> <img src="//mau.example/a.png"> <img src=x onerror=x()>');
    expect(r.querySelector("details")!.open).toBe(true);
    expect(r.querySelector("summary")!.textContent).toBe("Mais");
    const sub = r.querySelector("sub")!;
    expect([...sub.attributes].map((a) => a.name).filter((n) => !n.startsWith("data-"))).toEqual([]);
    expect(sub.hasAttribute("data-tex")).toBe(false);
    expect(r.querySelector("mark")).toBeTruthy();
    expect(r.querySelector("a")).toBeNull();
    expect([...r.querySelectorAll("img")].map((i) => i.getAttribute("src"))).toEqual(["http://recap-aula.localhost/x/x"]);
    expect(r.querySelector(PERIGOSAS)).toBeNull();
    expect(r.textContent).toContain('<a href="javascript:x()">');
  });

  it("blocos_a_mais_uns_dentro_dos_outros_nao_param_a_pagina", () => {
    const md = `${"<div>\n\n".repeat(3000)}Última linha.\n`;
    expect(abrir(md).textContent).toContain("Última linha.");
    const fechados = `${"<div>\n\n".repeat(60)}Meio.\n\n${"</div>\n\n".repeat(60)}Última linha.\n`;
    expect(abrir(fechados).textContent).toContain("Última linha.");
    expect(editar(fechados)).toBe(fechados);
  });

  it("mudar_o_texto_la_dentro_muda_so_o_texto", () => {
    const r = abrir("<details>\n<summary>Mais</summary>\n\nUm\n\n</details>\n\nH<sub>2</sub>O <!-- c -->\n");
    pedir("editar", true);
    r.querySelector("details p")!.textContent = "Outro";
    r.querySelector("sub")!.textContent = "3";
    expect(pedir("markdown", "a")).toBe("<details>\n<summary>Mais</summary>\n\nOutro\n\n</details>\n\nH<sub>3</sub>O <!-- c -->\n");
  });

  it("uma_linha_nova_numa_celula_nao_parte_a_tabela", () => {
    const r = abrir("| a | b |\n| --- | --- |\n| um | dois |\n");
    pedir("editar", true);
    const [c1, c2] = r.querySelectorAll("td");
    c1.innerHTML = "um<br>mais";
    c2.innerHTML = "dois<div>mais</div>";
    expect(pedir("markdown", "a")).toBe("| a | b |\n| --- | --- |\n| um<br>mais | dois<br>mais |\n");
  });

  it("a_selecao_para_perguntar_nao_leva_marcas_de_dentro", () => {
    const r = abrir("Um <!-- c\n\n\nd --> dois\n");
    const faixa = p.documento.createRange();
    faixa.selectNodeContents(r);
    p.janela.getSelection().addRange(faixa);
    p.janela.perguntarSelecao();
    const valor: string = p.mandadas.filter((m) => m.nome === "perguntar").at(-1).valor;
    expect(valor).not.toMatch(/[​\u{100000}-\u{10ffff}]/u);
  });

  it("o_html_mau_continua_a_nao_fazer_nada_e_le_se_todo", () => {
    const md = [
      "Primeira linha.", '<script>window.mau = 1</script>', '<img src=x onerror="window.mau = 2" name="getElementById">', '<iframe src="https://mau.example" srcdoc="<script>1</script>"></iframe>',
      '<meta http-equiv="refresh" content="0;url=https://mau.example">', '<base href="https://mau.example">', "<style>* { display: none }</style>", '<div id="editor-formula">a</div>',
      '<form name="body" action="https://mau.example"><button>Enviar</button></form>', '<a id="podePerguntar" href="https://mau.example" style="position: fixed">b</a>',
      "<svg onload=\"window.mau = 3\"><script>window.mau = 4</script></svg>", "<scr<script>ipt>window.mau = 5</script>", '<kbd> <img src=x onerror=window.mau=6 //*a*> </kbd>', '<a title="</a><img src=x onerror=window.mau=7>">c</a>', "Última linha.",
    ].join("\n\n") + "\n";
    const r = abrir(md);
    expect(r.querySelector(PERIGOSAS)).toBeNull();
    expect(p.janela.mau).toBeUndefined();
    // O que a página disse, e não o elemento com este `id`.
    expect(p.janela.podePerguntar).toBe(true);
    const gravado = editar(md);
    for (const t of ["Primeira linha.", "<script>window.mau = 1</script>", "<style>* { display: none }</style>", 'name="body"', "Última linha."]) expect(gravado).toContain(t);
    expect(editar(gravado)).toBe(gravado);
  });
});

describe("o caso que se vê no browser", () => {
  it("editar_noutro_sitio_nao_lhe_muda_nada", async () => {
    const { HTML_NO_TEXTO } = await import("../src/simulado-notas");
    expect(abrir(HTML_NO_TEXTO).textContent).toContain("Esta é a última linha");
    expect(editar(HTML_NO_TEXTO)).toBe(HTML_NO_TEXTO);
  });
});

describe("bocados ao acaso", () => {
  it("por_mais_partido_que_o_html_esteja_nao_se_perde_uma_palavra", () => {
    const BOCADOS = [
      "<title>", "</title>", "<b>", "</b>", "<u>", "</u>", "<br>", "<!-- c -->", "<!--", "-->", "<script>", "</script>", "<style>", "</style>", "<pre>", "</pre>", "<details>", "</details>",
      "<summary>", "</summary>", "<div>", "</div>", "<p>", "</p>", "<hr>", "<a href='https://x.pt'>", "</a>", "<img src='a b.png'>", "List<Object>", "$x<y$", "`<b>`", "**", "*", "\n", "\n", "\n\n",
      "\n\n", "- ", "> ", "# ", "| a | b |\n| --- | --- |\n| c | d |\n", " ", " ", "```\n", "a < b", "<", ">", "&lt;", "[l](https://y.pt)", "<?php $z ?>", "<svg onload=x>", "\\", "[", "]", "~~",
    ];
    let s = 12345;
    const acaso = (n: number) => ((s ^= s << 13), (s ^= s >>> 17), (s ^= s << 5), s >>> 0) % n;
    abrir("");
    for (let i = 0; i < 400; i++) {
      let md = "";
      let palavras = 0;
      for (let k = 4 + acaso(12); k > 0; k--) md += BOCADOS[acaso(BOCADOS.length)] + (acaso(2) ? `pal${palavras++}avra` : "");
      pedir("mostrar", `${md}\n\nUltimalinha\n`, "x/", false, `d${i}`);
      const r = p.documento.getElementById("conteudo")!;
      expect(r.querySelector("script, style, title, iframe, object, template, svg:not(.katex *)"), md).toBeNull();
      const gravado: string = pedir("markdown");
      for (const t of [...Array(palavras).keys()].map((n) => `pal${n}avra`).concat("Ultimalinha")) expect(gravado.includes(t), `${t} em ${JSON.stringify(md)}`).toBe(true);
      // Nem sobra nenhum dos sinais de dentro.
      expect(gravado).not.toMatch(/[​\u{100000}-\u{10ffff}]/u);
    }
  });
});
