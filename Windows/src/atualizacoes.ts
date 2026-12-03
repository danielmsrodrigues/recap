// As versões novas do Recap: ver se há, e instalar quando a pessoa manda. As vistas estão em `vistas/atualizacao.ts`.

import { fazer, fecharDefinicoes } from "./ajustes";
import { erroUi } from "./api";
import type { Folha, Loja } from "./estado";
import type { Atualizacao } from "./tipos-ajustes";

export interface FolhaAtualizacao {
  tipo: "atualizacao";
  /** Muda de cada vez que a folha se abre: o que se começou numa que já se fechou não instala nada, nem mexe na seguinte. */
  vez: symbol;
  atualizacao: Atualizacao;
  fase: "parada" | "aDescarregar" | "aInstalar";
  erro: string | null;
}

const desta = (vez: symbol) => (f: Folha | undefined): f is FolhaAtualizacao => f?.tipo === "atualizacao" && f.vez === vez;
const mudar = (loja: Loja, vez: symbol, m: Partial<FolhaAtualizacao>) => loja.mudar({ folhas: loja.e.folhas.map((f) => (desta(vez)(f) ? { ...f, ...m } : f)) });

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
  if (!loja.e.folhas.length) loja.abrirFolha({ tipo: "atualizacao", vez: Symbol(), atualizacao, fase: "parada", erro: null });
}

export async function instalar(loja: Loja, { vez }: FolhaAtualizacao): Promise<void> {
  mudar(loja, vez, { fase: "aDescarregar", erro: null });
  try {
    await loja.api.descarregarAtualizacao();
    // Entretanto desistiu-se, ou abriu-se outra coisa por cima: só se instala com esta folha à vista.
    if (!desta(vez)(loja.e.folhas.at(-1))) return mudar(loja, vez, { fase: "parada" });
    await passarAoInstalador(loja, vez, []);
  } catch (e) {
    mudar(loja, vez, { fase: "parada", erro: erroUi(e).mensagem });
  }
}

/** `aceites`: os motivos a que a pessoa já disse que sim. Se entretanto há outro, pergunta-se outra vez. */
async function passarAoInstalador(loja: Loja, vez: symbol, aceites: string[]): Promise<void> {
  mudar(loja, vez, { fase: "aInstalar", erro: null });
  const motivos = await loja.api.instalarAtualizacao(aceites);
  // Sem motivos, o Recap está a fechar-se.
  if (!motivos.length) return;
  mudar(loja, vez, { fase: "parada" });
  await loja.antesDeSair(motivos, {
    sim: "Instalar agora",
    perde: "Instalar e perder",
    responder: (ja, lidos) => {
      if (ja) void passarAoInstalador(loja, vez, lidos).catch((e) => mudar(loja, vez, { fase: "parada", erro: erroUi(e).mensagem }));
    },
  });
}
