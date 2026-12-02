// O que vem de `src-tauri/src/dto_ajustes.rs`, campo por campo: as definições, a cadeira e exportar.

import type { Caminho } from "./tipos";

/** Nunca traz a chave da API: só se há uma. */
export interface Definicoes {
  pasta: string;
  pastaPorDefeito: string;
  usaAPorDefeito: boolean;
  motor: "claudeCode" | "api";
  /** Vazio = procurar nos sítios habituais. */
  caminhoClaude: string;
  claudeEncontrado: string | null;
  modeloClaude: string;
  modelosClaude: Opcao[];
  esforco: string;
  esforcos: Opcao[];
  temChave: boolean;
  chavePorLer: string | null;
  modelos: Modelo[];
  pastaDosModelos: string;
}

export interface Opcao {
  valor: string;
  nome: string;
}

export interface Modelo {
  id: string;
  nome: string;
  descricao: string;
  bytes: number;
  escolhido: boolean;
  sugerido: boolean;
  descarregado: boolean;
  /** De 0 a 1, enquanto se descarrega. */
  progresso: number | null;
  jaTransferidos: number;
  /** É a fila que o está a descarregar: cancela-se lá. */
  pelaFila: boolean;
  erro: string | null;
}

/** Só o que se muda. */
export interface PedidoDefinicoes {
  motor?: string;
  caminhoClaude?: string;
  modeloClaude?: string;
  esforco?: string;
  modeloWhisper?: string;
}

/** A pasta que se acabou de escolher; ainda não se mudou para ela. */
export interface PastaProposta {
  pasta: string;
  cadeiras: number;
  aulas: number;
  vazia: boolean;
}

export interface Preferencias {
  contexto: string;
  idioma: string;
  lingua: string;
  organizacao: string;
  inicios: number[];
  duracao: number;
  /** O ficheiro existe e não se lê: não se mudam. */
  porLer: string | null;
}

/** Só o que se muda. */
export interface PedidoPreferencias {
  contexto?: string;
  idioma?: string;
  lingua?: string;
  organizacao?: string;
  inicios?: number[];
  duracao?: number;
}

export interface CadeiraEditavel {
  glossario: string;
  /** "" = a do curso. */
  idioma: string;
  cor: number | null;
  idiomaDoCurso: string;
}

/** `null` é para ficar como está. */
export interface PedidoCadeira {
  pasta: Caminho;
  glossario: string | null;
  /** "" = a do curso. */
  idioma: string | null;
  /** -1 = automática. */
  cor: number | null;
}

/** Onde a pessoa escolheu guardar: o caminho fica no Recap. */
export interface Destino {
  id: string;
  nome: string;
}

/** Uma versão nova do Recap. */
export interface Atualizacao {
  versao: string;
  /** O que mudou, em texto simples. */
  notas: string;
}
