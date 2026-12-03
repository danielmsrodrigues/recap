// A folha das definições, com as secções e os textos do Mac (`SettingsView.swift`): Geral, Claude e Transcrição.

import {
  abrirDefinicoes, apagarChave, comOModelo, escolherPasta, fecharDefinicoes, gravarCaminho, gravarContexto, guardarChave, lerDefinicoes, mudarDefinicoes, mudarPreferencias, porqueNaoMuda,
  verificar, type FolhaDefinicoes, type Separador, type Sitio,
} from "../ajustes";
import { barraDeProgresso, botao } from "../componentes/comuns";
import { dialogo } from "../componentes/dialogo";
import { escolha } from "../componentes/escolha";
import { icone } from "../componentes/icones";
import { radios } from "../componentes/radios";
import { megas } from "../datas";
import { h, type Filho, type No } from "../dom";
import type { Loja } from "../estado";
import type { Definicoes, Modelo, Preferencias } from "../tipos-ajustes";
import { linhaDaVersao } from "./atualizacao";
import { IDIOMAS } from "./importar";

const SEPARADORES: { id: Separador; nome: string }[] = [{ id: "geral", nome: "Geral" }, { id: "claude", nome: "Claude" }, { id: "transcricao", nome: "Transcrição" }];
/** `LinguaApontamentos`. */
const LINGUAS = [["pt-PT", "Português de Portugal"], ["pt-BR", "Português do Brasil"], ["es", "Espanhol"], ["en", "Inglês"]] as const;
/** `CalendarioLetivo.opcoes`. */
const CALENDARIOS = [
  { nome: "Semestres de setembro e fevereiro", inicios: [9, 2] }, { nome: "Semestres de fevereiro e agosto", inicios: [2, 8] },
  { nome: "Trimestres de setembro, janeiro e abril", inicios: [9, 1, 4] }, { nome: "Ano inteiro, sem períodos", inicios: [9] },
];
const MESES = "janeiro fevereiro março abril maio junho julho agosto setembro outubro novembro dezembro".split(" ");

export function folhaDefinicoes(loja: Loja, f: FolhaDefinicoes, parada: boolean): No {
  const tecla = (e: KeyboardEvent) => {
    const i = SEPARADORES.findIndex((s) => s.id === f.separador);
    const n = SEPARADORES.length;
    const para = { ArrowRight: (i + 1) % n, ArrowLeft: (i - 1 + n) % n, Home: 0, End: n - 1 }[e.key];
    if (para === undefined) return;
    e.preventDefault();
    abrirDefinicoes(loja, SEPARADORES[para].id);
    document.getElementById(`definicoes-${SEPARADORES[para].id}`)?.focus();
  };
  const d = f.definicoes;
  return dialogo({
    id: "definicoes", titulo: "Definições", classe: "definicoes", parada, aoFechar: () => void fecharDefinicoes(loja),
    corpo: [
      h(
        "div",
        { classe: "separadores", role: "tablist", "aria-label": "Definições", chave: "separadores", montar: () => acompanhar(loja), ao: { keydown: tecla } },
        SEPARADORES.map((s) =>
          h(
            "button",
            {
              type: "button", role: "tab", id: `definicoes-${s.id}`, "aria-selected": String(s.id === f.separador), "aria-controls": s.id === f.separador ? "definicoes-painel" : undefined,
              tabindex: s.id === f.separador ? "0" : "-1", "data-foco": s.id === f.separador, ao: { click: () => abrirDefinicoes(loja, s.id) },
            },
            s.nome,
          ),
        ),
      ),
      h(
        "div",
        { classe: "painel-definicoes", role: "tabpanel", id: "definicoes-painel", "aria-labelledby": `definicoes-${f.separador}`, chave: f.separador },
        d ? { geral, claude, transcricao }[f.separador](loja, f, d) : f.erroAoLer
          ? [h("p", { classe: "mensagem mal", role: "alert" }, icone("erro"), h("span", {}, f.erroAoLer)), botao("Tentar de novo", { ao: () => void lerDefinicoes(loja) })]
          : h("p", { classe: "nota", role: "status" }, "A ler as definições…"),
      ),
    ],
    pe: [
      botao("Preparar o Recap…", { ao: () => loja.abrirPreparar(), props: { title: "O que falta instalar e descarregar neste PC" } }),
      h("span", { classe: "espaco" }),
      botao("Fechar", { tipo: "principal", ao: () => void fecharDefinicoes(loja) }),
    ],
  });
}

/** Enquanto a folha está aberta: o download a andar, e o Claude Code que se instalou entretanto noutra janela. */
function acompanhar(loja: Loja): () => void {
  const ler = () => void lerDefinicoes(loja);
  let acabou = false;
  let deixar = () => {};
  void loja.api.ouvir("modelo", ler).then((f) => (acabou ? f() : (deixar = f)));
  window.addEventListener("focus", ler);
  return () => {
    acabou = true;
    deixar();
    window.removeEventListener("focus", ler);
  };
}

// MARK: Peças

function seccao(titulo: string, nota: Filho, ...corpo: Filho[]): No {
  return h("section", { classe: "seccao-def", chave: titulo, "aria-label": titulo }, h("h3", {}, titulo), h("div", { classe: "cartao" }, corpo), nota && h("p", { classe: "nota" }, nota));
}

/** O rótulo à esquerda e o que se escolhe à direita. */
const linha = (rotulo: Filho, ...direita: Filho[]): No => h("div", { classe: "linha-def" }, h("span", { classe: "rotulo" }, rotulo), h("div", { classe: "direita-def" }, direita));

const erroEm = (f: FolhaDefinicoes, sitio: Sitio): Filho =>
  f.erro?.sitio === sitio && h("p", { classe: "mensagem mal", role: "alert", chave: `erro-${sitio}` }, icone("erro"), h("span", {}, f.erro.texto));

const escolhaDe = (loja: Loja, id: string, rotulo: string, valor: string, opcoes: { valor: string; nome: string }[], aoEscolher: (v: string) => void): No =>
  linha(rotulo, escolha(loja, { id, rotulo, valor, opcoes, aoEscolher }));

// MARK: Geral

function geral(loja: Loja, f: FolhaDefinicoes, d: Definicoes): Filho {
  const p = f.preferencias;
  const nome = loja.e.cursos.find((c) => c.id === f.curso)?.nome;
  const titulo = loja.e.cursos.length > 1 && nome ? `O curso "${nome}"` : "O teu curso";
  return [
    p && (p.porLer ? porLer(titulo, p.porLer) : curso(loja, f, p, titulo)),
    pasta(loja, f, d),
    p && !p.porLer && barraLateral(loja, p),
    loja.e.arranque?.atualizacoes && seccao("Versão", "O Recap vê uma vez por dia, ao abrir, se há uma versão nova. Só a instala quando carregas no botão.", linhaDaVersao(loja, f), erroEm(f, "versao")),
  ];
}

const porLer = (titulo: string, porque: string): No =>
  seccao(
    titulo, null,
    h(
      "p", { classe: "mensagem atencao", role: "status" }, icone("aviso"),
      h("span", {}, `As definições deste curso ainda não se leram: estão a chegar da nuvem, ou não se consegue ler o ficheiro _recap/definicoes.json. Tenta daqui a pouco. (${porque})`),
    ),
  );

function curso(loja: Loja, f: FolhaDefinicoes, p: Preferencias, titulo: string): No {
  return seccao(
    titulo,
    "O curso diz ao Claude para quem escreve. A língua das aulas é a em que o professor fala: o Whisper transcreve nela. Os apontamentos saem na língua dos apontamentos.",
    h(
      "div",
      { classe: "campo" },
      h("label", { for: "contexto-curso" }, "Curso"),
      h("textarea", {
        id: "contexto-curso", rows: "2", placeholder: "ex.: licenciatura em Ciência de Dados, 1.º ano, numa universidade espanhola", valor: f.contexto ?? p.contexto,
        ao: { input: (e: Event) => loja.mudarFolha("definicoes", { contexto: (e.target as HTMLTextAreaElement).value }), blur: () => void gravarContexto(loja) },
      }),
    ),
    escolhaDe(loja, "idioma-aulas", "Língua das aulas", p.idioma, IDIOMAS.map(([valor, n]) => ({ valor, nome: n })), (idioma) => void mudarPreferencias(loja, { idioma })),
    escolhaDe(loja, "lingua-apontamentos", "Língua dos apontamentos", p.lingua, LINGUAS.map(([valor, n]) => ({ valor, nome: n })), (lingua) => void mudarPreferencias(loja, { lingua })),
    erroEm(f, "curso"),
  );
}

function pasta(loja: Loja, f: FolhaDefinicoes, d: Definicoes): No {
  const porque = porqueNaoMuda(loja);
  const props = { "aria-describedby": porque ? "porque-nao-muda" : undefined };
  return seccao(
    loja.e.cursos.length > 1 ? "Pasta das aulas (de todos os cursos)" : "Pasta das aulas",
    "Noutra pasta, o Recap passa a ler só as aulas que lá estiverem. As atuais ficam onde estão, e os vídeos originais também: nada se move nem se apaga.",
    h("p", { classe: "caminho-def" }, icone("pasta"), h("span", {}, d.pasta)),
    h(
      "div",
      { classe: "acoes" },
      botao("Escolher…", { inativo: !!porque, ao: () => void escolherPasta(loja, "outra"), props }),
      loja.e.icloud && botao("Usar a do iCloud…", { inativo: !!porque, ao: () => void escolherPasta(loja, "icloud"), props: { ...props, title: loja.e.icloud } }),
      !d.usaAPorDefeito && botao("Pasta por defeito", { inativo: !!porque, ao: () => void escolherPasta(loja, "porDefeito"), props: { ...props, title: d.pastaPorDefeito } }),
    ),
    porque && h("p", { classe: "mensagem", id: "porque-nao-muda", role: "status" }, icone("relogio"), h("span", {}, porque)),
    erroEm(f, "pasta"),
  );
}

function nomeDoPeriodo(inicios: number[]): string {
  return { 2: "semestre", 3: "trimestre" }[inicios.length] ?? "período";
}

/** "1.º semestre de setembro a janeiro, 2.º de fevereiro a agosto" (`CalendarioLetivo.descricao`). */
function descricao(inicios: number[]): string {
  const n = inicios.length;
  if (n < 2) return `o ano letivo começa em ${MESES[inicios[0] - 1]}`;
  return inicios.map((m, i) => `${i + 1}.º${i ? "" : ` ${nomeDoPeriodo(inicios)}`} de ${MESES[m - 1]} a ${MESES[(inicios[(i + 1) % n] + 10) % 12]}`).join(", ");
}

function barraLateral(loja: Loja, p: Preferencias): No {
  const periodo = nomeDoPeriodo(p.inicios);
  const valor = p.inicios.join();
  const calendarios = CALENDARIOS.map((c) => ({ valor: c.inicios.join(), nome: c.nome }));
  // Um calendário escrito noutro aparelho continua escolhido até se mudar.
  if (!calendarios.some((c) => c.valor === valor)) calendarios.push({ valor, nome: descricao(p.inicios) });
  return seccao(
    "Barra lateral",
    `Por defeito, o ano e o ${periodo} vêm das datas das aulas (${descricao(p.inicios)}). Num curso de um ano ou sem semestres, escolhe "Só por ano" ou "Sem divisão".`,
    h("span", { classe: "rotulo", id: "organizacao" }, "Organização"),
    radios({
      classe: "opcoes", rotuladoPor: "organizacao", valor: p.organizacao, aoEscolher: (organizacao) => void mudarPreferencias(loja, { organizacao }),
      opcoes: [{ valor: "anoESemestre", corpo: `Por ano e ${periodo}` }, { valor: "ano", corpo: "Só por ano" }, { valor: "nenhuma", corpo: "Sem divisão" }],
    }),
    escolhaDe(loja, "calendario", "Calendário", valor, calendarios, (v) => void mudarPreferencias(loja, { inicios: v.split(",").map(Number) })),
    escolhaDe(
      loja, "duracao-curso", "Duração do curso", String(p.duracao),
      [...new Set([1, 2, 3, 4, 5, 6, 7, 8, p.duracao])].map((n) => ({ valor: String(n), nome: n === 1 ? "1 ano" : `${n} anos` })), (v) => void mudarPreferencias(loja, { duracao: Number(v) }),
    ),
  );
}

// MARK: Claude

function claude(loja: Loja, f: FolhaDefinicoes, d: Definicoes): Filho {
  const pelaApi = d.motor === "api";
  const no = (sitio: Sitio, p: Parameters<typeof mudarDefinicoes>[2]) => void mudarDefinicoes(loja, sitio, p);
  return [
    seccao(
      "Por onde",
      pelaApi
        ? "Usa a API da Anthropic, paga por utilização com créditos à parte da subscrição."
        : "Usa o Claude Code instalado neste PC e a tua subscrição (Pro/Max): sem custos à parte, conta para os limites de utilização.",
      radios({
        classe: "opcoes", rotulo: "Por onde", valor: d.motor, aoEscolher: (motor) => no("claude", { motor }),
        opcoes: [{ valor: "claudeCode", corpo: "Claude Code (subscrição)" }, { valor: "api", corpo: "API da Anthropic" }],
      }),
    ),
    pelaApi ? chave(loja, f, d) : claudeCode(loja, f, d),
    seccao(
      "Modelo",
      "Mais esforço dá apontamentos mais cuidados, mas gasta mais tokens de saída. \"Alto\" é o valor por defeito do Sonnet 5.5.",
      escolhaDe(loja, "modelo-claude", "Modelo", d.modeloClaude, d.modelosClaude, (modeloClaude) => no("claude", { modeloClaude })),
      escolhaDe(loja, "esforco", "Esforço", d.esforco, d.esforcos, (esforco) => no("claude", { esforco })),
      erroEm(f, "claude"),
    ),
  ];
}

function claudeCode(loja: Loja, f: FolhaDefinicoes, d: Definicoes): No {
  const c = loja.e.preparacao?.claude;
  return seccao(
    "Claude Code",
    "Se ainda não fizeste login, abre o PowerShell, corre claude e entra com a tua conta.",
    d.claudeEncontrado
      ? h("p", { classe: "caminho-def" }, icone("visto", "feito"), h("span", {}, c?.versao && `${c.versao} · `, d.claudeEncontrado))
      : h("p", { classe: "mensagem mal" }, icone("erro"), h("span", {}, "Não encontrado. \"Preparar o Recap\" mostra como se instala.")),
    h(
      "div",
      { classe: "campo" },
      h("label", { for: "caminho-claude" }, "Caminho do claude"),
      h("input", {
        id: "caminho-claude", type: "text", placeholder: "automático", autocomplete: "off", spellcheck: "false", valor: f.caminho ?? d.caminhoClaude,
        ao: {
          input: (e: Event) => loja.mudarFolha("definicoes", { caminho: (e.target as HTMLInputElement).value }),
          blur: () => void gravarCaminho(loja),
          keydown: (e: KeyboardEvent) => e.key === "Enter" && void gravarCaminho(loja),
        },
      }),
    ),
    c?.erro && h("p", { classe: "mensagem mal", role: "alert" }, icone("erro"), h("span", {}, c.erro)),
    d.claudeEncontrado && c && !c.sessao && !c.erro && h("p", { classe: "mensagem atencao", role: "status" }, icone("aviso"), h("span", {}, "Falta iniciar sessão com a tua conta Claude.")),
    h("div", { classe: "acoes" }, botao(f.aVerificar ? "A verificar…" : "Verificar", { inativo: f.aVerificar || !d.claudeEncontrado, ao: () => void verificar(loja) })),
  );
}

/** O campo não tem `valor`: o que lá se escreve nunca passa pelo estado. */
function chave(loja: Loja, f: FolhaDefinicoes, d: Definicoes): No {
  const campo = () => document.getElementById("chave-api") as HTMLInputElement;
  const guardar = () => void guardarChave(loja, campo());
  return seccao(
    "Anthropic",
    "Cria uma chave em platform.claude.com → API Keys. Fica só no Gestor de Credenciais deste PC, cifrada com a tua conta do Windows.",
    d.temChave
      ? linha("Chave API", h("span", { classe: "nota" }, "Guardada no Gestor de Credenciais do Windows"), botao("Remover", { ao: () => void apagarChave(loja) }))
      : [
          h(
            "div",
            { classe: "campo", chave: "chave" },
            h("label", { for: "chave-api" }, "Chave API"),
            h("input", {
              id: "chave-api", type: "password", placeholder: "sk-ant-…", autocomplete: "off", spellcheck: "false",
              ao: {
                input: (e: Event) => {
                  const haChave = (e.target as HTMLInputElement).value.trim() !== "";
                  if (haChave !== f.haChave) loja.mudarFolha("definicoes", { haChave });
                },
                keydown: (e: KeyboardEvent) => e.key === "Enter" && guardar(),
              },
            }),
          ),
          h("div", { classe: "acoes", chave: "guardar-chave" }, botao("Guardar a chave", { inativo: !f.haChave, ao: guardar })),
        ],
    d.chavePorLer && h("p", { classe: "mensagem mal", role: "alert" }, icone("erro"), h("span", {}, `Não se consegue saber se há uma chave guardada: ${d.chavePorLer}.`)),
    erroEm(f, "chave"),
  );
}

// MARK: Transcrição

function transcricao(loja: Loja, f: FolhaDefinicoes, d: Definicoes): Filho {
  const aDescarregar = d.modelos.some((m) => m.progresso !== null);
  return seccao(
    "Modelo do Whisper",
    `O modelo é descarregado na primeira transcrição, se ainda não estiver aqui. Fica em ${d.pastaDosModelos}. A língua das aulas escolhe-se em Geral.`,
    radios({
      classe: "modelos", rotulo: "Modelo do Whisper", valor: d.modelos.find((m) => m.escolhido)?.id ?? "", aoEscolher: (modeloWhisper) => void mudarDefinicoes(loja, "modelo", { modeloWhisper }),
      opcoes: d.modelos.map((m) => ({
        valor: m.id, nome: `${m.nome}. ${m.descricao}`,
        corpo: [h("span", { classe: "bola", "aria-hidden": "true" }), h("span", {}, h("strong", {}, m.nome), ` · ${megas(m.bytes)}`, m.sugerido && h("small", { classe: "etiqueta" }, "Sugerido para este PC"), h("small", {}, m.descricao))],
      })),
    }),
    h("ul", { classe: "estado-dos-modelos" }, d.modelos.map((m) => estadoDoModelo(loja, m, aDescarregar))),
    erroEm(f, "modelo"),
  );
}

function estadoDoModelo(loja: Loja, m: Modelo, aDescarregar: boolean): No {
  const fazer = (f: () => Promise<void>) => () => void comOModelo(loja, f);
  const comNome = (verbo: string) => ({ "aria-label": `${verbo} ${m.nome}` });
  const aMeio = m.jaTransferidos > 0;
  return h(
    "li",
    { chave: m.id },
    linha(
      m.nome,
      m.progresso !== null
        ? [barraDeProgresso(`Descarregar ${m.nome}`, m.progresso), m.pelaFila ? h("small", {}, "Para a aula na fila") : botao("Cancelar", { ao: fazer(() => loja.api.modeloCancelar()), props: comNome("Cancelar") })]
        : m.descarregado
          ? [h("span", { classe: "nota" }, "Descarregado"), botao("Apagar", { ao: fazer(() => loja.api.modeloApagar(m.id)), props: comNome("Apagar") })]
          : [
              aMeio && h("span", { classe: "nota" }, `${megas(m.jaTransferidos)} já vieram`),
              botao(aMeio ? "Continuar" : "Descarregar", { inativo: aDescarregar, ao: fazer(() => loja.api.modeloDescarregarEste(m.id)), props: comNome(aMeio ? "Continuar" : "Descarregar") }),
            ],
    ),
    m.erro && h("p", { classe: "mensagem mal", role: "alert" }, icone("erro"), h("span", {}, m.erro)),
  );
}
