// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { h, pintar } from "../src/dom";

let raiz: HTMLElement;
beforeEach(() => {
  document.body.replaceChildren();
  raiz = document.body.appendChild(document.createElement("div"));
});

describe("dom", () => {
  it("o_texto_nunca_vira_html", () => {
    pintar(raiz, h("p", { title: "<b>" }, "<img src=x onerror=alert(1)>", 3));
    expect(raiz.querySelector("img")).toBeNull();
    expect(raiz.textContent).toBe("<img src=x onerror=alert(1)>3");
  });

  it("voltar_a_pintar_mexe_so_no_que_mudou_e_mantem_o_foco", () => {
    const vista = (n: number, texto: string) =>
      h("div", {}, n > 1 && h("p", {}, "novo"), h("input", { chave: "campo", valor: texto }), h("button", { disabled: n > 1 }, `n ${n}`));
    pintar(raiz, vista(1, "a"));
    const campo = raiz.querySelector("input")!;
    campo.focus();
    pintar(raiz, vista(2, "b"));
    expect(raiz.querySelector("input")).toBe(campo);
    expect(document.activeElement).toBe(campo);
    expect(campo.value).toBe("b");
    expect(raiz.querySelector("button")!.disabled).toBe(true);
    pintar(raiz, vista(1, "b"));
    expect(raiz.querySelector("button")!.hasAttribute("disabled")).toBe(false);
    expect(raiz.querySelector("p")).toBeNull();
  });

  it("as_listas_com_chave_reaproveitam_os_elementos_pela_chave", () => {
    const vista = (ids: string[]) => h("ul", {}, ids.map((i) => h("li", { chave: i }, i)));
    pintar(raiz, vista(["a", "b", "c"]));
    const b = raiz.querySelectorAll("li")[1];
    pintar(raiz, vista(["b", "d", "a"]));
    expect([...raiz.querySelectorAll("li")].map((l) => l.textContent)).toEqual(["b", "d", "a"]);
    expect(raiz.querySelectorAll("li")[0]).toBe(b);
  });

  it("os_acontecimentos_usam_sempre_a_funcao_mais_recente", () => {
    const antiga = vi.fn();
    const nova = vi.fn();
    pintar(raiz, h("button", { ao: { click: antiga } }));
    pintar(raiz, h("button", { ao: { click: nova } }));
    raiz.querySelector("button")!.click();
    expect(antiga).not.toHaveBeenCalled();
    expect(nova).toHaveBeenCalledOnce();
    pintar(raiz, h("button", {}));
    raiz.querySelector("button")!.click();
    expect(nova).toHaveBeenCalledOnce();
  });

  it("montar_corre_uma_vez_e_a_limpeza_ao_sair", () => {
    const limpar = vi.fn();
    const montar = vi.fn(() => limpar);
    const vista = (ver: boolean) => h("div", {}, ver && h("section", {}, h("p", { montar })));
    pintar(raiz, vista(true));
    pintar(raiz, vista(true));
    expect(montar).toHaveBeenCalledOnce();
    expect(limpar).not.toHaveBeenCalled();
    pintar(raiz, vista(false));
    expect(limpar).toHaveBeenCalledOnce();
  });

  it("com_memo_igual_nao_se_volta_a_fazer", () => {
    const fazer = vi.fn(() => h("li", {}, "x"));
    const dados = {};
    pintar(raiz, h("ol", { memo: [dados, 1] }, fazer));
    pintar(raiz, h("ol", { memo: [dados, 1] }, fazer));
    expect(fazer).toHaveBeenCalledOnce();
    pintar(raiz, h("ol", { memo: [dados, 2] }, fazer));
    expect(fazer).toHaveBeenCalledTimes(2);
    expect(raiz.querySelectorAll("li").length).toBe(1);
  });

  it("os_estilos_vao_pelo_cssom_e_nao_por_atributo_para_a_csp_ser_fechada", () => {
    pintar(raiz, h("i", { estilo: { "--cor": "red", width: "40%" } }));
    const i = raiz.querySelector("i")!;
    expect(i.style.getPropertyValue("--cor")).toBe("red");
    pintar(raiz, h("i", { estilo: { width: "50%" } }));
    expect([i.style.getPropertyValue("--cor"), i.style.width]).toEqual(["", "50%"]);
  });
});
