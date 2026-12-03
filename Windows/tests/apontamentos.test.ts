// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { montar, type App } from "../src/app";
import { criarSimulado, type Simulado } from "../src/simulado";
import { encherIframe, type Pagina } from "./apoio/pagina";

let api: Simulado;
let app: App;
let p: Pagina;

async function abrir(caso = "normal", tema: string | null = "Derivadas"): Promise<void> {
  document.body.innerHTML = '<div id="app"></div>';
  api = criarSimulado(caso, { vivo: false, agora: new Date(2026, 11, 2, 15) });
  app = await montar(document.getElementById("app")!, api, { agora: () => new Date(2026, 11, 2, 15) });
  await calma();
  p = encherIframe(q("iframe") as HTMLIFrameElement);
  await calma();
  if (tema) {
    aulaDaLista(tema).click();
    await calma();
  }
}

async function calma(): Promise<void> {
  for (let i = 0; i < 60; i++) await Promise.resolve();
}
const passar = async (ms: number) => {
  await vi.advanceTimersByTimeAsync(ms);
  await calma();
};

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"], now: new Date(2026, 11, 2, 15) });
  localStorage.clear();
});
afterEach(() => {
  app?.desmontar();
  p?.fechar();
  vi.useRealTimers();
});

const q = (s: string, em: ParentNode = document) => em.querySelector<HTMLElement>(s);
const todos = (s: string, em: ParentNode = document) => [...em.querySelectorAll<HTMLElement>(s)];
const texto = (e: Element | null | undefined) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const nome = (e: HTMLElement) => e.getAttribute("aria-label") ?? texto(e);
const botao = (t: string | RegExp, em: ParentNode = document) =>
  todos("button", em).find((b) => (typeof t === "string" ? nome(b) === t : t.test(nome(b)))) as HTMLButtonElement | undefined;
const carregar = async (t: string | RegExp, em?: ParentNode) => {
  const b = botao(t, em);
  if (!b) throw new Error(`não há botão "${t}": ${todos("button", em ?? document).map(nome).join(" | ")}`);
  b.click();
  await calma();
};
const tecla = async (key: string, alvo: Element = document.body, x: KeyboardEventInit = {}) => {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...x });
  alvo.dispatchEvent(e);
  await calma();
  return e;
};
const teclaNaPagina = async (key: string, x: KeyboardEventInit = {}) => {
  conteudo().dispatchEvent(new p.janela.KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...x }));
  await calma();
};
const aulaDaLista = (t: string) => todos('.lista [role="option"]').find((a) => texto(a).includes(t))!;
const folha = () => q('[role="dialog"]');
const tituloDaFolha = () => texto(document.getElementById(folha()?.getAttribute("aria-labelledby") ?? ""));
const separador = () => texto(q('[role="tab"][aria-selected="true"]'));
const conteudo = () => p.documento.getElementById("conteudo")!;
const aVista = () => !q(".notas")!.classList.contains("fora");
const aEditar = () => conteudo().contentEditable === "true";
const gravacoes = () => api.chamadas.filter((c) => c.nome === "guardarApontamentos").map((c) => c.pedido as { texto: string; repor: boolean; versao: string });
const escrever = async (t: string) => {
  const novo = p.documento.createElement("p");
  novo.textContent = t;
  conteudo().append(novo);
  novo.dispatchEvent(new p.janela.Event("input", { bubbles: true }));
  await calma();
};
/** A página continua a trabalhar, mas o que ela manda fica à espera. Devolve como se solta (as primeiras `n`, ou tudo). */
const segurar = () => {
  const { postMessage } = p.janela.parent;
  const seguradas: [unknown, string][] = [];
  p.janela.parent.postMessage = (d: unknown, o: string) => void seguradas.push([d, o]);
  return (n?: number) => {
    if (n === undefined) p.janela.parent.postMessage = postMessage;
    seguradas.splice(0, n ?? Infinity).forEach(([d, o]) => postMessage(d, o));
  };
};
const DISCO_CHEIO = { codigo: "disco", mensagem: "Não foi possível guardar os apontamentos: não se conseguiu gravar o ficheiro: o disco está cheio." };

describe("ler", () => {
  it("abre_nos_apontamentos_com_formulas_tabela_esquema_e_o_slide", async () => {
    await abrir();
    expect(todos('[role="tab"]').map(texto)).toEqual(["Apontamentos", "Transcrição", "Materiais"]);
    expect(separador()).toBe("Apontamentos");
    expect(aVista()).toBe(true);
    expect(p.documento.querySelector(".katex")).toBeTruthy();
    expect(p.documento.querySelector("table")).toBeTruthy();
    expect(p.documento.querySelector(".esquema")).toBeTruthy();
    expect(p.documento.querySelector("img.slide")).toBeTruthy();
    for (const c of ["extra", "importante", "erro-comum", "mencionado", "guia"]) expect(p.documento.querySelector(`blockquote.${c}`), c).toBeTruthy();
    expect(q("iframe")!.title).toBe("Apontamentos da aula");
    // Só scripts, e na origem dela: nada de formulários, janelas novas nem sair da app.
    expect(q("iframe")!.getAttribute("sandbox")).toBe("allow-scripts allow-same-origin");
  });

  it("a_iframe_e_sempre_a_mesma_e_outra_aula_nunca_se_ve_com_o_texto_da_anterior", async () => {
    await abrir();
    const iframe = q("iframe");
    const antes = texto(conteudo());
    const soltar = api.adiar("aula");
    aulaDaLista("Continuidade").click();
    await calma();
    expect(aVista()).toBe(false);
    soltar();
    await calma();
    expect(aVista()).toBe(true);
    expect(texto(conteudo())).not.toBe(antes);
    todos(".barra [data-nav]")[0].click();
    await calma();
    expect(aVista()).toBe(false);
    aulaDaLista("Derivadas").click();
    await calma();
    expect(q("iframe")).toBe(iframe);
    expect(texto(conteudo())).toBe(antes);
  });

  it("um_momento_dos_apontamentos_abre_a_transcricao_e_repete_se", async () => {
    await abrir();
    const a = p.documento.querySelector<HTMLElement>("a.ts")!;
    const clicar = async () => {
      a.dispatchEvent(new p.janela.MouseEvent("click", { bubbles: true, cancelable: true }));
      await calma();
    };
    const ir = vi.fn();
    Element.prototype.scrollIntoView = ir;
    await clicar();
    expect(separador()).toBe("Transcrição");
    expect(aVista()).toBe(false);
    expect(q(".transcricao li.alvo")).toBeTruthy();
    await carregarSeparador("Apontamentos");
    await clicar();
    expect(ir).toHaveBeenCalledTimes(2);
  });

  it("um_link_para_uma_seccao_vai_la_e_um_desconhecido_procura_se", async () => {
    await abrir();
    const ir = vi.spyOn(p.janela, "irParaSeccao");
    const link = async (href: string, t: string) => {
      const a = p.documento.createElement("a");
      a.className = "seccao";
      a.href = href;
      a.textContent = t;
      conteudo().append(a);
      a.dispatchEvent(new p.janela.MouseEvent("click", { bubbles: true, cancelable: true }));
      a.remove();
      await calma();
    };
    const titulos = [...conteudo().querySelectorAll(":scope > h1, :scope > h2, :scope > h3")].map(texto);
    await link("#regra-do-produto", "Regra do produto");
    expect(ir).toHaveBeenLastCalledWith(titulos.findIndex((t) => t.startsWith("Regra do produto")));
    await link("#nao-existe", "declive da reta");
    expect((q(".procura-nas-notas input") as HTMLInputElement).value).toBe("declive da reta");
  });

  it("os_links_de_fora_abrem_se_no_browser", async () => {
    await abrir();
    const a = [...p.documento.querySelectorAll("a")].find((x) => x.getAttribute("href")?.startsWith("https://"))!;
    a.dispatchEvent(new p.janela.MouseEvent("click", { bubbles: true, cancelable: true }));
    await calma();
    expect(api.chamadas.at(-1)).toEqual({ nome: "abrirLigacao", pedido: a.getAttribute("href") });
  });

  it("ao_mudar_de_tema_os_esquemas_desenham_se_outra_vez", async () => {
    await abrir();
    app.loja.mudouTema();
    await calma();
    expect(aVista()).toBe(false);
    p.fechar();
    p = encherIframe(q("iframe") as HTMLIFrameElement);
    await calma();
    expect(aVista()).toBe(true);
    expect(p.documento.querySelector(".esquema")).toBeTruthy();
    // A editar não se mexe na página.
    await carregar("Editar");
    app.loja.mudouTema();
    await calma();
    expect([aVista(), aEditar()]).toEqual([true, true]);
  });

  it("se_mudarem_por_fora_a_pagina_mostra_os_novos", async () => {
    await abrir();
    api.mudarNotas("Derivadas", "# Aula 4\n\nEscrito no Mac.\n");
    await calma();
    expect(texto(conteudo())).toContain("Escrito no Mac.");
    expect(gravacoes()).toEqual([]);
  });

  it("sem_apontamentos_diz_se_porque_e_nao_ha_editar", async () => {
    await abrir("normal", "Integrais");
    expect(separador()).toBe("Transcrição");
    await carregarSeparador("Apontamentos");
    expect(texto(q(".detalhe"))).toContain("Ainda sem apontamentos");
    expect(aVista()).toBe(false);
    expect(botao("Editar")).toBeUndefined();
    await carregar("Gerar apontamentos");
    expect(separador()).toBe("Apontamentos");
  });

  it("o_texto_a_chegar_le_se_na_mesma_pagina_e_depois_ficam_os_guardados", async () => {
    await abrir("a-gerar", null);
    q(".fila button")!.click();
    await calma();
    expect(separador()).toBe("Apontamentos");
    expect(aVista()).toBe(true);
    expect(p.documento.querySelector("h1")).toBeTruthy();
    const antes = texto(conteudo()).length;
    for (let i = 0; i < 6; i++) api.avancar();
    await passar(400);
    expect(texto(conteudo()).length).toBeGreaterThan(antes);
    expect(botao("Editar")?.disabled ?? true).toBe(true);
    const desenhos: string[] = [];
    const render = p.janela.renderMarkdown;
    p.janela.renderMarkdown = (...a: unknown[]) => {
      render(...a);
      desenhos.push(texto(conteudo()));
    };
    api.acabar();
    await passar(400);
    // Entre o fim e a aula relida não se volta atrás (a nada, ou aos apontamentos antigos).
    expect(desenhos.every((d) => d.startsWith("Séries"))).toBe(true);
    expect(aVista()).toBe(true);
    expect(botao("Editar")!.disabled).toBe(false);
  });

  it("as_setas_andam_nos_separadores", async () => {
    await abrir();
    const t = q('[role="tab"][aria-selected="true"]')!;
    t.focus();
    await tecla("ArrowRight", t);
    expect(separador()).toBe("Transcrição");
    expect(document.activeElement).toBe(q('[role="tab"][aria-selected="true"]'));
    for (const x of todos('[role="tab"]')) {
      const painel = document.getElementById(x.getAttribute("aria-controls")!);
      if (x.getAttribute("aria-selected") === "true") expect(painel?.getAttribute("role")).toBe("tabpanel");
    }
  });
});

const carregarSeparador = async (t: string) => {
  todos('[role="tab"]').find((x) => texto(x) === t)!.click();
  await calma();
};

describe("procurar nos apontamentos", () => {
  it("ctrl_f_abre_a_barra_conta_anda_e_fecha_com_esc", async () => {
    await abrir();
    await carregarSeparador("Transcrição");
    await tecla("f", document.body, { ctrlKey: true });
    expect(separador()).toBe("Apontamentos");
    const campo = q(".procura-nas-notas input") as HTMLInputElement;
    expect([campo.placeholder, document.activeElement]).toEqual(["Procurar nos apontamentos", campo]);
    campo.value = "DERIVADA";
    campo.dispatchEvent(new Event("input", { bubbles: true }));
    await calma();
    const conta = () => /^(\d+) de (\d+)$/.exec(texto(q(".procura-nas-notas [role=status]")))!.slice(1).map(Number);
    const [atual, total] = conta();
    expect(atual).toBe(1);
    expect(total).toBeGreaterThan(2);
    await tecla("Enter", campo);
    expect(conta()).toEqual([2, total]);
    await tecla("Enter", campo, { shiftKey: true });
    await carregar("Anterior");
    expect(conta()).toEqual([total, total]);
    await teclaNaPagina("F3");
    expect(conta()).toEqual([1, total]);
    campo.value = "xyz";
    campo.dispatchEvent(new Event("input", { bubbles: true }));
    await calma();
    expect(texto(q(".procura-nas-notas [role=status]"))).toBe("Sem resultados");
    expect(botao("Seguinte")!.disabled).toBe(true);
    await tecla("Escape", campo);
    expect(q(".procura-nas-notas")).toBeNull();
  });

  it("os_atalhos_valem_com_o_foco_na_pagina", async () => {
    await abrir();
    await teclaNaPagina("f", { ctrlKey: true });
    expect(q(".procura-nas-notas")).toBeTruthy();
    await teclaNaPagina("Escape");
    expect(q(".procura-nas-notas")).toBeNull();
    const antes = api.chamadas.length;
    await teclaNaPagina("F5");
    expect(api.chamadas.slice(antes).some((c) => c.nome === "atualizar")).toBe(true);
    await teclaNaPagina(",", { ctrlKey: true });
    expect(tituloDaFolha()).toBe("Definições");
  });

  it("um_resultado_da_procura_global_abre_a_aula_nessa_passagem", async () => {
    await abrir("normal", "Continuidade");
    await tecla("f", document.body, { ctrlKey: true, shiftKey: true });
    const campo = q("#procurar") as HTMLInputElement;
    expect(document.activeElement).toBe(campo);
    campo.value = "declive";
    campo.dispatchEvent(new Event("input", { bubbles: true }));
    await passar(300);
    todos(".resultado").find((r) => r.title === "Nos apontamentos")!.click();
    await calma();
    expect(texto(q(".detalhe h1"))).toBe("Aula 4 · Derivadas");
    expect(separador()).toBe("Apontamentos");
    expect((q(".procura-nas-notas input") as HTMLInputElement).value).toMatch(/^declive/);
    expect(texto(q(".procura-nas-notas [role=status]"))).toMatch(/^1 de/);
  });

  it("outra_aula_fecha_a_barra", async () => {
    await abrir();
    await tecla("f", document.body, { ctrlKey: true });
    aulaDaLista("Continuidade").click();
    await calma();
    expect(q(".procura-nas-notas")).toBeNull();
  });
});

describe("editar", () => {
  it("abrir_e_fechar_a_edicao_sem_mexer_nunca_grava", async () => {
    await abrir();
    await carregar("Editar");
    expect(aEditar()).toBe(true);
    expect(texto(q(".edicao .dito"))).toBe("Grava sozinho");
    expect(api.chamadas.filter((c) => c.nome === "aEditar").map((c) => c.pedido)).toEqual([true]);
    await carregar("Concluído");
    expect(aEditar()).toBe(false);
    expect(q(".edicao")).toBeNull();
    await passar(5000);
    expect(gravacoes()).toEqual([]);
    expect(api.chamadas.filter((c) => c.nome === "aEditar").map((c) => c.pedido)).toEqual([true, false]);
    expect(document.activeElement).toBe(botao("Editar"));
  });

  it("grava_segundo_e_meio_depois_da_ultima_alteracao", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("um");
    await passar(1000);
    await escrever("dois");
    await passar(1400);
    expect(gravacoes().length).toBe(0);
    await passar(200);
    expect(gravacoes().length).toBe(1);
    expect(gravacoes()[0].texto).toContain("um\n\ndois");
    expect(texto(q(".edicao"))).toContain("Guardado às 15:00");
    // E mais nada enquanto não se mexer.
    await passar(10_000);
    expect(gravacoes().length).toBe(1);
    // O que se gravou é o que fica à vista, sem voltar atrás.
    await carregar("Concluído");
    expect(texto(conteudo())).toContain("um");
    expect(texto(conteudo())).toContain("dois");
    expect(api.notasDe("Derivadas")).toContain("dois");
    expect(app.loja.e.aberta!.edicoesManuais).toBe(true);
  });

  it("voltar_ao_que_estava_grava_o_original_tal_e_qual", async () => {
    await abrir();
    const original = api.notasDe("Derivadas");
    await carregar("Editar");
    await escrever("engano");
    await passar(1600);
    conteudo().lastElementChild!.remove();
    conteudo().dispatchEvent(new p.janela.Event("input", { bubbles: true }));
    await passar(1600);
    expect(gravacoes().length).toBe(2);
    // Não o que o Turndown faz dele.
    expect(api.notasDe("Derivadas")).toBe(original);
  });

  it.each([
    ["mudar_de_aula", async () => void aulaDaLista("Continuidade").click()],
    ["ir_ao_inicio", async () => void todos(".barra [data-nav]")[0].click()],
    ["mudar_de_separador", () => carregarSeparador("Transcrição")],
    ["a_janela_perder_o_foco", async () => void window.dispatchEvent(new Event("blur"))],
    ["a_pagina_perder_o_foco", async () => void p.janela.dispatchEvent(new p.janela.Event("blur"))],
  ])("%s_grava_logo", async (_, sair) => {
    await abrir();
    await carregar("Editar");
    await escrever("a correr");
    await sair();
    await calma();
    expect(gravacoes().length).toBe(1);
    expect(api.notasDe("Derivadas")).toContain("a correr");
  });

  it("mudar_de_aula_fecha_a_edicao_e_abre_a_outra", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("x");
    aulaDaLista("Continuidade").click();
    await calma();
    expect(texto(q(".detalhe h1"))).toBe("Aula 3 · Continuidade");
    expect([aEditar(), q(".edicao")]).toEqual([false, null]);
    expect(texto(conteudo())).not.toContain("a correr");
  });

  it("nunca_ha_duas_gravacoes_ao_mesmo_tempo_e_a_ultima_conta", async () => {
    await abrir();
    await carregar("Editar");
    const soltar = api.adiar("guardarApontamentos");
    await escrever("um");
    await passar(1600);
    await escrever("dois");
    await passar(1600);
    window.dispatchEvent(new Event("blur"));
    await calma();
    expect(gravacoes().length).toBe(1);
    soltar();
    await calma();
    expect(gravacoes().length).toBe(2);
    expect(api.notasDe("Derivadas")).toContain("dois");
    // A segunda partiu da versão que a primeira deixou: não é um conflito.
    expect(api.copias("Derivadas")).toEqual([]);
  });

  it("se_mudou_por_fora_fica_o_que_se_escreveu_e_avisa_se_onde_esta_a_outra", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("o meu");
    api.mudarNotas("Derivadas", "# Do Mac\n");
    await calma();
    // A editar, o que está na página não se troca.
    expect(texto(conteudo())).toContain("o meu");
    await passar(1600);
    expect(api.notasDe("Derivadas")).toContain("o meu");
    expect(api.copias("Derivadas")).toEqual([["apontamentos.conflito-2026-12-02-1500.md", "# Do Mac\n"]]);
    const aviso = q(".aviso-das-notas")!;
    expect(aviso.getAttribute("role")).toBe("alert");
    expect(texto(aviso)).toContain("apontamentos.conflito-2026-12-02-1500.md");
    await carregar("Abrir pasta", aviso);
    expect(api.chamadas.at(-1)!.nome).toBe("mostrarPasta");
    await carregar("Fechar o aviso", aviso);
    expect(q(".aviso-das-notas")).toBeNull();
  });

  it("um_conflito_que_so_se_descobre_ao_sair_diz_se_na_mesma", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("o meu");
    api.mudarNotas("Derivadas", "# Do Mac\n");
    todos(".barra [data-nav]")[0].click();
    await calma();
    expect(texto(q(".detalhe h1"))).toMatch(/^Tens/);
    expect(texto(q(".aviso-das-notas"))).toContain("Aula 4 · Derivadas");
    expect(texto(q(".aviso-das-notas"))).toContain("apontamentos.conflito-");
  });

  it("uma_gravacao_que_falha_diz_o_fica_com_o_texto_e_tenta_outra_vez", async () => {
    await abrir();
    await carregar("Editar");
    api.falhar("guardarApontamentos", DISCO_CHEIO);
    await escrever("por gravar");
    await passar(1600);
    expect(texto(q('.edicao [role="alert"]'))).toContain("o disco está cheio");
    expect(texto(conteudo())).toContain("por gravar");
    await passar(6000);
    expect(gravacoes().length).toBe(2);
    expect(q('.edicao [role="alert"]')).toBeNull();
    expect(api.notasDe("Derivadas")).toContain("por gravar");
  });

  it("sair_com_uma_gravacao_falhada_pergunta_primeiro", async () => {
    await abrir();
    await carregar("Editar");
    api.falharSempre("guardarApontamentos", DISCO_CHEIO);
    await escrever("por gravar");
    aulaDaLista("Continuidade").click();
    await calma();
    expect(tituloDaFolha()).toBe("O que escreveste não ficou guardado");
    expect(texto(folha())).toContain("o disco está cheio");
    await carregar("Ficar aqui", folha()!);
    expect([texto(q(".detalhe h1")), aEditar()]).toEqual(["Aula 4 · Derivadas", true]);
    expect(texto(conteudo())).toContain("por gravar");
    aulaDaLista("Continuidade").click();
    await calma();
    await carregar("Sair e perder", folha()!);
    expect([texto(q(".detalhe h1")), aEditar(), q(".edicao")]).toEqual(["Aula 3 · Continuidade", false, null]);
    await passar(60_000);
    expect(api.notasDe("Derivadas")).not.toContain("por gravar");
  });

  it("concluir_sem_conseguir_gravar_fica_a_editar", async () => {
    await abrir();
    await carregar("Editar");
    api.falhar("guardarApontamentos", DISCO_CHEIO);
    await escrever("x");
    await carregar("Concluído");
    expect(aEditar()).toBe(true);
    expect(texto(q('.edicao [role="alert"]'))).toContain("o disco está cheio");
    await teclaNaPagina("Enter", { ctrlKey: true });
    expect(aEditar()).toBe(false);
    expect(api.notasDe("Derivadas")).toContain("x");
  });

  it("uma_resposta_atrasada_nunca_escreve_uma_aula_por_cima_de_outra", async () => {
    await abrir();
    const a = api.notasDe("Derivadas");
    const b = api.notasDe("Continuidade");
    await carregar("Editar");
    await escrever("o texto de A");
    // A página para: recebe os pedidos e não responde.
    p.janela.postMessage = () => undefined;
    Object.defineProperty(q("iframe")!, "contentWindow", { configurable: true, get: () => p.janela });
    aulaDaLista("Continuidade").click();
    await passar(8500);
    expect(tituloDaFolha()).toBe("O que escreveste não ficou guardado");
    await carregar("Sair e perder", folha()!);
    expect(texto(q(".detalhe h1"))).toBe("Aula 3 · Continuidade");
    // E volta a abrir, já com a outra aula.
    p.fechar();
    p = encherIframe(q("iframe") as HTMLIFrameElement);
    await passar(60_000);
    expect(texto(conteudo())).toContain("Aula 3");
    expect([api.notasDe("Derivadas"), api.notasDe("Continuidade"), gravacoes(), aEditar()]).toEqual([a, b, [], false]);
  });

  it("uma_resposta_que_chega_depois_de_se_sair_e_perder_nao_se_grava", async () => {
    await abrir();
    const a = api.notasDe("Derivadas");
    await carregar("Editar");
    await escrever("perdido");
    const soltar = segurar();
    aulaDaLista("Continuidade").click();
    await passar(8500);
    await carregar("Sair e perder", folha()!);
    soltar();
    await passar(60_000);
    expect([gravacoes(), api.notasDe("Derivadas")]).toEqual([[], a]);
  });

  it("editar_e_sair_logo_nao_deixa_a_outra_aula_aberta_a_escrita", async () => {
    await abrir();
    // Como a sério: a página responde um pouco depois de cada pedido.
    const soltar = segurar();
    botao("Editar")!.click();
    await calma();
    aulaDaLista("Continuidade").click();
    for (let i = 0; i < 6; i++) {
      await calma();
      soltar(1);
    }
    soltar();
    await calma();
    expect(texto(q(".detalhe h1"))).toBe("Aula 3 · Continuidade");
    expect([aEditar(), q(".edicao"), app.loja.e.edicao]).toEqual([false, null, null]);
    expect(api.chamadas.filter((c) => c.nome === "aEditar").at(-1)?.pedido ?? false).toBe(false);
    expect(folha()).toBeNull();
  });

  it("sair_antes_de_a_pagina_responder_a_editar_nao_diz_que_falhou", async () => {
    await abrir();
    const soltar = segurar();
    botao("Editar")!.click();
    await calma();
    todos(".barra [data-nav]")[0].click();
    await calma();
    for (let i = 0; i < 6; i++) {
      soltar(1);
      await calma();
    }
    soltar();
    await passar(12_000);
    expect(app.loja.e.falha).toBeNull();
    expect([aEditar(), q(".edicao"), folha()]).toEqual([false, null, null]);
    expect(texto(q(".detalhe h1"))).toMatch(/^Tens/);
  });

  it("uma_marca_de_dentro_nunca_se_grava", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("texto \u{10FF27} com uma marca");
    await passar(1600);
    expect(gravacoes()).toEqual([]);
    expect(texto(q('.edicao [role="alert"]'))).toContain("marcas internas");
    expect(texto(conteudo())).toContain("com uma marca");
    conteudo().lastElementChild!.textContent = "texto sem ela";
    await passar(6000);
    expect(api.notasDe("Derivadas")).toContain("texto sem ela");
  });

  it("se_a_marca_ja_la_estava_e_dos_apontamentos", async () => {
    await abrir();
    api.mudarNotas("Derivadas", "Um \u{10FF27} dois.\n\nFim.\n");
    await calma();
    await carregar("Editar");
    await escrever("novo");
    await passar(1600);
    expect(api.notasDe("Derivadas")).toBe("Um \u{10FF27} dois.\n\nFim.\n\nnovo\n");
  });

  it("sem_saber_que_bloco_e_qual_guarda_primeiro_uma_copia_e_diz_no_uma_vez", async () => {
    await abrir();
    const original = api.notasDe("Derivadas");
    // Algo na página que não veio dos apontamentos.
    conteudo().append(p.documento.createElement("hr"));
    await carregar("Editar");
    await escrever("um");
    await passar(1600);
    await escrever("dois");
    await passar(1600);
    expect(api.copias("Derivadas")).toEqual([["apontamentos.antes-de-editar.md", original]]);
    expect(todos(".aviso-das-notas").length).toBe(1);
    expect(texto(q(".aviso-das-notas"))).toContain("apontamentos.antes-de-editar.md");
    expect(gravacoes().map((g) => (g as unknown as { copiar: boolean }).copiar)).toEqual([true, false]);
    expect(api.notasDe("Derivadas")).toContain("dois");
  });

  it("no_caminho_normal_nao_ha_copias_e_o_que_nao_se_mexeu_fica_igual", async () => {
    await abrir();
    const original = api.notasDe("Derivadas");
    await carregar("Editar");
    await escrever("um");
    await passar(1600);
    expect(api.notasDe("Derivadas")).toBe(`${original}\num\n`);
    expect([api.copias("Derivadas"), q(".aviso-das-notas")]).toEqual([[], null]);
  });

  it("sair_de_uma_aula_a_editar_nao_a_volta_a_pedir", async () => {
    await abrir();
    const a = app.loja.e.aberta!.pasta;
    await carregar("Editar");
    await escrever("x");
    const antes = api.chamadas.length;
    aulaDaLista("Continuidade").click();
    await calma();
    // As imagens são das aulas que se pedem: a de que se sai não pode ser a última.
    expect(api.chamadas.slice(antes).filter((c) => c.nome === "aula").map((c) => c.pedido)).not.toContain(a);
  });

  it("descartar_sem_conseguir_gravar_fica_a_tentar_e_acaba_sozinho", async () => {
    await abrir();
    const original = api.notasDe("Derivadas");
    await carregar("Editar");
    await escrever("lixo");
    await passar(1600);
    api.falhar("guardarApontamentos", DISCO_CHEIO);
    await carregar("Descartar");
    await carregar("Descartar", folha()!);
    expect(aEditar()).toBe(true);
    expect(texto(q('.edicao [role="alert"]'))).toContain("volta a tentar repor");
    await passar(6000);
    expect([api.notasDe("Derivadas"), aEditar(), q(".edicao")]).toEqual([original, false, null]);
    expect(texto(conteudo())).not.toContain("lixo");
  });

  it("depois_de_um_descartar_falhado_concluido_fica_com_o_texto", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("afinal fica");
    await passar(1600);
    await escrever("e isto também");
    api.falhar("guardarApontamentos", DISCO_CHEIO);
    await carregar("Descartar");
    await carregar("Descartar", folha()!);
    await carregar("Concluído");
    expect(aEditar()).toBe(false);
    expect(api.notasDe("Derivadas")).toContain("afinal fica\n\ne isto também");
  });

  it("escrever_depois_de_um_descartar_falhado_volta_a_gravar_o_texto", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("um");
    await passar(1600);
    api.falhar("guardarApontamentos", DISCO_CHEIO);
    await carregar("Descartar");
    await carregar("Descartar", folha()!);
    await escrever("dois");
    await passar(20_000);
    expect([aEditar(), api.notasDe("Derivadas").includes("um\n\ndois")]).toEqual([true, true]);
  });

  it("sair_com_um_descartar_por_fazer_diz_o_que_fica_no_disco", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("lixo");
    await passar(1600);
    api.falharSempre("guardarApontamentos", DISCO_CHEIO);
    await carregar("Descartar");
    await carregar("Descartar", folha()!);
    aulaDaLista("Continuidade").click();
    await calma();
    expect(tituloDaFolha()).toBe("As alterações ainda não foram descartadas");
    expect(texto(folha())).toContain("ficam com o que se gravou");
  });

  it("se_so_falhou_o_registo_da_edicao_diz_so_isso_e_tenta_o_outra_vez", async () => {
    await abrir();
    await carregar("Editar");
    api.falharRegisto("O texto ficou guardado, mas não o registo de que o mudaste à mão, em aula.json: está em uso.");
    await escrever("guardado");
    await passar(1600);
    const aviso = texto(q(".edicao .mensagem"));
    expect(aviso).toContain("O texto ficou guardado");
    expect(aviso).not.toContain("O texto continua aqui");
    expect(texto(q(".edicao .dito"))).toMatch(/^Guardado às/);
    await passar(6000);
    expect(q(".edicao .mensagem")).toBeNull();
    expect(gravacoes().map((g) => g.texto)).toEqual([gravacoes()[0].texto, gravacoes()[0].texto]);
    expect(app.loja.e.aberta && api.editadoEm("Derivadas")).toBeTruthy();
    // E o texto não se volta a gravar sem razão.
    await passar(60_000);
    expect(gravacoes().length).toBe(2);
  });

  it("enquanto_nao_grava_a_barra_diz_por_guardar", async () => {
    await abrir();
    await carregar("Editar");
    api.falharSempre("guardarApontamentos", DISCO_CHEIO);
    await escrever("x");
    await passar(1600);
    expect(texto(q(".edicao .dito"))).toBe("Por guardar");
    api.reparar();
    await passar(6000);
    expect(texto(q(".edicao .dito"))).toMatch(/^Guardado às/);
  });

  it("uma_pagina_que_nao_fecha_a_edicao_nao_prende_ninguem_e_volta_a_abrir", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("guardado");
    p.janela.definirEdicao = () => {
      throw new Error("partiu");
    };
    await carregar("Concluído");
    expect([q(".edicao"), folha(), aVista()]).toEqual([null, null, false]);
    expect(api.notasDe("Derivadas")).toContain("guardado");
    p.fechar();
    p = encherIframe(q("iframe") as HTMLIFrameElement);
    await calma();
    expect([aVista(), aEditar()]).toEqual([true, false]);
    expect(texto(conteudo())).toContain("guardado");
  });

  it("a_aula_desaparecer_ou_a_pasta_sair_nao_leva_o_que_se_esta_a_escrever", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("a meio");
    api.tirarPasta();
    await passar(1600);
    expect([aVista(), aEditar()]).toEqual([true, true]);
    expect(texto(q('.edicao [role="alert"]'))).toContain("Não se encontra");
    api.reparar();
    api.mudarPorFora();
    await passar(10_000);
    expect(api.notasDe("Derivadas")).toContain("a meio");
    await escrever("mais");
    api.tirarAula("Derivadas");
    await calma();
    expect([aVista(), aEditar(), texto(conteudo()).includes("mais")]).toEqual([true, true, true]);
  });

  it("descartar_pergunta_e_repoe_o_original", async () => {
    await abrir();
    const original = api.notasDe("Derivadas");
    await carregar("Editar");
    // Sem alterações, descartar é só sair.
    await carregar("Descartar");
    expect([folha(), aEditar()]).toEqual([null, false]);
    await carregar("Editar");
    await escrever("lixo");
    await passar(1600);
    await carregar("Descartar");
    expect(tituloDaFolha()).toBe("Descartar as alterações desta edição?");
    await carregar("Descartar", folha()!);
    expect([api.notasDe("Derivadas"), aEditar()]).toEqual([original, false]);
    expect(gravacoes().at(-1)).toMatchObject({ repor: true, texto: original });
    expect(texto(conteudo())).not.toContain("lixo");
  });

  it("enquanto_se_geram_nao_se_editam_e_diz_se_porque", async () => {
    await abrir("caminhos", null);
    q(".fila button")!.click();
    await calma();
    expect(botao("Editar")!.disabled).toBe(true);
    expect(texto(document.getElementById(botao("Editar")!.getAttribute("aria-describedby")!))).toContain("estão a ser gerados");
    await tecla("e", document.body, { ctrlKey: true });
    expect(aEditar()).toBe(false);
  });

  it("se_a_fila_comeca_a_gerar_a_meio_grava_se_e_fecha_se_a_edicao", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("antes de gerar");
    expect(botao("Gerar de novo…")!.disabled).toBe(true);
    api.gerarPorFora("Derivadas");
    await calma();
    expect(aEditar()).toBe(false);
    expect(api.notasDe("Derivadas")).toContain("antes de gerar");
    expect(texto(q(".aviso-das-notas"))).toContain("apontamentos.anterior.md");
  });

  it("a_barra_tem_os_comandos_do_mac_e_usa_se_com_as_setas", async () => {
    await abrir();
    await tecla("e", document.body, { ctrlKey: true });
    const barra = q('[role="toolbar"]')!;
    expect(barra.getAttribute("aria-label")).toBe("Formatação");
    expect(todos("button", barra).map(nome)).toEqual([
      "Estilo do parágrafo: Texto normal", "Negrito", "Itálico", "Lista com pontos", "Lista numerada", "Fórmula", "Desfazer", "Refazer",
    ]);
    expect(botao("Negrito")!.title).toBe("Negrito (Ctrl+B)");
    const comando = vi.spyOn(p.janela, "comando");
    for (const b of ["Negrito", "Itálico", "Lista com pontos", "Lista numerada", "Desfazer", "Refazer"]) await carregar(b, barra);
    expect(comando.mock.calls.map((c) => c[0])).toEqual(["bold", "italic", "insertUnorderedList", "insertOrderedList", "undo", "redo"]);
    // O estado vem da página.
    p.janela.webkit.messageHandlers.formato.postMessage({ negrito: true, italico: false, bloco: "h2" });
    await calma();
    expect(botao("Negrito")!.getAttribute("aria-pressed")).toBe("true");
    expect(nome(q('[role="combobox"]', barra)!)).toBe("Estilo do parágrafo: Título 2");
    q('[role="combobox"]', barra)!.click();
    await calma();
    expect(todos('[role="option"]', barra).map(texto)).toEqual(["Texto normal", "Título 1", "Título 2", "Título 3", "Definição / destaque"]);
    todos('[role="option"]', barra)[4].click();
    await calma();
    expect(comando).toHaveBeenLastCalledWith("formatBlock", "blockquote");
    // Uma paragem do Tab, e as setas andam.
    expect(todos("button", barra).filter((b) => b.tabIndex === 0).length).toBe(1);
    const primeiro = todos("button", barra)[0];
    primeiro.focus();
    await tecla("ArrowRight", primeiro);
    expect(document.activeElement).toBe(botao("Negrito"));
    await tecla("End", document.activeElement!);
    expect(document.activeElement).toBe(botao("Refazer"));
    expect(todos("button", barra).filter((b) => b.tabIndex === 0)).toEqual([botao("Refazer")]);
  });

  it("a_formula_escolhe_se_num_menu", async () => {
    await abrir();
    await carregar("Editar");
    const comando = vi.spyOn(p.janela, "comando");
    const b = botao("Fórmula")!;
    expect(b.getAttribute("aria-haspopup")).toBe("menu");
    b.focus();
    await tecla("ArrowDown", b);
    expect(todos('[role="menuitem"]').map(texto)).toEqual(["Fórmula no texto", "Fórmula em destaque (linha própria)"]);
    expect(document.activeElement).toBe(todos('[role="menuitem"]')[0]);
    await tecla("ArrowDown", document.activeElement!);
    await tecla("Enter", document.activeElement!);
    expect(comando).toHaveBeenLastCalledWith("formula", "bloco");
    expect(q('[role="menu"]')).toBeNull();
    b.click();
    await calma();
    await tecla("Escape", document.activeElement!);
    expect([q('[role="menu"]'), document.activeElement]).toEqual([null, b]);
    expect(aEditar()).toBe(true);
  });

  it("um_momento_nao_tira_da_edicao", async () => {
    await abrir();
    await carregar("Editar");
    p.janela.webkit.messageHandlers.timestamp.postMessage(30);
    await calma();
    expect(separador()).toBe("Apontamentos");
  });
});

describe("fechar o Recap a editar", () => {
  it("grava_primeiro_e_so_depois_fecha", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("à última hora");
    const soltar = api.adiar("guardarApontamentos");
    api.pedirFecho("aEditar");
    await calma();
    // O Recap sabe logo que a página está a tratar disso.
    expect(api.chamadas.some((c) => c.nome === "fechoVisto")).toBe(true);
    expect(api.chamadas.some((c) => c.nome === "fechar")).toBe(false);
    soltar();
    await calma();
    expect(api.notasDe("Derivadas")).toContain("à última hora");
    expect(api.chamadas.filter((c) => !c.nome.startsWith("estudo")).at(-1)).toMatchObject({ nome: "fechar", pedido: true });
    expect(folha()).toBeNull();
  });

  it("um_conflito_na_ultima_gravacao_diz_se_antes_de_fechar", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("o meu");
    api.mudarNotas("Derivadas", "# Do Mac\n");
    api.pedirFecho("aEditar");
    await calma();
    expect(api.chamadas.some((c) => c.nome === "fechar")).toBe(false);
    expect(tituloDaFolha()).toBe("Ficaram duas versões dos apontamentos");
    expect(texto(folha())).toContain("apontamentos.conflito-");
    await carregar("Fechar o Recap", folha()!);
    expect(api.chamadas.at(-1)).toMatchObject({ nome: "fechar", pedido: true });
  });

  it("se_nao_consegue_gravar_pergunta", async () => {
    await abrir();
    await carregar("Editar");
    api.falharSempre("guardarApontamentos", DISCO_CHEIO);
    await escrever("x");
    api.pedirFecho("aEditar");
    await calma();
    expect(tituloDaFolha()).toBe("O que escreveste não ficou guardado");
    await carregar("Ficar aqui", folha()!);
    expect(api.chamadas.at(-1)).toMatchObject({ nome: "fechar", pedido: false });
    api.pedirFecho("aEditar");
    await calma();
    await carregar("Fechar e perder", folha()!);
    expect(api.chamadas.at(-1)).toMatchObject({ nome: "fechar", pedido: true });
  });

  it("uma_gravacao_que_nunca_mais_acaba_nao_prende_o_fecho", async () => {
    await abrir();
    await carregar("Editar");
    await escrever("x");
    api.adiar("guardarApontamentos");
    api.pedirFecho("aEditar");
    await passar(8500);
    expect(tituloDaFolha()).toBe("O que escreveste não ficou guardado");
    expect(texto(folha())).toContain("está a demorar");
  });

  it("com_uma_aula_a_processar_grava_e_depois_pergunta_o_de_sempre", async () => {
    await abrir("a-transcrever");
    await carregar("Editar");
    await escrever("x");
    api.pedirFecho("aProcessar");
    await calma();
    expect(api.notasDe("Derivadas")).toContain("x");
    expect(tituloDaFolha()).toBe("Há uma aula a ser processada");
  });

  it("se_nao_consegue_gravar_a_pergunta_diz_tambem_o_resto_que_se_perde", async () => {
    await abrir("a-transcrever");
    await carregar("Editar");
    api.falharSempre("guardarApontamentos", DISCO_CHEIO);
    await escrever("x");
    api.motivoParaNaoFechar("porGuardar");
    api.pedirFecho("porGuardar");
    await calma();
    expect(tituloDaFolha()).toBe("O que escreveste não ficou guardado");
    expect(texto(folha())).toContain("O Recap acabou uma aula");
    await carregar("Fechar e perder", folha()!);
    // Uma pergunta chega: leu-se tudo.
    expect([folha(), api.fechou()]).toEqual([null, true]);
  });
});

describe("instalar uma versão nova a editar", () => {
  const pedidos = () => api.chamadas.filter((c) => c.nome === "instalarAtualizacao").map((c) => c.pedido);
  const instalar = async () => {
    await carregar("Versão nova: 0.2.0");
    await carregar("Instalar e reabrir");
  };

  it("grava_o_que_se_escreveu_e_so_depois_instala", async () => {
    await abrir("atualizacao");
    api.motivosParaNaoInstalar(["aEditar"]);
    await carregar("Editar");
    await escrever("à última hora");
    const soltar = api.adiar("guardarApontamentos");
    await instalar();
    expect(pedidos()).toEqual([[]]);
    soltar();
    await calma();
    expect(api.notasDe("Derivadas")).toContain("à última hora");
    expect([pedidos(), api.chamadas.some((c) => c.nome === "fechar")]).toEqual([[[], ["aEditar"]], false]);
  });

  it("se_nao_consegue_gravar_pergunta_e_ficar_nao_perde_nada", async () => {
    await abrir("atualizacao");
    api.motivosParaNaoInstalar(["aEditar"]);
    await carregar("Editar");
    api.falharSempre("guardarApontamentos", DISCO_CHEIO);
    await escrever("x");
    await instalar();
    const pergunta = todos('[role="dialog"]').at(-1)!;
    expect(texto(pergunta)).toContain("O que escreveste não ficou guardado");
    expect(botao("Instalar e perder", pergunta)).toBeTruthy();
    await carregar("Ficar aqui", pergunta);
    expect([pedidos(), aEditar()]).toEqual([[[]], true]);
  });
});

describe("as perguntas que perdem coisas", () => {
  const botoes = () => ({ forte: texto(q(".folha .principal")), foco: texto(document.activeElement), todos: todos(".folha footer button").map(texto) });

  it.each([
    ["sair_com_texto_por_gravar", "Ficar aqui", async () => {
      await abrir();
      await carregar("Editar");
      api.falharSempre("guardarApontamentos", DISCO_CHEIO);
      await escrever("x");
      aulaDaLista("Continuidade").click();
    }],
    ["fechar_com_texto_por_gravar", "Ficar aqui", async () => {
      await abrir();
      await carregar("Editar");
      api.falharSempre("guardarApontamentos", DISCO_CHEIO);
      await escrever("x");
      api.pedirFecho("aEditar");
    }],
    ["descartar_a_edicao", "Cancelar", async () => {
      await abrir();
      await carregar("Editar");
      await escrever("x");
      await carregar("Descartar");
    }],
    ["fechar_um_trabalho_por_gravar", "Cancelar", async () => {
      await abrir("por-gravar", null);
      q(".fila button")!.click();
      await calma();
      await carregar("Fechar", q(".trabalho")!);
    }],
    ["fechar_o_recap_com_trabalho_por_gravar", "Ficar aqui", async () => {
      await abrir("por-gravar", null);
      api.pedirFecho("porGuardar");
    }],
  ])("%s: o botão forte e o foco são os que não perdem nada", async (_, seguro, chegar) => {
    await chegar();
    await calma();
    const b = botoes();
    expect([b.forte, b.foco, b.todos.length, b.todos.at(-1)]).toEqual([seguro, seguro, 2, seguro]);
  });
});

describe("html mau nos apontamentos", () => {
  it("nao_faz_nada", async () => {
    await abrir("html-mau", "Derivadas");
    expect(conteudo().querySelector("script, iframe, style, meta, form, svg, [onerror], [onload], [id], [name], [style]:not(.katex *)")).toBeNull();
    expect(p.janela.apanhado).toBeUndefined();
    expect(texto(conteudo())).toContain("Este texto tem de se ler");
    expect(texto(conteudo())).toContain("A página continua a funcionar");
    // E editar outra coisa não leva nada dele.
    const antes = api.notasDe("Derivadas");
    await carregar("Editar");
    await escrever("ACRESCENTADO");
    await carregar("Concluído");
    const depois = api.notasDe("Derivadas");
    for (const l of antes.split("\n").filter((x) => /^<|^#/.test(x))) expect(depois).toContain(l);
    expect(depois).toMatch(/uma fórmula e um momento \[00:28\]\.\n\nACRESCENTADO\n$/);
    expect(api.chamadas.some((c) => ["abrirLigacao", "gerarApontamentos"].includes(c.nome))).toBe(false);
  });
});
