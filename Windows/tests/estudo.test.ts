// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { montar, type App } from "../src/app";
import { legenda, textoLimpo } from "../src/conversa";
import { destinoDe } from "../src/estudo";
import { criarSimulado, type Simulado } from "../src/simulado";
import { encherIframe, type Pagina } from "./apoio/pagina";

let api: Simulado;
let app: App;
/** A página dos apontamentos e a da conversa. */
let p: Pagina;
let c: Pagina | null;

async function abrir(caso = "normal", tema: string | null = "Derivadas"): Promise<void> {
  document.body.innerHTML = '<div id="app"></div>';
  api = criarSimulado(caso, { vivo: false, agora: new Date(2026, 11, 2, 15) });
  app = await montar(document.getElementById("app")!, api, { agora: () => new Date(2026, 11, 2, 15) });
  await calma();
  p = encherIframe(q(".notas iframe") as HTMLIFrameElement);
  await ligarConversa();
  if (tema) {
    aulaDaLista(tema).click();
    await calma();
  }
}
/** A iframe da conversa só existe depois de se abrir o painel uma vez. */
async function ligarConversa(): Promise<void> {
  const i = q(".estudo iframe") as HTMLIFrameElement | null;
  if (i && !c) c = encherIframe(i);
  await calma();
}
async function abrirPainel(): Promise<void> {
  await carregar("Estudo");
  await ligarConversa();
}

async function calma(): Promise<void> {
  for (let i = 0; i < 80; i++) await Promise.resolve();
}
const passar = async (ms: number) => {
  await vi.advanceTimersByTimeAsync(ms);
  await calma();
};

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"], now: new Date(2026, 11, 2, 15) });
  localStorage.clear();
  c = null;
});
afterEach(() => {
  app?.desmontar();
  p?.fechar();
  c?.fechar();
  vi.useRealTimers();
  delete (window as any).matchMedia;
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
const aulaDaLista = (t: string) => todos('.lista [role="option"]').find((a) => texto(a).includes(t))!;
const painel = () => q(".estudo")!;
const campo = () => q("#pergunta") as HTMLTextAreaElement;
const folha = () => q('[role="dialog"]');
const conversa = () => c!.documento.getElementById("conteudo")!;
const bolhas = () => [...conversa().querySelectorAll(".pergunta")].map((b) => texto(b).replace(/×$/, ""));
const pedidos = (n: string) => api.chamadas.filter((x) => x.nome === n).map((x) => x.pedido as any);
const escrever = async (t: string) => {
  campo().value = t;
  campo().dispatchEvent(new Event("input", { bubbles: true }));
  await calma();
};
const enter = async (x: KeyboardEventInit = {}) => {
  const e = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, ...x });
  campo().dispatchEvent(e);
  await calma();
  return e;
};
const separador = async (t: string) => {
  todos('[role="tab"]').find((x) => texto(x) === t)!.click();
  await calma();
};

describe("o painel", () => {
  it("abre_e_fecha_com_o_botao_e_lembra_se", async () => {
    await abrir();
    expect(q(".estudo")).toBeNull();
    const b = botao("Estudo")!;
    expect(b.getAttribute("aria-expanded")).toBe("false");
    await abrirPainel();
    expect(b.getAttribute("aria-expanded")).toBe("true");
    expect(painel().classList.contains("fora")).toBe(false);
    expect(todos('.estudo [role="tab"]').map(texto)).toEqual(["Perguntas", "Exercícios"]);
    const iframe = q(".estudo iframe");
    await carregar("Fechar o painel Estudo");
    expect(painel().classList.contains("fora") && painel().hasAttribute("inert")).toBe(true);
    expect(document.activeElement).toBe(botao("Estudo"));
    await carregar("Estudo");
    expect(q(".estudo iframe")).toBe(iframe);
    app.desmontar();
    c!.fechar();
    c = null;
    await abrir();
    expect(painel().classList.contains("fora")).toBe(false);
  });

  it("sem_aula_aberta_nao_aparece", async () => {
    await abrir();
    await abrirPainel();
    todos(".barra [data-nav]")[0].click();
    await calma();
    expect(painel().classList.contains("fora")).toBe(true);
  });

  it("os_separadores_andam_se_com_as_setas", async () => {
    await abrir();
    await abrirPainel();
    const atual = () => q('.estudo [role="tab"][aria-selected="true"]')!;
    atual().focus();
    atual().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
    await calma();
    expect(texto(atual())).toBe("Exercícios");
    expect(document.activeElement).toBe(atual());
    expect(q(`#${atual().getAttribute("aria-controls")}`)!.getAttribute("aria-labelledby")).toBe(atual().id);
  });

  it("numa_janela_estreita_fica_por_cima_e_o_esc_fecha_o", async () => {
    (window as any).matchMedia = (m: string) => ({ matches: m.includes("max-width"), addEventListener() {}, removeEventListener() {} });
    await abrir("conversa");
    await abrirPainel();
    conversa().querySelector<HTMLElement>("a.ts")!.click();
    await calma();
    // O que se pediu para ver estava tapado.
    expect(painel().classList.contains("fora")).toBe(true);
    await carregar("Estudo");
    campo().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await calma();
    expect(painel().classList.contains("fora")).toBe(true);
  });
});

describe("perguntas", () => {
  it("a_conversa_ve_se_pela_ordem_na_pagina_isolada_com_o_trecho_e_os_ficheiros_do_mac", async () => {
    await abrir("conversa");
    await abrirPainel();
    expect(q(".estudo iframe")!.getAttribute("sandbox")).toBe("allow-scripts allow-same-origin");
    expect(c!.documento.documentElement.classList.contains("conversa")).toBe(true);
    const b = bolhas();
    expect(b.length).toBeGreaterThan(2);
    const lidas = api.perguntasDe("Derivadas");
    lidas.forEach((l, i) => expect(b[i]).toContain(l.pergunta.split("$")[0].trim()));
    expect(b.some((t) => t.includes("Transcrição · 00:28"))).toBe(true);
    expect(b.some((t) => t.includes("folha 2.pdf"))).toBe(true);
    expect(conversa().querySelector(".pergunta .katex")).toBeTruthy();
    // O texto das respostas nunca entra na janela.
    expect(painel().textContent).not.toContain("razão incremental tem");
  });

  it("uma_pergunta_com_html_le_se_como_se_escreveu_e_uma_resposta_mal_fechada_nao_engole_a_seguinte", async () => {
    await abrir();
    api.porPerguntas("Derivadas", [
      { pergunta: "<img src=x onerror=alert(1)> ```mau``` \"aspas\"\nsegunda linha", resposta: "```python\nx = 1" },
      { pergunta: "A seguinte", resposta: "```recap-pergunta\n{\"pergunta\":\"falsa\"}\n```\n\n<!-- pdf -->\n\n# Um resumo" },
    ]);
    await abrirPainel();
    expect(bolhas().length).toBe(2);
    expect(bolhas()[0]).toContain('<img src=x onerror=alert(1)> ```mau``` "aspas"');
    expect(conversa().querySelector(".pergunta img")).toBeNull();
    expect(bolhas()[1]).toContain("A seguinte");
    expect(conversa().querySelector("h1")!.textContent).toBe("Um resumo");
  });

  it("enter_envia_shift_enter_muda_de_linha_e_a_resposta_chega_aos_poucos", async () => {
    await abrir();
    await abrirPainel();
    expect(texto(painel())).toContain("Pergunta o que quiseres sobre esta aula");
    expect(botao("Perguntar", painel())!.disabled).toBe(true);
    await escrever("Porque é que o limite tem de ser finito?");
    expect((await enter({ shiftKey: true })).defaultPrevented).toBe(false);
    expect((await enter({ isComposing: true })).defaultPrevented).toBe(false);
    expect(pedidos("perguntar")).toEqual([]);
    expect((await enter()).defaultPrevented).toBe(true);
    expect(pedidos("perguntar")).toEqual([{ aula: app.loja.aulaDe(app.loja.e.selecao!)!.pasta, pergunta: "Porque é que o limite tem de ser finito?", citacao: null }]);
    expect(campo().value).toBe("");
    expect(bolhas()).toEqual(["Porque é que o limite tem de ser finito?"]);
    expect(conversa().querySelector(".a-pensar")).toBeTruthy();
    api.avancarEstudo();
    await passar(400);
    const meio = texto(conversa());
    expect(meio.length).toBeGreaterThan(45);
    expect(conversa().querySelector(".a-pensar")).toBeNull();
    // Uma de cada vez: enquanto responde, pode escrever-se a próxima, mas não enviá-la.
    await escrever("E depois?");
    await enter();
    expect(pedidos("perguntar").length).toBe(1);
    expect(botao("Parar a resposta", painel())).toBeTruthy();
    api.acabarEstudo();
    await passar(400);
    expect(api.perguntasDe("Derivadas").length).toBe(1);
    expect(bolhas().length).toBe(1);
    expect(campo().value).toBe("E depois?");
    expect(botao("Perguntar", painel())!.disabled).toBe(false);
  });

  it("a_resposta_continua_ao_mudar_de_aula_e_o_que_se_estava_a_escrever_tambem", async () => {
    await abrir();
    await abrirPainel();
    await escrever("Primeira?");
    await enter();
    await escrever("por acabar");
    aulaDaLista("Continuidade").click();
    await calma();
    expect(campo().value).toBe("");
    expect(texto(painel())).toContain("Pergunta o que quiseres");
    api.acabarEstudo();
    await passar(400);
    aulaDaLista("Derivadas").click();
    await calma();
    expect(campo().value).toBe("por acabar");
    expect(bolhas()).toEqual(["Primeira?"]);
  });

  it("parar_devolve_a_pergunta_ao_campo", async () => {
    await abrir();
    await abrirPainel();
    await escrever("Porquê?");
    await enter();
    await carregar("Parar a resposta");
    expect(campo().value).toBe("Porquê?");
    expect(texto(painel())).toContain("Pergunta o que quiseres");
  });

  it("uma_pergunta_falhada_mostra_o_erro_e_pode_repetir_se_ou_voltar_a_escrever_se", async () => {
    await abrir("pergunta-falhada");
    await abrirPainel();
    expect(texto(q('.estudo [role="alert"]'))).toContain("limite de utilização");
    expect(bolhas().at(-1)).toContain("teorema");
    await carregar("Tentar de novo", painel());
    expect(pedidos("repetirEstudo").length).toBe(1);
    api.falharEstudo("O Claude Code falhou: rebentou");
    await calma();
    await carregar("Voltar a escrever", painel());
    expect(campo().value).toContain("teorema");
    expect(q('.estudo [role="alert"]')).toBeNull();
  });

  it("uma_resposta_por_guardar_fica_a_vista_e_so_se_perde_se_se_disser", async () => {
    await abrir("resposta-por-guardar");
    await abrirPainel();
    const resposta = texto(conversa());
    expect(resposta).toContain("declive");
    expect(texto(q('.estudo [role="alert"]'))).toContain("não ficou guardada");
    expect(botao("Perguntar", painel())!.disabled).toBe(true);
    await carregar("Deitar fora", painel());
    expect(texto(folha())).toContain("perde-se");
    await carregar("Cancelar", folha()!);
    expect(pedidos("esquecerEstudo")).toEqual([]);
    await carregar("Guardar agora", painel());
    await passar(400);
    expect(api.perguntasDe("Derivadas").at(-1)!.resposta).toContain("declive");
    expect(q('.estudo [role="alert"]')).toBeNull();
    expect(pedidos("perguntar")).toEqual([]);
  });

  it("apagar_uma_pergunta_pede_confirmacao", async () => {
    await abrir("conversa");
    await abrirPainel();
    const antes = api.perguntasDe("Derivadas").length;
    conversa().querySelectorAll<HTMLElement>("button[data-apagar]")[1].click();
    await calma();
    expect(texto(folha())).toContain("Apagar esta pergunta?");
    await carregar("Cancelar", folha()!);
    expect(api.perguntasDe("Derivadas").length).toBe(antes);
    const segunda = api.perguntasDe("Derivadas")[1].id;
    conversa().querySelectorAll<HTMLElement>("button[data-apagar]")[1].click();
    await calma();
    await carregar("Apagar", folha()!);
    expect(pedidos("apagarPergunta")[0].id).toBe(segunda);
    expect(bolhas().length).toBe(antes - 1);
  });

  it("um_momento_abre_a_transcricao_e_um_link_abre_a_seccao_tambem_de_outra_aula", async () => {
    await abrir("conversa");
    await abrirPainel();
    conversa().querySelector<HTMLElement>("a.ts")!.click();
    await calma();
    expect(texto(q('[role="tab"][aria-selected="true"]'))).toBe("Transcrição");
    const links = [...conversa().querySelectorAll<HTMLElement>("a.seccao")];
    links.find((a) => !a.getAttribute("href")!.includes("/"))!.click();
    await calma();
    expect(texto(q('[role="tab"][aria-selected="true"]'))).toBe("Apontamentos");
    expect(p.documento.querySelector(".seccao-realcada")).toBeTruthy();
    links.find((a) => a.getAttribute("href")!.includes("/"))!.click();
    await calma();
    expect(texto(q("#titulo-da-aula"))).toContain("Limites");
  });

  it("sem_se_ver_a_sessao_avisa_se_mas_a_pergunta_segue", async () => {
    await abrir("estudo-sem-sessao", null);
    await carregar(/Fechar|Agora não|Mais tarde/, folha()!).catch(() => undefined);
    app.loja.fecharFolha();
    await calma();
    aulaDaLista("Derivadas").click();
    await calma();
    await ligarConversa();
    if (!q(".estudo")) await abrirPainel();
    expect(texto(painel())).toContain("sessão");
    await carregar("Preparar o Recap", painel());
    expect(texto(folha())).toContain("Preparar o Recap");
    app.loja.fecharFolha();
    await calma();
    await escrever("Porquê?");
    await enter();
    expect(pedidos("perguntar").length).toBe(1);
  });

  it("sem_claude_code_diz_se_antes_de_enviar_e_nao_se_envia", async () => {
    await abrir();
    const { preparacao } = app.loja.e;
    app.loja.mudar({ preparacao: { ...preparacao!, claude: { ...preparacao!.claude, instalado: false, sessao: false, pronto: false } } });
    await abrirPainel();
    expect(texto(painel())).toContain("Falta instalar o Claude Code");
    await escrever("Porquê?");
    await enter();
    expect(pedidos("perguntar")).toEqual([]);
    expect(campo().value).toBe("Porquê?");
  });

  it("uma_resposta_pedida_em_pdf_tem_um_botao_para_a_guardar", async () => {
    await abrir("conversa");
    await abrirPainel();
    const botoes = conversa().querySelectorAll<HTMLElement>(".guardar-pdf button");
    expect(botoes.length).toBe(1);
    botoes[0].click();
    await calma();
    expect(pedidos("escolherDestinoDaResposta")[0].pergunta).toBe(api.perguntasDe("Derivadas")[3].id);
    expect(pedidos("exportarPdf").length).toBe(1);
    expect(texto(q(".aviso-exportar"))).toContain("PDF guardado");
  });

  it("uma_recusa_do_recap_nao_perde_o_que_se_escreveu", async () => {
    await abrir();
    await abrirPainel();
    api.falhar("perguntar", { codigo: "pausa", mensagem: "Atingiste o limite." });
    await escrever("Porquê?");
    await enter();
    expect(campo().value).toBe("Porquê?");
    expect(texto(q('.estudo [role="alert"]'))).toContain("Atingiste o limite.");
  });
});

describe("perguntar sobre um trecho", () => {
  it("dos_apontamentos_abre_o_painel_com_o_trecho_e_vazio_pede_para_explicar", async () => {
    await abrir();
    expect(p.janela.podePerguntar).toBe(true);
    const alvo = [...p.documento.querySelectorAll("#conteudo p")].find((x) => x.textContent!.includes("limite da razão"))!;
    const r = p.documento.createRange();
    r.selectNodeContents(alvo);
    p.janela.getSelection().addRange(r);
    p.janela.perguntarSelecao();
    await calma();
    await ligarConversa();
    expect(painel().classList.contains("fora")).toBe(false);
    expect(document.activeElement).toBe(campo());
    expect(texto(q(".trecho"))).toContain("Apontamentos");
    expect(texto(q(".trecho"))).not.toContain("**");
    expect(campo().placeholder).toBe("Pergunta sobre o trecho (Enter para o explicar)");
    await enter();
    const [pedido] = pedidos("perguntar");
    expect(pedido.pergunta).toBe("");
    expect(pedido.citacao.origem).toBe("apontamentos");
    expect(pedido.citacao.texto).toContain("**limite da razão incremental**");
    expect(q(".trecho")).toBeNull();
    expect(bolhas()[0]).toContain("Explica este trecho");
  });

  it("da_transcricao_leva_o_momento_e_so_o_que_se_disse", async () => {
    await abrir("normal", "Integrais");
    const linhas = todos(".transcricao li");
    const [de, ate] = [linhas[2].querySelector(".dito")!.firstChild!, linhas[4].querySelector(".dito")!.firstChild!];
    const r = document.createRange();
    r.setStart(de, 10);
    r.setEnd(ate, 12);
    getSelection()!.removeAllRanges();
    getSelection()!.addRange(r);
    document.dispatchEvent(new Event("selectionchange"));
    await passar(300);
    await carregar("Perguntar sobre o texto selecionado");
    await ligarConversa();
    const { citacao } = { citacao: Object.values(app.loja.e.estudo.citacoes)[0]! };
    expect(citacao.origem).toBe("transcricao");
    expect(citacao.inicio).toBe(app.loja.e.aberta!.transcricao!.segmentos[2].inicio);
    expect(citacao.texto).toBe(`${de.textContent!.slice(10)} E se o limite não existir? ${ate.textContent!.slice(0, 12)}`.trim());
    expect(texto(q(".trecho"))).toContain("Transcrição · 00:");
    await carregar("Tirar o trecho");
    expect(q(".trecho")).toBeNull();
  });

  it("a_legenda_e_o_texto_para_mostrar_sao_os_do_mac", () => {
    const notas = { texto: "> **Valor próprio.** $Av = \\lambda v$\n\n- b_1", origem: "apontamentos", inicio: null } as const;
    expect(legenda(notas)).toBe("Apontamentos");
    expect(textoLimpo(notas)).toBe("Valor próprio. Av = λ v\nb1");
    expect(legenda({ texto: "x", origem: "transcricao", inicio: 754 })).toBe("Transcrição · [12:34]");
  });

  it("um_link_para_outra_aula_acha_se_pelo_nome_da_pasta", () => {
    const aulas = [{ pasta: "C:\\Aulas\\Empresas\\2026-10-21_Aula 2" }, { pasta: "/a/Empresas/2026-10-28_Opções" }] as any[];
    expect(destinoDe({ ancora: "#2026-10-21-aula-2/fiscalidade", texto: "F" }, aulas)).toEqual({ aula: aulas[0], seccao: { ancora: "fiscalidade", texto: "F" } });
    expect(destinoDe({ ancora: "2026-10-28-op%C3%A7oes/x", texto: "F" }, aulas).aula).toBe(aulas[1]);
    expect(destinoDe({ ancora: "resumo", texto: "R" }, aulas)).toEqual({ aula: null, seccao: { ancora: "resumo", texto: "R" } });
  });
});

describe("exercícios", () => {
  it("geram_se_e_a_resolucao_esta_fechada_ate_se_clicar", async () => {
    await abrir();
    await abrirPainel();
    await separador("Exercícios");
    await carregar("Gerar exercícios", painel());
    expect(texto(painel())).toContain("A criar exercícios…");
    api.acabarEstudo();
    await passar(400);
    expect(conversa().querySelector("h1")!.textContent).toContain("Exercícios");
    const d = conversa().querySelector<HTMLDetailsElement>("details.resolucao")!;
    expect(d.open).toBe(false);
    expect(texto(d.querySelector("summary"))).toBe("Ver resolução");
  });

  it("gerar_outros_pede_confirmacao_e_diz_onde_ficam_os_atuais", async () => {
    await abrir("exercicios");
    await abrirPainel();
    await separador("Exercícios");
    const antes = texto(conversa());
    await carregar("Gerar outros…", painel());
    expect(texto(folha())).toContain("exercicios.anterior.md");
    await carregar("Gerar outros", folha()!);
    expect(pedidos("gerarExercicios").length).toBe(1);
    api.falharEstudo("O Claude Code falhou: rebentou");
    await passar(400);
    // Se falha, ficam à vista os que havia.
    expect(texto(conversa())).toBe(antes);
    expect(texto(q('.estudo [role="alert"]'))).toContain("rebentou");
    await separador("Perguntas");
    expect(q('.estudo [role="alert"]')).toBeNull();
    expect(texto(painel())).toContain("Pergunta o que quiseres");
  });
});

describe("materiais", () => {
  it("listam_se_com_o_nome_e_o_tamanho_abrem_se_e_removem_se_com_confirmacao", async () => {
    await abrir("materiais");
    await separador("Materiais");
    const linhas = () => todos(".materiais li").map(texto);
    expect(linhas()[0]).toContain("Tema 3 - Derivadas.pdf");
    expect(linhas()[0]).toMatch(/2,4 MB/);
    await carregar(/^Abrir .*Tema 3/);
    expect(pedidos("abrirMaterial")[0].id).toBe("slides-professor.pdf");
    const n = linhas().length;
    api.falhar("removerMaterial", { codigo: "material", mensagem: "Não foi possível mandar para a Reciclagem. Não se apagou nada." });
    await carregar(/^Remover .*Tema 3/);
    expect(texto(folha())).toContain("Reciclagem");
    await carregar("Remover", folha()!);
    expect(linhas().length).toBe(n);
    expect(texto(q(".avisos-em-baixo"))).toContain("Não se apagou nada.");
    await carregar(/^Remover .*Tema 3/);
    await carregar("Remover", folha()!);
    expect(linhas().length).toBe(n - 1);
  });

  it("depois_de_juntar_a_uma_aula_com_apontamentos_propoe_gerar_de_novo", async () => {
    await abrir("materiais");
    await separador("Materiais");
    await carregar("Juntar materiais…");
    expect(texto(folha())).toContain("Gerar de novo os apontamentos?");
    expect(texto(folha())).toContain("feitos sem");
    await carregar("Cancelar", folha()!);
    expect(pedidos("gerarApontamentos")).toEqual([]);
    api.falhar("juntarMateriais", { codigo: "caminho", mensagem: "Nada." });
    await carregar("Juntar materiais…");
    expect(folha()).toBeNull();
  });

  it("sem_apontamentos_ou_sem_se_poder_gerar_nao_se_propoe_nada", async () => {
    await abrir("normal", "Integrais");
    await separador("Materiais");
    expect(texto(q("#painel-materiais"))).toContain("Ainda sem materiais");
    await carregar("Juntar materiais…");
    expect(folha()).toBeNull();
    expect(todos(".materiais li").length).toBeGreaterThan(0);
    app.desmontar();
    await abrir("guia", "Pilhas");
    await separador("Materiais");
    await carregar("Juntar materiais…");
    expect(folha()).toBeNull();
  });

  it("largar_um_ficheiro_na_aula_junta_o_e_um_video_continua_a_importar_se", async () => {
    await abrir("normal", "Integrais");
    api.largar(["folha 3.pdf"]);
    await calma();
    expect(pedidos("juntarLargados").length).toBe(1);
    expect(texto(q('[role="tab"][aria-selected="true"]'))).toBe("Materiais");
    expect(texto(q(".materiais"))).toContain("folha 3.pdf");
    api.largar(["aula 6.mp4"]);
    await calma();
    expect(texto(folha())).toContain("aula 6.mp4");
    app.loja.fecharFolha();
    // Sem aula aberta, só vídeos.
    todos(".barra [data-nav]")[0].click();
    await calma();
    api.largar(["folha 4.pdf"]);
    await calma();
    expect(pedidos("juntarLargados").length).toBe(1);
    expect(texto(q(".avisos-em-baixo"))).toContain("Só são aceites vídeos");
  });

  it("o_que_o_recap_diz_ao_juntar_mostra_se_como_vem", async () => {
    await abrir("materiais");
    await separador("Materiais");
    api.proximosJuntados({ pdfs: 0, outros: 0, total: 1, erro: "\"x.exe\" não é um tipo de ficheiro que o Recap saiba ler." });
    await carregar("Juntar materiais…");
    expect(texto(q(".avisos-em-baixo"))).toContain('"x.exe" não é um tipo de ficheiro que o Recap saiba ler.');
    api.proximosJuntados({ pdfs: 0, outros: 0, total: 2, erro: null });
    await carregar("Juntar materiais…");
    expect(texto(q(".avisos-em-baixo"))).toContain("Estes ficheiros já estão nesta aula.");
  });
});

describe("fechar o Recap", () => {
  it("com_uma_aula_a_processar_e_uma_resposta_a_meio_diz_as_duas_coisas", async () => {
    await abrir();
    for (const [motivo, resposta] of [["aProcessar+aEstudar", "ainda está a escrever"], ["aProcessar+respostaPorGuardar", "não a conseguiu guardar"]] as const) {
      api.pedirFecho(motivo);
      await calma();
      expect(texto(folha())).toContain("fica na fila e continua");
      expect(texto(folha())).toContain(resposta);
      // O botão forte é o que não perde nada.
      expect(texto(q(".principal", folha()!))).toBe("Ficar aqui");
      await carregar("Ficar aqui", folha()!);
    }
  });

  it("com_uma_resposta_a_meio_ou_por_guardar_pergunta", async () => {
    await abrir();
    api.pedirFecho("aEstudar");
    await calma();
    expect(texto(folha())).toContain("resposta a meio");
    await carregar("Ficar aqui", folha()!);
    expect(pedidos("fechar")).toEqual([false]);
    api.pedirFecho("respostaPorGuardar");
    await calma();
    expect(texto(folha())).toContain("por guardar");
    await carregar("Fechar e perder", folha()!);
    expect(pedidos("fechar")).toEqual([false, true]);
  });
});
