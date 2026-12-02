import { describe, expect, it } from "vitest";
import { ancora, resolver, seccoes } from "../src/notas/seccoes";
import { termosParaRealcar } from "../src/procura";

// Os mesmos apontamentos de `ApontamentosTests/SeccoesTests.swift`.
const notas = `# Aula 1 · Conceito de empresa

## Resumo
Texto do resumo.

## O que é uma empresa [00:00]

### Definição tradicional [00:00]

### Valor **não** é o mesmo que benefício [03:01]

\`\`\`python
# isto é um comentário, não um título
\`\`\`

### Exemplo: Amazon, que setor? [23:01]

## Valores próprios $\\lambda_1$ [41:20] ##

#semespaco não é título

> ## Dentro de uma citação também não

### Exemplo: Amazon, que setor? [52:00]
`;
const ir = (a: string, texto: string) => resolver({ ancora: a, texto }, seccoes(notas));

describe("as secções dos apontamentos", () => {
  it("tem_as_ancoras_do_mac", () => {
    expect(seccoes(notas)).toEqual([
      "aula-1-conceito-de-empresa", "resumo", "o-que-e-uma-empresa", "definicao-tradicional", "valor-nao-e-o-mesmo-que-beneficio",
      "exemplo-amazon-que-setor", "valores-proprios-1", "exemplo-amazon-que-setor-2",
    ]);
    expect(ancora("Ação & Reação — Ñandú")).toBe("acao-reacao-nandu");
    expect(ancora("  --  ")).toBe("");
  });

  it("resolve_a_ancora_exata_com_ou_sem_acentos", () => {
    expect(ir("#definicao-tradicional", "Definição tradicional")).toBe(3);
    expect(ir("exemplo-amazon-que-setor-2", "x")).toBe(7);
    expect(ir("#O-que-é-uma-empresa", "")).toBe(2);
    expect(ir("#o-que-%C3%A9-uma-empresa", "")).toBe(2);
    expect(ir("#100%", "Resumo")).toBe(1);
  });

  it("resolve_pelo_texto_ou_por_um_titulo_parecido", () => {
    expect(ir("#seccao-3", "Definição tradicional [00:00]")).toBe(3);
    expect(ir("#valores-proprios", "Valores próprios")).toBe(6);
    expect(ir("#resumo-da-aula", "")).toBe(1);
    expect(ir("#presa", "")).toBeNull();
    expect(ir("#redes-neuronais", "Redes neuronais")).toBeNull();
    expect(ir("#", "")).toBeNull();
  });
});

describe("do resultado da procura para a página", () => {
  it("procura_a_frase_e_depois_so_a_palavra", () => {
    expect(termosParaRealcar("o polinómio característico de A é det(A - λI)", "polinomio")).toEqual(["polinómio característico de A é det", "polinómio"]);
    expect(termosParaRealcar("a regra de Cauchy", "cauchy")).toEqual(["Cauchy"]);
    expect(termosParaRealcar("nada disto", "outra coisa")).toEqual(["outra"]);
    expect(termosParaRealcar(`valor ${"palavra ".repeat(10)}`, "valor")[0]).toBe("valor palavra palavra palavra palavra");
  });
});
