// A folha "Importar vídeo": a cadeira, o título e o dia de um vídeo largado ou escolhido.

import { botao } from "../componentes/comuns";
import { dialogo } from "../componentes/dialogo";
import { escolha } from "../componentes/escolha";
import { icone } from "../componentes/icones";
import { contar } from "../datas";
import { h, type No } from "../dom";
import { faltaNaFolha, type FolhaImportar, type Loja } from "../estado";
import { chaveDoSemestre, semestres } from "../revisao";

const NOVA = "\0nova";

/** As línguas em que se transcreve (`IdiomaAula`). */
export const IDIOMAS = [["es", "Espanhol"], ["pt", "Português"], ["en", "Inglês"], ["fr", "Francês"], ["it", "Italiano"], ["de", "Alemão"]] as const;

export function folhaImportar(loja: Loja, f: FolhaImportar, parada: boolean): No {
  const falta = faltaNaFolha(f);
  const { videos } = loja.e;
  const fechar = () => !f.aGuardar && loja.fecharFolha("importar");
  const campo = (id: string, rotulo: string, props: Record<string, unknown>, aoMudar: (v: string) => void) =>
    h(
      "div",
      { classe: "campo", chave: id },
      h("label", { for: id }, rotulo),
      h("input", { id, type: "text", autocomplete: "off", ...props, ao: { input: (e: Event) => aoMudar((e.target as HTMLInputElement).value) } }),
    );
  const todas = loja.todas();
  const opcoes = semestres(todas).flatMap((s) =>
    todas.filter((c) => chaveDoSemestre(c.semestre) === chaveDoSemestre(s)).map((c) => ({ valor: c.nome, nome: c.nome, grupo: s.nome })),
  );
  return dialogo({
    id: "importar", chave: `importar-${f.video.id}`, titulo: "Importar vídeo", parada, aoFechar: fechar, aoConfirmar: () => void loja.importar(f),
    corpo: [
      h("p", { classe: "ficheiro", title: f.video.nome }, icone("video"), h("span", {}, f.video.nome)),
      h(
        "div",
        { classe: "campo", chave: "cadeira" },
        h("label", { for: "importar-cadeira" }, "Cadeira"),
        escolha(loja, {
          id: "importar-cadeira", rotulo: "Cadeira", valor: f.cadeira ?? NOVA, opcoes: [...opcoes, { valor: NOVA, nome: "Nova cadeira…", grupo: opcoes.length ? "Outra" : undefined }],
          aoEscolher: (v) => loja.escolherCadeira(f, v === NOVA ? null : v),
        }),
      ),
      f.cadeira === null && [
        campo("importar-nova", "Nome da cadeira", { placeholder: "ex.: Álgebra Linear", valor: f.nova, "data-foco": true }, (nova) => loja.preencher({ nova })),
        linguas(loja, f),
      ],
      campo("importar-titulo", "Título da aula", { placeholder: "ex.: Aula 3", valor: f.titulo, "data-foco": f.cadeira !== null }, (titulo) => loja.preencher({ titulo })),
      campo("importar-data", "Data da aula", { type: "date", valor: f.data }, (data) => loja.preencher({ data })),
      h(
        "button",
        { type: "button", role: "switch", classe: "interruptor", chave: "gerar", "aria-checked": String(f.gerar), ao: { click: () => loja.preencher({ gerar: !f.gerar }) } },
        h("span", { classe: "calha", "aria-hidden": "true" }), h("span", {}, "Gerar apontamentos depois de transcrever"),
      ),
      f.erro && h("p", { classe: "mensagem mal", role: "alert", chave: "erro" }, icone("erro"), h("span", {}, f.erro)),
    ],
    pe: [
      h("p", { classe: "nota" }, falta ?? (videos.length ? `Mais ${contar(videos.length, "vídeo", "vídeos")} a seguir` : "")),
      botao(videos.length ? "Saltar este vídeo" : "Cancelar", { ao: fechar, inativo: f.aGuardar }),
      botao(f.aGuardar ? "A adicionar…" : "Adicionar à fila", { tipo: "principal", ao: () => void loja.importar(f), inativo: !!falta || f.aGuardar }),
    ],
  });
}

/** Nenhuma vem escolhida: uma transcrição na língua errada não se emenda, só se faz outra vez. */
function linguas(loja: Loja, f: FolhaImportar): No {
  const escolhida = IDIOMAS.findIndex(([c]) => c === f.idioma);
  const tecla = (e: KeyboardEvent) => {
    const passo = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!passo) return;
    e.preventDefault();
    const i = (Math.max(0, escolhida) + (escolhida < 0 ? 0 : passo) + IDIOMAS.length) % IDIOMAS.length;
    loja.preencher({ idioma: IDIOMAS[i][0] });
    (e.currentTarget as Element).querySelectorAll<HTMLElement>('[role="radio"]')[i].focus();
  };
  return h(
    "div",
    { classe: "campo", chave: "linguas" },
    h("span", { classe: "rotulo", id: "importar-lingua" }, "Língua em que são dadas as aulas"),
    h(
      "div",
      { classe: "opcoes", role: "radiogroup", "aria-labelledby": "importar-lingua", "aria-describedby": "importar-lingua-nota", ao: { keydown: tecla } },
      IDIOMAS.map(([codigo, nome], i) =>
        h(
          "button",
          {
            type: "button", role: "radio", "aria-checked": String(i === escolhida), tabindex: i === Math.max(0, escolhida) ? "0" : "-1",
            ao: { click: () => loja.preencher({ idioma: codigo }) },
          },
          nome,
        ),
      ),
    ),
    h("p", { classe: "nota", id: "importar-lingua-nota" }, "O Recap transcreve nesta língua todas as aulas da cadeira. Uma transcrição na língua errada não se corrige depois."),
  );
}
