// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { montar, type App } from "../src/app";
import { criarSimulado, type Simulado } from "../src/simulado";
import { CASOS_DOS_AJUSTES } from "../src/simulado-ajustes";

let api: Simulado;
let app: App;
const AGORA = new Date(2026, 11, 2, 15);

async function calma(): Promise<void> {
  for (let i = 0; i < 25; i++) await Promise.resolve();
}
async function abrir(caso = "normal"): Promise<void> {
  document.body.innerHTML = '<div id="app"></div>';
  api = criarSimulado(caso, { vivo: false, agora: AGORA });
  app = await montar(document.getElementById("app")!, api, { agora: () => AGORA });
  await api.demonstrar(app.loja);
  await calma();
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] });
  localStorage.clear();
});
afterEach(() => {
  app?.desmontar();
  vi.useRealTimers();
});

const q = (s: string, em: ParentNode = document) => em.querySelector<HTMLElement>(s);
const todos = (s: string, em: ParentNode = document) => [...em.querySelectorAll<HTMLElement>(s)];
const texto = (e: Element | null | undefined) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const nome = (e: HTMLElement) => e.getAttribute("aria-label") ?? texto(e);
const folha = () => todos('[role="dialog"]').at(-1) ?? null;
const tituloDaFolha = () => texto(q("h2", folha()!));
const botao = (t: string | RegExp, em: ParentNode = folha() ?? document) => todos("button", em).find((b) => (typeof t === "string" ? nome(b) === t : t.test(nome(b)))) as HTMLButtonElement | undefined;
const carregar = async (t: string | RegExp, em?: ParentNode) => {
  const b = botao(t, em);
  if (!b) throw new Error(`não há botão "${t}": ${todos("button", em ?? folha() ?? document).map(nome).join(" | ")}`);
  b.click();
  await calma();
};
const tecla = async (key: string, alvo: Element = document.activeElement ?? document.body, extra: KeyboardEventInit = {}) => {
  alvo.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...extra }));
  await calma();
};
const escrever = async (id: string, t: string, sair = true) => {
  const c = document.getElementById(id) as HTMLInputElement;
  c.focus();
  c.value = t;
  c.dispatchEvent(new Event("input", { bubbles: true }));
  if (sair) c.blur();
  await calma();
};
const separador = async (t: string) => {
  todos('[role="tab"]', folha()!).find((x) => texto(x) === t)!.click();
  await calma();
};
const escolher = async (rotulo: string, opcao: string) => {
  todos('[role="combobox"]', folha()!).find((c) => nome(c).startsWith(rotulo))!.click();
  await calma();
  todos('[role="listbox"] [role="option"]', folha()!).find((x) => texto(x).startsWith(opcao))!.click();
  await calma();
};
const radio = (t: string) => todos('[role="radio"]', folha()!).find((r) => nome(r).startsWith(t))!;
const pedidos = (n: string) => api.chamadas.filter((c) => c.nome === n).map((c) => c.pedido);

describe("as definições", () => {
  it("abrem_se_com_ctrl_virgula_e_no_botao_e_percorrem_se_com_o_teclado", async () => {
    await abrir();
    await tecla(",", document.body, { ctrlKey: true });
    expect(tituloDaFolha()).toBe("Definições");
    expect(todos('[role="tab"]', folha()!).map(texto)).toEqual(["Geral", "Claude", "Transcrição"]);
    const geral = todos('[role="tab"]', folha()!)[0];
    geral.focus();
    await tecla("ArrowRight");
    expect(texto(document.activeElement)).toBe("Claude");
    expect(q('[role="tabpanel"]', folha()!)!.getAttribute("aria-labelledby")).toBe(document.activeElement!.id);
    await tecla("Escape");
    expect(folha()).toBeNull();
    await carregar("Definições (Ctrl+,)", document);
    expect(tituloDaFolha()).toBe("Definições");
  });

  it("preparar_o_recap_continua_e_abre_se_daqui", async () => {
    await abrir();
    await carregar("Definições (Ctrl+,)", document);
    await separador("Claude");
    await carregar("Preparar o Recap…");
    expect(tituloDaFolha()).toBe("Preparar o Recap");
    await carregar("Começar");
    expect(tituloDaFolha()).toBe("Definições");
  });

  it("o_claude_o_modelo_e_o_esforco_mudam_se_logo_e_so_vai_o_que_mudou", async () => {
    await abrir("definicoes");
    await separador("Claude");
    await escolher("Modelo", "Opus 5.5");
    await escolher("Esforço", "Máximo");
    radio("API da Anthropic").click();
    await calma();
    expect(pedidos("mudarDefinicoes")).toEqual([{ modeloClaude: "claude-opus-5-5" }, { esforco: "max" }, { motor: "api" }]);
    expect(texto(folha())).toContain("paga por utilização");
    // As setas andam nas opções, com uma só paragem do Tab.
    radio("API da Anthropic").focus();
    await tecla("ArrowUp");
    expect(radio("Claude Code").getAttribute("aria-checked")).toBe("true");
    expect(document.activeElement).toBe(radio("Claude Code"));
    expect(todos('[role="radio"][tabindex="0"]', folha()!).length).toBe(1);
  });

  it("o_caminho_do_claude_grava_se_ao_sair_do_campo_e_verificar_diz_a_versao", async () => {
    await abrir("definicoes");
    await separador("Claude");
    await escrever("caminho-claude", "C:\\x\\claude.exe", false);
    expect(pedidos("mudarDefinicoes")).toEqual([]);
    document.getElementById("caminho-claude")!.blur();
    await calma();
    expect(pedidos("mudarDefinicoes")).toEqual([{ caminhoClaude: "C:\\x\\claude.exe" }]);
    await carregar("Verificar");
    expect(texto(folha())).toContain("2.1.40");
  });

  it("um_erro_ao_gravar_diz_se_na_folha_e_fica_o_que_estava", async () => {
    await abrir("definicoes");
    await separador("Claude");
    api.falhar("mudarDefinicoes", { codigo: "disco", mensagem: "Não foi possível guardar as definições: o disco está cheio." });
    await escolher("Modelo", "Haiku");
    expect(texto(q('[role="alert"]', folha()!))).toContain("o disco está cheio");
    expect(nome(todos('[role="combobox"]', folha()!)[0])).toContain("Sonnet 5.5");
  });
});

describe("a chave da API", () => {
  const CHAVE = "sk-ant-api03-SEGREDO";

  it("vai_uma_vez_para_o_recap_e_nao_fica_em_lado_nenhum_da_pagina", async () => {
    await abrir("definicoes");
    await separador("Claude");
    radio("API da Anthropic").click();
    await calma();
    const campo = document.getElementById("chave-api") as HTMLInputElement;
    expect([campo.type, campo.autocomplete]).toEqual(["password", "off"]);
    expect(botao("Guardar a chave")!.disabled).toBe(true);
    await escrever("chave-api", CHAVE, false);
    expect(JSON.stringify(app.loja.e)).not.toContain("SEGREDO");
    await carregar("Guardar a chave");
    expect(api.chaveGuardada()).toBe(CHAVE);
    expect(campo.value).toBe("");
    expect(texto(folha())).toContain("Guardada no Gestor de Credenciais do Windows");
    expect(document.documentElement.outerHTML + JSON.stringify(app.loja.e) + JSON.stringify(api.chamadas) + JSON.stringify({ ...localStorage })).not.toContain("SEGREDO");
    await carregar("Remover");
    expect(api.chaveGuardada()).toBeNull();
    expect(document.getElementById("chave-api")).toBeTruthy();
  });

  it("se_nao_se_guarda_diz_porque_e_o_campo_fica_vazio", async () => {
    await abrir("definicoes");
    await separador("Claude");
    radio("API da Anthropic").click();
    await calma();
    api.falhar("guardarChave", { codigo: "chave", mensagem: "Não foi possível guardar a chave: o cofre não abre." });
    await escrever("chave-api", CHAVE, false);
    await tecla("Enter", document.getElementById("chave-api")!);
    expect(texto(q('[role="alert"]', folha()!))).toContain("o cofre não abre");
    expect((document.getElementById("chave-api") as HTMLInputElement).value).toBe("");
    expect(document.documentElement.outerHTML).not.toContain("SEGREDO");
  });

  it("com_uma_guardada_so_se_sabe_que_existe", async () => {
    await abrir("definicoes-chave");
    expect(texto(q('[role="tab"][aria-selected="true"]', folha()!))).toBe("Claude");
    expect(texto(folha())).toContain("Guardada no Gestor de Credenciais do Windows");
    expect(document.getElementById("chave-api")).toBeNull();
  });
});

describe("a pasta das aulas", () => {
  it("escolher_explica_o_que_acontece_e_so_muda_com_um_sim", async () => {
    await abrir("definicoes");
    await carregar("Escolher…");
    expect(tituloDaFolha()).toBe("Usar esta pasta?");
    expect(texto(folha())).toContain("As aulas atuais ficam em C:\\Users\\Ana\\Aulas");
    await carregar("Cancelar");
    expect(pedidos("mudarPasta")).toEqual([]);
    await carregar("Escolher…");
    await carregar("Usar esta pasta");
    expect(pedidos("mudarPasta")).toEqual([false]);
    expect(tituloDaFolha()).toBe("Definições");
    expect(texto(folha())).toContain("D:\\Outras aulas");
    // A biblioteca à vista já é a outra.
    expect(app.loja.todas().map((c) => c.nome)).toEqual(["Física"]);
    expect(app.loja.e.selecao).toBeNull();
    await carregar("Pasta por defeito");
    await carregar("Usar esta pasta");
    expect(pedidos("mudarPasta")).toEqual([false, true]);
    expect(app.loja.todas().length).toBe(3);
  });

  it("com_uma_aula_a_processar_nao_se_muda_e_diz_se_porque", async () => {
    await abrir("pasta-recusada");
    expect(botao("Escolher…")!.disabled).toBe(true);
    expect(texto(folha())).toContain("Espera que a aula em curso acabe para mudar de pasta");
  });

  it("se_o_recap_recusa_diz_se_e_fica_tudo_como_estava", async () => {
    await abrir("definicoes");
    api.falhar("mudarPasta", { codigo: "ocupada", mensagem: "Espera que a aula em curso acabe para mudar de pasta, ou cancela o que está na fila." });
    await carregar("Escolher…");
    await carregar("Usar esta pasta");
    expect(texto(q('[role="alert"]', folha()!))).toContain("Espera que a aula em curso acabe");
    expect(app.loja.todas().length).toBe(3);
  });

  it("a_do_icloud_propoe_se_no_inicio_e_muda_com_um_sim", async () => {
    await abrir("icloud");
    expect(texto(q(".icloud"))).toContain("As tuas aulas estão no iCloud");
    await carregar("Usar esta pasta…");
    expect(tituloDaFolha()).toBe("Usar esta pasta?");
    expect(texto(folha())).toContain("iCloud~pt~danielrodrigues~Recap");
    expect(texto(folha())).toContain("Já tem 2 aulas em 1 cadeira.");
    expect(pedidos("mudarPasta")).toEqual([]);
    await carregar("Usar esta pasta");
    expect(app.loja.todas().map((c) => c.nome)).toEqual(["Física"]);
    expect(q(".icloud")).toBeNull();
    // De volta à de origem, por vontade própria: o Início não insiste, e nas definições continua à mão.
    await carregar("Pasta por defeito");
    await carregar("Usar esta pasta");
    expect(q(".icloud")).toBeNull();
    expect(botao("Usar a do iCloud…")).toBeTruthy();
  });

  it("dizer_que_nao_a_do_icloud_fica_lembrado", async () => {
    await abrir("icloud");
    await carregar("Agora não");
    expect(q(".icloud")).toBeNull();
    app.desmontar();
    await abrir("icloud");
    expect(q(".icloud")).toBeNull();
  });

  it("sem_nada_no_icloud_nao_se_fala_dele", async () => {
    await abrir("definicoes");
    expect(q(".icloud")).toBeNull();
    expect(botao("Usar a do iCloud…")).toBeUndefined();
  });

  it("sem_a_pasta_ainda_se_pode_escolher_outra", async () => {
    await abrir("sem-pasta");
    await carregar("Escolher outra pasta…", document);
    expect(tituloDaFolha()).toBe("Definições");
    await carregar("Escolher…");
    await carregar("Usar esta pasta");
    expect(app.loja.todas().map((c) => c.nome)).toEqual(["Física"]);
  });
});

describe("o curso", () => {
  it("grava_se_so_o_que_se_muda_e_a_barra_acompanha", async () => {
    await abrir("definicoes");
    await escolher("Língua das aulas", "Português");
    await escolher("Calendário", "Trimestres");
    radio("Só por ano").click();
    await calma();
    expect(pedidos("mudarPreferencias")).toEqual([
      { curso: "", pedido: { idioma: "pt" } }, { curso: "", pedido: { inicios: [9, 1, 4] } }, { curso: "", pedido: { organizacao: "ano" } },
    ]);
    expect(app.loja.e.cadeiras!.organizacao).toBe("ano");
    expect(texto(folha())).toContain("1.º trimestre de setembro a dezembro, 2.º de janeiro a março, 3.º de abril a agosto");
    await escolher("Língua das aulas", "Português");
    expect(pedidos("mudarPreferencias").length).toBe(3);
  });

  it("o_texto_do_curso_grava_se_ao_sair_do_campo_e_tambem_ao_fechar_com_esc", async () => {
    await abrir("definicoes");
    await escrever("contexto-curso", "Física, 1.º ano");
    await escrever("contexto-curso", "Física, 2.º ano", false);
    await tecla("Escape");
    expect(folha()).toBeNull();
    expect(pedidos("mudarPreferencias")).toEqual([{ curso: "", pedido: { contexto: "Física, 1.º ano" } }, { curso: "", pedido: { contexto: "Física, 2.º ano" } }]);
  });

  it("se_o_texto_nao_se_grava_a_folha_nao_se_fecha_com_ele", async () => {
    await abrir("definicoes");
    api.falhar("mudarPreferencias", { codigo: "disco", mensagem: "Não foi possível guardar: o disco está cheio." });
    await escrever("contexto-curso", "Física", false);
    await tecla("Escape");
    expect(tituloDaFolha()).toBe("Definições");
    expect((document.getElementById("contexto-curso") as HTMLTextAreaElement).value).toBe("Física");
    await tecla("Escape");
    expect(folha()).toBeNull();
  });

  it("com_o_ficheiro_por_ler_nada_se_muda", async () => {
    await abrir("preferencias-por-ler");
    expect(texto(folha())).toContain("As definições deste curso ainda não se leram");
    expect(q("#contexto-curso")).toBeNull();
    expect(todos('[role="combobox"]', folha()!).length).toBe(0);
    expect(botao("Escolher…")).toBeTruthy();
  });
});

describe("a transcrição", () => {
  it("escolhe_se_descarrega_se_e_apaga_se_um_modelo", async () => {
    await abrir("definicoes");
    await separador("Transcrição");
    expect(radio("Large v3 Turbo").getAttribute("aria-checked")).toBe("true");
    expect(texto(folha())).toContain("Sugerido para este PC");
    await carregar("Descarregar Small");
    expect(pedidos("modeloDescarregarEste")).toEqual(["ggml-small-q5_1.bin"]);
    expect(q('[role="progressbar"]', folha()!)).toBeTruthy();
    for (let i = 0; i < 12; i++) api.avancar();
    await calma();
    radio("Small").click();
    await calma();
    expect(pedidos("mudarDefinicoes")).toEqual([{ modeloWhisper: "ggml-small-q5_1.bin" }]);
    await carregar("Apagar Large v3 Turbo");
    expect(botao("Descarregar Large v3 Turbo")).toBeTruthy();
  });
});

describe("editar a cadeira", () => {
  const abrirCadeira = async () => {
    await abrir();
    todos(".barra [data-nav]").find((b) => texto(b).includes("Cálculo"))!.click();
    await calma();
    await carregar("Editar cadeira…", document);
  };

  it("glossario_lingua_e_cor_e_so_vai_o_que_mudou", async () => {
    await abrirCadeira();
    expect(tituloDaFolha()).toBe("Editar cadeira");
    expect(texto(folha())).toContain("Cálculo");
    const glossario = document.getElementById("cadeira-glossario") as HTMLTextAreaElement;
    expect(glossario.value).toBe("derivada = derivada\n");
    // Num texto com linhas, o Enter é uma linha.
    const e = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    glossario.dispatchEvent(e);
    expect(e.defaultPrevented).toBe(false);
    await escrever("cadeira-glossario", "límite = limite");
    radio("Roxo").click();
    await calma();
    await carregar("Guardar");
    expect(pedidos("guardarCadeira")).toEqual([{ pasta: "C:\\Users\\Ana\\Aulas\\Cálculo", glossario: "límite = limite", idioma: null, cor: 3 }]);
    expect(folha()).toBeNull();
    expect(app.loja.todas().find((c) => c.nome === "Cálculo")!.cor).toBe(3);
  });

  it("um_erro_fica_na_folha_com_o_que_se_escreveu", async () => {
    await abrirCadeira();
    api.falhar("guardarCadeira", { codigo: "porLer", mensagem: "As definições desta cadeira ainda não se leram." });
    await escrever("cadeira-glossario", "novo");
    await carregar("Guardar");
    expect(texto(q('[role="alert"]', folha()!))).toContain("ainda não se leram");
    expect((document.getElementById("cadeira-glossario") as HTMLTextAreaElement).value).toBe("novo");
  });
});

describe("os casos das definições", () => {
  it("nada_de_caixas_do_browser_e_tudo_tem_nome", async () => {
    for (const caso of CASOS_DOS_AJUSTES) {
      await abrir(caso);
      for (const s of ["Geral", "Claude", "Transcrição"]) {
        if (caso.startsWith("definicoes")) await separador(s);
        expect(document.querySelector("select"), caso).toBeNull();
        expect(todos("button, input, textarea").filter((b) => !nome(b) && !q(`label[for="${b.id}"]`)).map((b) => b.outerHTML), caso).toEqual([]);
        const ids = todos("[id]").map((e) => e.id);
        expect(new Set(ids).size, caso).toBe(ids.length);
        for (const e of todos("[aria-labelledby], [aria-describedby], [aria-controls]", folha() ?? document.createElement("i"))) {
          for (const a of ["aria-labelledby", "aria-describedby", "aria-controls"]) {
            const id = e.getAttribute(a);
            if (id) expect(document.getElementById(id), `${caso}: ${a}=${id}`).toBeTruthy();
          }
        }
      }
      app.desmontar();
    }
  });
});

describe("exportar", () => {
  const derivadas = async () => {
    await abrir();
    app.loja.abrirAula(app.loja.todas().flatMap((c) => c.aulas).find((a) => a.tema === "Derivadas")!.chave);
    await calma();
  };
  const exportar = async (opcao: string) => {
    await carregar("Exportar", document);
    todos('[role="menuitem"]').find((m) => texto(m) === opcao)!.click();
    await calma();
  };
  const aviso = () => q(".aviso-exportar");

  it("o_pdf_mostra_que_se_esta_a_criar_e_depois_abre_se_ou_mostra_se_na_pasta", async () => {
    await derivadas();
    const soltar = api.adiar("exportarPdf");
    await exportar("Guardar PDF…");
    expect(texto(aviso())).toContain("A criar o PDF");
    expect(aviso()!.getAttribute("role")).toBe("status");
    expect(botao("Exportar", document)!.disabled).toBe(true);
    soltar();
    await calma();
    expect(texto(aviso())).toContain("Aula 4 - Derivadas.pdf");
    await carregar("Abrir", aviso()!);
    await carregar("Mostrar na pasta", aviso()!);
    expect(pedidos("abrirExportado")).toEqual([{ destino: "d1", naPasta: false }, { destino: "d1", naPasta: true }]);
    await carregar("Fechar o aviso", aviso()!);
    expect(aviso()).toBeNull();
  });

  it("o_markdown_tambem_e_desistir_nao_diz_nada", async () => {
    await derivadas();
    api.desistirDeGuardar();
    await exportar("Guardar Markdown…");
    expect(aviso()).toBeNull();
    await exportar("Guardar Markdown…");
    expect(pedidos("exportarMarkdown")).toEqual(["d1"]);
    expect(texto(aviso())).toContain(".md");
  });

  it("se_falha_diz_porque_e_tenta_se_de_novo_no_mesmo_sitio", async () => {
    await abrir("exportar-falhou");
    expect(aviso()!.getAttribute("role")).toBe("alert");
    expect(texto(aviso())).toContain("Não foi possível criar o PDF");
    await carregar("Tentar de novo", aviso()!);
    expect(pedidos("exportarPdf")).toEqual(["d1", "d1"]);
    expect(pedidos("escolherDestino").length).toBe(1);
    expect(texto(aviso())).toContain("PDF guardado");
  });

  it("a_editar_ou_sem_apontamentos_nao_se_exporta", async () => {
    await derivadas();
    app.loja.mudar({ edicao: { aula: app.loja.aulaDe(app.loja.e.selecao!)! } as never });
    await calma();
    expect(botao("Exportar", document)!.disabled).toBe(true);
    app.loja.mudar({ edicao: null });
    app.loja.abrirAula(app.loja.todas().flatMap((c) => c.aulas).find((a) => a.tema === "Aula 5")!.chave);
    await calma();
    expect(botao("Exportar", document)).toBeUndefined();
  });
});
