// A app e a página dos apontamentos. A página vive numa iframe de outra origem e só se fala com ela por `postMessage`; o lado
// de lá é `pagina.js`. De cá confirma-se tudo o que chega: os apontamentos podem trazer HTML de qualquer pessoa.
//
//   app → página   { tipo: "ola" }                           quando a iframe carrega; a página fixa a origem da app
//                  { tipo: "pedido", id, nome, args }        uma função de `PEDIDOS` (pagina.js)
//   página → app   { tipo: "pronta" }                        resposta ao "ola"
//                  { tipo: "resposta", id, valor | erro }
//                  { tipo: "mensagem", nome, valor }         uma das nove do `notes.js` (as de `NotesWebView.mensagens`)
//                  { tipo: "tecla", tecla }                  um atalho da app, com o foco lá dentro
//                  { tipo: "ligacao", url }                  carregou-se num link http(s)
//                  { tipo: "saiu" }                          a página perdeu o foco
//                  { tipo: "apagar", id }                    na conversa, o botão de apagar uma pergunta
//
// Todas levam `recap: "notas"`.

export const MENSAGENS = ["timestamp", "alterado", "formato", "selecao", "perguntar", "procura", "seccao", "guardarPDF", "altura"] as const;

export interface Formato {
  negrito: boolean;
  italico: boolean;
  /** "p", "h1", "blockquote"… */
  bloco: string;
}

export interface Procura {
  total: number;
  /** -1 sem nenhuma. */
  atual: number;
}

/** Um link `[Título](#ancora)`. */
export interface Ligacao {
  ancora: string;
  texto: string;
}

export interface Tecla {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
}

export interface EventosDasNotas {
  /** Segundos. */
  timestamp: number;
  alterado: true;
  formato: Formato;
  /** Há texto selecionado sobre o qual se pode perguntar. */
  selecao: boolean;
  perguntar: string;
  procura: Procura;
  seccao: Ligacao;
  guardarPDF: number;
  altura: number;
  tecla: Tecla;
  ligacao: string;
  saiu: null;
  /** O `id` de uma pergunta. */
  apagar: string;
  /** A página não sabe de que bloco da fonte é cada coisa: o que se gravar vem todo refeito (ver `blocos.js`). */
  semBlocos: null;
  /** Este documento já está desenhado na página; "" se ela vai abrir outra vez. */
  desenhada: string;
}

const numero = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v) && v >= 0;
const texto = (v: unknown, maximo = 200_000): v is string => typeof v === "string" && v.length <= maximo;
const campos = (v: unknown): Record<string, unknown> => (v && typeof v === "object" ? (v as Record<string, unknown>) : {});

/** Cada mensagem do `notes.js` como se espera, ou `undefined` se não é de jeito. */
const LER: { [N in (typeof MENSAGENS)[number]]: (v: unknown) => EventosDasNotas[N] | undefined } = {
  timestamp: (v) => (numero(v) ? v : undefined),
  alterado: () => true,
  formato(v) {
    const { negrito, italico, bloco } = campos(v);
    return texto(bloco, 20) ? { negrito: !!negrito, italico: !!italico, bloco } : undefined;
  },
  selecao: (v) => !!v,
  perguntar: (v) => (texto(v) ? v : undefined),
  procura(v) {
    const { total, atual } = campos(v);
    return numero(total) && typeof atual === "number" ? { total, atual } : undefined;
  },
  seccao(v) {
    const { ancora, texto: t } = campos(v);
    return texto(ancora, 2000) ? { ancora, texto: texto(t, 2000) ? t : "" } : undefined;
  },
  guardarPDF: (v) => (numero(v) ? v : undefined),
  altura: (v) => (numero(v) ? v : undefined),
};

const TECLAS = new Set(["f5", "f3", "escape", "ctrl+f", "ctrl+g", "ctrl+r", "ctrl+o", "ctrl+,", "ctrl+e", "ctrl+enter"]);

/** Entre dois desenhos do texto a chegar: refazer a página a cada pedaço era pesado (no Mac é igual). */
const ENTRE_DESENHOS = 330;
const PRAZO = 10_000;
const PRAZO_EDITAR = 3000;

/**
 * Onde está a página. Na app é um endereço à parte (`src-tauri/src/esquema.rs`), e não é `recap-notas.localhost`: o Tauri toma
 * esse por seu, e a página podia usar os comandos. A desenvolver no browser, vem do servidor do Vite.
 */
export function enderecoDasNotas(): string {
  if (!("__TAURI_INTERNALS__" in window)) return "/web/notas.html";
  return navigator.userAgent.includes("Windows") ? "http://recap-notas.pagina.localhost/notas.html" : "recap-notas://pagina/notas.html";
}

interface Documento {
  md: string;
  pasta: string;
  emStreaming: boolean;
  documento: string;
}

interface Pedido {
  nome: string;
  args: unknown[];
  ok: (v: any) => void;
  falha: (e: Error) => void;
  relogio: ReturnType<typeof setTimeout>;
  /** Só vale para este documento. */
  documento: string | null;
  mandado: boolean;
}

export class Notas {
  readonly endereco: string;
  private readonly origem: string;
  private iframe: HTMLIFrameElement | null = null;
  private pronta = false;
  private ultimo = 0;
  private readonly pedidos = new Map<number, Pedido>();
  private readonly ouvintes = new Map<string, (v: never) => void>();
  private mostrado: Documento | null = null;
  private porMostrar: Documento | null = null;
  private desenhadaEm = 0;
  private relogio?: ReturnType<typeof setTimeout>;
  /** O documento que se está a editar. */
  private aEditar: string | null = null;
  private coresDoWindows: unknown = null;

  /** `conversa`: a do painel Estudo, com a letra mais pequena e as perguntas em balões (ver `conversa.js`). */
  constructor(modo?: "conversa") {
    this.endereco = enderecoDasNotas() + (modo ? `?${modo}` : "");
    this.origem = this.endereco.startsWith("/") ? location.origin : /^[\w-]+:\/\/[^/]+/.exec(this.endereco)![0];
  }

  /** Liga-se à iframe acabada de criar, antes de ela carregar. */
  ligar(iframe: HTMLIFrameElement): void {
    this.iframe = iframe;
    window.addEventListener("message", this.receber);
    iframe.addEventListener("load", this.carregou);
  }

  desligar(): void {
    window.removeEventListener("message", this.receber);
    this.iframe?.removeEventListener("load", this.carregou);
    this.iframe = null;
    this.pronta = false;
    clearTimeout(this.relogio);
    for (const p of this.pedidos.values()) clearTimeout(p.relogio);
    this.pedidos.clear();
  }

  em<N extends keyof EventosDasNotas>(nome: N, fn: (v: EventosDasNotas[N]) => void): void {
    this.ouvintes.set(nome, fn as (v: never) => void);
  }

  /**
   * Mostra uns apontamentos. `pastaAula`: de onde vêm as imagens (`AulaAberta.imagens`). `documento`: de quem são; o mesmo
   * documento com outro texto fica no sítio onde se estava a ler. A editar, não se chama: o texto é o que está na página.
   */
  mostrar(md: string, pastaAula: string, x: { emStreaming?: boolean; documento?: string } = {}): void {
    const d: Documento = { md, pasta: pastaAula, emStreaming: !!x.emStreaming, documento: x.documento ?? pastaAula };
    const igual = this.porMostrar ?? this.mostrado;
    if (igual && igual.md === md && igual.pasta === d.pasta && igual.emStreaming === d.emStreaming && igual.documento === d.documento) return;
    this.porMostrar = d;
    if (!this.pronta) return;
    const falta = d.emStreaming ? this.desenhadaEm + ENTRE_DESENHOS - Date.now() : 0;
    clearTimeout(this.relogio);
    if (falta <= 0) this.desenhar();
    else this.relogio = setTimeout(() => this.desenhar(), falta);
  }

  private desenhar(): void {
    const d = this.porMostrar;
    if (!d || !this.pronta) return;
    this.porMostrar = null;
    this.mostrado = d;
    this.desenhadaEm = Date.now();
    this.pedir("mostrar", d.md, d.pasta, d.emStreaming, d.documento).then(
      () => this.avisar("desenhada", d.documento),
      // A página parou ou voltou a carregar: quando estiver pronta, desenha-se outra vez.
      () => undefined,
    );
  }

  /** A editar, o que está na página é isto: se ela voltar a carregar sozinha, é o que se repõe. */
  assentar(md: string): void {
    if (this.mostrado) this.mostrado = { ...this.mostrado, md, emStreaming: false };
  }

  /** Depois de editar, a página pode não ter o último texto que se mandou mostrar: o próximo desenha-se sempre. */
  esquecer(): void {
    this.mostrado = null;
  }

  /** Com `documento`, a página recusa se já mostra outro. Passar a mostrar outro acaba sempre a edição. */
  async editar(ligar: boolean, documento?: string): Promise<void> {
    this.aEditar = ligar ? (documento ?? this.mostrado?.documento ?? null) : null;
    try {
      const r = await this.pedirDe<unknown>(documento ?? null, "editar", ligar, documento ?? null);
      if (ligar && campos(r).porBlocos !== true) this.avisar("semBlocos", null);
    } catch (e) {
      if (ligar) this.aEditar = null;
      throw e;
    }
  }

  /** O texto da página. Com `documento`, só se for dele: uma resposta atrasada não traz o de outra aula. */
  markdown(documento?: string): Promise<string> {
    return this.pedirDe(documento ?? null, "markdown", documento ?? null);
  }

  /** Já ninguém quer saber deste documento: o que se pediu dele falha, e não se volta a pedir. */
  largar(documento: string): void {
    if (this.aEditar === documento) this.aEditar = null;
    this.falhar((p) => p.documento === documento, "Já se saiu destes apontamentos.");
  }

  private falhar(quais: (p: Pedido) => boolean, mensagem: string): void {
    for (const [id, p] of this.pedidos) {
      if (!quais(p)) continue;
      this.pedidos.delete(id);
      clearTimeout(p.relogio);
      p.falha(new Error(mensagem));
    }
  }

  comando(nome: string, valor?: string): Promise<void> {
    return this.pedir("comando", nome, valor ?? null);
  }

  /** Procura um texto, ou o primeiro de vários que exista na página. */
  procurar(termo: string | string[]): Promise<Procura & { termo: string }> {
    return this.pedir("procurar", [termo].flat());
  }

  andarProcura(passo: 1 | -1): void {
    this.semResposta("andarProcura", passo);
  }

  limparProcura(): void {
    this.semResposta("limparProcura");
  }

  /** O n-ésimo título de topo, a contar de 0 (ver `seccoes.ts`). */
  irParaSeccao(n: number): void {
    this.semResposta("irParaSeccao", n);
  }

  cores(cores: { claro: string; escuro: string }): void {
    this.coresDoWindows = cores;
    if (this.pronta) this.semResposta("cores", cores);
  }

  /** Volta a abrir a página, com o que lá está. */
  recarregar(): void {
    if (!this.iframe || !this.pronta) return;
    this.pronta = false;
    this.avisar("desenhada", "");
    this.iframe.src = this.endereco;
  }

  /** Põe o teclado na página. */
  focar(): void {
    this.iframe?.focus();
  }

  // MARK: As mensagens

  private semResposta(nome: string, ...args: unknown[]): void {
    this.pedir(nome, ...args).catch(() => undefined);
  }

  private pedir<T>(nome: string, ...args: unknown[]): Promise<T> {
    return this.pedirDe(null, nome, ...args);
  }

  private pedirDe<T>(documento: string | null, nome: string, ...args: unknown[]): Promise<T> {
    return new Promise((ok, falha) => {
      const id = ++this.ultimo;
      const relogio = setTimeout(() => {
        this.pedidos.delete(id);
        falha(new Error("A página dos apontamentos não respondeu."));
      }, nome === "editar" ? PRAZO_EDITAR : PRAZO);
      const p: Pedido = { nome, args, ok, falha, relogio, documento, mandado: false };
      this.pedidos.set(id, p);
      if (this.pronta) this.mandarPedido(id, p);
    });
  }

  private mandarPedido(id: number, p: Pedido): void {
    p.mandado = true;
    this.mandar({ tipo: "pedido", id, nome: p.nome, args: p.args });
  }

  private mandar(m: object): void {
    this.iframe?.contentWindow?.postMessage({ recap: "notas", ...m }, this.origem);
  }

  private readonly carregou = (): void => {
    // Também quando volta a carregar sozinha: nada do que se tinha pedido vai ter resposta, e pedi-lo outra vez era pedi-lo a
    // uma página que pode já ter outra aula.
    this.pronta = false;
    this.falhar((p) => p.mandado, "A página dos apontamentos voltou a abrir.");
    this.mandar({ tipo: "ola" });
  };

  private comecou(): void {
    if (this.pronta) return;
    // Os pedidos feitos antes de a página abrir esperam pelo documento, que vai à frente.
    const aEspera = [...this.pedidos];
    this.pronta = true;
    if (this.coresDoWindows) this.semResposta("cores", this.coresDoWindows);
    this.porMostrar ??= this.mostrado;
    this.desenhar();
    const editar = this.aEditar !== null && this.aEditar === this.mostrado?.documento && !aEspera.some(([, p]) => p.nome === "editar");
    if (editar) this.editar(true, this.aEditar!).catch(() => undefined);
    aEspera.forEach(([id, p]) => this.mandarPedido(id, p));
  }

  private readonly receber = (e: MessageEvent): void => {
    if (!this.iframe || e.source !== this.iframe.contentWindow || e.source === null || e.origin !== this.origem) return;
    const m = campos(e.data);
    if (m.recap !== "notas") return;
    if (m.tipo === "pronta") return this.comecou();
    if (m.tipo === "saiu") return this.avisar("saiu", null);
    if (m.tipo === "apagar") return void (texto(m.id, 100) && this.avisar("apagar", m.id));
    if (m.tipo === "resposta") {
      const p = this.pedidos.get(m.id as number);
      if (!p) return;
      this.pedidos.delete(m.id as number);
      clearTimeout(p.relogio);
      if (typeof m.erro === "string") p.falha(new Error(m.erro));
      else if (p.nome === "markdown" && typeof m.valor !== "string") p.falha(new Error("A página dos apontamentos não devolveu o texto."));
      else p.ok(m.valor);
    } else if (m.tipo === "mensagem" && MENSAGENS.includes(m.nome as never)) {
      const nome = m.nome as (typeof MENSAGENS)[number];
      const valor = LER[nome](m.valor);
      if (valor !== undefined) this.avisar(nome, valor);
    } else if (m.tipo === "tecla") {
      const { key, ctrlKey, shiftKey } = campos(m.tecla);
      if (texto(key, 20) && TECLAS.has((ctrlKey ? "ctrl+" : "") + key.toLowerCase())) this.avisar("tecla", { key, ctrlKey: !!ctrlKey, shiftKey: !!shiftKey });
    } else if (m.tipo === "ligacao" && texto(m.url, 2048) && /^https?:\/\//i.test(m.url)) {
      // Só com a pessoa a carregar: a página não abre links sozinha.
      if (navigator.userActivation?.isActive !== false) this.avisar("ligacao", m.url);
    }
  };

  private avisar<N extends keyof EventosDasNotas>(nome: N, valor: EventosDasNotas[N]): void {
    (this.ouvintes.get(nome) as ((v: EventosDasNotas[N]) => void) | undefined)?.(valor);
  }
}
