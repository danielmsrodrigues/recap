// A janela: junta as três colunas, as folhas por cima, os atalhos e os avisos, e volta a desenhar quando o estado muda.

import { abrirDefinicoes } from "./ajustes";
import type { Api } from "./api";
import { procurarAoAbrir } from "./atualizacoes";
import { botao, botaoIcone, vazio } from "./componentes/comuns";
import { dialogo } from "./componentes/dialogo";
import { icone, soLeitor } from "./componentes/icones";
import { h, pintar, type Filho, type No } from "./dom";
import { Loja, type Folha } from "./estado";
import type { Arranque } from "./tipos";
import { avisosDasNotas, paginaDasNotas } from "./vistas/apontamentos";
import { folhaAtualizacao } from "./vistas/atualizacao";
import { vistaDaAula, vistaSoDoTrabalho } from "./vistas/aula";
import { colunaDasAulas } from "./vistas/aulas";
import { folhaCadeira } from "./vistas/cadeira";
import { barraLateral } from "./vistas/cadeiras";
import { folhaDefinicoes } from "./vistas/definicoes";
import { avisoDeExportar } from "./vistas/exportar";
import { faixas } from "./vistas/fila";
import { folhaImportar } from "./vistas/importar";
import { painelEstudo } from "./vistas/estudo";
import { inicio } from "./vistas/inicio";
import { folhaPreparar } from "./vistas/preparar";

export interface App {
  loja: Loja;
  desmontar(): void;
}

export async function montar(raiz: HTMLElement, api: Api, opcoes: { agora?: () => Date } = {}): Promise<App> {
  let marcado = false;
  let acabou = false;
  let abertaAntes: string | null = null;
  let coresDe: Arranque | null = null;
  const desenhar = () => {
    marcado = false;
    if (acabou) return;
    if (loja.e.arranque !== coresDe) destaque((coresDe = loja.e.arranque));
    pintar(raiz, janela(loja));
    if (loja.fechoPorConfirmar && loja.e.folhas.some((f) => f.tipo === "confirmar" && f.fecho)) {
      loja.fechoPorConfirmar = false;
      void loja.tentar(() => api.fechoVisto());
    }
    // Aberta de um sítio que saiu do ecrã (o Início), a aula fica com o foco na lista: senão o teclado recomeçava do zero.
    const { selecao, folhas } = loja.e;
    const perdido = !document.activeElement || document.activeElement === document.body;
    if (selecao && selecao !== abertaAntes && perdido && !folhas.length) raiz.querySelector<HTMLElement>('.aula[aria-selected="true"]')?.focus();
    abertaAntes = selecao;
  };
  // Um desenho por cada leva de mudanças, e já a seguir: quem muda o foco a partir de uma tecla conta com isso.
  const loja: Loja = new Loja(
    api,
    () => {
      if (marcado) return;
      marcado = true;
      queueMicrotask(desenhar);
    },
    opcoes.agora ?? (() => new Date()),
  );
  const atalho = (e: KeyboardEvent) => atalhos(loja, e);
  // O menu do WebView2 (Voltar, Atualizar, Imprimir) não é da app; num campo ou com texto escolhido serve para copiar.
  const menu = (e: Event) => {
    if (!(e.target as Element).closest("input, textarea, code") && !getSelection()?.toString()) e.preventDefault();
  };
  // Um atalho da app com o foco nos apontamentos, que estão noutra janela: chega como se fosse desta.
  for (const n of [loja.notas, loja.estudo.pagina]) n.em("tecla", (t) => document.dispatchEvent(new KeyboardEvent("keydown", { ...t, cancelable: true })));
  const gravar = () => loja.gravarEdicao();
  const tema = window.matchMedia?.("(prefers-color-scheme: dark)");
  const mudouTema = () => loja.mudouTema();
  tema?.addEventListener("change", mudouTema);
  // Uma folha de preparação aberta vê sozinha que se instalou o Claude Code entretanto.
  const voltou = () => loja.e.folhas.some((f) => f.tipo === "preparar") && void loja.lerPreparacao();
  document.addEventListener("keydown", atalho);
  document.addEventListener("contextmenu", menu);
  window.addEventListener("focus", voltou);
  window.addEventListener("blur", gravar);
  document.addEventListener("visibilitychange", gravar);
  desenhar();
  await loja.arrancar();
  void procurarAoAbrir(loja);
  return {
    loja,
    desmontar() {
      acabou = true;
      loja.fechar();
      document.removeEventListener("keydown", atalho);
      document.removeEventListener("contextmenu", menu);
      window.removeEventListener("focus", voltou);
      window.removeEventListener("blur", gravar);
      tema?.removeEventListener("change", mudouTema);
      document.removeEventListener("visibilitychange", gravar);
      pintar(raiz, []);
    },
  };
}

/** A cor de destaque do Windows, com o texto por cima que se leia melhor. */
function destaque(a: Arranque | null): void {
  if (!a?.cores) return;
  const raiz = document.documentElement.style;
  for (const [tema, cor] of Object.entries(a.cores)) {
    const canais = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(cor)?.slice(1).map((x) => parseInt(x, 16) / 255);
    if (!canais) continue;
    const [r, g, b] = canais.map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
    raiz.setProperty(`--acento-${tema}`, cor);
    raiz.setProperty(`--sobre-acento-${tema}`, 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.18 ? "#000" : "#fff");
  }
}

function atalhos(loja: Loja, e: KeyboardEvent): void {
  const tecla = e.key.toLowerCase();
  const ctrl = e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
  const comCtrl = e.ctrlKey && !e.altKey && !e.metaKey;
  const livre = loja.e.folhas.length === 0;
  let fazer: (() => void) | null = null;
  if (tecla === "f5" || (ctrl && tecla === "r")) fazer = () => void loja.atualizar();
  else if (ctrl && tecla === "o") fazer = () => livre && void loja.escolherVideos();
  else if (ctrl && tecla === ",") fazer = () => livre && abrirDefinicoes(loja);
  else if (comCtrl && tecla === "f") {
    // Com uns apontamentos abertos, procura-se neles; com Shift, ou sem eles, em todas as aulas.
    const neles = !e.shiftKey && loja.podeProcurarNasNotas();
    fazer = () => {
      if (!livre) return;
      if (neles) loja.abrirProcuraNasNotas();
      // Depois de a barra aparecer.
      queueMicrotask(() => {
        const campo = document.querySelector<HTMLInputElement>(neles ? "#procurar-nas-notas" : "#procurar");
        campo?.focus();
        campo?.select();
      });
    };
  } else if (tecla === "f3" || (comCtrl && tecla === "g")) fazer = () => livre && loja.e.procuraNotas && loja.notas.andarProcura(e.shiftKey ? -1 : 1);
  else if (ctrl && tecla === "e") fazer = () => livre && void loja.comecarEdicao();
  else if (ctrl && tecla === "enter" && loja.e.edicao) fazer = () => livre && void loja.concluirEdicao();
  // Vem da página dos apontamentos; as outras barras tratam do seu.
  else if (tecla === "escape" && e.target === document && loja.e.procuraNotas) fazer = () => loja.fecharProcuraNasNotas();
  else if (tecla === "escape" && e.target === document && livre && loja.estudo.aVista() && loja.estudo.porCima()) fazer = () => loja.estudo.fechar();
  if (!fazer) return;
  // Mesmo sem nada a fazer: recarregar a página ou a procura do browser não são para aqui.
  e.preventDefault();
  fazer();
}

// ---------------------------------------------------------------------------
// O desenho
// ---------------------------------------------------------------------------

function janela(loja: Loja): No[] {
  const { e } = loja;
  return [
    h(
      "div",
      { classe: loja.estudo.aVista() ? "janela com-estudo" : "janela", chave: "janela", inert: e.folhas.length > 0 },
      barraLateral(loja), colunaDasAulas(loja), h("main", { classe: "direita" }, faixas(loja), avisosDasNotas(loja), detalhe(loja), paginaDasNotas(loja)), painelEstudo(loja),
    ),
    // Fora da janela, para se ver e ouvir também com uma folha aberta.
    avisos(loja),
    ...e.folhas.map((f, i) => folha(loja, f, i, i < e.folhas.length - 1)),
    ...(e.arrasto ? [h("div", { classe: "arrasto", chave: "arrasto", "aria-hidden": "true" }, oQueSeLarga(loja, e.arrasto))] : []),
  ];
}

function oQueSeLarga(loja: Loja, o: "videos" | "materiais"): No {
  if (o === "videos") return h("p", {}, icone("video"), "Larga para importar");
  const aula = loja.estudo.aula();
  return aula ? h("p", {}, icone("documento"), `Larga para juntar a "${aula.titulo}"`) : h("p", {}, icone("documento"), "Abre primeiro a aula a que o queres juntar");
}

function detalhe(loja: Loja): Filho {
  const { e } = loja;
  // Uma edição a meio está sempre à vista, mesmo que a aula ou a pasta toda tenham desaparecido.
  if (e.edicao && e.selecao) return vistaDaAula(loja, loja.aulaDe(e.selecao) ?? e.edicao.aula);
  if (loja.semPasta()) {
    return h(
      "div",
      { classe: "detalhe", chave: "sem-pasta" },
      h("div", { role: "alert" }, vazio("pasta", "A pasta das aulas não está acessível", h("p", {}, e.erro!.mensagem), h("div", { classe: "acoes" }, botao("Tentar de novo", { tipo: "principal", ao: () => void loja.atualizar() }), botao("Escolher outra pasta…", { ao: () => abrirDefinicoes(loja) })))),
    );
  }
  if (e.erro) {
    return h(
      "div",
      { classe: "detalhe", chave: "erro" },
      h("div", { role: "alert" }, vazio("aviso", "As aulas não se leem", h("p", {}, e.erro.mensagem), botao("Tentar de novo", { tipo: "principal", ao: () => void loja.atualizar() }))),
    );
  }
  if (!e.pronto) return h("div", { classe: "detalhe", chave: "a-ler" }, h("p", { classe: "nota", role: "status" }, "A ler as aulas…"));
  const aula = e.selecao ? loja.aulaDe(e.selecao) : undefined;
  if (aula) return vistaDaAula(loja, aula);
  const job = e.selecao ? loja.jobDe(e.selecao) : undefined;
  return job ? vistaSoDoTrabalho(loja, job) : inicio(loja);
}

function folha(loja: Loja, f: Folha, i: number, parada: boolean): No {
  if (f.tipo === "importar") return folhaImportar(loja, f, parada);
  if (f.tipo === "preparar") return folhaPreparar(loja, f.aVerificar, parada);
  if (f.tipo === "definicoes") return folhaDefinicoes(loja, f, parada);
  if (f.tipo === "atualizacao") return folhaAtualizacao(loja, f, parada);
  if (f.tipo === "cadeira") return folhaCadeira(loja, f, parada);
  const responder = (depois?: () => void) => () => {
    loja.fecharFolha("confirmar");
    depois?.();
  };
  return dialogo({
    id: `confirmar-${i}`, titulo: f.titulo, parada, classe: "pergunta", aoFechar: responder(f.aoNao), corpo: f.paragrafos.map((p) => h("p", {}, p)),
    // O foco começa no que não muda nada. Se a resposta perde alguma coisa, o botão forte também é esse, e fica no fim.
    pe: f.perde
      ? [botao(f.sim, { ao: responder(f.aoSim) }), botao(f.nao, { tipo: "principal", ao: responder(f.aoNao), props: { "data-foco": true } })]
      : [botao(f.nao, { ao: responder(f.aoNao), props: { "data-foco": true } }), botao(f.sim, { tipo: "principal", ao: responder(f.aoSim) })],
  });
}

/** Em baixo, ao centro: o que acabou de acontecer. */
function avisos(loja: Loja): No {
  const { falha, revista } = loja.e;
  const parar = { mouseenter: () => loja.esperarPorMim(), mouseleave: () => loja.contarParaFechar(), focusin: () => loja.esperarPorMim(), focusout: () => loja.contarParaFechar() };
  return h(
    "div",
    { classe: "avisos-em-baixo", chave: "avisos" },
    avisoDeExportar(loja),
    falha && h("div", { classe: "aviso-em-baixo mal", role: "alert", chave: "falha" }, icone("erro"), h("p", {}, falha), botaoIcone("fechar", "Fechar o aviso", () => loja.mudar({ falha: null }))),
    revista &&
      h(
        "div",
        { classe: "aviso-em-baixo aviso-revista", role: "status", chave: "revista", ao: parar },
        icone("visto", "feito"),
        h("p", {}, h("strong", {}, "Revista"), soLeitor(". "), h("small", {}, revista.proxima ? `Próxima: ${revista.proxima.titulo}` : "Não há mais aulas por rever")),
        revista.proxima &&
          botao("Próxima", {
            tipo: "principal",
            ao: () => {
              loja.mudar({ revista: null });
              loja.abrirAula(revista.proxima!.chave);
            },
          }),
        botao("Desfazer", { ao: () => void loja.marcarRevista(revista.aula, false) }),
      ),
  );
}
