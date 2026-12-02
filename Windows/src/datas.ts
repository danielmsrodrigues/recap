// Datas, durações e tamanhos como o Mac os escreve.

const MESES = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
const DIAS = ["Domingo", "Segunda-feira", "Terça-feira", "Quarta-feira", "Quinta-feira", "Sexta-feira", "Sábado"];

const dataDe = (d: string | Date) => (typeof d === "string" ? new Date(d) : d);
/** Um número por dia do calendário local. */
const dia = (d: Date) => Math.round(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86_400_000);

/** "3 out" */
export function dataCurta(d: string | Date): string {
  const x = dataDe(d);
  return `${x.getDate()} ${MESES[x.getMonth()].slice(0, 3)}`;
}

/** "3 out 2026", sem se partir ao meio. */
export function dataComAno(d: string | Date): string {
  return `${dataCurta(d)} ${dataDe(d).getFullYear()}`.replaceAll(" ", "\u00a0");
}

/** "Quarta-feira, 21 de outubro" */
export function diaPorExtenso(d: Date): string {
  return `${DIAS[d.getDay()]}, ${d.getDate()} de ${MESES[d.getMonth()]}`;
}

/** "Hoje", "Ontem" ou o dia por extenso (com o ano, se não for este). */
export function nomeDoDia(d: Date, agora: Date): string {
  const ha = dia(agora) - dia(d);
  if (ha === 0) return "Hoje";
  if (ha === 1) return "Ontem";
  return diaPorExtenso(d) + (d.getFullYear() === agora.getFullYear() ? "" : ` de ${d.getFullYear()}`);
}

export function mesmoDia(a: Date, b: Date): boolean {
  return dia(a) === dia(b);
}

/** `mm:ss`, com os minutos a passar dos 59 (89:59). */
export function tempo(segundos: number): string {
  const t = Math.max(0, Math.floor(segundos));
  const dois = (n: number) => String(n).padStart(2, "0");
  return `${dois(Math.floor(t / 60))}:${dois(t % 60)}`;
}

/** "1 h 32 min", "45 min", "40 s" */
export function duracao(segundos: number): string {
  const t = Math.round(segundos);
  const [horas, minutos] = [Math.floor(t / 3600), Math.floor((t % 3600) / 60)];
  if (horas > 0) return `${horas} h ${minutos} min`;
  return minutos > 0 ? `${minutos} min` : `${t} s`;
}

/** "574 MB" */
export function megas(bytes: number): string {
  return `${Math.round(bytes / 1_000_000)} MB`;
}

/** "2,4 MB", "340 KB" */
export function tamanho(bytes: number): string {
  if (bytes >= 1_000_000) return `${(bytes / 1_000_000).toFixed(1).replace(".", ",").replace(/,0$/, "")} MB`;
  return bytes >= 1000 ? `${Math.round(bytes / 1000)} KB` : `${bytes} bytes`;
}

/** "1 aula", "3 aulas" */
export function contar(n: number, um: string, varios: string): string {
  return `${n} ${n === 1 ? um : varios}`;
}
