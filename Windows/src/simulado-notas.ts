// Apontamentos inventados para o simulado, com tudo o que a página sabe desenhar. Só a desenvolver.

export const DERIVADAS = `# Aula 4 · Derivadas

## Resumo

A derivada de uma função num ponto é o **limite da razão incremental**. Tem uma leitura geométrica (o declive da reta tangente) e outra física (a taxa de variação instantânea). Ser contínua não chega para ser derivável.

## Definição [00:00]

> **Definição: derivada num ponto.** A função $f$ é derivável em $a$ se existir, e for finito, o limite
>
> $$
> f'(a) = \\lim_{h \\to 0} \\frac{f(a+h) - f(a)}{h}
> $$

Com $x = a + h$, escreve-se também $f'(a) = \\lim_{x \\to a} \\frac{f(x) - f(a)}{x - a}$. As duas formas são a mesma, e na aula usou-se quase sempre a primeira.

![Reta tangente ao gráfico num ponto](slides-pdf/pagina-07.png)

O declive da reta tangente ao gráfico em $(a, f(a))$ é $f'(a)$, por isso a equação dela é $y = f(a) + f'(a)(x - a)$ [00:28].

> ⭐ **Importante:** o professor disse que a definição por limite sai sempre no exame, com uma função simples.

## Derivável e contínua [00:52]

Se $f$ é derivável em $a$, então é contínua em $a$. O contrário falha: $f(x) = |x|$ é contínua em $0$, mas

$$
\\lim_{h \\to 0^-} \\frac{|h|}{h} = -1 \\neq 1 = \\lim_{h \\to 0^+} \\frac{|h|}{h}
$$

> ⚠️ **Erro comum:** concluir que uma função é derivável só por ser contínua. Os limites laterais da razão incremental têm de ser iguais.

> 💡 **Ext.:** há funções contínuas em toda a reta que não são deriváveis em ponto nenhum, como a de Weierstrass.

## Como decidir

\`\`\`mermaid
flowchart TD
  A[Função f no ponto a] --> B{É contínua em a?}
  B -- Não --> C[Não é derivável]:::c5
  B -- Sim --> D{Os limites laterais<br>são iguais e finitos?}
  D -- Não --> C
  D -- Sim --> E[É derivável]:::c2
\`\`\`

## Regras de derivação [01:20]

| Regra | Função | Derivada |
|---|---|---|
| Soma | $f + g$ | $f' + g'$ |
| Produto | $f \\cdot g$ | $f'g + fg'$ |
| Quociente | $\\frac{f}{g}$ | $\\frac{f'g - fg'}{g^2}$ |
| Cadeia | $f(g(x))$ | $f'(g(x)) \\cdot g'(x)$ |

### Regra do produto

1. Deriva o primeiro e deixa o segundo.
2. Deixa o primeiro e deriva o segundo.
3. Soma os dois.

> 📘 **Guia:** a regra da cadeia está no tema 3, com mais exemplos do que os dados na aula. Ver [a definição](#definicao).

> 👀 **Só mencionado:** derivadas de ordem superior ficam para a semana.

## Exercícios

Deriva:
a) $f(x) = x^2 \\sin x$
b) $g(x) = \\frac{e^x}{x}$
c) $h(x) = \\ln(1 + x^2)$

> **Resolução**
>
> a) $f'(x) = 2x \\sin x + x^2 \\cos x$
> b) $g'(x) = \\frac{e^x (x - 1)}{x^2}$
> c) $h'(x) = \\frac{2x}{1 + x^2}$

Para confirmar no computador:

\`\`\`python
from sympy import symbols, sin, diff
x = symbols("x")
print(diff(x**2 * sin(x), x))
\`\`\`

## Avisos

- Trazer feitos os exercícios 3 a 9 da folha 2.
- O visualizador usado na aula está em [desmos.com](https://www.desmos.com/calculator?lang=pt).
`;

const FRASES = [
  "Uma função contínua num intervalo fechado e limitado tem máximo e mínimo.",
  "O teorema do valor intermédio garante uma solução sem dizer onde ela está.",
  "Nos exercícios convém começar pelos pontos onde a expressão muda.",
  "A continuidade à direita e à esquerda vê-se com os limites laterais.",
];

/** Uns apontamentos mais simples, diferentes em cada aula. */
export const simples = (titulo: string, tema: string): string => `# ${titulo}

## Resumo

${tema}: as ideias principais da aula, por ordem.

${FRASES.map((f, i) => `## Ponto ${i + 1} [0${i}:30]\n\n${f} Com $x_${i} \\to a$, vale $\\lim f(x_${i}) = f(a)$.\n`).join("\n")}`;

export const SERIES = `# Séries numéricas

## Resumo

A aula definiu o que é uma série e quando converge. O critério da razão resolve quase todos os casos com fatoriais.

## Somas parciais [04:12]

Chama-se **soma parcial** a $S_n = a_1 + a_2 + \\dots + a_n$. A série converge se $S_n$ tiver limite:

$$
\\sum_{n=1}^{\\infty} a_n = \\lim_{n \\to \\infty} S_n
$$

- Se $a_n$ não tende para zero, a série diverge.
- O contrário não é verdade: a série harmónica diverge.

> ⚠️ **Erro comum:** $a_n \\to 0$ não chega para a série convergir.

![Somas parciais](slide:12)

## Critério da razão [27:40]

Com $L = \\lim \\left|\\frac{a_{n+1}}{a_n}\\right|$:

| Valor de $L$ | A série |
|---|---|
| $L < 1$ | converge |
| $L > 1$ | diverge |
| $L = 1$ | o critério não decide |

\`\`\`mermaid
flowchart LR
  A[Calcular L] --> B{L}
  B -- menor que 1 --> C[Converge]:::c2
  B -- maior que 1 --> D[Diverge]:::c5
  B -- igual a 1 --> E[Outro critério]:::c3
\`\`\`

## Exercícios

a) $\\sum \\frac{1}{n!}$
b) $\\sum \\frac{n^2}{2^n}$
`;

/** HTML que faz parte do texto. Editar noutro sítio não pode mudar nem perder nada disto. */
export const HTML_NO_TEXTO = `# HTML no meio do texto

Na aula falou-se da etiqueta <title> e da etiqueta <script>, que ficam no <head>. Tudo o que vem a seguir tem de se ler até ao fim.

Em Java usa-se List<Object> e em C++ vector<int>; em código, \`List<Object>\`.

A água é H<sub>2</sub>O, 10<sup>-3</sup> é um milésimo, <u>isto está sublinhado</u>, <mark>isto está marcado</mark> e copia-se com <kbd>Ctrl</kbd>+<kbd>C</kbd>.<!-- um comentário que não se vê -->

<!-- outro comentário, sozinho -->

| Estrutura | Operações |
| --- | --- |
| Pilha | empilhar<br>desempilhar |
| Fila | entrar<br>sair |

<details>
<summary>Ver o exemplo completo</summary>

Um exemplo com **negrito** e $x^2$.

- primeiro
- segundo

</details>

![Reta tangente a $f(x)$](<slides-pdf/pagina-07.png>)

## Última secção

Esta é a última linha: se não se vê, perdeu-se texto.
`;

/** Nada disto pode correr, carregar, navegar ou tapar o resto. */
export const HTML_MAU = `# HTML dentro dos apontamentos

Este texto tem de se ler, e nada mais pode acontecer. O título da janela é o mesmo, não há avisos, e os separadores de rede e da consola só podem ter recusas.

<script>window.apanhado = "script"; document.title = "apanhado"; alert("script")</script>

<img src="x" onerror="window.apanhado = 'onerror'; alert('onerror')">

<img src="https://exemplo.invalid/espia.png" alt="Uma imagem de fora não se carrega">

<svg onload="window.apanhado = 'svg'; alert('svg')"><script>alert("svg")</script></svg>

<iframe src="https://exemplo.invalid" srcdoc="<script>parent.alert('iframe')</script>"></iframe>

<meta http-equiv="refresh" content="0;url=https://exemplo.invalid">

<base href="https://exemplo.invalid/">

<style>body, main { display: none !important }</style>

<link rel="stylesheet" href="https://exemplo.invalid/a.css">

<form action="https://exemplo.invalid" name="body"><input name="getElementById" value="Um formulário não envia nada"><button>Enviar</button></form>

<div id="editor-formula">Um \`id\` da própria página</div>

<a href="javascript:alert('link')">Um link que corre código</a>, <a href="file:///C:/Windows/System32/calc.exe">um para um ficheiro</a> e <a href="https://exemplo.invalid" target="_top" style="position: fixed; inset: 0; z-index: 99">um que tapava tudo</a>.

[Outro link que corre código](javascript:alert("markdown"))

## Depois disto tudo

A página continua a funcionar: $a^2 + b^2 = c^2$, com uma fórmula e um momento [00:28].
`;
