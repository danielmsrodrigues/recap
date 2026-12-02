// As versões novas do Recap: ver se há, e instalar quando a pessoa manda. As vistas estão em `vistas/atualizacao.ts`.

import { fazer, fecharDefinicoes } from "./ajustes";
import { erroUi } from "./api";
import type { Loja } from "./estado";
import type { Atualizacao } from "./tipos-ajustes";

export interface FolhaAtualizacao {
  tipo: "atualizacao";
  atualizacao: Atualizacao;
  fase: "parada" | "aDescarregar" | "aInstalar";
  erro: string | null;
}

const mudar = (loja: Loja, m: Partial<FolhaAtualizacao>) => loja.mudarFolha("atualizacao", m);

/** Sem rede não se diz nada: ninguém pediu isto. O Recap só procura uma vez por dia. */
export async function procurarAoAbrir(loja: Loja): Promise<void> {
  if (!loja.e.arranque?.atualizacoes) return;
  const atualizacao = await loja.api.procurarAtualizacao(false).catch(() => null);
  if (atualizacao) loja.mudar({ atualizacao });
}

/** A pedido, nas definições: aqui um erro diz-se. */
export async function procurar(loja: Loja): Promise<void> {
  loja.mudarFolha("definicoes", { procura: "aProcurar" });
  const respondeu = await fazer(loja, "versao", async () => loja.mudar({ atualizacao: await loja.api.procurarAtualizacao(true) }));
  loja.mudarFolha("definicoes", { procura: respondeu && !loja.e.atualizacao ? "emDia" : null });
}

export async function abrirAtualizacao(loja: Loja): Promise<void> {
  const { atualizacao } = loja.e;
  if (!atualizacao) return;
  // Instalar fecha o Recap: o que se estava a escrever nas definições grava-se primeiro.
  if (loja.e.folhas.some((f) => f.tipo === "definicoes")) await fecharDefinicoes(loja);
  if (!loja.e.folhas.length) loja.abrirFolha({ tipo: "atualizacao", atualizacao, fase: "parada", erro: null });
}

export async function instalar(loja: Loja): Promise<void> {
  mudar(loja, { fase: "aDescarregar", erro: null });
  try {
    await loja.api.descarregarAtualizacao();
    // Entretanto desistiu-se, ou abriu-se outra coisa por cima: só se instala com esta folha à vista.
    if (loja.e.folhas.at(-1)?.tipo !== "atualizacao") return mudar(loja, { fase: "parada" });
    await passarAoInstalador(loja, false);
  } catch (e) {
    mudar(loja, { fase: "parada", erro: erroUi(e).mensagem });
  }
}

async function passarAoInstalador(loja: Loja, sim: boolean): Promise<void> {
  mudar(loja, { fase: "aInstalar", erro: null });
  const motivos = await loja.api.instalarAtualizacao(sim);
  // Sem motivos, o Recap está a fechar-se.
  if (!motivos.length) return;
  mudar(loja, { fase: "parada" });
  await loja.antesDeSair(motivos, {
    sim: "Instalar agora",
    perde: "Instalar e perder",
    responder: (ja) => {
      if (ja) void passarAoInstalador(loja, true).catch((e) => mudar(loja, { fase: "parada", erro: erroUi(e).mensagem }));
    },
  });
}
