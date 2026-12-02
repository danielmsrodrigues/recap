// @vitest-environment jsdom
// O lado da página na janela escondida do PDF (`src-tauri/src/exportar.rs` chama `prepararPDF` e pergunta pelo `estadoDoPDF`).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { abrirPagina, type Pagina } from "./apoio/pagina";

let p: Pagina;
afterEach(() => p?.fechar());
const calma = () => new Promise((r) => setTimeout(r, 20));
const estado = () => p.janela.estadoDoPDF as string;

describe("os apontamentos para o PDF", () => {
  it("desenham_se_em_claro_e_ficam_prontos_quando_as_imagens_chegam", async () => {
    p = abrirPagina();
    expect(estado()).toBe("");
    p.janela.prepararPDF("# Derivadas\n\n$x^2$\n\n![Slide](slides-pdf/pagina-07.jpg)\n\n![Falta](slides/x.png)\n", "recap-aula://abc/");
    expect(p.documento.documentElement.classList.contains("impressao")).toBe(true);
    const [boa, falta] = p.documento.querySelectorAll("img");
    expect(boa.getAttribute("src")).toBe("http://recap-aula.localhost/abc/slides-pdf/pagina-07.jpg");
    expect(p.documento.querySelector(".katex")).toBeTruthy();
    await calma();
    expect(estado()).toBe("a preparar");
    boa.dispatchEvent(new p.janela.Event("load"));
    falta.dispatchEvent(new p.janela.Event("error"));
    await calma();
    expect(estado()).toBe("pronto");
  });

  it("espera_pelos_esquemas_e_pelas_letras", async () => {
    let soltar = () => {};
    let letra = () => {};
    const aCarregar = { status: "loading", loaded: new Promise<void>((r) => (letra = () => ((aCarregar.status = "loaded"), r()))) };
    p = abrirPagina({ antes: (j) => Object.defineProperty(j.document, "fonts", { value: [aCarregar] }) });
    p.janela.esquemasProntos = () => new Promise<void>((r) => (soltar = r));
    p.janela.prepararPDF("texto", "recap-aula://abc/");
    await calma();
    expect(estado()).toBe("a preparar");
    soltar();
    await calma();
    expect(estado()).toBe("a preparar");
    letra();
    await calma();
    expect(estado()).toBe("pronto");
  });

  it("um_erro_diz_se_em_vez_de_esperar_para_sempre", async () => {
    p = abrirPagina();
    p.janela.esquemasProntos = () => Promise.reject(new Error("o esquema partiu"));
    p.janela.prepararPDF("texto", "");
    await calma();
    expect(estado()).toBe("erro: o esquema partiu");
  });

  it("o_html_dobrado_abre_se_e_a_resolucao_fica_como_no_mac", async () => {
    p = abrirPagina();
    p.janela.prepararPDF("<details>\n<summary>Mais</summary>\n\ntexto\n\n</details>\n\n> **Resolução**: x\n", "");
    await calma();
    expect(p.documento.querySelector("details:not(.resolucao)")!.hasAttribute("open")).toBe(true);
    expect(p.documento.querySelector("details.resolucao")!.hasAttribute("open")).toBe(false);
  });

  it("nada_lhe_muda_o_estado_por_fora", () => {
    p = abrirPagina();
    expect(() => p.janela.eval("'use strict'; estadoDoPDF = 'pronto'")).toThrow();
  });

  it("ao_imprimir_nada_fica_numa_caixa_que_desliza_ou_que_nao_se_parte", () => {
    const css = readFileSync(join(import.meta.dirname, "..", "src", "notas", "pagina.css"), "utf8");
    const impressao = /@media print \{([\s\S]*?)\n\}/.exec(css)![1];
    expect(impressao).toMatch(/main \{[^}]*contain: none/);
    expect(impressao).toMatch(/main > table \{[^}]*display: table;[^}]*overflow: visible/);
    expect(impressao).toMatch(/pre \{[^}]*white-space: pre-wrap/);
  });
});
