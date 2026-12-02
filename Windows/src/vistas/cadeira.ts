// "Editar cadeira": o glossário, a língua e a cor (`CadeiraSheet.swift`). O nome, o semestre e a câmara mudam-se no Mac.

import { guardarCadeira, type FolhaCadeira } from "../ajustes";
import { botao } from "../componentes/comuns";
import { dialogo } from "../componentes/dialogo";
import { escolha } from "../componentes/escolha";
import { icone } from "../componentes/icones";
import { radios } from "../componentes/radios";
import { h, type No } from "../dom";
import type { Loja } from "../estado";
import { NOMES_DAS_CORES, PALETA } from "../revisao";
import { IDIOMAS } from "./importar";

const nomeDe = (codigo: string) => IDIOMAS.find(([c]) => c === codigo)?.[1] ?? "Espanhol";

export function folhaCadeira(loja: Loja, f: FolhaCadeira, parada: boolean): No {
  const mudar = (m: Partial<FolhaCadeira>) => loja.mudarFolha("cadeira", { erro: null, ...m });
  const fechar = () => !f.aGuardar && loja.fecharFolha("cadeira");
  return dialogo({
    id: "cadeira", titulo: "Editar cadeira", classe: "larga", parada, aoFechar: fechar, aoConfirmar: () => void guardarCadeira(loja, f),
    corpo: [
      h("p", { classe: "ficheiro", title: f.cadeira.nome }, icone("livro"), h("span", {}, f.cadeira.nome)),
      h(
        "div",
        { classe: "campo", chave: "cor" },
        h("span", { classe: "rotulo", id: "cadeira-cor" }, "Cor"),
        radios({
          classe: "opcoes cores", rotuladoPor: "cadeira-cor", valor: String(f.cor ?? -1), aoEscolher: (v) => mudar({ cor: Number(v) < 0 ? null : Number(v) }),
          opcoes: [
            { valor: "-1", corpo: "Automática", dica: "Uma cor que nenhuma outra cadeira do semestre tem, escolhida pelo nome" },
            ...PALETA.map((matiz, i) => ({ valor: String(i), nome: NOMES_DAS_CORES[i], dica: NOMES_DAS_CORES[i], corpo: h("span", { classe: "cor", estilo: { "--matiz": String(matiz) } }) })),
          ],
        }),
      ),
      h(
        "div",
        { classe: "campo", chave: "idioma" },
        h("span", { classe: "rotulo" }, "Língua das aulas"),
        escolha(loja, {
          id: "cadeira-idioma", rotulo: "Língua das aulas", valor: f.idioma, aoEscolher: (idioma) => mudar({ idioma }),
          opcoes: [{ valor: "", nome: `A das Definições (${nomeDe(f.antes.idiomaDoCurso)})` }, ...IDIOMAS.map(([valor, nome]) => ({ valor, nome }))],
        }),
        h("p", { classe: "nota" }, "Vale para as próximas transcrições. As que já estão feitas ficam na língua em que se fizeram."),
      ),
      h(
        "div",
        { classe: "campo", chave: "glossario" },
        h("label", { for: "cadeira-glossario" }, "Glossário"),
        h(
          "p", { classe: "nota", id: "cadeira-glossario-nota" },
          `Um termo por linha, em ${nomeDe(f.idioma || f.antes.idiomaDoCurso).toLowerCase()}, como o professor o diz. Podes acrescentar a tradução: autovalor = valor próprio. Os termos ajudam o Whisper a reconhecê-los (só cabem cerca de 30) e o Claude a traduzi-los.`,
        ),
        h("textarea", {
          id: "cadeira-glossario", classe: "codigo", rows: "8", spellcheck: "false", "aria-describedby": "cadeira-glossario-nota", valor: f.glossario, "data-foco": true,
          ao: { input: (e: Event) => mudar({ glossario: (e.target as HTMLTextAreaElement).value }) },
        }),
      ),
      f.erro && h("p", { classe: "mensagem mal", role: "alert", chave: "erro" }, icone("erro"), h("span", {}, f.erro)),
    ],
    pe: [botao("Cancelar", { ao: fechar, inativo: f.aGuardar }), botao(f.aGuardar ? "A guardar…" : "Guardar", { tipo: "principal", ao: () => void guardarCadeira(loja, f), inativo: f.aGuardar })],
  });
}
