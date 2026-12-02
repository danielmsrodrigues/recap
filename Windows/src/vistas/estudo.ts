// O painel Estudo, à direita da aula: a conversa com o Claude e os exercícios. As respostas desenham-se na mesma página isolada
// dos apontamentos (uma segunda iframe); à volta só estão o campo, os botões e o que correu mal.

import { botao, botaoIcone, vazio } from "../componentes/comuns";
import { icone, soLeitor } from "../componentes/icones";
import { separadores } from "../componentes/separadores";
import { legenda, textoLimpo } from "../conversa";
import { h, type Filho, type No } from "../dom";
import type { Loja } from "../estado";
import type { SeparadorEstudo } from "../estudo";
import type { Citacao, TipoDePedido } from "../tipos";

const SEPARADORES: { id: SeparadorEstudo; nome: string }[] = [{ id: "perguntas", nome: "Perguntas" }, { id: "exercicios", nome: "Exercícios" }];
const SUGESTOES = [
  "Resume a aula em 3 frases",
  "Qual foi a parte mais difícil? Explica-a de forma simples",
  "Houve avisos de exames ou entregas?",
  "Que perguntas podem sair no exame sobre esta matéria?",
];

/** O botão que o abre, no cabeçalho da aula. */
export function botaoDoEstudo(loja: Loja): No {
  const { aberto } = loja.e.estudo;
  return botao("Estudo", {
    icone: "balao", ao: () => (aberto ? loja.estudo.fechar() : loja.estudo.abrir()), classe: aberto ? "ligado" : "",
    props: { id: "abrir-estudo", "aria-expanded": String(aberto), "aria-controls": aberto ? "estudo" : undefined, title: "Perguntas e exercícios sobre esta aula" },
  });
}

/** Depois de aberto uma vez fica sempre na janela, mesmo fora de vista: a iframe não se pode voltar a criar. */
export function painelEstudo(loja: Loja): Filho {
  const { estudo } = loja;
  if (!loja.e.estudo.montado) return null;
  const aVista = estudo.aVista();
  const { separador } = loja.e.estudo;
  const fechar = () => {
    estudo.fechar();
    // Depois de a janela se desenhar sem ele.
    queueMicrotask(() => document.getElementById("abrir-estudo")?.focus());
  };
  const tecla = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || e.defaultPrevented || !estudo.porCima()) return;
    e.preventDefault();
    fechar();
  };
  return h(
    "aside",
    { classe: aVista ? "estudo" : "estudo fora", id: "estudo", chave: "estudo", inert: !aVista, "aria-label": "Estudo", ao: { keydown: tecla } },
    h(
      "header",
      {},
      separadores({ nome: "Estudo", prefixo: "estudo-", lista: SEPARADORES, atual: separador, aoEscolher: (s) => estudo.escolherSeparador(s) }),
      botaoIcone("fechar", "Fechar o painel Estudo", fechar),
    ),
    h(
      "div",
      { classe: "conteudo", role: "tabpanel", id: `painel-estudo-${separador}`, "aria-labelledby": `separador-estudo-${separador}`, chave: "conteudo" },
      aVista && separador === "exercicios" && barraDosExercicios(loja),
      aVista && !estudo.documento() && h("div", { classe: "sem-conversa", chave: "sem-conversa" }, separador === "perguntas" ? semPerguntas(loja) : semExercicios(loja)),
      paginaDaConversa(loja),
      aVista && problema(loja, separador === "perguntas" ? "pergunta" : "exercicios"),
      aVista && separador === "perguntas" && [trecho(loja, estudo.citacao()), campo(loja)],
    ),
    soLeitorDoEstado(loja),
  );
}

function paginaDaConversa(loja: Loja): No {
  const aVista = loja.estudo.aVista() && loja.estudo.paginaAVista();
  return h(
    "section",
    { chave: "pagina", classe: aVista ? "pagina" : "pagina fora", inert: !aVista, depois: () => loja.estudo.acertarPagina() },
    h("iframe", {
      src: loja.estudo.pagina.endereco, title: "Respostas e exercícios", sandbox: "allow-scripts allow-same-origin", referrerpolicy: "no-referrer",
      montar: (el: HTMLIFrameElement) => loja.estudo.pagina.ligar(el),
    }),
  );
}

/** O que se ouve quando começa e acaba; o texto a chegar, na iframe, não se lê aos bocados. */
function soLeitorDoEstado(loja: Loja): No {
  const p = loja.estudo.pedido(loja.e.estudo.separador === "perguntas" ? "pergunta" : "exercicios");
  const diz = p?.estado !== "aCorrer" ? "" : p.tipo === "pergunta" ? "O Claude está a responder…" : "O Claude está a criar exercícios…";
  return h("div", { role: "status", chave: "diz" }, diz && soLeitor(diz));
}

// ---------------------------------------------------------------------------
// O que impede, e o que correu mal
// ---------------------------------------------------------------------------

function problema(loja: Loja, tipo: TipoDePedido): Filho {
  const { estudo } = loja;
  const { recusa, erro } = loja.e.estudo;
  const dados = estudo.dados();
  const caixa = (chave: string, classe: string, texto: string, ...acoes: Filho[]) =>
    h(
      "div",
      { classe: `problema ${classe}`, role: classe === "mal" ? "alert" : "note", chave },
      h("p", {}, icone(classe === "mal" ? "erro" : "aviso"), h("span", {}, texto)), acoes.some(Boolean) && h("div", { classe: "acoes" }, acoes),
    );
  if (erro && !dados) return caixa("ler", "mal", erro, botao("Tentar de novo", { ao: () => void estudo.ler() }));
  const p = estudo.pedido(tipo);
  const parado = loja.e.estudo.aMandar;
  if (p?.estado === "porGuardar") {
    return caixa(
      "porGuardar", "mal", p.erro ?? "", botao("Deitar fora", { inativo: parado, ao: () => estudo.deitarFora(tipo) }),
      botao("Guardar agora", { tipo: "principal", inativo: parado, ao: () => void estudo.repetir(tipo) }),
    );
  }
  const impedimento = estudo.impedimento();
  const duvida = estudo.duvida();
  const recusado = recusa && recusa.chave === loja.e.selecao && recusa.tipo === tipo ? recusa.erro.mensagem : null;
  const porLer = tipo === "pergunta" ? dados?.perguntasPorLer : dados?.exerciciosPorLer;
  return [
    p?.estado === "falhou" &&
      caixa(
        "falhou", "mal", p.erro ?? "", tipo === "pergunta" && botao("Voltar a escrever", { inativo: parado, ao: () => void estudo.largar(tipo) }),
        botao("Tentar de novo", { tipo: "principal", inativo: parado || !!impedimento, ao: () => void estudo.repetir(tipo) }),
      ),
    duvida && caixa("duvida", "atencao", duvida, botao("Preparar o Recap", { ao: () => loja.abrirPreparar() })),
    impedimento && caixa("impedimento", "atencao", impedimento.texto, impedimento.acao && botao(impedimento.acao, { ao: impedimento.ao })),
    // O que impede já o diz.
    recusado && !impedimento && caixa("recusa", "mal", recusado),
    porLer &&
      caixa(
        "porLer", "mal", `${tipo === "pergunta" ? "As perguntas desta aula não se leem" : "Os exercícios desta aula não se leem"}: ${porLer}. Se estão a chegar da nuvem, tenta daqui a pouco.`,
        botao("Tentar de novo", { ao: () => void estudo.ler() }),
      ),
  ];
}

// ---------------------------------------------------------------------------
// Perguntas
// ---------------------------------------------------------------------------

function semPerguntas(loja: Loja): Filho {
  const dados = loja.estudo.dados();
  if (!dados || dados.perguntasPorLer) return null;
  return [
    vazio("balao", "Pergunta o que quiseres sobre esta aula", h("p", {}, "As respostas vêm da transcrição, dos slides e dos apontamentos, com os minutos da aula.")),
    h(
      "ul",
      { classe: "sugestoes", "aria-label": "Sugestões" },
      SUGESTOES.map((s) => h("li", {}, h("button", { type: "button", disabled: !loja.estudo.podePerguntar(), ao: { click: () => void loja.estudo.enviar(s) } }, s))),
    ),
  ];
}

function trecho(loja: Loja, c: Citacao | null): Filho {
  return (
    c &&
    h(
      "div",
      { classe: "trecho", chave: "trecho" },
      h("div", {}, h("small", {}, legenda(c).replace(/[[\]]/g, "")), h("p", {}, textoLimpo(c))),
      botaoIcone("fechar", "Tirar o trecho", () => loja.estudo.tirarCitacao(), { title: "Perguntar sem este trecho" }),
    )
  );
}

/** Cresce com o texto até umas oito linhas, e depois desliza (`field-sizing` em estilo.css). */
function campo(loja: Loja): No {
  const { estudo } = loja;
  const corre = estudo.pedido("pergunta")?.estado === "aCorrer";
  const tecla = (e: KeyboardEvent) => {
    // A meio de compor um acento, o Enter é para isso.
    if (e.key !== "Enter" || e.shiftKey || e.isComposing || e.keyCode === 229) return;
    e.preventDefault();
    void estudo.enviar();
  };
  return h(
    "div",
    { classe: "campo-da-pergunta", chave: "campo" },
    h("textarea", {
      id: "pergunta", rows: "1", "aria-label": "Pergunta sobre esta aula", placeholder: estudo.citacao() ? "Pergunta sobre o trecho (Enter para o explicar)" : "Pergunta sobre esta aula…",
      valor: estudo.rascunho(), ao: { input: (e: Event) => estudo.escrever((e.target as HTMLTextAreaElement).value), keydown: tecla }, depois: (el: HTMLElement) => estudo.focar(el),
    }),
    corre
      ? botaoIcone("parar", "Parar a resposta", () => void estudo.parar("pergunta"), { chave: "parar", disabled: loja.e.estudo.aMandar })
      : botaoIcone("enviar", "Perguntar", () => void estudo.enviar(), { chave: "enviar", classe: "botao so-icone enviar", disabled: !estudo.podeEnviar(), title: "Perguntar (Enter; Shift+Enter muda de linha)" }),
  );
}

// ---------------------------------------------------------------------------
// Exercícios
// ---------------------------------------------------------------------------

function barraDosExercicios(loja: Loja): Filho {
  const { estudo } = loja;
  const corre = estudo.pedido("exercicios")?.estado === "aCorrer";
  if (!estudo.dados()?.exercicios && !corre) return null;
  return h(
    "div",
    { classe: "barra-dos-exercicios", chave: "barra" },
    h("p", { classe: "nota" }, "Clica em \"Ver resolução\" depois de tentares cada exercício."),
    corre
      ? botao("Parar", { icone: "parar", inativo: loja.e.estudo.aMandar, ao: () => void estudo.parar("exercicios") })
      : botao("Gerar outros…", { inativo: !podeGerar(loja), ao: () => estudo.gerarExercicios() }),
  );
}

const podeGerar = (loja: Loja) => !loja.e.estudo.aMandar && !loja.estudo.impedimento() && !loja.estudo.dados()?.exerciciosPorLer && (loja.estudo.pedido("exercicios")?.estado ?? "falhou") === "falhou";

function semExercicios(loja: Loja): Filho {
  const dados = loja.estudo.dados();
  if (!dados || dados.exerciciosPorLer) return null;
  if (loja.estudo.pedido("exercicios")?.estado === "aCorrer") return vazio("lapis", "A criar exercícios…", h("p", {}, "O texto aparece aqui à medida que chega."));
  return vazio(
    "lapis", "Exercícios para treinar",
    h("p", {}, "Exercícios parecidos com os da aula, do mais fácil ao mais difícil, com a resolução escondida até a abrires. Só usam matéria desta aula."),
    botao("Gerar exercícios", { tipo: "principal", inativo: !podeGerar(loja), ao: () => loja.estudo.gerarExercicios() }),
  );
}
