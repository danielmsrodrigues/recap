// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { montar, type App } from "../src/app";
import { CASOS, criarSimulado, type Simulado } from "../src/simulado";

let api: Simulado;
let app: App;

async function abrir(caso = "normal"): Promise<void> {
  document.body.innerHTML = '<div id="app"></div>';
  // Sem tempo a passar: cada teste manda o simulado avançar.
  api = criarSimulado(caso, { vivo: false, agora: new Date(2026, 11, 2, 15) });
  app = await montar(document.getElementById("app")!, api, { agora: () => new Date(2026, 11, 2, 15) });
  await calma();
}

/** Deixa acabar os pedidos ao simulado e os desenhos que eles puxam. */
async function calma(): Promise<void> {
  for (let i = 0; i < 12; i++) await Promise.resolve();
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
/** O nome que um leitor de ecrã lê, na parte que aqui interessa. */
const nome = (e: HTMLElement) => e.getAttribute("aria-label") ?? texto(e);
const botao = (t: string | RegExp, em: ParentNode = document) =>
  todos("button", em).find((b) => (typeof t === "string" ? nome(b) === t : t.test(nome(b))));
const carregar = async (t: string | RegExp, em?: ParentNode) => {
  const b = botao(t, em);
  if (!b) throw new Error(`não há botão "${t}": ${todos("button", em ?? document).map(nome).join(" | ")}`);
  b.click();
  await calma();
};
const tecla = async (key: string, alvo: Element = document.activeElement ?? document.body, extra: KeyboardEventInit = {}) => {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...extra });
  alvo.dispatchEvent(e);
  await calma();
  return e;
};
const escrever = async (campo: HTMLElement | null, t: string) => {
  (campo as HTMLInputElement).value = t;
  campo!.dispatchEvent(new Event("input", { bubbles: true }));
  await calma();
};
const aulas = () => todos('.lista [role="option"]');
const aulaDaLista = (t: string) => aulas().find((a) => texto(a).includes(t))!;
const verTranscricao = async () => {
  todos('[role="tab"]').find((t) => texto(t) === "Transcrição")!.click();
  await calma();
};
const cadeira = (n: string) => todos(".barra [data-nav]").find((b) => texto(b).includes(n))!;
const folha = () => q('[role="dialog"]');
const tituloDaFolha = () => texto(document.getElementById(folha()?.getAttribute("aria-labelledby") ?? ""));
const escolher = async (rotulo: string, opcao: string) => {
  const caixa = todos('[role="combobox"]').find((c) => nome(c).startsWith(rotulo))!;
  caixa.click();
  await calma();
  const o = todos('[role="listbox"] [role="option"]', folha() ?? document).find((x) => texto(x).startsWith(opcao));
  if (!o) throw new Error(`não há opção "${opcao}" em "${rotulo}"`);
  o.click();
  await calma();
};
const largar = async (...nomes: string[]) => {
  const e = new Event("drop", { bubbles: true, cancelable: true });
  Object.assign(e, { dataTransfer: { files: nomes.map((n) => new File(["x"], n, { lastModified: new Date(2026, 10, 3, 10).getTime() })), types: ["Files"] } });
  document.body.dispatchEvent(e);
  await calma();
};

describe("as três colunas", () => {
  it("barra_lista_e_inicio", async () => {
    await abrir();
    expect(todos(".barra [data-nav]").slice(0, 4).map((b) => texto(b.querySelector(".nome")))).toEqual(["Início", "Todas as aulas", "Por rever", "Esta semana"]);
    expect(cadeira("Início").getAttribute("aria-current")).toBe("page");
    expect(texto(cadeira("Cálculo"))).toContain("CÁ");
    expect(aulas().length).toBeGreaterThan(3);
    expect(texto(q(".detalhe h1"))).toMatch(/^Tens \d aulas por rever/);
    expect(botao(/Escolher um vídeo/)).toBeTruthy();
  });

  it("cada_aula_mostra_o_tema_a_sigla_o_numero_a_data_e_o_estado", async () => {
    await abrir();
    cadeira("Cálculo").click();
    await calma();
    expect(texto(aulaDaLista("Derivadas"))).toMatch(/^Derivadas CÁ · Aula 4 · 26 nov .*Por rever/);
    expect(q('[title="Revista"]', aulaDaLista("Limites"))).toBeTruthy();
    expect(texto(aulaDaLista("Aula 5"))).toContain("Por transcrever");
  });

  it("a_cadeira_mostra_quantas_faltam_ou_o_visto", async () => {
    await abrir();
    expect(cadeira("Cálculo").title).toBe("5 aulas, 2 por rever");
    expect(texto(q(".conta", cadeira("Cálculo")))).toBe("2 por rever");
    expect(q('[title="Tudo revisto"]', cadeira("Álgebra"))).toBeTruthy();
  });

  it("abrir_uma_aula_mostra_o_cabecalho_e_a_transcricao", async () => {
    await abrir();
    aulaDaLista("Derivadas").click();
    await calma();
    expect(texto(q(".detalhe h1"))).toBe("Aula 4 · Derivadas");
    expect(texto(q(".detalhe .subtitulo"))).toContain("Cálculo · 26 nov 2026");
    expect(aulaDaLista("Derivadas").getAttribute("aria-selected")).toBe("true");
    await verTranscricao();
    const linhas = todos(".transcricao li");
    expect(linhas.length).toBeGreaterThan(3);
    expect(texto(q("time", linhas[0]))).toBe("00:00");
    expect(texto(linhas.find((l) => l.classList.contains("aluno")))).toContain("Aluno");
    expect(botao("Gerar de novo…")).toBeTruthy();
    expect(botao("Abrir pasta")).toBeTruthy();
    expect(todos('[role="tab"]').map(texto)).toEqual(["Apontamentos", "Transcrição", "Materiais"]);
  });

  it("inicio_fecha_a_aula", async () => {
    await abrir();
    aulaDaLista("Derivadas").click();
    await calma();
    cadeira("Início").click();
    await calma();
    expect(texto(q(".detalhe h1"))).toMatch(/^Tens/);
  });

  it("textos_compridos_ou_com_html_ficam_texto", async () => {
    await abrir("nomes");
    expect(document.querySelector("img, script, b")).toBeNull();
    expect(document.body.textContent).toContain("<img src=x onerror=alert(1)>");
  });
});

describe("por rever e revista", () => {
  it("marcar_como_revista_propoe_a_proxima_e_desfaz_se", async () => {
    await abrir();
    cadeira("Por rever").click();
    await calma();
    const antes = aulas().length;
    aulaDaLista("Derivadas").click();
    await calma();
    await carregar("Marcar como revista");
    expect(aulas().length).toBe(antes - 1);
    expect(botao("Revista")!.getAttribute("aria-pressed")).toBe("true");
    const aviso = q(".aviso-revista")!;
    expect(texto(aviso)).toContain("Próxima: ");
    await carregar("Desfazer", aviso);
    expect(aulas().length).toBe(antes);
    expect(q(".aviso-revista")).toBeNull();
    await carregar("Marcar como revista");
    vi.advanceTimersByTime(5100);
    await calma();
    expect(q(".aviso-revista")).toBeNull();
  });

  it("proxima_abre_a_aula_seguinte", async () => {
    await abrir();
    aulaDaLista("Derivadas").click();
    await calma();
    await carregar("Marcar como revista");
    const seguinte = texto(q(".aviso-revista small")).replace("Próxima: ", "");
    await carregar("Próxima", q(".aviso-revista")!);
    expect(texto(q(".detalhe h1"))).toBe(seguinte);
    await verTranscricao();
    expect(todos(".transcricao li").length).toBeGreaterThan(0);
    expect(q(".aviso-revista")).toBeNull();
  });

  it("sem_nada_por_rever_di_lo", async () => {
    await abrir("revisto");
    expect(texto(q(".detalhe h1"))).toBe("Está tudo revisto.");
    cadeira("Por rever").click();
    await calma();
    expect(texto(q(".lista"))).toContain("Está tudo revisto");
  });

  it("se_nao_se_consegue_gravar_fica_como_estava_e_diz_porque", async () => {
    await abrir();
    aulaDaLista("Derivadas").click();
    await calma();
    api.falhar("marcarRevista", { codigo: "disco", mensagem: "Não foi possível guardar: o disco está cheio." });
    await carregar("Marcar como revista");
    expect(texto(q('[role="alert"]'))).toContain("o disco está cheio");
    expect(botao("Marcar como revista")).toBeTruthy();
  });
});

describe("cursos", () => {
  it("o_seletor_so_aparece_com_mais_de_um", async () => {
    await abrir();
    expect(q(".seletor-curso")).toBeNull();
    app.desmontar();
    await abrir("cursos");
    const caixa = q('.seletor-curso [role="combobox"]')!;
    expect(nome(caixa)).toBe("Curso: Engenharia Informática");
    caixa.click();
    await calma();
    expect(todos('.seletor-curso [role="option"]').map(texto)).toEqual(["Engenharia Informática", "Mestrado em Dados", "Curso antigo"]);
    todos('.seletor-curso [role="option"]')[1].click();
    await calma();
    expect(cadeira("Aprendizagem Automática")).toBeTruthy();
    expect(cadeira("Cálculo")).toBeFalsy();
    // Da próxima vez abre no mesmo.
    app.desmontar();
    await abrir("cursos");
    expect(cadeira("Aprendizagem Automática")).toBeTruthy();
  });

  it("muda_se_de_semestre_e_o_mais_recente_vem_primeiro", async () => {
    await abrir("cursos");
    expect(cadeira("Programação")).toBeFalsy();
    await escolher("Semestre", "1.º ano · 2.º semestre");
    expect(cadeira("Programação")).toBeTruthy();
    expect(cadeira("Cálculo")).toBeFalsy();
  });
});

describe("importar", () => {
  it("largar_um_mp4_abre_importar_com_o_titulo_proposto_e_a_cadeira_aberta", async () => {
    await abrir();
    cadeira("Álgebra").click();
    await calma();
    await largar("gravação.mp4");
    expect(tituloDaFolha()).toBe("Importar vídeo");
    expect(texto(folha())).toContain("gravação.mp4");
    expect(nome(q('[role="combobox"]', folha()!)!)).toBe("Cadeira: Álgebra Linear");
    expect(q("#importar-titulo") as HTMLInputElement).toHaveProperty("value", "Aula 3");
    expect(q("#importar-data") as HTMLInputElement).toHaveProperty("value", "2026-11-03");
    // Uma cadeira que já existe tem língua: não se pergunta.
    expect(todos('[role="radiogroup"]').length).toBe(0);
    // O título proposto muda com a cadeira, enquanto não se escrever outro.
    await escolher("Cadeira", "Cálculo");
    expect((q("#importar-titulo") as HTMLInputElement).value).toBe("Aula 6");
    await escrever(q("#importar-titulo"), "Revisões");
    await escolher("Cadeira", "Álgebra Linear");
    expect((q("#importar-titulo") as HTMLInputElement).value).toBe("Revisões");
    await carregar("Adicionar à fila");
    expect(folha()).toBeNull();
    expect(api.chamadas.filter((c) => c.nome === "importarVideo")[0].pedido).toMatchObject({
      curso: "", cadeira: "Álgebra Linear", nova: false, titulo: "Revisões", data: "2026-11-03", gerar: true,
    });
    expect(texto(q(".detalhe h1"))).toBe("Revisões");
    expect(texto(q(".fila"))).toContain("Revisões");
  });

  it("uma_cadeira_nova_pede_a_lingua_sem_a_adivinhar", async () => {
    await abrir("vazia");
    await largar("a.mov");
    expect(nome(q('[role="combobox"]', folha()!)!)).toBe("Cadeira: Nova cadeira…");
    expect((botao("Adicionar à fila") as HTMLButtonElement).disabled).toBe(true);
    await escrever(q("#importar-nova"), "Cálculo");
    const linguas = todos('[role="radio"]', folha()!);
    expect(linguas.map(texto)).toEqual(["Espanhol", "Português", "Inglês", "Francês", "Italiano", "Alemão"]);
    expect(linguas.some((l) => l.getAttribute("aria-checked") === "true")).toBe(false);
    expect((botao("Adicionar à fila") as HTMLButtonElement).disabled).toBe(true);
    expect(texto(folha())).toContain("Falta escolher a língua das aulas");
    linguas[1].click();
    await calma();
    await carregar("Adicionar à fila");
    expect(api.chamadas.find((c) => c.nome === "importarVideo")!.pedido).toMatchObject({ cadeira: "Cálculo", nova: true, idioma: "pt" });
    expect(cadeira("Cálculo")).toBeTruthy();
  });

  it("varios_videos_vem_um_a_seguir_ao_outro_e_os_outros_ficheiros_dizem_se", async () => {
    await abrir();
    await largar("a.mp4", "b.mkv", "notas.docx");
    expect(texto(q('[role="alert"]'))).toContain("Só são aceites vídeos .mp4, .mov, .m4v ou .mkv");
    expect(texto(folha())).toContain("Mais 1 vídeo a seguir");
    await carregar("Saltar este vídeo");
    expect(texto(folha())).toContain("b.mkv");
    await tecla("Escape");
    expect(folha()).toBeNull();
  });

  it("no_fim_de_varios_o_foco_volta_a_quem_abriu", async () => {
    await abrir();
    const b = botao("Importar vídeo")!;
    b.focus();
    await largar("a.mp4", "b.mp4", "c.mp4");
    for (let i = 0; i < 3; i++) {
      expect(folha()!.contains(document.activeElement)).toBe(true);
      await tecla("Escape");
    }
    expect(folha()).toBeNull();
    expect(document.activeElement).toBe(b);
  });

  it("se_a_cadeira_nova_ficou_criada_a_folha_passa_para_ela", async () => {
    await abrir("vazia");
    await largar("a.mp4");
    await escrever(q("#importar-nova"), "Cálculo");
    todos('[role="radio"]', folha()!)[1].click();
    await calma();
    api.falharDepoisDaCadeira();
    await carregar("Adicionar à fila");
    expect(texto(q('[role="alert"]', folha()!))).toContain("o disco está cheio");
    expect(nome(q('[role="combobox"]', folha()!)!)).toBe("Cadeira: Cálculo");
    await carregar("Adicionar à fila");
    expect(folha()).toBeNull();
  });

  it("um_erro_ao_importar_fica_na_folha_com_o_que_se_escreveu", async () => {
    await abrir();
    await largar("mudo.mp4");
    api.falhar("importarVideo", { codigo: "video", mensagem: "Este vídeo não tem som." });
    await carregar("Adicionar à fila");
    expect(texto(q('[role="alert"]', folha()!))).toBe("Este vídeo não tem som.");
  });

  it("ctrl_o_abre_a_janela_do_sistema", async () => {
    await abrir();
    expect((await tecla("o", document.body, { ctrlKey: true })).defaultPrevented).toBe(true);
    expect(tituloDaFolha()).toBe("Importar vídeo");
    await tecla("Enter", q("#importar-titulo")!);
    expect(folha()).toBeNull();
    expect(api.chamadas.some((c) => c.nome === "importarVideo")).toBe(true);
  });
});

describe("procurar", () => {
  it("mostra_o_trecho_e_abre_no_momento", async () => {
    await abrir();
    const e = await tecla("f", document.body, { ctrlKey: true });
    expect(e.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(q("#procurar"));
    await escrever(q("#procurar"), "DERIVADA");
    vi.advanceTimersByTime(300);
    await calma();
    const r = todos(".resultado");
    expect(r.length).toBeGreaterThan(1);
    const daTranscricao = r.find((x) => x.querySelector("time"))!;
    expect(texto(q("mark", daTranscricao))).toBe("derivada");
    daTranscricao.click();
    await calma();
    expect(texto(q(".detalhe h1"))).toBe("Aula 4 · Derivadas");
    const alvo = q(".transcricao li.alvo")!;
    expect(texto(q("time", alvo))).toBe(texto(q("time", daTranscricao)));
    await tecla("Escape", q("#procurar")!);
    expect((q("#procurar") as HTMLInputElement).value).toBe("");
    expect(todos(".resultado").length).toBe(0);
  });

  it("um_resultado_de_outro_semestre_larga_a_cadeira_que_estava_escolhida", async () => {
    await abrir("cursos");
    cadeira("Cálculo").click();
    await calma();
    await escrever(q("#procurar"), "ciclos");
    vi.advanceTimersByTime(300);
    await calma();
    q(".resultado")!.click();
    await escrever(q("#procurar"), "");
    expect(cadeira("Todas as aulas").getAttribute("aria-current")).toBe("page");
    expect(aulaDaLista("Ciclos").getAttribute("aria-selected")).toBe("true");
  });

  it("sem_resultados_di_lo", async () => {
    await abrir();
    await escrever(q("#procurar"), "xyz");
    vi.advanceTimersByTime(300);
    await calma();
    expect(texto(q(".lista"))).toContain("Nada encontrado em nenhuma aula.");
  });
});

describe("a fila", () => {
  it("um_trabalho_falhado_mostra_o_erro_e_tentar_de_novo", async () => {
    await abrir("falhou");
    const linha = q(".fila button")!;
    expect(texto(linha)).toContain("Falhou");
    linha.click();
    await calma();
    const cartao = q(".trabalho")!;
    expect(texto(q('[role="alert"]', cartao))).toContain("O vídeo desta aula não foi encontrado");
    expect(texto(q(".etapa.falhou", cartao))).toContain("Extrair áudio");
    await carregar("Tentar de novo", cartao);
    expect(api.chamadas.some((c) => c.nome === "filaRepetir")).toBe(true);
    expect(texto(q(".trabalho"))).toContain("Em espera na fila");
  });

  it("o_progresso_e_o_texto_chegam_enquanto_corre", async () => {
    await abrir("a-gerar");
    q(".fila button")!.click();
    await calma();
    expect(texto(q(".etapa.emCurso"))).toContain("Gerar apontamentos");
    const aChegar = () => app.loja.notasAMostrar()!;
    const antes = aChegar().md;
    expect([aChegar().emStreaming, antes.length > 0]).toEqual([true, true]);
    api.avancar();
    await calma();
    expect(aChegar().md.length).toBeGreaterThan(antes.length);
    await carregar("Cancelar", q(".trabalho")!);
    expect(texto(q(".trabalho"))).toContain("Cancelado");
  });

  it("a_transcrever_tem_barra_de_progresso_com_nome", async () => {
    await abrir("a-transcrever");
    q(".fila button")!.click();
    await calma();
    const barra = q('.trabalho [role="progressbar"]')!;
    expect(barra.getAttribute("aria-valuenow")).toBe("42");
    expect(barra.getAttribute("aria-label")).toBe("Transcrever");
    expect(texto(q(".fila button"))).toContain("Transcrever · 42%");
  });

  it("quando_acaba_rele_se_a_aula_e_ficam_os_avisos", async () => {
    await abrir("a-gerar");
    q(".fila button")!.click();
    await calma();
    api.acabar(["Não foi possível desenhar as páginas 3 e 4 do PDF Tema 1: x"]);
    await calma();
    expect(q(".fila")).toBeNull();
    expect(texto(q(".trabalho .avisos"))).toContain("páginas 3 e 4");
    expect(botao("Gerar de novo…")).toBeTruthy();
    await carregar("Fechar", q(".trabalho")!);
    expect(q(".trabalho")).toBeNull();
  });

  it("o_claude_em_pausa_diz_se_uma_vez_e_retoma_se", async () => {
    await abrir("pausa");
    const faixa = q(".faixas")!;
    expect(texto(faixa)).toContain("Os apontamentos das outras aulas esperam até tentares de novo");
    await carregar("Tentar de novo", faixa);
    expect(api.chamadas.some((c) => c.nome === "filaRetomar")).toBe(true);
    expect(texto(q(".faixas"))).not.toContain("esperam até tentares");
  });

  it("os_avisos_da_fila_mostram_se_e_fecham_se", async () => {
    await abrir("avisos");
    expect(texto(q(".faixas"))).toContain("já não está na pasta das aulas e saiu da fila");
    await carregar(/^Fechar/, q(".faixas")!);
    expect(api.chamadas.some((c) => c.nome === "filaEsquecerAvisos")).toBe(true);
  });

  it("um_trabalho_de_uma_aula_que_nao_se_le_tambem_se_abre_e_se_fecha", async () => {
    await abrir("por-ler");
    const linha = todos(".fila button")[0];
    expect(texto(linha)).toContain("Aula 3");
    linha.click();
    await calma();
    expect(texto(q(".detalhe h1"))).toBe("Aula 3");
    await carregar("Fechar", q(".trabalho")!);
    expect(q(".fila")).toBeNull();
    expect(texto(q(".detalhe h1"))).toMatch(/^Tens/);
  });

  it("fechar_um_trabalho_com_o_que_falta_gravar_pergunta_primeiro", async () => {
    await abrir("por-gravar");
    q(".fila button")!.click();
    await calma();
    await carregar("Fechar", q(".trabalho")!);
    expect(tituloDaFolha()).toBe("Perder o trabalho que falta gravar?");
    await carregar("Cancelar", folha()!);
    expect(api.chamadas.some((c) => c.nome === "filaRemover")).toBe(false);
    await carregar("Fechar", q(".trabalho")!);
    await carregar("Fechar e perder", folha()!);
    expect(q(".trabalho")).toBeNull();
  });

  it("trabalhos_de_outro_curso_so_se_contam", async () => {
    await abrir("cursos");
    expect(texto(q(".fila"))).toContain("1 aula noutro curso");
    expect(todos(".fila button").length).toBe(0);
  });
});

describe("a aula", () => {
  it("gerar_pela_primeira_vez_vai_direto_e_de_novo_pergunta", async () => {
    await abrir();
    aulaDaLista("Integrais").click();
    await calma();
    await carregar("Gerar apontamentos");
    expect(api.chamadas.some((c) => c.nome === "gerarApontamentos")).toBe(true);
    aulaDaLista("Derivadas").click();
    await calma();
    await carregar("Gerar de novo…");
    expect(tituloDaFolha()).toBe("Gerar de novo os apontamentos?");
    expect(texto(folha())).toContain("apontamentos.anterior.md");
    expect(texto(folha())).toContain("fizeste alterações à mão");
    const antes = api.chamadas.length;
    await tecla("Escape");
    expect(folha()).toBeNull();
    expect(api.chamadas.length).toBe(antes);
    await carregar("Gerar de novo…");
    await carregar("Gerar de novo", folha()!);
    expect(api.chamadas.at(-1)!.nome === "filaEstado" || api.chamadas.some((c, i) => i >= antes && c.nome === "gerarApontamentos")).toBe(true);
  });

  it("apontamentos_do_mac_com_guia_nao_se_geram_e_diz_se_porque", async () => {
    await abrir("guia");
    aulaDaLista("Pilhas").click();
    await calma();
    expect((botao("Gerar de novo…") as HTMLButtonElement).disabled).toBe(true);
    expect(texto(q(".detalhe"))).toContain("Volta a gerá-los no Mac");
    // Com guia mas sem apontamentos do Mac, avisa-se antes.
    aulaDaLista("Filas").click();
    await calma();
    await carregar("Gerar apontamentos…");
    expect(texto(folha())).toContain("ainda não o usa");
    await carregar("Gerar apontamentos", folha()!);
    expect(api.chamadas.some((c) => c.nome === "gerarApontamentos")).toBe(true);
  });

  it("um_video_que_nao_se_encontra_localiza_se", async () => {
    await abrir("falhou");
    q(".fila button")!.click();
    await calma();
    expect(texto(q(".video-em-falta"))).toContain("foi movido ou apagado");
    await carregar("Localizar vídeo…");
    expect(api.chamadas.some((c) => c.nome === "localizarVideo")).toBe(true);
    expect(q(".video-em-falta")).toBeNull();
  });

  it("ja_transcrita_o_video_em_falta_nao_incomoda", async () => {
    await abrir("mac");
    aulaDaLista("Determinantes").click();
    await calma();
    await verTranscricao();
    expect(todos(".transcricao li").length).toBeGreaterThan(0);
    expect(q(".video-em-falta")).toBeNull();
  });

  it("sem_transcricao_e_com_video_pode_transcrever_se", async () => {
    await abrir();
    aulaDaLista("Aula 5").click();
    await calma();
    expect(texto(q(".detalhe"))).toContain("Esta aula ainda não foi transcrita.");
    await carregar("Transcrever");
    expect(api.chamadas.find((c) => c.nome === "transcrever")!.pedido).toMatchObject({ gerar: true });
  });

  it("transcrever_respeita_a_escolha_de_nao_gerar_apontamentos", async () => {
    localStorage.setItem("gerarApontamentos", "nao");
    await abrir();
    aulaDaLista("Aula 5").click();
    await calma();
    await carregar("Transcrever");
    expect(api.chamadas.find((c) => c.nome === "transcrever")!.pedido).toMatchObject({ gerar: false });
  });

  it("transcrever_uma_aula_que_ja_tem_apontamentos_pergunta_antes_de_os_trocar", async () => {
    await abrir("mac");
    aulaDaLista("Determinantes").click();
    await calma();
    // Apagou-se o transcricao.json para a transcrever outra vez: os apontamentos ficaram.
    const semTranscricao = { ...app.loja.e.aberta!, transcricao: null, video: { nome: "v.mp4", caminho: "C:\\v.mp4", existe: true } };
    app.loja.mudar({ aberta: semTranscricao, separador: "transcricao" });
    await calma();
    const transcritas = () => api.chamadas.filter((c) => c.nome === "transcrever").map((c) => c.pedido);
    await carregar("Transcrever", q(".detalhe")!);
    expect(tituloDaFolha()).toBe("Gerar de novo os apontamentos?");
    expect(texto(folha())).toContain("apontamentos.anterior.md");
    expect(texto(folha())).not.toContain("A transcrição e os slides são reutilizados");
    expect(transcritas()).toEqual([]);
    await carregar("Cancelar", folha()!);
    expect(transcritas()).toEqual([]);
    await carregar("Transcrever", q(".detalhe")!);
    await carregar("Transcrever e gerar de novo", folha()!);
    expect(transcritas()).toMatchObject([{ gerar: true }]);
  });

  it("com_apontamentos_que_so_o_mac_pode_refazer_transcreve_so", async () => {
    await abrir("mac");
    aulaDaLista("Determinantes").click();
    await calma();
    app.loja.mudar({ aberta: { ...app.loja.e.aberta!, transcricao: null, video: { nome: "v.mp4", caminho: "C:\\v.mp4", existe: true }, gerar: { pode: false, aviso: "No Mac." } }, separador: "transcricao" });
    await calma();
    await carregar("Transcrever", q(".detalhe")!);
    expect(api.chamadas.find((c) => c.nome === "transcrever")!.pedido).toMatchObject({ gerar: false });
  });

  it("uma_transcricao_que_nao_se_le_nao_se_confunde_com_nenhuma", async () => {
    await abrir("por-ler");
    aulaDaLista("Ondas").click();
    await calma();
    await verTranscricao();
    expect(texto(q(".detalhe"))).toContain("não se consegue ler o ficheiro transcricao.json");
    expect(botao("Transcrever")).toBeFalsy();
  });
});

describe("marcas do professor", () => {
  it("a_aula_com_pdfs_tem_o_documento_e_a_cadeira_com_guia_o_livro", async () => {
    await abrir();
    const comPdf = aulaDaLista("Derivadas").querySelector<HTMLElement>(".pdf")!;
    expect(comPdf.title).toBe("Tem PDFs do professor");
    expect(texto(comPdf)).toContain("PDF");
    expect(q(".pdf", aulaDaLista("Limites"))).toBeNull();
    expect(q('[title="Tem guia de estudo"]', cadeira("Cálculo"))).toBeTruthy();
    expect(q('[title="Tem guia de estudo"]', cadeira("Álgebra"))).toBeNull();
    // Quem ouve também sabe.
    expect(comPdf.textContent).toContain("Tem PDFs do professor");
    expect(q('[title="Tem guia de estudo"]', cadeira("Cálculo"))!.textContent).toContain("Tem guia de estudo");
  });
});

describe("o que não se lê", () => {
  it("cadeiras_aulas_e_preferencias_por_ler_estao_a_vista", async () => {
    await abrir("por-ler");
    expect(texto(q(".faixas"))).toContain("As definições deste curso ainda não se leram");
    expect(texto(q(".faixas"))).toContain("1 aula ainda não se consegue ler. Está na cadeira dela, ao fundo da lista.");
    expect(q('[title^="Não se consegue ler esta cadeira"]', cadeira("Química"))).toBeTruthy();
    cadeira("Física").click();
    await calma();
    expect(texto(q(".por-ler"))).toContain("2026-11-20_Aula 3");
    expect(texto(q(".por-ler"))).toContain("ainda não se consegue ler");
    await carregar(/Abrir pasta/, q(".por-ler")!);
    expect(api.chamadas.some((c) => c.nome === "mostrarPasta")).toBe(true);
  });

  it("se_a_pasta_nao_se_le_diz_se_e_tenta_se_de_novo", async () => {
    await abrir("erro");
    expect(texto(q('[role="alert"]'))).toContain("Não foi possível ler a pasta das aulas");
    api.reparar();
    await carregar("Tentar de novo");
    expect(aulas().length).toBeGreaterThan(0);
  });

  it("sem_a_pasta_das_aulas_nao_parece_vazia_nem_deixa_importar_e_volta_sozinha", async () => {
    await abrir("sem-pasta");
    expect(texto(q(".detalhe"))).toContain("A pasta das aulas não está acessível");
    expect(texto(q(".detalhe"))).toContain("C:\\Users\\Ana\\Aulas");
    expect(document.body.textContent).not.toContain("Começa pela primeira aula");
    expect(aulas().length).toBe(0);
    expect(q("#procurar")).toBeNull();
    expect((botao("Importar vídeo") as HTMLButtonElement).disabled).toBe(true);
    await tecla("o", document.body, { ctrlKey: true });
    expect(api.chamadas.some((c) => c.nome === "escolherVideos")).toBe(false);
    await largar("a.mp4");
    expect(folha()).toBeNull();
    expect(texto(q(".aviso-em-baixo"))).toContain("não está acessível");
    api.reparar();
    await carregar("Tentar de novo", q(".detalhe")!);
    expect(aulas().length).toBeGreaterThan(0);
    expect((botao("Importar vídeo") as HTMLButtonElement).disabled).toBe(false);
  });

  it("se_a_pasta_sai_a_meio_a_lista_antiga_sai_do_ecra_e_volta_com_ela", async () => {
    await abrir();
    aulaDaLista("Derivadas").click();
    await calma();
    api.tirarPasta();
    await calma();
    expect(aulas().length).toBe(0);
    expect(texto(q(".detalhe"))).toContain("A pasta das aulas não está acessível");
    api.reparar();
    api.mudarPorFora();
    await calma();
    expect(aulaDaLista("Derivadas")).toBeTruthy();
  });

  it("um_pedido_que_da_com_a_pasta_em_falta_mostra_o_mesmo_ecra", async () => {
    await abrir();
    aulaDaLista("Derivadas").click();
    await calma();
    api.tirarPasta(true);
    await carregar("Abrir pasta");
    await calma();
    expect(texto(q(".detalhe"))).toContain("A pasta das aulas não está acessível");
  });

  it("sem_aulas_nenhumas_mostra_por_onde_comecar", async () => {
    await abrir("vazia");
    expect(texto(q(".detalhe h1"))).toBe("Começa pela primeira aula.");
    expect(botao(/Escolher um vídeo/)).toBeTruthy();
  });

  it("a_cor_do_windows_entra_assim_que_se_sabe", async () => {
    document.body.innerHTML = '<div id="app"></div>';
    api = criarSimulado("normal", { vivo: false, cores: { claro: "#804000", escuro: "#ffd000" } });
    const soltar = api.adiar("cadeiras");
    const aAbrir = montar(document.getElementById("app")!, api);
    await calma();
    expect(document.documentElement.style.getPropertyValue("--acento-claro")).toBe("#804000");
    expect(document.documentElement.style.getPropertyValue("--sobre-acento-escuro")).toBe("#000");
    soltar();
    app = await aAbrir;
    document.documentElement.removeAttribute("style");
  });

  it("f5_e_as_mudancas_na_pasta_releem", async () => {
    await abrir();
    const quantas = () => api.chamadas.filter((c) => c.nome === "cadeiras").length;
    const antes = quantas();
    expect((await tecla("F5", document.body)).defaultPrevented).toBe(true);
    expect(api.chamadas.some((c) => c.nome === "atualizar")).toBe(true);
    expect(quantas()).toBe(antes + 1);
    api.mudarPorFora();
    await calma();
    expect(quantas()).toBe(antes + 2);
    expect(aulaDaLista("Chegou da nuvem")).toBeTruthy();
  });
});

describe("preparar o Recap", () => {
  it("abre_sozinho_na_primeira_vez_com_os_dois_passos", async () => {
    await abrir("primeira-vez");
    expect(tituloDaFolha()).toBe("Preparar o Recap");
    const passos = todos(".passo", folha()!);
    expect(passos.length).toBe(2);
    expect(texto(passos[0])).toContain("irm https://claude.ai/install.ps1 | iex");
    expect(texto(passos[1])).toContain("574 MB");
    api.instalarClaude(false);
    await carregar("Verificar", passos[0]);
    expect(texto(todos(".passo", folha()!)[0])).toContain("Falta iniciar sessão");
    api.instalarClaude(true);
    await carregar("Verificar");
    expect(texto(todos(".passo", folha()!)[0])).toContain("Instalado e com sessão iniciada.");
  });

  it("uma_verificacao_que_falhou_nao_passa_a_verde_sozinha", async () => {
    await abrir("claude-parado");
    const passo = () => todos(".passo", folha()!)[0];
    await carregar("Verificar", passo());
    expect(texto(passo())).toContain("não respondeu");
    // O download a andar e a janela a voltar à frente voltam a perguntar, sem verificar.
    await carregar("Descarregar");
    api.avancar();
    window.dispatchEvent(new Event("focus"));
    await calma();
    expect(texto(passo())).toContain("não respondeu");
    expect(passo().classList.contains("feito")).toBe(false);
    api.instalarClaude(true);
    await carregar("Verificar", passo());
    expect(passo().classList.contains("feito")).toBe(true);
  });

  it("copiar_um_comando_diz_se_conseguiu", async () => {
    await abrir("primeira-vez");
    const escreverLa = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: escreverLa } });
    await carregar(/^Copiar irm/);
    expect(escreverLa).toHaveBeenCalledWith("irm https://claude.ai/install.ps1 | iex");
    expect(texto(q(".comando [role=status]"))).toBe("Copiado");
    escreverLa.mockRejectedValueOnce(new Error("não"));
    await carregar(/^Copiar irm/);
    expect(texto(q(".comando [role=status]"))).toContain("Não foi possível copiar");
  });

  it("descarregar_mostra_o_progresso_cancela_e_continua", async () => {
    await abrir("primeira-vez");
    await carregar("Descarregar");
    api.avancar();
    await calma();
    const barra = q('.passo [role="progressbar"]')!;
    expect(Number(barra.getAttribute("aria-valuenow"))).toBeGreaterThan(0);
    await carregar("Cancelar");
    expect(q('.passo [role="progressbar"]')).toBeNull();
    expect(texto(folha())).toContain("fica guardado");
    await carregar("Continuar");
    for (let i = 0; i < 12; i++) api.avancar();
    await calma();
    expect(texto(todos(".passo", folha()!)[1])).toContain("Descarregado.");
  });

  it("com_tudo_pronto_nao_abre_e_volta_se_a_ele_pelas_definicoes", async () => {
    await abrir();
    expect(folha()).toBeNull();
    await tecla(",", document.body, { ctrlKey: true });
    await carregar("Preparar o Recap…", folha()!);
    await calma();
    expect(todos('[role="dialog"]').length).toBe(2);
    app.loja.fecharFolha("definicoes");
    await calma();
    expect(tituloDaFolha()).toBe("Preparar o Recap");
    await carregar("Começar");
    expect(folha()).toBeNull();
  });
});

describe("respostas fora de ordem", () => {
  const derivadasRevista = () => !!q('[title="Revista"]', aulaDaLista("Derivadas"));

  it("marcar_como_revista_nao_se_desfaz_com_uma_leitura_que_ja_vinha_a_caminho", async () => {
    await abrir();
    aulaDaLista("Derivadas").click();
    await calma();
    const soltar = api.adiar("cadeiras");
    api.mudarPorFora();
    await calma();
    await carregar("Marcar como revista");
    expect(derivadasRevista()).toBe(true);
    soltar();
    await calma();
    expect(derivadasRevista()).toBe(true);
    // E o que mudou por fora também chegou.
    expect(aulaDaLista("Chegou da nuvem")).toBeTruthy();
  });

  it("as_releituras_juntam_se_uma_de_cada_vez_e_mais_uma", async () => {
    await abrir();
    const soltar = api.adiar("cadeiras");
    const quantas = () => api.chamadas.filter((c) => c.nome === "cadeiras").length;
    const antes = quantas();
    for (let i = 0; i < 5; i++) await tecla("F5", document.body);
    expect(quantas()).toBe(antes + 1);
    soltar();
    await calma();
    await calma();
    expect(quantas()).toBe(antes + 2);
  });

  it("uma_leitura_do_curso_antigo_nao_o_traz_de_volta", async () => {
    await abrir("cursos");
    const soltar = api.adiar("cadeiras");
    await tecla("F5", document.body);
    await escolher("Curso", "Mestrado em Dados");
    soltar();
    await calma();
    await calma();
    expect(nome(q('.seletor-curso [role="combobox"]')!)).toBe("Curso: Mestrado em Dados");
    expect(cadeira("Aprendizagem Automática")).toBeTruthy();
  });

  it("localizar_o_video_de_uma_aula_nao_tira_o_conteudo_de_outra", async () => {
    await abrir("falhou");
    q(".fila button")!.click();
    await calma();
    const soltarVideo = api.adiar("localizarVideo");
    await carregar("Localizar vídeo…");
    const soltarAula = api.adiar("aula");
    aulaDaLista("Derivadas").click();
    await calma();
    soltarVideo();
    await calma();
    soltarAula();
    await calma();
    expect(texto(q(".detalhe h1"))).toBe("Aula 4 · Derivadas");
    await verTranscricao();
    expect(todos(".transcricao li").length).toBeGreaterThan(0);
  });

  it("a_preparacao_le_se_uma_de_cada_vez_e_a_ultima_conta", async () => {
    await abrir("primeira-vez");
    const soltar = api.adiar("preparacao");
    const quantas = () => api.chamadas.filter((c) => c.nome === "preparacao").length;
    const antes = quantas();
    window.dispatchEvent(new Event("focus"));
    api.instalarClaude(true);
    window.dispatchEvent(new Event("focus"));
    window.dispatchEvent(new Event("focus"));
    await calma();
    expect(quantas()).toBe(antes + 1);
    soltar();
    await calma();
    expect(quantas()).toBe(antes + 2);
    expect(texto(todos(".passo", folha()!)[0])).toContain("Instalado e com sessão iniciada.");
  });
});

describe("caminhos escritos de outra forma", () => {
  it("o_trabalho_e_da_aula_mesmo_com_outra_caixa_e_outros_acentos", async () => {
    await abrir("caminhos");
    expect(texto(aulaDaLista("Derivadas"))).toContain("A processar…");
    q(".fila button")!.click();
    await calma();
    expect(texto(q(".detalhe h1"))).toBe("Aula 4 · Derivadas");
    expect(aulaDaLista("Derivadas").getAttribute("aria-selected")).toBe("true");
    expect(q(".trabalho")).toBeTruthy();
    expect(app.loja.notasAMostrar()!.md).toContain("Séries");
  });
});

describe("os botões da aula numa coluna estreita", () => {
  const menu = () => q("#mais-acoes")!;
  const itens = () => todos('#mais-acoes-menu [role="menuitem"]');

  it("o_menu_tem_o_que_a_coluna_estreita_esconde_e_anda_se_nele_com_o_teclado", async () => {
    await abrir();
    aulaDaLista("Derivadas").click();
    await calma();
    expect([nome(menu()), menu().getAttribute("aria-haspopup")]).toEqual(["Mais ações", "menu"]);
    const escondidos = todos(".cabecalho .so-com-largura").map((b) => nome(b.matches("button") ? b : b.querySelector("button")!));
    expect(escondidos).toEqual(["Gerar de novo…", "Exportar", "Abrir pasta"]);
    menu().focus();
    await tecla("ArrowDown");
    expect(itens().map(texto)).toEqual(["Gerar de novo…", "Guardar PDF…", "Guardar Markdown…", "Abrir pasta"]);
    expect(document.activeElement).toBe(itens()[0]);
    await tecla("End");
    await tecla("Enter");
    expect(api.chamadas.at(-1)!.nome).toBe("mostrarPasta");
    expect(document.activeElement).toBe(menu());
  });

  it("um_item_que_agora_nao_se_pode_usar_diz_o_e_nao_faz_nada", async () => {
    await abrir("a-escrever");
    aulaDaLista("Derivadas").click();
    await calma();
    menu().click();
    await calma();
    const [gerar] = itens();
    expect(gerar.getAttribute("aria-disabled")).toBe("true");
    gerar.click();
    await calma();
    expect([folha(), itens().length]).toEqual([null, 4]);
  });

  it("sem_apontamentos_nao_ha_nada_a_esconder", async () => {
    await abrir();
    aulaDaLista("Integrais").click();
    await calma();
    expect([q("#mais-acoes"), todos(".cabecalho .so-com-largura").length]).toEqual([null, 0]);
    expect(botao("Abrir pasta")).toBeTruthy();
  });
});

describe("fechar", () => {
  it("diz_ao_recap_que_a_pergunta_esta_a_vista_de_cada_vez_que_ele_pergunta", async () => {
    await abrir("a-transcrever");
    const vistos = () => api.chamadas.filter((c) => c.nome === "fechoVisto").length;
    api.pedirFecho("aProcessar");
    await calma();
    expect(vistos()).toBe(1);
    api.pedirFecho("aProcessar");
    await calma();
    expect([vistos(), todos('[role="dialog"]').length]).toEqual([2, 1]);
    // Entretanto passou a haver trabalho por guardar: a pergunta passa a ser essa.
    api.pedirFecho("porGuardar");
    await calma();
    expect([vistos(), todos('[role="dialog"]').length]).toEqual([3, 1]);
    expect(texto(folha())).toContain("perde-se");
  });

  it("com_uma_aula_a_meio_pergunta_e_diz_que_continua", async () => {
    await abrir("a-transcrever");
    api.pedirFecho("aProcessar");
    await calma();
    expect(tituloDaFolha()).toBe("Há uma aula a ser processada");
    expect(texto(folha())).toContain("quando voltares a abrir");
    await carregar("Ficar aqui");
    expect(api.chamadas.at(-1)).toMatchObject({ nome: "fechar", pedido: false });
    api.pedirFecho("porGuardar");
    await calma();
    expect(texto(folha())).toContain("perde-se");
    await carregar("Fechar o Recap");
    expect(api.chamadas.at(-1)).toMatchObject({ nome: "fechar", pedido: true });
  });

  it("um_motivo_que_apareceu_com_a_pergunta_aberta_pergunta_se_outra_vez", async () => {
    await abrir("a-transcrever");
    api.pedirFecho("aProcessar");
    await calma();
    api.motivoParaNaoFechar("porGuardar");
    await carregar("Fechar o Recap");
    expect([tituloDaFolha(), api.fechou()]).toEqual(["Há trabalho feito por guardar", false]);
    await carregar("Fechar o Recap");
    expect([folha(), api.fechou()]).toEqual([null, true]);
  });
});

describe("teclado e leitores de ecrã", () => {
  it("as_setas_andam_na_lista_e_na_barra", async () => {
    await abrir();
    aulas()[0].focus();
    await tecla("ArrowDown");
    expect(aulas()[1].getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(aulas()[1]);
    await tecla("End");
    expect(document.activeElement).toBe(aulas().at(-1));
    await tecla("Home");
    await tecla("ArrowUp");
    expect(document.activeElement).toBe(aulas()[0]);
    // Só uma paragem do Tab em cada lista.
    expect(aulas().filter((a) => a.tabIndex === 0).length).toBe(1);
    cadeira("Início").focus();
    await tecla("ArrowDown");
    expect(cadeira("Todas as aulas").getAttribute("aria-current")).toBe("page");
    expect(document.activeElement).toBe(cadeira("Todas as aulas"));
    expect(todos(".barra [data-nav]").filter((b) => b.tabIndex === 0).length).toBe(1);
  });

  it("abrir_uma_aula_pelo_inicio_leva_o_foco_para_ela_na_lista", async () => {
    await abrir();
    const b = todos(".por-rever li button")[0];
    b.focus();
    b.click();
    await calma();
    expect(document.activeElement).toBe(q('.aula[aria-selected="true"]'));
  });

  it("uma_folha_prende_o_foco_e_devolve_o", async () => {
    await abrir();
    const b = botao("Importar vídeo")!;
    b.focus();
    b.click();
    await calma();
    expect(folha()!.contains(document.activeElement)).toBe(true);
    expect(q(".janela")!.hasAttribute("inert")).toBe(true);
    const focaveis = todos('button:not([disabled]):not([tabindex="-1"]), input', folha()!);
    focaveis.at(-1)!.focus();
    await tecla("Tab");
    expect(document.activeElement).toBe(focaveis[0]);
    await tecla("Tab", document.activeElement!, { shiftKey: true });
    expect(document.activeElement).toBe(focaveis.at(-1));
    await tecla("Escape");
    expect(q(".janela")!.hasAttribute("inert")).toBe(false);
    expect(document.activeElement).toBe(botao("Importar vídeo"));
  });

  it("a_caixa_de_escolha_usa_se_so_com_o_teclado", async () => {
    await abrir();
    await largar("a.mp4");
    const caixa = q('[role="combobox"]', folha()!)!;
    caixa.focus();
    await tecla("ArrowDown", caixa);
    expect(caixa.getAttribute("aria-expanded")).toBe("true");
    await tecla("Home", caixa);
    const ativa = () => document.getElementById(caixa.getAttribute("aria-activedescendant")!);
    const primeira = texto(ativa());
    await tecla("ArrowDown", caixa);
    expect(texto(ativa())).not.toBe(primeira);
    // O Esc fecha só a lista, não a folha.
    await tecla("Escape", caixa);
    expect(caixa.getAttribute("aria-expanded")).toBe("false");
    expect(folha()).toBeTruthy();
    await tecla("Enter", caixa);
    await tecla("End", caixa);
    await tecla("Enter", caixa);
    expect(nome(caixa)).toBe("Cadeira: Nova cadeira…");
    expect(folha()).toBeTruthy();
  });

  it("nada_de_caixas_do_browser_e_todos_os_botoes_tem_nome", async () => {
    for (const caso of CASOS) {
      await abrir(caso.id);
      if (!folha()) await largar("a.mp4");
      expect(document.querySelector("select"), caso.id).toBeNull();
      expect(todos("button").filter((b) => !nome(b)).length, caso.id).toBe(0);
      const ids = todos("[id]").map((e) => e.id);
      expect(new Set(ids).size, caso.id).toBe(ids.length);
      for (const e of todos("[aria-labelledby]")) expect(document.getElementById(e.getAttribute("aria-labelledby")!), caso.id).toBeTruthy();
      expect(document.querySelector("[style*='url(']"), caso.id).toBeNull();
      app.desmontar();
    }
  });
});
