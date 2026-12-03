// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { montar, type App } from "../src/app";
import { criarSimulado, type Simulado } from "../src/simulado";

let api: Simulado;
let app: App;
const AGORA = new Date(2026, 11, 2, 15);

async function calma(): Promise<void> {
  for (let i = 0; i < 30; i++) await Promise.resolve();
}
async function abrir(caso: string, antes?: (a: Simulado) => void): Promise<void> {
  document.body.innerHTML = '<div id="app"></div>';
  api = criarSimulado(caso, { vivo: false, agora: AGORA });
  antes?.(api);
  app = await montar(document.getElementById("app")!, api, { agora: () => AGORA });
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

const todos = (s: string, em: ParentNode = document) => [...em.querySelectorAll<HTMLElement>(s)];
const texto = (e: Element | null | undefined) => e?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const folha = () => todos('[role="dialog"]').at(-1) ?? null;
const titulo = () => texto(folha()?.querySelector("h2"));
const nome = (e: HTMLElement) => e.getAttribute("aria-label") ?? texto(e);
const botao = (t: string | RegExp, em: ParentNode = folha() ?? document) => todos("button", em).find((b) => (typeof t === "string" ? nome(b) === t : t.test(nome(b)))) as HTMLButtonElement | undefined;
const carregar = async (t: string | RegExp, em?: ParentNode) => {
  const b = botao(t, em);
  if (!b) throw new Error(`não há botão "${t}": ${todos("button", em ?? folha() ?? document).map(nome).join(" | ")}`);
  b.click();
  await calma();
};
const pedidos = (n: string) => api.chamadas.filter((c) => c.nome === n).map((c) => c.pedido);
const SEM_REDE = { codigo: "atualizacao", mensagem: "Não foi possível procurar atualizações. Vê a ligação à internet e tenta outra vez." };
const instalarPelaBarra = async () => {
  if (!folha()) await carregar("Versão nova: 0.2.0");
  await carregar("Instalar e reabrir");
};

describe("ao abrir", () => {
  it("com_uma_versao_nova_mostra_um_botao_na_barra_e_nao_instala_nada", async () => {
    await abrir("atualizacao");
    expect(pedidos("procurarAtualizacao")).toEqual([false]);
    expect(botao("Versão nova: 0.2.0")).toBeTruthy();
    expect([folha(), pedidos("descarregarAtualizacao"), pedidos("instalarAtualizacao")]).toEqual([null, [], []]);
  });

  it("sem_rede_nao_se_ve_nada", async () => {
    // O Recap não devolve erros a esta procura; se algum escapasse, a página também o calava.
    await abrir("atualizacao", (a) => a.falhar("procurarAtualizacao", SEM_REDE));
    expect(pedidos("procurarAtualizacao")).toEqual([false]);
    expect(botao(/Versão nova/)).toBeUndefined();
    expect([app.loja.e.falha, todos('[role="alert"]').length, folha()]).toEqual([null, 0, null]);
  });

  it("sem_chave_publica_nao_se_procura_nem_se_fala_nisso", async () => {
    await abrir("normal");
    expect(pedidos("procurarAtualizacao")).toEqual([]);
    await carregar("Definições (Ctrl+,)");
    expect(texto(folha())).not.toMatch(/atualizaç/i);
  });
});

describe("nas definições", () => {
  it("procura_a_pedido_e_diz_que_esta_em_dia", async () => {
    await abrir("atualizacao-em-dia");
    await carregar("Definições (Ctrl+,)");
    expect(texto(folha())).toContain("Recap 0.1.0");
    await carregar("Procurar atualizações");
    expect(pedidos("procurarAtualizacao")).toEqual([false, true]);
    expect(texto(folha())).toContain("Tens a versão mais recente.");
  });

  it("uma_procura_a_pedido_que_falha_diz_porque", async () => {
    await abrir("atualizacao-sem-rede");
    await carregar("Definições (Ctrl+,)");
    await carregar("Procurar atualizações");
    expect(texto(folha()!.querySelector('[role="alert"]'))).toBe(SEM_REDE.mensagem);
    expect(botao("Procurar atualizações")!.disabled).toBe(false);
  });

  it("com_uma_versao_nova_passa_para_a_folha_dela_e_grava_o_que_se_escrevia", async () => {
    await abrir("atualizacao");
    await carregar("Definições (Ctrl+,)");
    const contexto = document.getElementById("contexto-curso") as HTMLTextAreaElement;
    contexto.value = "Matemática";
    contexto.dispatchEvent(new Event("input", { bubbles: true }));
    await carregar("Instalar a versão 0.2.0…");
    expect([titulo(), todos('[role="dialog"]').length]).toEqual(["Recap 0.2.0", 1]);
    expect(pedidos("mudarPreferencias")).toHaveLength(1);
  });
});

describe("instalar", () => {
  it("diz_o_que_muda_e_so_instala_quando_se_carrega", async () => {
    await abrir("atualizacao");
    await carregar("Versão nova: 0.2.0");
    expect(texto(folha())).toContain("Tens a 0.1.0");
    expect(texto(folha())).toContain("As perguntas ao Claude");
    await carregar("Agora não");
    expect([folha(), pedidos("descarregarAtualizacao")]).toEqual([null, []]);
    await instalarPelaBarra();
    expect([pedidos("descarregarAtualizacao").length, pedidos("instalarAtualizacao")]).toEqual([1, [[]]]);
    expect(texto(folha())).toContain("O Recap vai fechar-se");
  });

  it("com_uma_aula_a_processar_pergunta_antes", async () => {
    await abrir("atualizacao-a-processar");
    await instalarPelaBarra();
    expect(titulo()).toBe("Há uma aula a ser processada");
    expect(texto(folha())).toContain("continua quando voltares a abrir");
    expect(pedidos("instalarAtualizacao")).toEqual([[]]);
    await carregar("Ficar aqui");
    // Nem se instala, nem o Recap pensa que se respondeu a um X.
    expect([pedidos("instalarAtualizacao"), pedidos("fechar")]).toEqual([[[]], []]);
    expect(titulo()).toBe("Recap 0.2.0");
    await carregar("Instalar e reabrir");
    await carregar("Instalar agora");
    expect(pedidos("instalarAtualizacao")).toEqual([[], [], ["aProcessar"]]);
  });

  it("um_motivo_que_apareceu_com_a_pergunta_aberta_pergunta_se_outra_vez", async () => {
    await abrir("atualizacao-a-processar");
    await instalarPelaBarra();
    api.motivosParaNaoInstalar(["porGuardar"]);
    await carregar("Instalar agora");
    expect(titulo()).toBe("Há trabalho feito por guardar");
    await carregar("Instalar agora");
    expect(pedidos("instalarAtualizacao")).toEqual([[], ["aProcessar"], ["porGuardar"]]);
    expect(texto(folha())).toContain("O Recap vai fechar-se");
  });

  it.each([
    [["emEspera"], "Há aulas à espera na fila", "continuam quando o Recap voltar a abrir", "Instalar agora"],
    [["porGuardar"], "Há trabalho feito por guardar", "perde-se", "Instalar agora"],
    [["aEstudar"], "Há uma resposta a meio", "perde-se", "Instalar e perder"],
    [["aExportar"], "Há um PDF a ser criado", "outra vez", "Instalar agora"],
    [["aProcessar", "aEstudar"], "Há trabalho a meio na fila e no painel Estudo", "perde-se", "Instalar e perder"],
    [["emEspera", "aExportar"], "Há trabalho a meio", "PDF", "Instalar agora"],
  ])("avisa de %j", async (motivos, t, diz, sim) => {
    await abrir("atualizacao", (a) => a.motivosParaNaoInstalar(motivos));
    await instalarPelaBarra();
    expect(titulo()).toBe(t);
    expect(texto(folha())).toContain(diz);
    expect(botao(sim)).toBeTruthy();
  });

  it("o_x_da_janela_por_cima_da_pergunta_de_instalar_passa_a_perguntar_se_fecha", async () => {
    await abrir("atualizacao-a-processar");
    await instalarPelaBarra();
    api.pedirFecho("aProcessar");
    await calma();
    await carregar("Fechar o Recap");
    expect([pedidos("fechar"), pedidos("instalarAtualizacao")]).toEqual([[true], [[]]]);
  });

  it("se_nao_se_descarrega_diz_porque_e_deixa_tentar_outra_vez", async () => {
    await abrir("atualizacao-falha");
    await instalarPelaBarra();
    expect(texto(folha()!.querySelector('[role="alert"]'))).toContain("não é o que foi publicado");
    expect(pedidos("instalarAtualizacao")).toEqual([]);
    await carregar("Instalar e reabrir");
    expect(pedidos("instalarAtualizacao")).toEqual([[]]);
  });

  it("fechar_a_folha_a_meio_do_download_desiste_de_instalar", async () => {
    await abrir("atualizacao");
    const chegou = api.adiar("descarregarAtualizacao");
    await instalarPelaBarra();
    expect(texto(folha())).toContain("A descarregar");
    await carregar("Agora não");
    chegou();
    await calma();
    expect(pedidos("instalarAtualizacao")).toEqual([]);
  });

  it("desistir_e_voltar_a_abrir_a_folha_nao_instala_quando_o_download_antigo_acaba", async () => {
    await abrir("atualizacao");
    const chegou = api.adiar("descarregarAtualizacao");
    await instalarPelaBarra();
    await carregar("Agora não");
    await carregar("Versão nova: 0.2.0");
    chegou();
    await calma();
    expect(pedidos("instalarAtualizacao")).toEqual([]);
    expect([titulo(), botao("Instalar e reabrir")!.disabled]).toEqual(["Recap 0.2.0", false]);
  });

  it("o_download_antigo_nao_mexe_na_folha_nova", async () => {
    await abrir("atualizacao");
    const antigo = api.adiar("descarregarAtualizacao");
    await instalarPelaBarra();
    await carregar("Agora não");
    await carregar("Versão nova: 0.2.0");
    const novo = api.adiar("descarregarAtualizacao");
    await carregar("Instalar e reabrir");
    antigo();
    await calma();
    expect([texto(folha()).includes("A descarregar"), pedidos("instalarAtualizacao")]).toEqual([true, []]);
    novo();
    await calma();
    expect(pedidos("instalarAtualizacao")).toEqual([[]]);
  });

  it("com_outra_folha_aberta_entretanto_espera_que_se_carregue_outra_vez", async () => {
    await abrir("atualizacao");
    const chegou = api.adiar("descarregarAtualizacao");
    await instalarPelaBarra();
    app.loja.receberVideos({ videos: [{ id: "v1", nome: "aula.mp4", data: "2026-12-02" }], ignorados: 0, materiais: null });
    chegou();
    await calma();
    expect([titulo(), pedidos("instalarAtualizacao")]).toEqual(["Importar vídeo", []]);
  });
});
