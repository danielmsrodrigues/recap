// O separador "Materiais": os PDFs dos slides e os outros ficheiros do professor. Os caminhos ficam no Recap: daqui só vai o `id`.

import { botao, botaoIcone, vazio } from "../componentes/comuns";
import { icone, type NomeIcone } from "../componentes/icones";
import { tamanho } from "../datas";
import { h, type Filho, type No } from "../dom";
import type { Loja } from "../estado";
import type { Aula, Material } from "../tipos";

const ICONES: Record<string, NomeIcone> = { pdf: "documento", imagem: "imagem", folha: "tabela", apresentacao: "video", texto: "texto" };
const NOMES: Record<string, string> = { pdf: "PDF", imagem: "Imagem", folha: "Folha de cálculo", documento: "Documento", apresentacao: "Apresentação", texto: "Texto", outro: "O Recap não lê este ficheiro" };

export function materiais(loja: Loja, aula: Aula): Filho {
  const { estudo } = loja;
  const dados = estudo.dados();
  const juntar = botao(loja.e.estudo.aJuntar ? "A juntar…" : "Juntar materiais…", { icone: "mais", inativo: loja.e.estudo.aJuntar, ao: () => void estudo.juntar(aula) });
  if (!dados) return loja.e.estudo.erro && vazio("aviso", "Os materiais não se leem", h("p", {}, loja.e.estudo.erro), botao("Tentar de novo", { ao: () => void estudo.ler() }));
  if (dados.materiaisPorLer) return vazio("aviso", "Os materiais não se leem", h("p", {}, dados.materiaisPorLer), botao("Tentar de novo", { ao: () => void estudo.ler() }));
  if (!dados.materiais.length) {
    return vazio(
      "documento", "Ainda sem materiais",
      h("p", {}, "Junta os PDFs dos slides do professor, folhas de Excel, documentos ou imagens, ou larga-os na janela. Entram nos apontamentos e nas respostas às perguntas."), juntar,
    );
  }
  return h(
    "section",
    { classe: "materiais", "aria-label": "Materiais do professor", chave: "materiais" },
    h("div", { classe: "cabeca" }, h("p", { classe: "nota" }, "Entram nos apontamentos e nas respostas às perguntas. Também os podes largar na janela."), juntar),
    h("ul", {}, dados.materiais.map((m) => linha(loja, aula, m))),
  );
}

function linha(loja: Loja, aula: Aula, m: Material): No {
  return h(
    "li",
    { chave: m.id },
    h(
      "button",
      { type: "button", classe: "abrir", "aria-label": `Abrir ${m.nome}`, title: m.nome, disabled: m.tipo === "outro", ao: { click: () => loja.estudo.abrirMaterial(aula, m) } },
      icone(ICONES[m.tipo] ?? "documento"), h("span", { classe: "nome" }, m.nome), h("small", {}, `${NOMES[m.tipo] ?? "Ficheiro"} · ${tamanho(m.bytes)}`),
    ),
    botaoIcone("lixo", `Remover ${m.nome}`, () => loja.estudo.removerMaterial(aula, m), { title: "Remover (vai para a Reciclagem)" }),
  );
}
