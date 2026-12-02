// As palavras de uma procura dentro de um texto, sem ligar a maiúsculas nem a acentos.

const dobrar = (t: string) => t.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** As letras do texto e, de cada uma, se faz parte de uma das palavras procuradas. */
export function marcar(trecho: string, termo: string): { letras: string[]; marcada: boolean[] } {
  const palavras = termo.split(/\s+/u).map(dobrar).filter(Boolean);
  // Letra a letra, para saber a que bocado do texto original corresponde cada bocado do dobrado.
  const letras = [...trecho.normalize("NFC")];
  let dobrado = "";
  const origem: number[] = [];
  letras.forEach((l, i) => {
    for (const d of dobrar(l)) {
      for (let k = 0; k < d.length; k++) origem.push(i);
      dobrado += d;
    }
  });
  const marcada = new Array<boolean>(letras.length).fill(false);
  for (const p of palavras) {
    for (let i = dobrado.indexOf(p); i >= 0; i = dobrado.indexOf(p, i + p.length)) {
      for (let k = i; k < i + p.length; k++) marcada[origem[k]] = true;
    }
  }
  return { letras, marcada };
}

/**
 * O que procurar na página para chegar ao sítio de um resultado (`Pesquisa.termosParaRealcar`): a palavra e as seguintes, até
 * a uma fórmula, e depois só a palavra (a primeira ocorrência dela pode ser noutro parágrafo).
 */
export function termosParaRealcar(trecho: string, termo: string): string[] {
  const { letras, marcada } = marcar(trecho, termo);
  const inicio = marcada.indexOf(true);
  if (inicio < 0) return termo.trim().split(/\s+/u).slice(0, 1);
  let fim = inicio;
  while (marcada[fim]) fim++;
  const palavra = letras.slice(inicio, fim).join("");
  const seguintes = letras.slice(inicio, inicio + 45);
  const formula = seguintes.findIndex((l) => "λμσαβγδεθπη∇∂×·≤≥≠≈∈∞→Σ()[]=+^/|…".includes(l));
  let frase = seguintes.slice(0, formula < 0 ? undefined : formula).join("");
  if (formula < 0 && seguintes.length === 45 && frase.includes(" ")) frase = frase.slice(0, frase.lastIndexOf(" "));
  frase = frase.replace(/^[\s\p{P}]+|[\s\p{P}]+$/gu, "");
  return frase.length > palavra.length + 8 ? [frase, palavra] : [palavra];
}
