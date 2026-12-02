// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enderecoDasNotas, MENSAGENS, Notas } from "../src/notas/ponte";
import { abrirPagina, encherIframe, ORIGEM_APP, type Pagina } from "./apoio/pagina";

let p: Pagina;
let id = 0;
const ola = () => p.receber({ recap: "notas", tipo: "ola" });
const pedir = (nome: string, ...args: unknown[]) => {
  p.receber({ recap: "notas", tipo: "pedido", id: ++id, nome, args });
  return p.mandadas.find((m) => m.tipo === "resposta" && m.id === id);
};
const mensagens = (nome: string) => p.mandadas.filter((m) => m.tipo === "mensagem" && m.nome === nome).map((m) => m.valor);
const tecla = (key: string, x: KeyboardEventInit = {}, alvo: Element = p.documento.getElementById("conteudo")!) => {
  const e = new p.janela.KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...x });
  alvo.dispatchEvent(e);
  return e as KeyboardEvent;
};
const por = (md: string, base = "recap-aula://aula-1/", documento = "a") => pedir("mostrar", md, base, false, documento);

afterEach(() => p?.fechar());

describe("a página", () => {
  beforeEach(() => {
    p = abrirPagina();
    ola();
  });

  it("as_nove_mensagens_do_mac_chegam_a_app", () => {
    expect(MENSAGENS).toEqual(["timestamp", "alterado", "formato", "selecao", "perguntar", "procura", "seccao", "guardarPDF", "altura"]);
    for (const [i, nome] of MENSAGENS.entries()) p.janela.webkit.messageHandlers[nome].postMessage(i);
    expect(p.mandadas.filter((m) => m.tipo === "mensagem").map((m) => [m.nome, m.valor])).toEqual(MENSAGENS.map((n, i) => [n, i]));
  });

  it("o_que_se_passa_antes_do_ola_nao_se_perde", () => {
    p.fechar();
    p = abrirPagina();
    p.janela.webkit.messageHandlers.altura.postMessage(7);
    expect(p.mandadas).toEqual([]);
    ola();
    expect(p.mandadas.map((m) => m.tipo)).toEqual(["pronta", "mensagem"]);
  });

  it("so_ouve_a_app", () => {
    const antes = p.mandadas.length;
    const pedido = { recap: "notas", tipo: "pedido", id: 900, nome: "markdown", args: [] };
    p.receber(pedido, { origem: "http://mau.example" });
    p.receber(pedido, { janela: p.janela });
    p.receber(pedido, { janela: null });
    p.receber({ ...pedido, nome: "eval", args: ["1"] });
    p.receber({ ...pedido, nome: "constructor" });
    p.receber("texto solto");
    p.receber(null);
    const novas = p.mandadas.slice(antes);
    expect(novas.filter((m) => "valor" in m)).toEqual([]);
  });

  it("desenha_formulas_tabelas_caixas_e_imagens_da_aula", () => {
    por("# Título\n\nSeja $x^2$.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n> ⚠️ Erro comum\n\n![Gráfico](slides-pdf/página-07.jpg)\n");
    expect(p.documento.querySelector(".math .katex")).toBeTruthy();
    expect(p.documento.querySelectorAll("td").length).toBe(2);
    expect(p.documento.querySelector("blockquote.erro-comum")).toBeTruthy();
    const img = p.documento.querySelector("img")!;
    expect(img.getAttribute("src")).toBe("http://recap-aula.localhost/aula-1/slides-pdf/p%C3%A1gina-07.jpg");
    expect(pedir("markdown").valor).toContain("![Gráfico](slides-pdf/página-07.jpg)");
  });

  it.each([
    ["b", {}, "bold"], ["i", {}, "italic"], ["z", {}, "undo"], ["Z", { shiftKey: true }, "redo"], ["y", {}, "redo"],
  ])("ctrl_%s_%o_chega_uma_so_vez_a_comando", (key, x, nome) => {
    por("Olá");
    pedir("editar", true);
    const comando = vi.fn();
    p.janela.comando = comando;
    const e = tecla(key, { ctrlKey: true, ...x });
    expect(comando.mock.calls).toEqual([[nome]]);
    // O browser não faz o mesmo por cima.
    expect(e.defaultPrevented).toBe(true);
  });

  it("os_atalhos_do_browser_que_estragavam_o_texto_nao_fazem_nada", () => {
    por("Olá");
    pedir("editar", true);
    const comando = vi.fn();
    p.janela.comando = comando;
    expect(tecla("u", { ctrlKey: true }).defaultPrevented).toBe(true);
    expect(tecla("c", { ctrlKey: true }).defaultPrevented).toBe(false);
    // AltGr (Ctrl+Alt) escreve caracteres num teclado português.
    expect(tecla("z", { ctrlKey: true, altKey: true }).defaultPrevented).toBe(false);
    expect(comando).not.toHaveBeenCalled();
  });

  it("a_ler_ctrl_b_nao_faz_nada", () => {
    por("Olá");
    const comando = vi.fn();
    p.janela.comando = comando;
    tecla("b", { ctrlKey: true });
    expect(comando).not.toHaveBeenCalled();
  });

  it("desfazer_pelo_menu_do_browser_usa_o_desfazer_da_pagina", () => {
    por("Olá");
    pedir("editar", true);
    const comando = vi.fn();
    p.janela.comando = comando;
    const e = new p.janela.InputEvent("beforeinput", { inputType: "historyUndo", bubbles: true, cancelable: true });
    p.documento.getElementById("conteudo")!.dispatchEvent(e);
    expect(e.defaultPrevented).toBe(true);
    expect(comando.mock.calls).toEqual([["undo"]]);
  });

  it("ctrl_enter_aplica_a_formula_e_sem_ela_conclui", () => {
    por("Seja $x$ um número.");
    pedir("editar", true);
    p.documento.querySelector(".math")!.dispatchEvent(new p.janela.MouseEvent("dblclick", { bubbles: true, cancelable: true }));
    const area = p.documento.querySelector<HTMLTextAreaElement>("#editor-formula textarea")!;
    area.value = "y^2";
    // No campo da fórmula, o Ctrl+Z é o dele.
    expect(tecla("z", { ctrlKey: true }, area).defaultPrevented).toBe(false);
    const antes = mensagens("alterado").length;
    tecla("Enter", { ctrlKey: true }, p.documento.querySelector("#editor-formula input")!);
    expect(p.documento.querySelector("#editor-formula")).toBeNull();
    expect(p.documento.querySelector<HTMLElement>(".math")!.dataset.tex).toBe("y^2");
    expect(mensagens("alterado").length).toBe(antes + 1);
    expect(p.mandadas.some((m) => m.tipo === "tecla")).toBe(false);
    expect(tecla("Enter", { ctrlKey: true }).defaultPrevented).toBe(true);
    expect(p.mandadas.at(-1)).toMatchObject({ tipo: "tecla", tecla: { key: "Enter", ctrlKey: true } });
  });

  it("ctrl_enter_no_campo_da_formula_aplica_a_uma_so_vez", () => {
    por("Seja $x$ um número.");
    pedir("editar", true);
    p.documento.querySelector(".math")!.dispatchEvent(new p.janela.MouseEvent("dblclick", { bubbles: true, cancelable: true }));
    const area = p.documento.querySelector<HTMLTextAreaElement>("#editor-formula textarea")!;
    area.value = "z";
    const antes = mensagens("alterado").length;
    tecla("Enter", { ctrlKey: true }, area);
    expect(p.documento.querySelector("#editor-formula")).toBeNull();
    expect(mensagens("alterado").length).toBe(antes + 1);
  });

  it("os_atalhos_da_app_passam_para_ela", () => {
    for (const [key, x] of [["F5", {}], ["f", { ctrlKey: true }], ["o", { ctrlKey: true }], [",", { ctrlKey: true }], ["Escape", {}], ["e", { ctrlKey: true }], ["F3", { shiftKey: true }]] as const) {
      const e = tecla(key, x);
      expect(p.mandadas.at(-1), key).toMatchObject({ tipo: "tecla", tecla: { key, ctrlKey: "ctrlKey" in x, shiftKey: "shiftKey" in x } });
      expect(e.defaultPrevented, key).toBe(true);
    }
    const antes = p.mandadas.length;
    tecla("a");
    tecla("Tab");
    expect(tecla("p", { ctrlKey: true }).defaultPrevented).toBe(true);
    expect(p.mandadas.length).toBe(antes);
  });

  it("os_links_so_se_pedem_a_app_e_nada_navega", () => {
    por("[fora](https://exemplo.pt/a?b=1) [mau](javascript:alert(1)) [ficheiro](file:///C:/x) [rel](aula.pdf) <a href=\"#\">nada</a> [01:02]");
    const clicar = (a: Element, tipo = "click") => {
      const e = new p.janela.MouseEvent(tipo, { bubbles: true, cancelable: true });
      a.dispatchEvent(e);
      return e.defaultPrevented;
    };
    const links = [...p.documento.querySelectorAll("a")];
    expect(links.map((a) => clicar(a))).toEqual(links.map(() => true));
    expect(p.mandadas.filter((m) => m.tipo === "ligacao").map((m) => m.url)).toEqual(["https://exemplo.pt/a?b=1"]);
    expect(mensagens("timestamp")).toEqual([62]);
    // O botão do meio abria uma janela nova.
    expect(clicar(links[0], "auxclick")).toBe(true);
    // A editar, carregar num link é só pôr lá o cursor.
    pedir("editar", true);
    const antes = p.mandadas.filter((m) => m.tipo === "ligacao").length;
    expect(clicar(links[0])).toBe(true);
    expect(p.mandadas.filter((m) => m.tipo === "ligacao").length).toBe(antes);
  });

  it("so_responde_pelo_documento_que_se_pediu", () => {
    por("Um", undefined, "a");
    expect(pedir("markdown", "a").valor).toBe("Um");
    expect(pedir("markdown", "b")).toMatchObject({ erro: expect.stringContaining("outros apontamentos") });
    expect(pedir("editar", true, "b")).toMatchObject({ erro: expect.stringContaining("outros apontamentos") });
    expect(p.documento.getElementById("conteudo")!.contentEditable).not.toBe("true");
  });

  it("mostrar_outro_documento_acaba_sempre_a_edicao", () => {
    por("Um", undefined, "a");
    pedir("editar", true, "a");
    por("Dois", undefined, "b");
    expect(p.documento.getElementById("conteudo")!.contentEditable).toBe("false");
    expect(p.documento.body.classList.contains("editar")).toBe(false);
  });

  it("outra_aula_nao_herda_as_resolucoes_abertas_nem_a_procura", () => {
    const md = "> **Resolução** do 1\n";
    por(md);
    const d = p.documento.querySelector("details")!;
    d.open = true;
    d.dispatchEvent(new p.janela.Event("toggle"));
    por(md + "\nMais texto.");
    expect(p.documento.querySelector("details")!.open).toBe(true);
    pedir("procurar", ["resolução"]);
    por(md, undefined, "b");
    expect(p.documento.querySelector("details")!.open).toBe(false);
    const antes = mensagens("procura").length;
    por(md + "x", undefined, "b");
    expect(mensagens("procura").length).toBe(antes);
  });

  it("procura_o_primeiro_texto_que_exista", () => {
    por("A cadeia de valor de Porter.");
    expect(pedir("procurar", ["cadeia que não há", "VALOR"]).valor).toEqual({ termo: "VALOR", total: 1, atual: 0 });
    expect(mensagens("procura").at(-1)).toEqual({ total: 1, atual: 0 });
    expect(pedir("procurar", ["nada"]).valor).toEqual({ termo: "nada", total: 0, atual: -1 });
  });

  it("se_o_texto_muda_por_fora_fica_se_no_mesmo_paragrafo_mesmo_quando_as_imagens_chegam", () => {
    por("Um\n\nDois\n\nTrês\n\nQuatro");
    // Cada bloco tem 100 px, e já se leu até meio do segundo.
    let descido = 150;
    Object.defineProperty(p.janela, "scrollY", { configurable: true, get: () => descido });
    p.janela.scrollBy = (_: number, y: number) => (descido += y);
    let altura = 100;
    p.janela.Element.prototype.getBoundingClientRect = function (this: Element) {
      const topo = Array.prototype.indexOf.call(p.documento.getElementById("conteudo")!.children, this) * altura - descido;
      return { top: topo, bottom: topo + altura };
    };
    por("Zero\n\nUm e meio\n\nDois\n\nTrês\n\nQuatro");
    expect(descido).toBe(250);
    altura = 120;
    p.documento.querySelector("p")!.dispatchEvent(new p.janela.Event("load"));
    expect(descido).toBe(290);
    // Outra aula começa do princípio.
    const antes = p.janela.scrollTo.mock.calls.length;
    por("Outra", undefined, "b");
    expect(p.janela.scrollTo.mock.calls.slice(antes)).toEqual([[0, 0]]);
    p.janela.scrollBy = vi.fn();
  });

  it("diz_quando_a_janela_perde_o_foco", () => {
    p.janela.dispatchEvent(new p.janela.Event("blur"));
    expect(p.mandadas.at(-1)).toMatchObject({ tipo: "saiu" });
  });

  it("os_comandos_do_tauri_que_o_webview2_poe_em_todas_as_paginas_saem", () => {
    p.fechar();
    p = abrirPagina({ antes: (j) => (j.chrome = { webview: { postMessage() {} } }) });
    expect(p.janela.chrome).toBeUndefined();
  });

  it("um_pedido_que_falha_responde_com_o_erro", () => {
    p.janela.irParaSeccao = () => {
      throw new Error("partiu");
    };
    expect(pedir("irParaSeccao", 0)).toMatchObject({ tipo: "resposta", erro: "partiu" });
  });
});

describe("a Notas", () => {
  let notas: Notas;
  let iframe: HTMLIFrameElement;
  const calma = async () => {
    for (let i = 0; i < 6; i++) await Promise.resolve();
  };

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
    document.body.innerHTML = "<iframe></iframe>";
    iframe = document.querySelector("iframe")!;
    notas = new Notas();
    notas.ligar(iframe);
  });
  afterEach(() => {
    notas.desligar();
    vi.useRealTimers();
  });

  it("o_que_se_pede_antes_de_a_pagina_abrir_faz_se_quando_abrir", async () => {
    notas.mostrar("# Um", "", { documento: "a" });
    notas.mostrar("# Dois", "", { documento: "a" });
    const md = notas.markdown();
    p = encherIframe(iframe);
    expect(await md).toBe("# Dois");
  });

  it("editar_e_markdown_vao_e_voltam_e_as_mensagens_chegam_a_em", async () => {
    const alterado = vi.fn();
    const ligacao = vi.fn();
    notas.em("alterado", alterado);
    notas.em("ligacao", ligacao);
    p = encherIframe(iframe);
    notas.mostrar("Olá", "", { documento: "a" });
    await notas.editar(true);
    await notas.comando("insertUnorderedList");
    expect(p.documento.execCommand).toHaveBeenCalledWith("insertUnorderedList", false, null);
    expect(alterado).toHaveBeenCalledTimes(1);
    p.janela.parent.postMessage({ recap: "notas", tipo: "ligacao", url: "https://a.pt" }, location.origin);
    expect(ligacao).toHaveBeenCalledWith("https://a.pt");
  });

  it("nao_ouve_quem_nao_e_a_pagina_nem_o_que_nao_conhece", () => {
    p = encherIframe(iframe);
    const f = vi.fn();
    for (const n of ["timestamp", "seccao", "tecla", "ligacao", "procura"] as const) notas.em(n, f);
    const mandar = (data: unknown, x: MessageEventInit = {}) =>
      window.dispatchEvent(new MessageEvent("message", { data, origin: location.origin, source: iframe.contentWindow, ...x }));
    const boa = { recap: "notas", tipo: "mensagem", nome: "timestamp", valor: 3 };
    mandar(boa, { origin: "http://mau.example" });
    mandar(boa, { source: window });
    mandar({ ...boa, valor: "3" });
    mandar({ ...boa, valor: -1 });
    mandar({ ...boa, valor: NaN });
    mandar({ ...boa, nome: "toString" });
    mandar({ ...boa, nome: "seccao", valor: { ancora: 1 } });
    mandar({ ...boa, nome: "procura", valor: null });
    mandar({ recap: "notas", tipo: "tecla", tecla: { key: "s", ctrlKey: true } });
    mandar({ recap: "notas", tipo: "ligacao", url: "javascript:alert(1)" });
    mandar({ recap: "notas", tipo: "ligacao", url: "file:///C:/Windows" });
    mandar(null);
    expect(f).not.toHaveBeenCalled();
    mandar(boa);
    expect(f.mock.calls).toEqual([[3]]);
  });

  it("o_texto_a_chegar_desenha_se_no_maximo_tres_vezes_por_segundo_e_o_ultimo_conta", async () => {
    p = encherIframe(iframe);
    const render = vi.spyOn(p.janela, "renderMarkdown");
    for (let i = 1; i <= 10; i++) {
      notas.mostrar("a".repeat(i), "", { emStreaming: true, documento: "a" });
      vi.advanceTimersByTime(50);
    }
    vi.advanceTimersByTime(400);
    await calma();
    expect(render.mock.calls.length).toBeLessThanOrEqual(3);
    const texto = () => p.documento.getElementById("conteudo")!.textContent!.trim();
    expect([texto(), render.mock.calls.at(-1)![1]]).toEqual(["a".repeat(10), true]);
    // O fim não espera.
    notas.mostrar("fim", "", { documento: "a" });
    expect([texto(), render.mock.calls.at(-1)![1]]).toEqual(["fim", false]);
    const quantos = render.mock.calls.length;
    notas.mostrar("fim", "", { documento: "a" });
    expect(render.mock.calls.length).toBe(quantos);
  });

  it("se_a_pagina_voltar_a_carregar_volta_o_que_la_estava", async () => {
    p = encherIframe(iframe);
    notas.mostrar("Olá", "", { documento: "a" });
    p.fechar();
    p = encherIframe(iframe);
    expect(p.documento.getElementById("conteudo")!.textContent).toContain("Olá");
  });

  it("o_que_se_pediu_a_uma_pagina_que_voltou_a_abrir_falha_em_vez_de_ir_para_a_outra", async () => {
    p = encherIframe(iframe);
    notas.mostrar("De A", "", { documento: "a" });
    const calada = p.receber;
    Object.defineProperty(iframe, "contentWindow", { configurable: true, value: Object.assign(p.janela, { postMessage() {} }) });
    const md = notas.markdown("a");
    const visto = expect(md).rejects.toThrow("voltou a abrir");
    notas.mostrar("De B", "", { documento: "b" });
    p.receber = calada;
    p.fechar();
    p = encherIframe(iframe);
    await visto;
    expect(p.mandadas.some((m) => typeof m.valor === "string")).toBe(false);
  });

  it("largar_os_pedidos_de_um_documento_falha_os_logo", async () => {
    const [a, b] = [notas.markdown("a"), notas.markdown("b")];
    const visto = expect(a).rejects.toThrow();
    notas.largar("a");
    await visto;
    p = encherIframe(iframe);
    notas.mostrar("De B", "", { documento: "b" });
    await expect(b).rejects.toThrow("outros apontamentos");
  });

  it("uma_pagina_que_nao_responde_nao_deixa_ninguem_a_espera", async () => {
    const md = notas.markdown();
    const visto = expect(md).rejects.toThrow("não respondeu");
    await vi.advanceTimersByTimeAsync(11_000);
    await visto;
  });

  it("na_app_a_pagina_vem_de_outra_origem_que_o_tauri_nao_conhece", () => {
    expect(enderecoDasNotas()).toBe("/web/notas.html");
    const w = window as unknown as Record<string, unknown>;
    w.__TAURI_INTERNALS__ = {};
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Edg/130");
    // Com `recap-notas.localhost` o Tauri tomava-a por uma página da app e deixava-a usar os comandos (ver esquema.rs).
    expect(enderecoDasNotas()).toBe("http://recap-notas.pagina.localhost/notas.html");
    delete w.__TAURI_INTERNALS__;
    vi.restoreAllMocks();
    expect(ORIGEM_APP).toBe("http://tauri.localhost");
  });
});
