// Guardar os apontamentos em PDF ou em Markdown: o menu no cabeçalho da aula, e em baixo o que está a acontecer.

import { criar, exportar } from "../ajustes";
import { botao, botaoIcone } from "../componentes/comuns";
import { girador, icone } from "../componentes/icones";
import { menu } from "../componentes/menu";
import { h, type Filho } from "../dom";
import { aGerar, type Loja } from "../estado";
import type { Aula } from "../tipos";

export function menuExportar(loja: Loja, aula: Aula): Filho {
  if (!aula.temApontamentos) return null;
  const { edicao } = loja.e;
  return menu(loja, {
    id: "exportar", nome: "Exportar", icone: "exportar", title: edicao ? "Conclui a edição para exportar" : "Guardar os apontamentos noutro sítio", inativo: naoExporta(loja, aula),
    normal: true, classe: "so-com-largura", itens: itensDeExportar(loja, aula),
  });
}

const naoExporta = (loja: Loja, aula: Aula): boolean => !!loja.e.edicao || loja.e.exportacao?.fase === "aCriar" || aGerar(loja.jobDe(aula.chave));

/** Também vão no menu "Mais ações" (ver `aula.ts`). */
export const itensDeExportar = (loja: Loja, aula: Aula) => [
  { nome: "Guardar PDF…", inativo: naoExporta(loja, aula), ao: () => void exportar(loja, aula, true) },
  { nome: "Guardar Markdown…", inativo: naoExporta(loja, aula), ao: () => void exportar(loja, aula, false) },
];

export function avisoDeExportar(loja: Loja): Filho {
  const x = loja.e.exportacao;
  if (!x) return null;
  const abrir = (naPasta: boolean) => () => void loja.tentar(() => loja.api.abrirExportado(x.destino.id, naPasta));
  const fechar = botaoIcone("fechar", "Fechar o aviso", () => loja.mudar({ exportacao: null }));
  const aviso = (role: string, classe: string, ...corpo: Filho[]) => h("div", { classe: `aviso-em-baixo aviso-exportar ${classe}`, role, chave: `exportar-${x.fase}` }, corpo);
  if (x.fase === "aCriar") return aviso("status", "", girador(), h("p", {}, x.pdf ? "A criar o PDF…" : "A guardar…", h("small", {}, x.aula.titulo)));
  if (x.fase === "falhou") return aviso("alert", "mal", icone("erro"), h("p", {}, x.erro), botao("Tentar de novo", { ao: () => void criar(loja, x) }), fechar);
  return aviso(
    "status", "", icone("visto", "feito"), h("p", {}, h("strong", {}, x.pdf ? "PDF guardado" : "Markdown guardado"), h("small", { title: x.destino.nome }, x.destino.nome)),
    botao("Abrir", { tipo: "principal", ao: abrir(false) }), botao("Mostrar na pasta", { ao: abrir(true) }), fechar,
  );
}
