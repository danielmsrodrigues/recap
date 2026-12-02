// O painel Estudo e os materiais do simulado: conversas, exercícios e ficheiros inventados. Só a desenvolver.

import { PERGUNTA_SOBRE_TRECHO } from "./conversa";
import type { Aula, ErroUi, Estudo, Juntados, Material, PedidoEstudo, PedidoPergunta, Pergunta, TipoDePedido } from "./tipos";

const RESPOSTA = `A derivada em $a$ é o **declive da reta tangente** ao gráfico nesse ponto, e por isso o limite tem de existir e ser finito [00:28].

Se o limite fosse infinito, a reta era vertical e não tinha declive:

$$
\\lim_{h \\to 0} \\frac{\\sqrt[3]{h}}{h} = +\\infty
$$

> 💡 **Explicação extra:** é o caso de $\\sqrt[3]{x}$ em $0$: é contínua, mas não é derivável.

Está em [Derivável e contínua](#derivavel-e-continua).`;

const CONVERSA: Omit<Pergunta, "id">[] = [
  { pergunta: "Resume a aula em 3 frases", resposta: "1. A razão incremental tem um limite, e esse limite é a derivada [00:05].\n2. Lê-se no gráfico como o declive da tangente [00:28].\n3. Ser contínua não chega para ser derivável [00:52].", citacao: null, anexos: [] },
  { pergunta: "Porque é que $f'(a)$ tem de ser finito?", resposta: RESPOSTA, citacao: { texto: "Isto tem uma leitura geométrica: é o declive da reta tangente ao gráfico nesse ponto.", origem: "transcricao", inicio: 28 }, anexos: [] },
  {
    pergunta: "Como se resolve o exercício 3?", citacao: null, anexos: ["folha 2.pdf"],
    resposta: "Usa a regra do produto:\n\n| Fator | Derivada |\n|---|---|\n| $x^2$ | $2x$ |\n| $\\sin x$ | $\\cos x$ |\n\nOs limites de que precisas estão na aula 2, em [Ponto 1](#PREFIXO/ponto-1).\n\n```mermaid\nflowchart LR\n  A[\"Produto\"] --> B[\"Deriva um\"]:::c1\n  A --> C[\"Deriva o outro\"]:::c2\n```",
  },
  { pergunta: "Faz-me um PDF com as regras", citacao: null, anexos: [], resposta: "<!-- pdf -->\n\n# Regras de derivação\n\n- $(f + g)' = f' + g'$\n- $(fg)' = f'g + fg'$\n- $(f \\circ g)' = (f' \\circ g)\\,g'$" },
];

const EXERCICIOS = `# Exercícios: Derivadas

## Exercício 1 · Fácil

Calcula, pela definição, a derivada de $f(x) = 3x + 2$ em $x = 1$.

*Matéria da aula:* definição de derivada [00:05]

> **Resolução**
>
> A razão incremental é $\\frac{3(1+h) + 2 - 5}{h} = 3$, porque o $2$ e o $3$ se anulam com o $5$.
>
> **Resultado:** $f'(1) = 3$

## Exercício 2 · Médio

Deriva:
a) $g(x) = x^2 \\sin x$
b) $h(x) = \\ln(1 + x^2)$

*Matéria da aula:* regras [01:10]

> **Resolução**
>
> a) Regra do produto: $g'(x) = 2x \\sin x + x^2 \\cos x$
> b) Regra da cadeia: $h'(x) = \\frac{2x}{1 + x^2}$
>
> **Resultado:** os dois em cima
`;

const LIMITE = "Atingiste o limite de utilização da tua subscrição. Volta a tentar depois das 18:00.";
const DISCO = "A resposta está feita, mas não ficou guardada: não se conseguiu gravar o ficheiro: o disco está cheio. O Recap continua a tentar, sem a voltar a pedir ao Claude.";

interface DaAula {
  perguntas: Pergunta[];
  exercicios: string | null;
  materiais: Material[];
  pedidos: PedidoEstudo[];
}

const material = (nome: string, bytes: number, n = 0): Material => {
  const ext = nome.split(".").at(-1)!.toLowerCase();
  const tipo = { pdf: "pdf", png: "imagem", jpg: "imagem", xlsx: "folha", docx: "documento", pptx: "apresentacao", csv: "texto", txt: "texto", py: "texto" }[ext] ?? "outro";
  return { id: tipo === "pdf" ? `slides-professor${n > 1 ? `-${n}` : ""}.pdf` : `materiais/${nome}`, nome, bytes, tipo };
};

/** O que o painel precisa do resto do simulado. */
interface Resto {
  mudou: () => void;
  /** A aula dos casos. */
  aula: () => Aula;
  /** O princípio dos links para outra aula da mesma cadeira. */
  prefixo: () => string;
}

export function estudoSimulado(caso: string, resto: Resto) {
  const aulas = new Map<string, DaAula>();
  let proximo = 1;
  let juntados: Juntados | null = null;
  const largados = new Map<string, string[]>();
  const de = (a: Aula): DaAula => {
    const d = aulas.get(a.chave) ?? { perguntas: [], exercicios: null, materiais: a.temPdfs ? [material(`Tema 3 - ${a.tema}.pdf`, 2_412_000)] : [], pedidos: [] };
    aulas.set(a.chave, d);
    return d;
  };
  const comId = (p: Omit<Pergunta, "id">): Pergunta => ({ ...p, id: `p${proximo++}` });
  const pedido = (x: Partial<PedidoEstudo>): PedidoEstudo => ({ tipo: "pergunta", estado: "aCorrer", pergunta: null, citacao: null, texto: "", erro: null, ...x });
  const oQueChega = (p: PedidoEstudo) => (p.tipo === "pergunta" ? RESPOSTA : EXERCICIOS);

  const d = () => de(resto.aula());
  const conversa = () => CONVERSA.map((p) => comId({ ...p, resposta: p.resposta.replace("PREFIXO", resto.prefixo()) }));
  if (caso === "conversa") d().perguntas = conversa();
  if (caso === "a-responder") Object.assign(d(), { perguntas: conversa().slice(0, 1), pedidos: [pedido({ pergunta: "Porque é que o limite tem de ser finito?" })] });
  if (caso === "pergunta-falhada") Object.assign(d(), { perguntas: conversa().slice(0, 1), pedidos: [pedido({ estado: "falhou", pergunta: "Que teorema garante isto?", erro: LIMITE })] });
  if (caso === "resposta-por-guardar") Object.assign(d(), { perguntas: conversa().slice(0, 1), pedidos: [pedido({ estado: "porGuardar", pergunta: "Porque é que o limite tem de ser finito?", texto: RESPOSTA, erro: DISCO })] });
  if (caso === "exercicios") d().exercicios = EXERCICIOS;
  if (caso === "materiais") {
    d().materiais.push(
      material("Folha de exercícios com um nome mesmo muito comprido, daqueles que o professor copia do plano da cadeira.pdf", 340_000, 2), material("notas do 1.º teste.xlsx", 48_200),
      material("quadro.jpg", 1_900_000), material("newton.py", 812), material("instalador.exe", 12_000_000),
    );
  }

  const guardar = (a: DaAula, p: PedidoEstudo) => {
    const texto = p.texto || oQueChega(p);
    if (p.tipo === "pergunta") a.perguntas.push(comId({ pergunta: p.pergunta!, resposta: texto, citacao: p.citacao, anexos: [] }));
    else a.exercicios = texto;
    a.pedidos = a.pedidos.filter((x) => x !== p);
  };
  const aCorrer = () => [...aulas.values()].flatMap((a) => a.pedidos.filter((p) => p.estado === "aCorrer").map((p) => [a, p] as const));
  const comecar = (a: Aula, p: PedidoEstudo) => {
    const x = de(a);
    const ha = x.pedidos.find((y) => y.tipo === p.tipo);
    if (ha && ha.estado !== "falhou") throw { codigo: "ocupado", mensagem: "O Claude ainda está a responder à pergunta anterior." } satisfies ErroUi;
    x.pedidos = [...x.pedidos.filter((y) => y !== ha), p];
    resto.mudou();
  };
  const juntar = (a: Aula, nomes: string[]): Juntados => {
    if (juntados) {
      const j = juntados;
      juntados = null;
      return j;
    }
    const lista = de(a).materiais;
    const antes = lista.length;
    for (const n of nomes) lista.push(material(n, 182_000, lista.filter((m) => m.tipo === "pdf").length + 1));
    const pdfs = lista.slice(antes).filter((m) => m.tipo === "pdf").length;
    if (pdfs) a.temPdfs = true;
    return { pdfs, outros: nomes.length - pdfs, total: nomes.length, erro: null };
  };

  return {
    de,
    porPerguntas: (a: Aula, perguntas: { pergunta: string; resposta: string }[]) => void (de(a).perguntas = perguntas.map((p) => comId({ citacao: null, anexos: [], ...p }))),
    /** Chega mais um bocado do que o Claude está a escrever. */
    avancar() {
      for (const [a, p] of aCorrer()) {
        const tudo = oQueChega(p);
        p.texto = tudo.slice(0, p.texto.length + 24);
        if (p.texto === tudo) guardar(a, p);
      }
      if (aulas.size) resto.mudou();
    },
    acabar() {
      for (const [a, p] of aCorrer()) guardar(a, Object.assign(p, { texto: oQueChega(p) }));
      resto.mudou();
    },
    falhar(erro: string) {
      for (const [, p] of aCorrer()) Object.assign(p, { estado: "falhou", erro, texto: "" });
      resto.mudou();
    },
    proximosJuntados: (j: Juntados) => void (juntados = j),
    largar(nomes: string[]): string | null {
      if (!nomes.length) return null;
      const id = `l${proximo++}`;
      largados.set(id, nomes);
      return id;
    },

    ler: (a: Aula): Estudo => {
      const { perguntas, exercicios, materiais } = de(a);
      return { perguntas, perguntasPorLer: null, exercicios, exerciciosPorLer: null, materiais, materiaisPorLer: null };
    },
    perguntar: (a: Aula, p: PedidoPergunta) => comecar(a, pedido({ pergunta: p.pergunta.trim() || PERGUNTA_SOBRE_TRECHO, citacao: p.citacao })),
    gerarExercicios: (a: Aula) => comecar(a, pedido({ tipo: "exercicios" })),
    cancelar(a: Aula, tipo: TipoDePedido): boolean {
      const x = de(a);
      const antes = x.pedidos.length;
      x.pedidos = x.pedidos.filter((p) => p.tipo !== tipo || p.estado !== "aCorrer");
      resto.mudou();
      return x.pedidos.length < antes;
    },
    repetir(a: Aula, tipo: TipoDePedido) {
      const p = de(a).pedidos.find((x) => x.tipo === tipo);
      if (p?.estado === "porGuardar") guardar(de(a), p);
      if (p?.estado === "falhou") Object.assign(p, { estado: "aCorrer", texto: "", erro: null });
      resto.mudou();
    },
    esquecer(a: Aula, tipo: TipoDePedido) {
      de(a).pedidos = de(a).pedidos.filter((p) => p.tipo !== tipo || p.estado === "aCorrer");
      resto.mudou();
    },
    apagar: (a: Aula, id: string) => void (de(a).perguntas = de(a).perguntas.filter((p) => p.id !== id)),
    juntar: (a: Aula) => juntar(a, ["Tema 4.pdf", "dados.csv"]),
    juntarLargados(a: Aula, id: string): Juntados {
      const nomes = largados.get(id);
      if (!nomes) throw { codigo: "material", mensagem: "Estes ficheiros já não estão à espera. Larga-os outra vez." } satisfies ErroUi;
      largados.delete(id);
      return juntar(a, nomes);
    },
    remover: (a: Aula, id: string) => void (de(a).materiais = de(a).materiais.filter((m) => m.id !== id)),
  };
}
