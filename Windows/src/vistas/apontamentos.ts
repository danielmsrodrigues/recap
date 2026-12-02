// O separador "Apontamentos": a página deles (uma só iframe, que fica de uma aula para a outra), a barra de formatação a
// editar, a de procurar, e o que se diz quando não há apontamentos.

import { botao, botaoIcone, vazio } from "../componentes/comuns";
import { escolha } from "../componentes/escolha";
import { icone } from "../componentes/icones";
import { menu } from "../componentes/menu";
import { h, type Filho, type No } from "../dom";
import { aGerar, type Loja } from "../estado";
import type { Aula, AulaAberta, Job } from "../tipos";

/**
 * A iframe está sempre na janela, mesmo com outra coisa à vista: tirá-la ou mudá-la de sítio era voltar a carregar tudo (e
 * perder o que se estivesse a escrever). Só se mostra com os apontamentos da aula aberta já desenhados, para não se ver o
 * branco de uma página a abrir nem os de outra aula.
 */
export function paginaDasNotas(loja: Loja): No {
  const aVista = loja.notasAVista();
  return h(
    "section",
    {
      chave: "notas", classe: aVista ? "notas" : "notas fora", inert: !aVista, id: aVista ? "painel-apontamentos" : undefined,
      role: aVista ? "tabpanel" : undefined, "aria-labelledby": aVista ? "separador-apontamentos" : undefined, depois: () => loja.acertarNotas(),
    },
    h("iframe", {
      src: loja.notas.endereco, title: "Apontamentos da aula", sandbox: "allow-scripts allow-same-origin", referrerpolicy: "no-referrer",
      montar: (el: HTMLIFrameElement) => loja.notas.ligar(el),
    }),
  );
}

/** Por cima da página: a formatação e a procura. */
export function barrasDasNotas(loja: Loja): Filho[] {
  const { edicao, procuraNotas } = loja.e;
  if (loja.separador() !== "apontamentos") return [];
  return [edicao && barraDeFormatacao(loja), procuraNotas && barraDeProcura(loja)];
}

/** O que aconteceu aos apontamentos de uma aula (duas versões, por exemplo). Vê-se mesmo com outra coisa aberta. */
export function avisosDasNotas(loja: Loja): No[] {
  const { avisosNotas } = loja.e;
  return avisosNotas.map((a) =>
    h(
      "div",
      { classe: "aviso-das-notas", role: "alert", chave: `aviso-${a.texto}` },
      icone("aviso"), h("p", {}, a.texto), botao("Abrir pasta", { ao: () => void loja.tentar(() => loja.api.mostrarPasta(a.aula.pasta)) }),
      botaoIcone("fechar", "Fechar o aviso", () => loja.mudar({ avisosNotas: loja.e.avisosNotas.filter((x) => x !== a) })),
    ),
  );
}

// ---------------------------------------------------------------------------
// Editar
// ---------------------------------------------------------------------------

const ESTILOS = [
  { valor: "p", nome: "Texto normal" }, { valor: "h1", nome: "Título 1" }, { valor: "h2", nome: "Título 2" }, { valor: "h3", nome: "Título 3" },
  { valor: "blockquote", nome: "Definição / destaque" },
];

function barraDeFormatacao(loja: Loja): No {
  const { formato } = loja.e;
  const edicao = loja.e.edicao!;
  // Carregar com o rato não tira o cursor do texto; com o teclado, fica-se na barra.
  const comando = (nome: string) => (e: MouseEvent) => void loja.formatar(nome, undefined, e.detail === 0);
  const ferramenta = (nome: Parameters<typeof icone>[0], diz: string, atalho: string, c: string, ativa?: boolean) =>
    h(
      "button",
      {
        type: "button", classe: "botao so-icone", title: atalho ? `${diz} (${atalho})` : diz, "aria-label": diz, tabindex: "-1",
        "aria-pressed": ativa === undefined ? undefined : String(ativa), ao: { click: comando(c) },
      },
      icone(nome),
    );
  const risco = () => h("span", { classe: "risco", "aria-hidden": "true" });
  const porque = edicao.erro && `${edicao.erro} ${edicao.aDescartar ? "O Recap volta a tentar repor os apontamentos como estavam." : "O texto continua aqui e o Recap volta a tentar."}`;
  return h(
    "div",
    { classe: "barra-das-notas edicao", chave: "edicao" },
    h(
      "div",
      {
        classe: "ferramentas", role: "toolbar", "aria-label": "Formatação",
        ao: { keydown: andarNaBarra, focusin: fixarParagem, mousedown: (e: MouseEvent) => (e.target as Element).closest(".so-icone") && e.preventDefault() },
      },
      escolha(loja, {
        id: "estilo-do-paragrafo", rotulo: "Estilo do parágrafo", valor: ESTILOS.some((x) => x.valor === formato.bloco) ? formato.bloco : "p", opcoes: ESTILOS,
        aoEscolher: (bloco) => void loja.formatar("formatBlock", bloco), tabindex: "0",
      }),
      risco(), ferramenta("negrito", "Negrito", "Ctrl+B", "bold", formato.negrito), ferramenta("italico", "Itálico", "Ctrl+I", "italic", formato.italico),
      risco(), ferramenta("lista", "Lista com pontos", "", "insertUnorderedList"), ferramenta("numerada", "Lista numerada", "", "insertOrderedList"),
      risco(),
      menu(loja, {
        id: "formula", nome: "Fórmula", icone: "formula", soIcone: true, tabindex: "-1",
        title: "Inserir uma fórmula. Para editar uma fórmula existente, faz duplo clique nela.",
        itens: [
          { nome: "Fórmula no texto", ao: () => void loja.formatar("formula", "linha") },
          { nome: "Fórmula em destaque (linha própria)", ao: () => void loja.formatar("formula", "bloco") },
        ],
      }),
      risco(), ferramenta("desfazer", "Desfazer", "Ctrl+Z", "undo"), ferramenta("refazer", "Refazer", "Ctrl+Y", "redo"),
    ),
    h(
      "div",
      { classe: "fim" },
      h("small", { classe: "dito", role: "status", title: edicao.dito }, edicao.dito),
      botao("Descartar", { ao: () => loja.descartarEdicao(), props: { title: "Descartar as alterações feitas nesta edição" } }),
      botao("Concluído", { tipo: "principal", ao: () => void concluir(loja), props: { title: "Concluir a edição (Ctrl+Enter)" } }),
    ),
    porque && h("p", { classe: "mensagem mal", role: "alert", chave: "erro" }, icone("erro"), h("span", {}, porque)),
    edicao.aviso && h("p", { classe: "mensagem atencao", role: "status", chave: "aviso" }, icone("aviso"), h("span", {}, edicao.aviso)),
  );
}

/** O botão desaparece com a barra: o foco passa para o que abre a edição outra vez. */
async function concluir(loja: Loja): Promise<void> {
  if (!(await loja.concluirEdicao())) return;
  // Depois de a janela se desenhar sem a barra.
  await Promise.resolve();
  document.getElementById("editar")?.focus();
}

const daBarra = (el: HTMLElement) => [...el.querySelectorAll<HTMLElement>(":scope > button, :scope > .escolha > button, :scope > .com-menu > button")];

/** As setas, Home e End andam nos botões da barra. */
function andarNaBarra(e: KeyboardEvent): void {
  const botoes = daBarra(e.currentTarget as HTMLElement);
  const i = botoes.indexOf(e.target as HTMLElement);
  if (i < 0 || e.ctrlKey || e.altKey || e.metaKey) return;
  const n = botoes.length;
  const para = { ArrowRight: (i + 1) % n, ArrowLeft: (i - 1 + n) % n, Home: 0, End: n - 1 }[e.key];
  if (para === undefined) return;
  e.preventDefault();
  botoes[para].focus();
}

/** A barra é uma só paragem do Tab: o último botão onde se esteve. */
function fixarParagem(e: FocusEvent): void {
  const botoes = daBarra(e.currentTarget as HTMLElement);
  if (botoes.includes(e.target as HTMLElement)) botoes.forEach((b) => (b.tabIndex = b === e.target ? 0 : -1));
}

// ---------------------------------------------------------------------------
// Procurar
// ---------------------------------------------------------------------------

function barraDeProcura(loja: Loja): No {
  const p = loja.e.procuraNotas!;
  const resultado = !p.termo.trim() ? "" : p.total === 0 ? "Sem resultados" : `${p.atual + 1} de ${p.total}`;
  const tecla = (e: KeyboardEvent) => {
    if (e.key !== "Enter" && e.key !== "Escape") return;
    e.preventDefault();
    if (e.key === "Enter") return loja.notas.andarProcura(e.shiftKey ? -1 : 1);
    loja.fecharProcuraNasNotas();
    loja.notas.focar();
  };
  const andar = (passo: 1 | -1) => () => loja.notas.andarProcura(passo);
  return h(
    "div",
    { classe: "barra-das-notas procura-nas-notas", role: "search", "aria-label": "Procurar nos apontamentos", chave: "procura-nas-notas" },
    h(
      "div",
      { classe: "procura" },
      icone("lupa"),
      h("input", {
        type: "text", id: "procurar-nas-notas", placeholder: "Procurar nos apontamentos", "aria-label": "Procurar nos apontamentos", valor: p.termo, spellcheck: "false",
        autocomplete: "off", ao: { input: (e: Event) => loja.procurarNasNotas((e.target as HTMLInputElement).value), keydown: tecla },
      }),
      h("span", { role: "status", classe: p.total === 0 ? "conta nenhum" : "conta" }, resultado),
    ),
    botaoIcone("acima", "Anterior", andar(-1), { title: "Ocorrência anterior (Shift+F3)", disabled: p.total === 0 }),
    botaoIcone("baixo", "Seguinte", andar(1), { title: "Ocorrência seguinte (F3)", disabled: p.total === 0 }),
    botao("Fechar", { ao: () => loja.fecharProcuraNasNotas(), props: { title: "Fechar a procura (Esc)" } }),
  );
}

// ---------------------------------------------------------------------------
// Sem apontamentos
// ---------------------------------------------------------------------------

export function semNotas(loja: Loja, aula: Aula, aberta: AulaAberta, job: Job | undefined): No {
  if (aberta.apontamentosPorLer) {
    return vazio("aviso", "Os apontamentos não se leem", h("p", {}, `${aberta.apontamentosPorLer}. Se estão a chegar da nuvem, tenta daqui a pouco.`), botao("Tentar de novo", { ao: () => void loja.atualizar() }));
  }
  if (aGerar(job)) return vazio("texto", "A gerar apontamentos…", h("p", {}, "O texto aparece aqui à medida que chega."));
  return vazio("documento", "Ainda sem apontamentos", h("p", {}, aula.temTranscricao ? "A transcrição está pronta." : "Os apontamentos são gerados depois da transcrição."));
}
