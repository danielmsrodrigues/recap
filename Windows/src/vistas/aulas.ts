// A coluna do meio: procurar em todas as aulas e, por baixo, as aulas da lista escolhida (ou os resultados).

import { andar, botao, cor, vazio } from "../componentes/comuns";
import { girador, icone, marca, pilulaPdf, soLeitor } from "../componentes/icones";
import { contar, dataCurta, tempo } from "../datas";
import { h, type Filho, type No } from "../dom";
import type { Loja } from "../estado";
import { estaPorRever, matizes, porDia, porRever, semana, sigla, todasAsAulas } from "../revisao";
import type { Aula, Cadeira, Resultado } from "../tipos";

export function aulasDoFiltro(loja: Loja): Aula[] {
  const cadeiras = loja.cadeiras();
  const { filtro } = loja.e;
  switch (filtro.tipo) {
    case "porRever": return porRever(cadeiras);
    case "semana": return semana(cadeiras, loja.agora());
    case "cadeira": return loja.cadeiraDe(filtro.chave)?.aulas ?? [];
    default: return todasAsAulas(cadeiras);
  }
}

export function colunaDasAulas(loja: Loja): No {
  const { e } = loja;
  // Uma coluna vazia, sem contas nem procura: não é que não haja aulas, é que não se veem.
  if (loja.semPasta()) return h("section", { classe: "lista", "aria-label": "Aulas" });
  const cadeira = e.filtro.tipo === "cadeira" ? loja.cadeiraDe(e.filtro.chave) : undefined;
  const aulas = aulasDoFiltro(loja);
  const faltam = aulas.filter(estaPorRever).length;
  const titulo = { inicio: "Todas as aulas", todas: "Todas as aulas", porRever: "Por rever", semana: "Esta semana", cadeira: cadeira?.nome ?? "Cadeira" }[e.filtro.tipo];
  const aProcurar = e.pesquisa.trim() !== "";
  return h(
    "section",
    { classe: "lista", "aria-label": "Aulas" },
    h(
      "header",
      {},
      h("h2", { title: titulo }, titulo),
      h("p", {}, contar(aulas.length, "aula", "aulas") + (faltam ? ` · ${faltam} por rever` : "")),
      campoDeProcura(loja),
    ),
    h(
      "div",
      {
        classe: "rolo",
        // Enquanto um trabalho corre, a fila avisa dez vezes por segundo: a lista só se refaz se mudar alguma coisa nela.
        memo: [e.cadeiras, e.filtro, e.semestre, e.selecao, e.pesquisa, e.resultados, e.fila.jobs.find((j) => j.estado === "aCorrer")?.chave, loja.agora().toDateString()],
        chave: aProcurar ? "resultados" : e.filtro.tipo === "inicio" ? "todas" : `${e.filtro.tipo}${cadeira?.chave ?? ""}`,
      },
      () => aProcurar ? resultados(loja) : [aulas.length > 0 ? listaDeAulas(loja, aulas, !cadeira) : semAulas(loja, cadeira), cadeira && porLer(loja, cadeira)],
    ),
  );
}

function campoDeProcura(loja: Loja): No {
  const limpar = () => loja.escreverProcura("");
  const tecla = (ev: KeyboardEvent) => {
    if (ev.key === "Escape" && loja.e.pesquisa) {
      ev.preventDefault();
      limpar();
    } else if (ev.key === "ArrowDown") {
      ev.preventDefault();
      (ev.currentTarget as Element).closest(".lista")?.querySelector<HTMLElement>('.rolo [tabindex="0"], .rolo button')?.focus();
    }
  };
  return h(
    "div",
    { classe: "procura", role: "search" },
    icone("lupa"),
    h("input", {
      id: "procurar", type: "text", placeholder: "Procurar em todas as aulas", "aria-label": "Procurar em todas as aulas (Ctrl+F)", title: "Ctrl+F",
      autocomplete: "off", spellcheck: "false", valor: loja.e.pesquisa,
      ao: { input: (ev: Event) => loja.escreverProcura((ev.target as HTMLInputElement).value), keydown: tecla },
    }),
    loja.e.pesquisa && h("button", { type: "button", classe: "limpar", "aria-label": "Limpar a procura", title: "Limpar", ao: { click: limpar } }, icone("fechar")),
  );
}

function listaDeAulas(loja: Loja, aulas: Aula[], comDias: boolean): No {
  const { selecao } = loja.e;
  const cores = matizes(loja.cadeiras());
  const comFoco = aulas.some((a) => a.chave === selecao) ? selecao : aulas[0].chave;
  const linha = (a: Aula) => linhaDaAula(loja, a, cores.get(a.cadeira) ?? 215, a.chave === comFoco);
  const tecla = (ev: KeyboardEvent) => {
    const opcoes = [...(ev.currentTarget as Element).querySelectorAll<HTMLElement>('[role="option"]')];
    const i = opcoes.indexOf((ev.target as Element).closest<HTMLElement>('[role="option"]')!);
    const para = ev.key === "Enter" || ev.key === " " ? i : andar(ev.key, i, opcoes.length);
    if (para === null || para < 0) return;
    ev.preventDefault();
    const aula = aulas.find((a) => a.chave === opcoes[para].dataset.chave);
    opcoes[para].focus();
    if (aula) loja.abrirAula(aula.chave);
  };
  return h(
    "div",
    { role: "listbox", "aria-label": "Aulas", chave: "aulas", ao: { keydown: tecla } },
    // Com várias cadeiras misturadas, um cabeçalho por dia mostra a ordem.
    comDias
      ? porDia(aulas, loja.agora()).map((g) =>
          h("div", { role: "group", "aria-label": g.nome, chave: g.nome }, h("h3", { "aria-hidden": "true" }, g.nome), g.aulas.map(linha)),
        )
      : aulas.map(linha),
  );
}

function linhaDaAula(loja: Loja, a: Aula, matiz: number, comFoco: boolean): No {
  const job = loja.jobDe(a.chave);
  const aCorrer = job?.estado === "aCorrer";
  const estado = aCorrer ? "A processar…" : a.temApontamentos ? null : a.temTranscricao ? "Sem apontamentos" : "Por transcrever";
  return h(
    "div",
    {
      role: "option", chave: a.chave, classe: "aula", "data-chave": a.chave, tabindex: comFoco ? "0" : "-1",
      "aria-selected": String(loja.e.selecao === a.chave), ao: { click: () => loja.abrirAula(a.chave) },
    },
    h("span", { classe: "tema" }, a.tema),
    " ",
    h(
      "span",
      { classe: "dados" },
      cor(matiz), h("span", { title: a.cadeira }, [sigla(a.cadeira), `Aula ${a.numero}`, dataCurta(a.data), estado].filter(Boolean).join(" · ")),
    ),
    " ",
    h(
      "span",
      { classe: "sinais" },
      a.temPdfs && pilulaPdf(),
      aCorrer ? girador() : a.temApontamentos && (a.revista ? marca("visto", "Revista", "feito redondo") : h("span", { classe: "etiqueta" }, "Por rever")),
    ),
  );
}

function semAulas(loja: Loja, cadeira: Cadeira | undefined): Filho {
  const { filtro, cadeiras } = loja.e;
  if (!cadeiras) return null;
  if (filtro.tipo === "porRever") return vazio("visto", "Está tudo revisto");
  if (cadeira?.porLer) return vazio("aviso", "Não se consegue ler esta cadeira", h("p", {}, `${cadeira.porLer}.`), botao("Tentar de novo", { ao: () => void loja.atualizar() }));
  return vazio("video", filtro.tipo === "semana" ? "Nenhuma aula esta semana" : "Nenhuma aula");
}

/** As pastas de aula que existem e não se leem: ainda não se sabe o título, mas não se escondem. */
function porLer(loja: Loja, c: Cadeira): Filho {
  if (!c.aulasPorLer.length) return null;
  return h(
    "section",
    { classe: "por-ler", "aria-label": "Aulas por ler", chave: "por-ler" },
    h("h3", {}, "Por ler"),
    h("p", { classe: "nota" }, "Estão na pasta, mas ainda não se consegue ler o ficheiro delas. Se vêm da nuvem, aparecem quando chegarem."),
    c.aulasPorLer.map((a) =>
      h(
        "div",
        { classe: "aula", chave: a.pasta, title: a.erro },
        h("span", { classe: "tema" }, a.nome), h("span", { classe: "dados" }, a.erro),
        h("span", { classe: "sinais" }, h("button", { type: "button", classe: "botao so-icone", title: "Abrir pasta", "aria-label": `Abrir pasta de ${a.nome}`, ao: { click: () => void loja.tentar(() => loja.api.mostrarPasta(a.pasta)) } }, icone("pasta"))),
      ),
    ),
  );
}

// ---------------------------------------------------------------------------
// Os resultados da procura
// ---------------------------------------------------------------------------

const ONDE = { titulo: "Título da aula", apontamentos: "Nos apontamentos", transcricao: "Na transcrição" } as const;

function resultados(loja: Loja): Filho {
  const { resultados: lista, pesquisa } = loja.e;
  if (!lista) return h("p", { classe: "nota", role: "status" }, "A procurar…");
  if (!lista.length) return h("p", { classe: "nota", role: "status" }, "Nada encontrado em nenhuma aula.");
  const grupos: Resultado[][] = [];
  for (const r of lista) {
    if (grupos.at(-1)?.[0].chave === r.chave) grupos.at(-1)!.push(r);
    else grupos.push([r]);
  }
  return grupos.map((g) =>
    h(
      "section",
      { classe: "grupo-de-resultados", chave: g[0].chave },
      h("h3", { title: `${g[0].titulo} · ${g[0].cadeira}` }, `${g[0].titulo} · ${g[0].cadeira}`),
      g.map((r) =>
        h(
          "button",
          { type: "button", classe: "resultado", title: ONDE[r.origem], ao: { click: () => loja.abrirAula(r.chave, r.inicio ?? undefined) } },
          r.inicio === null ? icone(r.origem === "titulo" ? "texto" : "documento") : h("time", {}, tempo(r.inicio)),
          h("span", {}, soLeitor(`${ONDE[r.origem]}: `), realcar(r.trecho, pesquisa)),
        ),
      ),
    ),
  );
}

/** O trecho com as palavras procuradas marcadas, sem ligar a maiúsculas nem a acentos. */
export function realcar(trecho: string, termo: string): Filho[] {
  const dobrar = (t: string) => t.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const palavras = termo.split(/\s+/u).map(dobrar).filter(Boolean);
  // Letra a letra, para saber a que bocado do texto original corresponde cada bocado do dobrado.
  const letras = [...trecho.normalize("NFC")];
  let dobrado = "";
  const origem: number[] = [];
  letras.forEach((l, i) => {
    for (const d of dobrar(l)) {
      for (let k = 0; k < d.length; k++) origem.push(i);
      dobrado += d;
    }
  });
  const marcada = new Array<boolean>(letras.length).fill(false);
  for (const p of palavras) {
    for (let i = dobrado.indexOf(p); i >= 0; i = dobrado.indexOf(p, i + p.length)) {
      for (let k = i; k < i + p.length; k++) marcada[origem[k]] = true;
    }
  }
  const saida: Filho[] = [];
  for (let i = 0; i < letras.length; ) {
    let j = i;
    while (j < letras.length && marcada[j] === marcada[i]) j++;
    const bocado = letras.slice(i, j).join("");
    saida.push(marcada[i] ? h("mark", {}, bocado) : bocado);
    i = j;
  }
  return saida;
}
