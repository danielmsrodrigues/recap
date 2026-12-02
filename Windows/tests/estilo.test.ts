import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const css = readFileSync(fileURLToPath(new URL("../src/estilo.css", import.meta.url)), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
const raizes = [...css.matchAll(/:root\s*\{([^}]*)\}/g)].map((m) => m[1]);
const variavel = (tema: number, nome: string) => new RegExp(`--${nome}:\\s*([^;]+);`).exec(raizes[tema])?.[1] ?? new RegExp(`--${nome}:\\s*([^;]+);`).exec(raizes[0])![1];

type Cor = [number, number, number];
const hsl = (h: number, s: number, l: number): Cor => {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  };
  return [f(0), f(8), f(4)];
};
const luz = (c: Cor) => {
  const [r, g, b] = c.map((x) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contraste = (a: Cor, b: Cor) => (Math.max(luz(a), luz(b)) + 0.05) / (Math.min(luz(a), luz(b)) + 0.05);
const hex = (t: string): Cor => [1, 3, 5].map((i) => parseInt(t.slice(i, i + 2), 16) / 255) as Cor;
const porCima = (cor: Cor, alfa: number, fundo: Cor) => cor.map((c, i) => c * alfa + fundo[i] * (1 - alfa)) as Cor;
const MATIZES = [215, 140, 45, 285, 350, 180, 100, 255];

describe("o estilo", () => {
  it("as_cores_das_cadeiras_fazem_se_onde_ha_matiz", () => {
    // Uma variável calcula-se onde se declara: em :root não há --matiz e a cor saía inválida em todo o lado.
    expect(raizes.length).toBe(2);
    for (const r of raizes) expect(r).not.toContain("--matiz");
    expect(/\.sigla\s*\{[^}]*var\(--matiz\)/.test(css) && /\.cor\s*\{[^}]*var\(--matiz\)/.test(css)).toBe(true);
  });

  it.each([["claro", 0], ["escuro", 1]] as const)("no_%s_as_siglas_leem_se_e_os_pontos_veem_se_em_todos_os_matizes", (_, tema) => {
    const par = (nome: string) => variavel(tema, nome).match(/[\d.]+/g)!.map((n) => Number(n) / 100);
    const fundo = par("tom-sigla");
    const ponto = par("tom-cadeira");
    const coluna = hex(variavel(tema, "coluna"));
    for (const m of MATIZES) {
      const daSigla = hsl(m, fundo[0], fundo[1]);
      expect(contraste(porCima([0, 0, 0], 0.82, daSigla), daSigla), `sigla ${m}`).toBeGreaterThanOrEqual(4.5);
      expect(contraste(hsl(m, ponto[0], ponto[1]), coluna), `ponto ${m}`).toBeGreaterThanOrEqual(tema === 0 ? 2 : 3);
    }
  });

  it.each([["claro", 0], ["escuro", 1]] as const)("no_%s_o_contorno_dos_botoes_tem_contraste_3", (_, tema) => {
    expect(/\.botao\s*\{[^}]*border: 1px solid var\(--traco-forte\)/.test(css)).toBe(true);
    const [v, , , a] = variavel(tema, "traco-forte").match(/[\d.]+/g)!.map(Number);
    for (const sitio of ["papel", "fundo", "coluna"]) {
      const f = hex(variavel(tema, sitio));
      expect(contraste(porCima([v / 255, v / 255, v / 255], a / 100, f), f), sitio).toBeGreaterThanOrEqual(3);
    }
  });

  it("a_barra_de_edicao_cabe_numa_linha_a_1280_e_em_duas_a_900", () => {
    const medida = (re: RegExp) => Number(re.exec(css)![1]);
    const icones = 6 * medida(/\.ferramentas \.so-icone \{ width: (\d+)px/);
    const riscos = 4 * (1 + 2 * medida(/\.edicao \.risco \{[^}]*margin-inline: (\d+)px/));
    const folgas = 11 * medida(/\.edicao \.ferramentas \{[^}]*gap: (\d+)px/);
    const ferramentas = medida(/\.edicao \.escolha \{ width: (\d+)px/) + icones + medida(/\.com-menu \.botao \{[^}]*width: (\d+)px/) + riscos + folgas;
    const fim = medida(/\.edicao \.fim \{[^}]*flex: 1 1 (\d+)px/);
    const [, barra, lista] = /grid-template-columns: clamp\((.*?)\) clamp\((.*?)\) minmax/.exec(css)!;
    const coluna = (janela: number) => {
      const larga = (c: string) => {
        const [min, vw, max] = c.split(", ").map(parseFloat);
        return Math.min(max, Math.max(min, (janela * vw) / 100));
      };
      return janela - larga(barra) - larga(lista) - 2 * medida(/\.barra-das-notas\.edicao \{ padding-inline: (\d+)px/);
    };
    expect(ferramentas + 8 + fim).toBeLessThanOrEqual(coluna(1280));
    expect(Math.max(ferramentas, fim)).toBeLessThanOrEqual(coluna(900));
  });

  it("com_o_painel_estudo_ao_lado_a_aula_e_a_barra_de_edicao_ainda_cabem", () => {
    const colunas = /min-width: (\d+)px\) \{\s*\.janela\.com-estudo \{ grid-template-columns: clamp\((.*?)\) clamp\((.*?)\) minmax\(0, 1fr\) clamp\((.*?)\)/.exec(css)!;
    const de = Number(colunas[1]);
    const larga = (c: string, janela: number) => {
      const [min, vw, max] = c.split(", ").map(parseFloat);
      return Math.min(max, Math.max(min, (janela * vw) / 100));
    };
    for (const janela of [de, 1280, 1440, 1920]) expect(janela - colunas.slice(2).reduce((n, c) => n + larga(c, janela), 0), String(janela)).toBeGreaterThanOrEqual(402);
    // O mesmo número que faz o painel sair da frente (`PainelEstudo.porCima`).
    expect(readFileSync(fileURLToPath(new URL("../src/estudo.ts", import.meta.url)), "utf8")).toContain(`(max-width: ${de - 1}px)`);
  });

  it("o_texto_que_nao_cabe_na_procura_acaba_em_reticencias", () => {
    expect(css).toMatch(/input::placeholder\s*\{[^}]*text-overflow: ellipsis/);
  });
});
