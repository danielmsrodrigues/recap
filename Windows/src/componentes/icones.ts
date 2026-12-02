// Os ícones da app: poucos, de 16 px, com a cor do texto à volta. São só desenho; o nome vai em quem os usa (`marca`).

import { h, type No } from "../dom";

const TRACOS = {
  casa: "M2.5 7.5 8 2.8l5.5 4.7M4 6.5v6.7h3v-3.4h2v3.4h3V6.5",
  lista: "M5.5 4h8M5.5 8h8M5.5 12h8M2.5 4h.01M2.5 8h.01M2.5 12h.01",
  alvo: "M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11ZM8 6.2a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 0 0 0-3.6Z",
  relogio: "M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11ZM8 5v3.2l2 1.3",
  lupa: "M7 2.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9ZM10.3 10.3l3.2 3.2",
  visto: "m3.5 8.5 3 3 6-7",
  documento: "M4 2h5l3 3v9H4zM9 2v3h3M6 8.5h4M6 11h4",
  livro: "M8 4C6.6 3 4.7 2.7 2.5 3v9.5c2.2-.3 4.1 0 5.5 1 1.4-1 3.3-1.3 5.5-1V3C11.3 2.7 9.4 3 8 4Zm0 0v9.5",
  aviso: "M8 2.5 14 13H2zM8 6.5v3M8 11.3v.01",
  erro: "M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11ZM6 6l4 4M10 6l-4 4",
  pasta: "M2 4.2h4l1.5 1.6H14v7H2z",
  video: "M2 4h8.5v8H2zM10.5 7l3.5-2v6l-3.5-2",
  mais: "M8 3v10M3 8h10",
  fechar: "m4 4 8 8M12 4l-8 8",
  baixo: "m4 6.5 4 4 4-4",
  ajustes: "M2.5 5h5M11.5 5h2M2.5 11h2M8.5 11h5M9.5 3.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4ZM6.5 9.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4Z",
  copiar: "M5.5 5.5h7.5v7.5H5.5zM10.5 3H3v7.5",
  pausa: "M6 4v8M10 4v8",
  saltar: "M3 11c0-4 2.5-6 5.5-6H13M10.5 2.5 13 5l-2.5 2.5",
  circulo: "M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11Z",
  curso: "M1.5 6 8 3l6.5 3L8 9zM4.2 7.5v3.3c2 1.6 5.6 1.6 7.6 0V7.5M14.5 6v4",
  centelha: "M8 2.5 9.4 6.6 13.5 8 9.4 9.4 8 13.5 6.6 9.4 2.5 8l4.1-1.4Z",
  seguir: "m6 4 4 4-4 4",
  onda: "M2.5 7v2M5.25 4.5v7M8 2.5v11M10.75 5v6M13.5 7v2",
  texto: "M3 4h10M8 4v8.5",
  lapis: "M3 13l.6-2.9 7-7a1.2 1.2 0 0 1 1.7 0l.6.6a1.2 1.2 0 0 1 0 1.7l-7 7zM9.4 4.3l2.3 2.3",
  acima: "m4 9.5 4-4 4 4",
  negrito: "M4.8 3h3.7a2.4 2.4 0 0 1 0 4.8H4.8zM4.8 7.8h4.4a2.6 2.6 0 0 1 0 5.2H4.8z",
  italico: "M7 3h5M4 13h5M9.8 3 6.2 13",
  numerada: "M6.5 4h7M6.5 8h7M6.5 12h7M2.3 3.2l1-.7v3M2.2 10.6c.3-.6 1.7-.6 1.7.3 0 .7-1.7 1.3-1.7 2.2h1.8",
  formula: "M9.8 3.2C8.6 2.6 7.7 3 7.4 4.6L6.2 11c-.3 1.7-1.2 2.2-2.4 1.6M5 6.5h4.5M9.5 9.3l3.3 3.7M12.8 9.3 9.5 13",
  exportar: "M8 10V2.5M5 5l3-3 3 3M3 9.5v3.8h10V9.5",
  descarregar: "M8 2.5V10M5 7l3 3 3-3M3 9.5v3.8h10V9.5",
  pontos: "M3.5 8h.01M8 8h.01M12.5 8h.01",
  desfazer: "M5.5 2.8 2.8 5.5l2.7 2.7M3 5.5h6a3.7 3.7 0 0 1 0 7.4H6.5",
  refazer: "m10.5 2.8 2.7 2.7-2.7 2.7M13 5.5H7a3.7 3.7 0 0 0 0 7.4h2.5",
  balao: "M2.5 3h11v8H7.8L4.5 13.8V11h-2zM5.3 6h5.4M5.3 8.3h3.4",
  enviar: "M8 13V3.5M4 7.2l4-4 4 4",
  parar: "M4.5 4.5h7v7h-7z",
  lixo: "M3 4.5h10M6.3 4.5V2.8h3.4v1.7M4.3 4.5l.6 8.7h6.2l.6-8.7M6.8 7v3.8M9.2 7v3.8",
  imagem: "M2.5 3h11v10h-11zM2.5 11l3.3-3.3 2.6 2.6 1.6-1.6 3.5 3.3M10.5 5.7v.01",
  tabela: "M2.5 3h11v10h-11zM2.5 6.3h11M2.5 9.6h11M6.5 3v10",
} as const;

export type NomeIcone = keyof typeof TRACOS;

export function icone(nome: NomeIcone, classe = ""): No {
  return h("svg", { classe: `icone ${classe}`.trim(), viewBox: "0 0 16 16", "aria-hidden": "true", focusable: "false" }, h("path", { d: TRACOS[nome] }));
}

/** Um ícone que diz alguma coisa: o nome aparece por cima com o rato e é o que se ouve. */
export function marca(nome: NomeIcone, diz: string, classe = ""): No {
  return h("span", { classe: `marca ${classe}`.trim(), title: diz }, icone(nome), soLeitor(diz));
}

export const soLeitor = (t: string): No => h("span", { classe: "so-leitor" }, t);

export const girador = (): No => h("span", { classe: "girador", "aria-hidden": "true" });

/** O documento laranja das aulas com PDFs. */
export const pilulaPdf = (): No =>
  h("span", { classe: "pdf", title: "Tem PDFs do professor" }, icone("documento"), h("span", { "aria-hidden": "true" }, "PDF"), soLeitor("Tem PDFs do professor"));
