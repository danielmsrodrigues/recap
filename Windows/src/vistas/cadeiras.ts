// A barra da esquerda: as listas, as cadeiras do semestre com a cor delas, e a fila. Em baixo, o semestre e importar.

import { abrirDefinicoes } from "../ajustes";
import { andar, botao, botaoIcone, quadrado } from "../componentes/comuns";
import { escolha } from "../componentes/escolha";
import { icone, marca, soLeitor, type NomeIcone } from "../componentes/icones";
import { contar } from "../datas";
import { h, type Filho, type No } from "../dom";
import type { Filtro, Loja } from "../estado";
import { chaveDoSemestre, estadoDaCadeira, matizes, porRever, semana, semestres, todasAsAulas } from "../revisao";
import type { Cadeira } from "../tipos";
import { botaoDaAtualizacao } from "./atualizacao";
import { fila } from "./fila";

export function barraLateral(loja: Loja): No {
  const { e } = loja;
  const cadeiras = loja.cadeiras();
  const cores = matizes(cadeiras);
  const igual = (f: Filtro) => f.tipo === e.filtro.tipo && (f.tipo !== "cadeira" || (e.filtro.tipo === "cadeira" && e.filtro.chave === f.chave));
  const linhas: { chave: string; filtro: Filtro }[] = [];

  const linha = (chave: string, filtro: Filtro, frente: Filho, nome: string, depois: Filho, dica?: string) => {
    linhas.push({ chave, filtro });
    const escolhida = igual(filtro);
    return h(
      "button",
      {
        type: "button", chave, classe: "linha", title: dica, "data-nav": chave, "aria-current": escolhida ? "page" : undefined,
        // Uma paragem do Tab para todas: as setas andam entre elas.
        tabindex: escolhida || (chave === "inicio" && !haEscolhida) ? "0" : "-1", ao: { click: () => loja.filtrar(filtro) },
      },
      frente, h("span", { classe: "nome" }, nome), depois,
    );
  };
  const haEscolhida = e.filtro.tipo !== "cadeira" || cadeiras.some((c) => igual({ tipo: "cadeira", chave: c.chave }));
  const lista = (tipo: "inicio" | "todas" | "porRever" | "semana", i: NomeIcone, nome: string, n: number | null) =>
    linha(tipo, { tipo }, icone(i), nome, n ? h("span", { classe: "conta" }, n) : null);

  const tecla = (ev: KeyboardEvent) => {
    const alvo = (ev.target as Element).closest<HTMLElement>("[data-nav]");
    const i = linhas.findIndex((l) => l.chave === alvo?.dataset.nav);
    const para = i < 0 ? null : andar(ev.key, i, linhas.length);
    if (para === null) return;
    ev.preventDefault();
    loja.filtrar(linhas[para].filtro);
    (ev.currentTarget as Element).querySelectorAll<HTMLElement>("[data-nav]")[para]?.focus();
  };

  const todasDoCurso = loja.todas();
  const periodos = semestres(todasDoCurso);
  return h(
    "nav",
    { classe: "barra", "aria-label": "Listas e cadeiras" },
    e.cursos.length > 1 &&
      escolha(loja, {
        id: "curso", rotulo: "Curso", classe: "seletor-curso", icone: "curso", valor: e.curso,
        opcoes: [...e.cursos.filter((c) => !c.concluido), ...e.cursos.filter((c) => c.concluido)].map((c) => ({
          valor: c.id, nome: c.nome, grupo: c.concluido ? "Concluídos" : undefined, detalhe: c.porLer ? "por ler" : undefined,
        })),
        aoEscolher: (id) => void loja.abrirCurso(id),
      }),
    h(
      "div",
      { classe: "listas", inert: loja.semPasta(), ao: { keydown: tecla } },
      lista("inicio", "casa", "Início", null),
      lista("todas", "lista", "Todas as aulas", todasAsAulas(cadeiras).length),
      lista("porRever", "alvo", "Por rever", porRever(cadeiras).length),
      lista("semana", "relogio", "Esta semana", semana(cadeiras, loja.agora()).length),
      cadeiras.length > 0 && h("h2", {}, "Cadeiras"),
      cadeiras.map((c) =>
        linha(
          c.chave, { tipo: "cadeira", chave: c.chave }, quadrado(c.nome, cores.get(c.nome) ?? 215), c.nome,
          [c.temGuia && marca("livro", "Tem guia de estudo", "guia"), distintivo(c)], dica(c),
        ),
      ),
      fila(loja),
    ),
    h(
      "div",
      { classe: "rodape" },
      botaoDaAtualizacao(loja),
      e.cadeiras?.organizacao !== "nenhuma" && periodos.length > 0 &&
        escolha(loja, {
          id: "semestre", rotulo: e.cadeiras?.organizacao === "ano" ? "Ano" : maiuscula(e.cadeiras?.periodo ?? "semestre"), classe: "seletor-semestre",
          valor: chaveDoSemestre(loja.semestreAtual()!),
          opcoes: periodos.map((s) => {
            const n = porRever(todasDoCurso.filter((c) => chaveDoSemestre(c.semestre) === chaveDoSemestre(s))).length;
            return { valor: chaveDoSemestre(s), nome: s.nome, detalhe: n ? `${n} por rever` : undefined };
          }),
          aoEscolher: (semestre) => loja.mudar({ semestre, ...(e.filtro.tipo === "cadeira" ? { filtro: { tipo: "todas" } } : {}) }),
        }),
      h(
        "div",
        { classe: "acoes" },
        botao("Importar vídeo", { tipo: "principal", icone: "mais", inativo: loja.semPasta(), ao: () => void loja.escolherVideos(), props: { title: "Importar vídeo (Ctrl+O)" } }),
        botaoIcone("ajustes", "Definições (Ctrl+,)", () => abrirDefinicoes(loja)),
      ),
    ),
  );
}

const maiuscula = (t: string) => t.charAt(0).toUpperCase() + t.slice(1);

/** As aulas por rever, ou um visto quando não falta nenhuma: um número quer dizer que há trabalho. */
function distintivo(c: Cadeira): Filho {
  if (c.porLer) return marca("aviso", `Não se consegue ler esta cadeira: ${c.porLer}`, "atencao");
  if (c.aulasPorLer.length) return marca("aviso", `${contar(c.aulasPorLer.length, "aula", "aulas")} por ler`, "atencao");
  const estado = estadoDaCadeira(c);
  if (estado === "semNada") return null;
  if (estado === "emDia") return marca("visto", "Tudo revisto", "feito");
  return h("span", { classe: "conta" }, estado, soLeitor(" por rever"));
}

function dica(c: Cadeira): string {
  const estado = estadoDaCadeira(c);
  return contar(c.aulas.length, "aula", "aulas") + (estado === "semNada" ? "" : estado === "emDia" ? ", tudo revisto" : `, ${estado} por rever`);
}
