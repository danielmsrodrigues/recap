// O que as listas mostram a partir das aulas: o que falta rever, a sigla e a cor de cada cadeira (`Revisao.swift`).

import { mesmoDia, nomeDoDia } from "./datas";
import type { Aula, Cadeira, Chave, Semestre } from "./tipos";

/** A mais recente primeiro; no mesmo momento, a criada por último. */
export function maisRecentes(aulas: Aula[]): Aula[] {
  return [...aulas].sort((a, b) => b.data.localeCompare(a.data) || b.criadaEm.localeCompare(a.criadaEm));
}

export const todasAsAulas = (cadeiras: Cadeira[]): Aula[] => maisRecentes(cadeiras.flatMap((c) => c.aulas));

/** Com apontamentos e ainda não revista (uma aula sem apontamentos não tem o que rever). */
export const estaPorRever = (a: Aula): boolean => a.temApontamentos && !a.revista;

export const porRever = (cadeiras: Cadeira[]): Aula[] => todasAsAulas(cadeiras).filter(estaPorRever);

/** Depois de marcar uma como revista: a mais recente das outras. */
export const proximaPorRever = (chave: Chave, cadeiras: Cadeira[]): Aula | undefined => porRever(cadeiras).find((a) => a.chave !== chave);

/** As aulas dos últimos 7 dias. */
export function semana(cadeiras: Cadeira[], agora: Date): Aula[] {
  const desde = new Date(agora);
  desde.setDate(desde.getDate() - 7);
  return todasAsAulas(cadeiras).filter((a) => new Date(a.data) >= desde);
}

/** Quantas faltam rever, "emDia" se nenhuma, ou "semNada" se ainda não há apontamentos. */
export function estadoDaCadeira(c: Cadeira): number | "emDia" | "semNada" {
  const com = c.aulas.filter((a) => a.temApontamentos);
  if (!com.length) return "semNada";
  return com.filter((a) => !a.revista).length || "emDia";
}

/** As aulas (já por ordem) com um cabeçalho por dia. */
export function porDia(aulas: Aula[], agora: Date): { nome: string; aulas: Aula[] }[] {
  const grupos: { dia: Date; nome: string; aulas: Aula[] }[] = [];
  for (const a of aulas) {
    const d = new Date(a.data);
    const ultimo = grupos.at(-1);
    if (ultimo && mesmoDia(ultimo.dia, d)) ultimo.aulas.push(a);
    else grupos.push({ dia: d, nome: nomeDoDia(d, agora), aulas: [a] });
  }
  return grupos;
}

export const chaveDoSemestre = (s: Semestre): string => `${s.ano}.${s.numero}`;

/** Os que têm cadeiras, do mais recente para o mais antigo. */
export function semestres(cadeiras: Cadeira[]): Semestre[] {
  const unicos = new Map(cadeiras.map((c) => [chaveDoSemestre(c.semestre), c.semestre]));
  return [...unicos.values()].sort((a, b) => b.ano - a.ano || b.numero - a.numero);
}

// ---------------------------------------------------------------------------
// A sigla e a cor
// ---------------------------------------------------------------------------

const LIGACOES = new Set("de do da dos das e y i o a os as el la los las del em en no na para of and the to".split(" "));

/** Duas letras: as iniciais das duas primeiras palavras que contam, ou as duas primeiras letras de uma só. */
export function sigla(nome: string): string {
  const palavras = nome.normalize("NFC").split(/\s+/u).filter(Boolean);
  const contam = palavras.filter((p) => !LIGACOES.has(p.toLowerCase()));
  const usadas = contam.length ? contam : palavras;
  if (!usadas.length) return "?";
  const letras = (p: string, n: number) => [...p].slice(0, n).join("");
  return (usadas.length === 1 ? letras(usadas[0], 2) : letras(usadas[0], 1) + letras(usadas[1], 1)).toUpperCase();
}

/** Matizes, em graus, que não se confundem uns com os outros (`Revisao.paleta`). */
export const PALETA = [215, 140, 45, 285, 350, 180, 100, 255];
export const NOMES_DAS_CORES = ["Azul", "Verde", "Âmbar", "Roxo", "Vermelho", "Turquesa", "Lima", "Anil"];

/** A cor que sai do nome: a mesma em todos os aparelhos. Só interessa o resto por 8, por isso chegam 32 bits. */
function preferida(nome: string): number {
  let x = 5381;
  for (const c of nome.toLowerCase().normalize("NFD")) x = (Math.imul(x, 33) + c.codePointAt(0)!) >>> 0;
  return x % PALETA.length;
}

/**
 * O matiz de cada cadeira de um semestre, pelo nome. As escolhidas à mão ficam; as outras partem da cor do nome e, se já
 * for de outra, passam à seguinte livre. Só a partir de 8 cadeiras é que se repetem.
 */
export function matizes(cadeiras: { nome: string; cor: number | null }[]): Map<string, number> {
  const cores = new Map<string, number>();
  for (const c of cadeiras) if (c.cor !== null && PALETA[c.cor] !== undefined) cores.set(c.nome, PALETA[c.cor]);
  const tomadas = new Set(cores.values());
  let livres = PALETA.map((_, i) => i).filter((i) => !tomadas.has(PALETA[i]));
  const nfc = (t: string) => t.normalize("NFC");
  const semCor = [...new Set(cadeiras.map((c) => c.nome))].filter((n) => !cores.has(n)).sort((a, b) => (nfc(a) < nfc(b) ? -1 : 1));
  for (const nome of semCor) {
    const quer = preferida(nome);
    const i = livres.find((l) => l >= quer) ?? livres[0] ?? quer;
    livres = livres.filter((l) => l !== i);
    cores.set(nome, PALETA[i]);
  }
  return cores;
}
