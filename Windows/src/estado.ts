// O estado da janela e o que se pode fazer nela. As vistas só leem `loja.e` e chamam estas funções; cada mudança volta a
// desenhar a janela (ver `app.ts`).

import type { Exportacao, FolhaCadeira, FolhaDefinicoes } from "./ajustes";
import { erroUi, type Api } from "./api";
import type { FolhaAtualizacao } from "./atualizacoes";
import { destinoDe, estudoVazio, PainelEstudo, type EstadoEstudo } from "./estudo";
import { Edicao, type EstadoEdicao } from "./notas/edicao";
import { Notas, type Formato, type Ligacao, type Procura } from "./notas/ponte";
import { resolver, seccoes } from "./notas/seccoes";
import { chaveDoSemestre, proximaPorRever, semestres } from "./revisao";
import type { Atualizacao } from "./tipos-ajustes";
import type {
  Arranque, Aula, AulaAberta, Cadeira, Cadeiras, Caminho, Chave, Curso, ErroUi, EstadoFila, Job, MotivoFecho, PedidoImportar, Preparacao,
  Resultado, Semestre, VideoOferecido, Videos,
} from "./tipos";

export type Separador = "apontamentos" | "transcricao" | "materiais";

/** Onde ir numa aula: um momento da transcrição, um texto dos apontamentos (o primeiro que existir) ou uma secção deles. */
export interface Sitio {
  tempo?: number;
  termos?: string[];
  seccao?: Ligacao;
}

export type Filtro = { tipo: "inicio" | "todas" | "porRever" | "semana" } | { tipo: "cadeira"; chave: Chave };

/** O que se está a preencher ao importar um vídeo. */
export interface FolhaImportar {
  tipo: "importar";
  video: VideoOferecido;
  /** O nome da cadeira escolhida, ou `null` para uma nova. */
  cadeira: string | null;
  nova: string;
  idioma: string | null;
  titulo: string;
  /** O último título proposto: muda com a cadeira enquanto não se escrever outro. */
  proposto: string;
  data: string;
  gerar: boolean;
  aGuardar: boolean;
  erro: string | null;
}

export interface FolhaConfirmar {
  tipo: "confirmar";
  titulo: string;
  paragrafos: string[];
  sim: string;
  nao: string;
  aoSim: () => void;
  aoNao?: () => void;
  /** O "sim" perde alguma coisa: o botão forte, e o Enter, são o "não". */
  perde?: boolean;
  /** É a pergunta de fechar o Recap (ou de o fechar para instalar outra versão), por estes motivos. */
  fecho?: string;
}

/** Uma maneira de sair do Recap: o que dizem os botões, e o que se faz com a resposta. `aceites`: os motivos a que ela responde. */
export interface Saida {
  sim: string;
  perde: string;
  responder: (sim: boolean, aceites: string[]) => void;
}

export type Folha = FolhaImportar | FolhaConfirmar | FolhaDefinicoes | FolhaCadeira | FolhaAtualizacao | { tipo: "preparar"; aVerificar: boolean; copia: { texto: string; ok: boolean } | null };

export interface Estado {
  /** Já se leram os cursos e as cadeiras uma vez. */
  pronto: boolean;
  /** Porque é que não se leram. */
  erro: ErroUi | null;
  arranque: Arranque | null;
  cursos: Curso[];
  curso: string;
  cadeiras: Cadeiras | null;
  /** A chave do semestre escolhido; `null` = o mais recente. Não se guarda: ao abrir, mostra-se sempre o atual. */
  semestre: string | null;
  filtro: Filtro;
  /** A `chave` da aula aberta. Nada aqui se identifica pelo caminho: o mesmo pode vir escrito de duas maneiras. */
  selecao: Chave | null;
  aberta: AulaAberta | null;
  erroDaAberta: string | null;
  /** O momento da transcrição a mostrar; `vez` muda a cada pedido, para se poder repetir o mesmo. */
  destino: { chave: Chave; tempo: number; vez: number } | null;
  /** O separador escolhido; `null` é o que fizer mais sentido (ver `Loja.separador`). */
  separador: Separador | null;
  /** O texto dos apontamentos a chegar do Claude. Depois do fim fica até se reler a aula, para não se voltar aos antigos. */
  aChegar: { chave: Chave; texto: string } | null;
  /** De que aula é o que está desenhado na página dos apontamentos. */
  desenhada: string | null;
  edicao: EstadoEdicao | null;
  /** Como está o texto onde se está a escrever. */
  formato: Formato;
  /** A barra de procurar nos apontamentos, se está aberta. */
  procuraNotas: ({ termo: string } & Procura) | null;
  /** O que aconteceu aos apontamentos de uma aula. Ficam até se fecharem, mesmo que se saia dela. */
  avisosNotas: { texto: string; aula: Aula }[];
  pesquisa: string;
  /** `null` enquanto se procura. */
  resultados: Resultado[] | null;
  fila: EstadoFila;
  preparacao: Preparacao | null;
  /** As folhas abertas, umas por cima das outras. */
  folhas: Folha[];
  /** Vídeos à espera da vez na folha de importar. */
  videos: VideoOferecido[];
  arrasto: "videos" | "materiais" | null;
  estudo: EstadoEstudo;
  /** A caixa de escolha aberta e a opção onde se está. */
  escolha: { id: string; ativa: number } | null;
  revista: { aula: Aula; proxima: Aula | null } | null;
  /** Os apontamentos que se estão a guardar noutro sítio, ou que se acabaram de guardar. */
  exportacao: Exportacao | null;
  /** A versão nova que há para instalar. */
  atualizacao: Atualizacao | null;
  /** A pasta das aulas no iCloud Drive deste PC, se lá está e não é a de agora. */
  icloud: string | null;
  /** O último erro de uma ação (marcar, gerar…). */
  falha: string | null;
}

const PARA_REVISTA = 5000;
const PARA_PROCURAR = 250;
const SEM_FORMATO: Formato = { negrito: false, italico: false, bloco: "p" };
/** O que é de cada aula aberta, quando se passa para outra (ou para nenhuma). */
const OUTRA_AULA = { aberta: null, erroDaAberta: null, destino: null, separador: null, aChegar: null, procuraNotas: null };

/** Guardar o que é só comodidade; num sítio onde não se possa, não faz falta. */
export const lembrar = {
  ler(chave: string): string | null {
    try {
      return localStorage.getItem(chave);
    } catch {
      return null;
    }
  },
  por(chave: string, valor: string): void {
    try {
      localStorage.setItem(chave, valor);
    } catch {
      // fica por lembrar
    }
  },
};

/** O Claude está a escrever os apontamentos desta aula. */
export const aGerar = (j: Job | undefined): boolean => j?.estado === "aCorrer" && j.etapas.some((x) => x.etapa === "apontamentos" && x.fase === "emCurso");

export const ativo = (j: Job): boolean => j.estado === "emEspera" || j.estado === "aCorrer" || j.estado === "pausado";

/**
 * Um pedido de cada vez e, se entretanto se pediu mais vezes, mais um no fim: quantas mudanças chegarem juntas, a última
 * conta sempre, e nenhuma resposta passa à frente de outra. `f` trata dos seus erros. O que se devolve cumpre-se quando
 * acabar uma leitura começada depois de se pedir.
 */
export function umDeCadaVez(f: () => Promise<void>): () => Promise<void> {
  let aCorrer: Promise<void> | null = null;
  let aSeguir: Promise<void> | null = null;
  const pedir = (): Promise<void> => {
    if (!aCorrer) {
      aCorrer = f().finally(() => {
        aCorrer = null;
      });
      return aCorrer;
    }
    aSeguir ??= aCorrer.then(() => {
      aSeguir = null;
      return pedir();
    });
    return aSeguir;
  };
  return pedir;
}

/** O que se diz ao fechar, por motivo. Os dois últimos só se dizem antes de instalar uma versão nova. */
const AO_FECHAR = {
  aProcessar: { titulo: "Há uma aula a ser processada", paragrafo: "Se fechares o Recap agora, a aula que está a ser processada fica na fila e continua quando voltares a abrir. O que estiver a meio recomeça." },
  porGuardar: {
    titulo: "Há trabalho feito por guardar",
    paragrafo: "O Recap acabou uma aula, mas não a conseguiu gravar no disco. Se fechares agora, esse trabalho perde-se: abre-a na fila e carrega em \"Tentar de novo\".",
  },
  aEstudar: { titulo: "Há uma resposta a meio", paragrafo: "O Claude ainda está a escrever uma resposta no painel Estudo. Se fechares agora, o que ele fez perde-se e tens de o pedir outra vez." },
  respostaPorGuardar: {
    titulo: "Há uma resposta por guardar",
    paragrafo: "O Claude já acabou uma resposta, mas o Recap não a conseguiu guardar no disco. Se fechares agora, perde-se. Abre o painel Estudo dessa aula e carrega em \"Guardar agora\".",
  },
  emEspera: { titulo: "Há aulas à espera na fila", paragrafo: "As aulas que estão na fila não se perdem: continuam quando o Recap voltar a abrir." },
  aExportar: { titulo: "Há um PDF a ser criado", paragrafo: "Está a ser criado um PDF. Se fechares agora, ele não fica guardado e tens de o exportar outra vez. Os apontamentos não mudam." },
};

export class Loja {
  e: Estado = {
    pronto: false, erro: null, arranque: null, cursos: [], curso: "", cadeiras: null, semestre: null, filtro: { tipo: "inicio" },
    selecao: null, ...OUTRA_AULA, desenhada: null, edicao: null, formato: SEM_FORMATO, avisosNotas: [], pesquisa: "", resultados: null,
    fila: { jobs: [], pausa: null, avisos: [] }, preparacao: null, folhas: [], videos: [], arrasto: null, estudo: estudoVazio(), escolha: null, revista: null, exportacao: null, atualizacao: null, icloud: null, falha: null,
  };
  private relogioRevista?: ReturnType<typeof setTimeout>;
  private relogioProcura?: ReturnType<typeof setTimeout>;
  private deixarDeOuvir: (() => void)[] = [];
  /** Sobe a cada pedido: uma resposta que chegue depois de outro pedido já não conta. */
  private vez = { aula: 0, procura: 0 };
  /** Sobe quando se muda aqui o que uma leitura a caminho ainda não viu (uma aula marcada, outro curso). */
  private mudancas = 0;
  private porVerificar = false;
  readonly notas = new Notas();
  readonly estudo = new PainelEstudo(this);
  private edicao: Edicao | null = null;
  /** O que falta fazer na página quando a aula pedida lá estiver. */
  private sitio: { chave: Chave; sitio: Sitio } | null = null;
  /** Para onde se quer ir, à espera de se gravar o que se está a editar. O último pedido conta. */
  private saida: (() => void) | null = null;
  private aFechar = false;
  private pedidos = 0;
  /** O Recap perguntou se pode fechar e ainda não sabe que a pergunta está à vista (ver `app.ts`). */
  fechoPorConfirmar = false;

  constructor(
    readonly api: Api,
    private readonly mudou: () => void,
    readonly agora: () => Date,
  ) {
    const n = this.notas;
    n.em("desenhada", (desenhada) => {
      if (desenhada !== this.e.desenhada) this.mudar({ desenhada });
      this.irAoSitio();
    });
    n.em("alterado", () => this.edicao?.alterou());
    n.em("semBlocos", () => this.edicao?.semBlocos());
    n.em("saiu", () => void this.edicao?.gravar());
    n.em("formato", (formato) => this.e.edicao && this.mudar({ formato }));
    n.em("procura", (p) => this.e.procuraNotas && this.mudar({ procuraNotas: { ...this.e.procuraNotas, ...p } }));
    n.em("ligacao", (url) => void this.tentar(() => this.api.abrirLigacao(url)));
    // A editar, carregar num momento ou numa secção é só pôr lá o cursor.
    n.em("timestamp", (tempo) => this.e.selecao && !this.e.edicao && this.abrirAula(this.e.selecao, { tempo }));
    n.em("seccao", (seccao) => this.e.selecao && !this.e.edicao && this.abrirLigacaoDaAula(this.e.selecao, seccao));
    n.em("perguntar", (texto) => this.estudo.citar({ texto, origem: "apontamentos", inicio: null }));
  }

  mudar(m: Partial<Estado>): void {
    this.e = { ...this.e, ...m };
    this.mudou();
  }

  // MARK: Abrir

  async arrancar(): Promise<void> {
    const ouvir = async (p: Promise<() => void>) => void this.deixarDeOuvir.push(await p);
    await Promise.all([
      ouvir(this.api.ouvir("fila", () => void this.lerFila())),
      ouvir(this.api.ouvir("modelo", () => void this.lerPreparacao())),
      ouvir(this.api.ouvir("pasta-mudou", () => void this.reler())),
      ouvir(this.api.ouvir("estudo", () => void this.estudo.lerPedidos())),
      ouvir(this.api.ouvir("videos", (v) => this.receberVideos(v))),
      ouvir(this.api.ouvir("arrasto", (arrasto) => this.mudar({ arrasto }))),
      ouvir(this.api.ouvir("fecho-pedido", (m) => void this.perguntarSeFecha(m))),
    ]);
    try {
      const arranque = await this.api.arranque();
      this.mudar({ arranque, curso: lembrar.ler("curso") ?? "" });
      if (arranque.cores) [this.notas, this.estudo.pagina].forEach((n) => n.cores(arranque.cores!));
    } catch (e) {
      this.mudar({ erro: erroUi(e) });
    }
    void this.verIcloud();
    await Promise.all([this.reler(), this.lerFila(), this.lerPreparacao()]);
    if (this.e.preparacao && !this.e.preparacao.completa) this.abrirPreparar();
  }

  fechar(): void {
    this.deixarDeOuvir.forEach((f) => f());
    clearTimeout(this.relogioRevista);
    clearTimeout(this.relogioProcura);
    this.edicao?.abandonar();
    this.notas.desligar();
    this.estudo.pagina.desligar();
  }

  // MARK: Os cursos e as cadeiras

  /** Volta a ler tudo o que está à vista. */
  readonly reler = umDeCadaVez(() => this.relerJa());

  private async relerJa(): Promise<void> {
    // O que se leu antes de uma mudança feita aqui já não vale: lê-se outra vez em vez de a desfazer no ecrã.
    for (let visto = -1; visto !== this.mudancas; ) {
      visto = this.mudancas;
      try {
        const cursos = await this.api.cursos();
        const curso = (cursos.find((c) => c.id === this.e.curso) ?? cursos.find((c) => !c.concluido) ?? cursos[0])?.id ?? "";
        const cadeiras = await this.api.cadeiras(curso);
        if (visto !== this.mudancas) continue;
        this.mudar({ cursos, curso, cadeiras, pronto: true, erro: null });
        this.acertarSelecao();
      } catch (e) {
        if (visto !== this.mudancas) continue;
        const erro = erroUi(e);
        this.mudar({ erro, pronto: true });
        // Sem a pasta, a lista de há pouco não serve para nada: cada aula dava um erro. Volta toda quando ela voltar.
        if (erro.codigo === "semPasta") {
          // O que se está a editar fica à vista, e grava-se quando ela voltar.
          const aula = this.e.edicao ? {} : { selecao: null, ...OUTRA_AULA };
          this.mudar({ cadeiras: null, ...aula, filtro: { tipo: "inicio" }, pesquisa: "", resultados: null, revista: null });
        }
        return;
      }
    }
    if (this.e.selecao) await this.lerAula(this.e.selecao);
    if (this.e.pesquisa.trim()) void this.procurar(this.e.pesquisa);
  }

  semPasta(): boolean {
    return this.e.erro?.codigo === "semPasta";
  }

  /** Não encontrar a pasta do iCloud não é um erro: escolhe-se à mão. */
  async verIcloud(): Promise<void> {
    this.mudar({ icloud: await this.api.pastaDoIcloud().catch(() => null) });
  }

  async atualizar(): Promise<void> {
    void this.verIcloud();
    await this.api.atualizar().catch(() => undefined);
    await Promise.all([this.reler(), this.lerFila()]);
  }

  /** A aula aberta ou a cadeira escolhida podem ter desaparecido. */
  private acertarSelecao(): void {
    const { filtro, selecao } = this.e;
    if (filtro.tipo === "cadeira" && !this.cadeiraDe(filtro.chave)) this.mudar({ filtro: { tipo: "todas" } });
    // Com uma edição aberta, nem que a aula desapareça se larga o que se escreveu.
    if (selecao && !this.e.edicao && !this.aulaDe(selecao) && !this.jobDe(selecao)) this.mudar({ selecao: null, ...OUTRA_AULA });
  }

  abrirCurso(id: string): void {
    if (id === this.e.curso) return;
    this.sair(() => {
      this.mudancas++;
      lembrar.por("curso", id);
      this.mudar({ curso: id, cadeiras: null, semestre: null, filtro: { tipo: "inicio" }, selecao: null, ...OUTRA_AULA, pesquisa: "", resultados: null });
      void this.reler();
    });
  }

  /** A pasta das aulas já é outra: nada do que está à vista é de lá. */
  async mudouDePasta(): Promise<void> {
    this.mudancas++;
    this.mudar({ curso: "", cadeiras: null, semestre: null, filtro: { tipo: "inicio" }, selecao: null, ...OUTRA_AULA, pesquisa: "", resultados: null, revista: null });
    await Promise.all([this.reler(), this.lerFila(), this.verIcloud()]);
  }

  todas(): Cadeira[] {
    return this.e.cadeiras?.cadeiras ?? [];
  }

  semestreAtual(): Semestre | undefined {
    const lista = semestres(this.todas());
    return lista.find((s) => chaveDoSemestre(s) === this.e.semestre) ?? lista[0];
  }

  /** As cadeiras do semestre à vista. */
  cadeiras(): Cadeira[] {
    const atual = this.semestreAtual();
    return atual ? this.todas().filter((c) => chaveDoSemestre(c.semestre) === chaveDoSemestre(atual)) : [];
  }

  // Tudo por `chave`.

  aulaDe(chave: Chave): Aula | undefined {
    for (const c of this.todas()) {
      const a = c.aulas.find((x) => x.chave === chave);
      if (a) return a;
    }
    return undefined;
  }

  cadeiraDe(chave: Chave): Cadeira | undefined {
    return this.todas().find((c) => c.chave === chave);
  }

  jobDe(chave: Chave): Job | undefined {
    return this.e.fila.jobs.find((j) => j.chave === chave);
  }

  /** O caminho com que se pede uma aula. */
  private pastaDe(chave: Chave): Caminho | null {
    return this.aulaDe(chave)?.pasta ?? this.jobDe(chave)?.pasta ?? null;
  }

  pastaDaAberta(): Caminho | null {
    return this.e.selecao && this.pastaDe(this.e.selecao);
  }

  filtrar(filtro: Filtro): void {
    // "Início" fecha a aula aberta.
    if (filtro.tipo === "inicio") this.sair(() => this.mudar({ filtro, selecao: null, ...OUTRA_AULA }));
    else this.mudar({ filtro });
  }

  // MARK: A aula aberta

  abrirAula(chave: Chave, sitio?: Sitio): void {
    if (chave === this.e.selecao) this.irPara(chave, sitio);
    else this.sair(() => this.irPara(chave, sitio));
  }

  /** Um link para uma secção dos apontamentos desta aula, ou de outra da cadeira (`#<aula>/<secção>`). */
  abrirLigacaoDaAula(chave: Chave, l: Ligacao): void {
    const { aula, seccao } = destinoDe(l, this.todas().find((c) => c.aulas.some((a) => a.chave === chave))?.aulas ?? []);
    this.abrirAula(aula?.chave ?? chave, { seccao });
  }

  private irPara(chave: Chave, sitio: Sitio = {}): void {
    const aula = this.aulaDe(chave);
    const mesma = chave === this.e.selecao;
    const destino = sitio.tempo === undefined ? null : { chave, tempo: sitio.tempo, vez: ++this.pedidos };
    const naPagina = !!(sitio.termos || sitio.seccao);
    this.sitio = naPagina ? { chave, sitio } : null;
    const { filtro } = this.e;
    // Uma aula aberta pela procura, ou pela fila, traz o semestre dela e sai do Início.
    const cadeira = aula && this.todas().find((c) => c.aulas.includes(aula));
    this.mudar({
      selecao: chave, ...(mesma ? {} : OUTRA_AULA), ...(destino ? { destino, separador: "transcricao" as const } : {}), ...(naPagina ? { separador: "apontamentos" as const } : {}),
      ...(cadeira ? { semestre: chaveDoSemestre(cadeira.semestre) } : {}),
      // Outra cadeira escolhida deixava a aula aberta fora da lista.
      ...(filtro.tipo === "inicio" || (filtro.tipo === "cadeira" && cadeira && cadeira.chave !== filtro.chave) ? { filtro: { tipo: "todas" } as Filtro } : {}),
    });
    if (!mesma) void this.lerAula(chave);
    else this.irAoSitio();
    void this.lerFila();
  }

  private async lerAula(chave: Chave): Promise<void> {
    const pasta = this.pastaDe(chave);
    // Já se abriu outra: pedir esta tirava a vez à dela.
    if (!pasta || this.e.selecao !== chave) return;
    const vez = ++this.vez.aula;
    void this.estudo.ler();
    try {
      const aberta = await this.api.aula(pasta);
      if (vez !== this.vez.aula || this.e.selecao !== chave) return;
      // O que chegou do Claude já está nos apontamentos relidos (ou ficou pelo caminho).
      this.mudar({ aberta, erroDaAberta: null, ...(aGerar(this.jobDe(chave)) ? {} : { aChegar: null }) });
    } catch (e) {
      // A editar, o que está à vista não depende disto.
      if (vez === this.vez.aula && this.e.selecao === chave && !this.e.edicao) this.mudar({ aberta: null, erroDaAberta: erroUi(e).mensagem });
    }
  }

  // MARK: Os apontamentos

  /** O separador à vista. Sem se escolher nenhum, os apontamentos se os houver (ou estiverem a chegar), senão a transcrição. */
  separador(): Separador {
    const { separador, selecao, edicao, aChegar } = this.e;
    if (separador) return separador;
    const temNotas = !!edicao || !!aChegar || (selecao && (this.aulaDe(selecao)?.temApontamentos || aGerar(this.jobDe(selecao))));
    return temNotas ? "apontamentos" : "transcricao";
  }

  escolherSeparador(separador: Separador): void {
    void this.edicao?.gravar();
    this.mudar({ separador });
  }

  /** Os apontamentos da aula aberta, para a página: os que estão a chegar ou os guardados. */
  notasAMostrar(): { md: string; emStreaming: boolean } | null {
    const { selecao, aberta, aChegar } = this.e;
    if (!selecao) return null;
    if (aChegar?.chave === selecao) return { md: aChegar.texto, emStreaming: aGerar(this.jobDe(selecao)) };
    return aberta?.apontamentos ? { md: aberta.apontamentos.texto, emStreaming: false } : null;
  }

  /** A página dos apontamentos está no ecrã, e já com os desta aula. */
  notasAVista(): boolean {
    const { selecao, edicao, desenhada } = this.e;
    return !!selecao && this.separador() === "apontamentos" && desenhada === selecao && (!!edicao || !!this.notasAMostrar());
  }

  /** Corre a cada desenho da janela: põe na página o que lá deve estar. A editar, é ela que manda. */
  acertarNotas(): void {
    const { selecao, edicao, aberta } = this.e;
    const n = this.notasAMostrar();
    if (!selecao || !n || edicao) return;
    this.notas.mostrar(n.md, aberta?.imagens ?? "", { emStreaming: n.emStreaming, documento: selecao });
    // Se a página ainda tinha esta aula, não há desenho nenhum a acabar.
    this.irAoSitio();
  }

  /** O Windows passou de claro para escuro: o resto muda sozinho, mas os esquemas têm as cores escritas no desenho. */
  mudouTema(): void {
    this.estudo.mudouTema();
    if (this.e.edicao || !this.notasAMostrar()?.md.includes("```mermaid")) return;
    this.notas.recarregar();
  }

  /** O texto ou a secção que se pediu, quando a página já tiver a aula. */
  private irAoSitio(): void {
    const { selecao, desenhada, aberta } = this.e;
    const pedido = this.sitio;
    if (!pedido || pedido.chave !== selecao || desenhada !== selecao) return;
    this.sitio = null;
    const { termos, seccao } = pedido.sitio;
    if (termos) return this.procurarNasNotas(termos);
    if (!seccao) return;
    const n = resolver(seccao, seccoes(aberta?.apontamentos?.texto ?? ""));
    if (n !== null) this.notas.irParaSeccao(n);
    // Os apontamentos foram refeitos depois do link: procura-se o texto dele.
    else if (seccao.texto.trim()) this.procurarNasNotas([seccao.texto.trim()]);
  }

  podeProcurarNasNotas(): boolean {
    return !!this.e.selecao && (!!this.e.edicao || this.notasAMostrar()?.emStreaming === false);
  }

  abrirProcuraNasNotas(): void {
    this.mudar({ separador: "apontamentos", procuraNotas: this.e.procuraNotas ?? { termo: "", total: 0, atual: -1 } });
  }

  /** Com vários, o primeiro que existir na página. */
  procurarNasNotas(termos: string | string[]): void {
    const [termo] = [termos].flat();
    this.mudar({ procuraNotas: { total: 0, atual: -1, ...this.e.procuraNotas, termo } });
    this.notas.procurar(termos).then(
      (r) => this.e.procuraNotas?.termo === termo && this.mudar({ procuraNotas: r }),
      () => undefined,
    );
  }

  fecharProcuraNasNotas(): void {
    if (!this.e.procuraNotas) return;
    this.mudar({ procuraNotas: null });
    this.notas.limparProcura();
  }

  // MARK: Editar

  /** Porque é que agora não se podem editar, ou `null`. */
  porqueNaoEdita(): string | null {
    const { selecao } = this.e;
    return selecao && aGerar(this.jobDe(selecao)) ? "Os apontamentos desta aula estão a ser gerados. Podes editá-los quando acabarem." : null;
  }

  async comecarEdicao(): Promise<void> {
    const { selecao, aberta, aChegar, desenhada } = this.e;
    const aula = selecao && this.aulaDe(selecao);
    // Só com a página já a mostrar o que se leu: é disso que a edição parte.
    if (!aula || !aberta?.apontamentos || aChegar || this.edicao || desenhada !== selecao || this.porqueNaoEdita()) return;
    const edicao = new Edicao(aula, aberta.apontamentos, this.api, this.notas, {
      mudou: (estado) => this.edicao === edicao && this.mudar({ edicao: estado }),
      conflito: (ficheiro) =>
        this.avisarDasNotas(aula, `Os apontamentos de "${aula.titulo}" foram mudados noutro sítio enquanto os editavas. Ficou o que escreveste; a outra versão está na pasta da aula, em ${ficheiro}.`),
      copia: (ficheiro) =>
        this.avisarDasNotas(aula, `Nos apontamentos de "${aula.titulo}", o Recap não conseguiu separar o que mudaste do resto: pode ter mudado a forma como estão escritos. Os que estavam ficaram na pasta da aula, em ${ficheiro}.`),
      descartada: () => void this.acabarEdicao(edicao),
      agora: this.agora,
    });
    this.edicao = edicao;
    this.mudar({ edicao: edicao.estado, separador: "apontamentos", formato: SEM_FORMATO });
    try {
      // Pode ter-se saído enquanto a página respondia.
      if (!(await edicao.comecar()) || this.edicao !== edicao) return;
      void this.tentar(() => this.api.aEditar(true));
      this.notas.focar();
    } catch (e) {
      if (this.edicao !== edicao) return;
      edicao.abandonar();
      this.acabouEdicao(edicao);
      this.mudar({ falha: `Não foi possível começar a editar. ${erroUi(e).mensagem}` });
    }
  }

  private avisarDasNotas(aula: Aula, texto: string): void {
    this.mudar({ avisosNotas: [...this.e.avisosNotas, { aula, texto }] });
  }

  /** "Concluído". Se não se consegue gravar, continua-se a editar, com o erro à vista. */
  async concluirEdicao(): Promise<boolean> {
    const { edicao } = this;
    // Depois de um "Descartar" que falhou, quer dizer que afinal se quer o texto.
    edicao?.ficarComOTexto();
    return !!edicao && this.acabarEdicao(edicao);
  }

  private async acabarEdicao(edicao: Edicao): Promise<boolean> {
    if (!(await this.tentarTerminar(edicao))) return false;
    this.acabouEdicao(edicao);
    return true;
  }

  private tentarTerminar(edicao: Edicao): Promise<boolean> {
    return edicao.terminar().catch((e) => {
      this.mudar({ edicao: { ...edicao.estado, erro: erroUi(e).mensagem } });
      return false;
    });
  }

  descartarEdicao(): void {
    const { edicao } = this;
    if (!edicao) return;
    const fazer = async () => {
      if (await edicao.descartar().catch(() => false)) this.acabouEdicao(edicao);
    };
    if (!edicao.mudouAlgo) return void fazer();
    this.abrirFolha({
      tipo: "confirmar",
      titulo: "Descartar as alterações desta edição?",
      paragrafos: ["Os apontamentos voltam ao que eram quando carregaste em \"Editar\"."],
      sim: "Descartar",
      nao: "Cancelar",
      perde: true,
      aoSim: () => void fazer(),
    });
  }

  /** A edição já acabou: fica à vista o que está no disco, e relê-se a aula (a não ser que se esteja a ir para outra). */
  private acabouEdicao(edicao: Edicao, aSair = false): void {
    if (this.edicao !== edicao) return;
    this.edicao = null;
    this.notas.esquecer();
    const { aberta } = this.e;
    this.mudar({
      edicao: null,
      // O texto ficou guardado, mas não tudo o resto: a barra que o dizia fechou-se.
      ...(edicao.estado.aviso ? { falha: edicao.estado.aviso } : {}),
      aberta: aberta && { ...aberta, apontamentos: edicao.guardados, edicoesManuais: aberta.edicoesManuais || edicao.registada },
    });
    void this.tentar(() => this.api.aEditar(false));
    if (aSair) return;
    if (this.e.selecao) void this.lerAula(this.e.selecao);
    this.acertarSelecao();
  }

  /** Um comando da barra de formatação. Quem usa o teclado na barra fica nela. */
  async formatar(nome: string, valor?: string, ficar = false): Promise<void> {
    const daqui = ficar ? (document.activeElement as HTMLElement | null) : null;
    if (!ficar) this.notas.focar();
    await this.notas.comando(nome, valor).catch(() => undefined);
    daqui?.focus();
  }

  /** A janela perdeu o foco, ou escondeu-se. */
  gravarEdicao(): void {
    void this.edicao?.gravar();
  }

  /** Antes de largar a aula aberta: com uma edição a meio, grava-se primeiro, e se não der pergunta-se. */
  private sair(depois: () => void): void {
    // A página é a mesma para todas as aulas: o que está realçado sai com esta.
    this.fecharProcuraNasNotas();
    const { edicao } = this;
    if (!edicao) return depois();
    const aEspera = this.saida !== null;
    this.saida = depois;
    if (aEspera) return;
    void this.tentarTerminar(edicao).then((feito) => {
      const f = this.saida;
      this.saida = null;
      if (feito) {
        this.acabouEdicao(edicao, true);
        return f?.();
      }
      this.perguntarSePerde(edicao, "Sair e perder", () => {
        edicao.abandonar();
        this.acabouEdicao(edicao, true);
        f?.();
      });
    });
  }

  private perguntarSePerde(edicao: Edicao, sim: string, aoSim: () => void, fecho?: { motivo: string; tambem: string[]; aoNao: () => void }): void {
    const { erro, aDescartar } = edicao.estado;
    const pergunta: FolhaConfirmar = {
      tipo: "confirmar",
      titulo: aDescartar ? "As alterações ainda não foram descartadas" : "O que escreveste não ficou guardado",
      paragrafos: [
        erro ?? "Não foi possível guardar os apontamentos.",
        aDescartar
          ? "Se saíres agora, os apontamentos ficam com o que se gravou durante esta edição. Se ficares, o Recap continua a tentar repor os que estavam."
          : "Se saíres agora, perdes o que falta guardar. Se ficares, o Recap continua a tentar.",
        ...(fecho?.tambem ?? []),
      ],
      sim: aDescartar ? sim.replace("perder", "deixar assim") : sim,
      nao: "Ficar aqui",
      perde: true,
      aoSim,
      aoNao: fecho?.aoNao,
      fecho: fecho?.motivo,
    };
    if (fecho) this.abrirFecho(pergunta);
    else this.abrirFolha(pergunta);
  }

  /** Uma ação que pode falhar: o erro aparece por baixo da janela, e nada do que está à vista se perde. */
  async tentar(f: () => Promise<unknown>): Promise<boolean> {
    try {
      await f();
      return true;
    } catch (e) {
      const { codigo, mensagem } = erroUi(e);
      this.mudar({ falha: mensagem });
      // Foi por aqui que se soube: o ecrã todo tem de o dizer.
      if (codigo === "semPasta") void this.reler();
      return false;
    }
  }

  async marcarRevista(aula: Aula, revista: boolean): Promise<void> {
    const feito = await this.tentar(() => this.api.marcarRevista(aula.pasta, revista));
    if (!feito) return;
    this.mudancas++;
    const cadeiras = this.e.cadeiras && {
      ...this.e.cadeiras,
      cadeiras: this.todas().map((c) => ({ ...c, aulas: c.aulas.map((a) => (a.chave === aula.chave ? { ...a, revista } : a)) })),
    };
    this.mudar({ cadeiras, revista: null });
    if (revista) {
      this.mudar({ revista: { aula, proxima: proximaPorRever(aula.chave, this.cadeiras()) ?? null } });
      this.contarParaFechar();
    }
  }

  /** O aviso "Revista" sai sozinho; com o rato ou o foco em cima, espera. */
  contarParaFechar(): void {
    this.esperarPorMim();
    this.relogioRevista = setTimeout(() => this.mudar({ revista: null }), PARA_REVISTA);
  }

  esperarPorMim(): void {
    clearTimeout(this.relogioRevista);
  }

  /** `porque`: o que dizer primeiro, se foi o Recap a propô-lo. */
  gerar(aula: Aula, porque?: string): void {
    const fazer = () => {
      // É lá que o texto aparece.
      this.mudar({ separador: "apontamentos" });
      void this.tentar(() => this.api.gerarApontamentos(aula.pasta));
    };
    this.confirmarGerar(aula, fazer, { porque });
  }

  /** Uma aula com vídeo e sem transcrição. Os apontamentos seguem a última escolha ao importar; se os do Mac não se podem refazer aqui, ficam. */
  transcrever(aula: Aula): void {
    const gerar = lembrar.ler("gerarApontamentos") !== "nao" && this.e.aberta?.gerar.pode !== false;
    const fazer = () => void this.tentar(() => this.api.transcrever(aula.pasta, gerar));
    if (gerar) this.confirmarGerar(aula, fazer, { aTranscrever: true });
    else fazer();
  }

  /** Só pergunta se se troca ou se perde alguma coisa. */
  private confirmarGerar(aula: Aula, fazer: () => void, { porque, aTranscrever }: { porque?: string; aTranscrever?: boolean }): void {
    const { aberta } = this.e;
    if (this.edicao) return;
    const paragrafos: string[] = porque ? [porque] : [];
    if (aula.temApontamentos) {
      const reutiliza = aTranscrever ? "A aula transcreve-se primeiro." : "A transcrição e os slides são reutilizados.";
      paragrafos.push(`Os apontamentos atuais são substituídos e ficam guardados em apontamentos.anterior.md. ${reutiliza}`);
      if (aberta?.edicoesManuais) paragrafos.push("Atenção: fizeste alterações à mão depois da última geração.");
    }
    if (aberta?.gerar.aviso) paragrafos.push(aberta.gerar.aviso);
    if (!paragrafos.length) return fazer();
    this.abrirFolha({
      tipo: "confirmar",
      titulo: aula.temApontamentos ? "Gerar de novo os apontamentos?" : "Gerar os apontamentos sem o guia?",
      paragrafos,
      sim: aTranscrever ? `Transcrever e gerar${aula.temApontamentos ? " de novo" : ""}` : aula.temApontamentos ? "Gerar de novo" : "Gerar apontamentos",
      nao: "Cancelar",
      aoSim: fazer,
    });
  }

  async localizarVideo(aula: Aula): Promise<void> {
    await this.tentar(async () => {
      if (await this.api.localizarVideo(aula.pasta)) await this.lerAula(aula.chave);
    });
  }

  // MARK: Procurar

  escreverProcura(pesquisa: string): void {
    this.mudar({ pesquisa, resultados: null });
    clearTimeout(this.relogioProcura);
    if (pesquisa.trim()) this.relogioProcura = setTimeout(() => this.procurar(pesquisa), PARA_PROCURAR);
  }

  private async procurar(termo: string): Promise<void> {
    const vez = ++this.vez.procura;
    try {
      const resultados = await this.api.procurar(this.e.curso, termo.trim());
      if (vez === this.vez.procura && this.e.pesquisa === termo) this.mudar({ resultados });
    } catch (e) {
      if (vez === this.vez.procura) this.mudar({ resultados: [], falha: erroUi(e).mensagem });
    }
  }

  // MARK: A fila

  readonly lerFila = umDeCadaVez(async () => {
    const antes = this.e.fila.jobs;
    try {
      const aberta = this.e.selecao;
      const fila = await this.api.filaEstado(aberta && this.pastaDe(aberta));
      const aqui = this.e.selecao ? fila.jobs.find((j) => j.chave === this.e.selecao) : undefined;
      // No fim, o que chegou fica à vista até se reler a aula.
      this.mudar({ fila, ...(aqui?.estado === "aCorrer" && aqui.texto ? { aChegar: { chave: aqui.chave, texto: aqui.texto } } : {}) });
      void this.largarParaGerar();
    } catch {
      // A app está a fechar: fica o que estava.
      return;
    }
    // Um trabalho que deixou de correr mudou a aula: o título, a transcrição, os apontamentos.
    const parou = this.e.fila.jobs.some((j) => j.estado !== "aCorrer" && j.estado !== "emEspera" && antes.some((a) => a.id === j.id && a.estado === "aCorrer"));
    if (parou) void this.reler();
    else this.acertarSelecao();
  });

  /** A fila começou a gerar os apontamentos que se estão a editar: grava-se e fecha-se a edição, para não haver dois textos. */
  private async largarParaGerar(): Promise<void> {
    const { edicao } = this;
    if (!edicao || !aGerar(this.jobDe(edicao.estado.aula.chave)) || !(await this.acabarEdicao(edicao))) return;
    const { aula } = edicao.estado;
    this.avisarDasNotas(aula, `O Recap começou a gerar de novo os apontamentos de "${aula.titulo}" e a edição fechou-se. O que escreveste está guardado: quando os novos chegarem, fica em apontamentos.anterior.md.`);
  }

  /** "Fechar" num trabalho parado. Se ele guarda o que o disco não deixou gravar, pergunta-se: perde-se com ele. */
  fecharTrabalho(j: Job): void {
    const fazer = () => void this.tentar(() => this.api.filaRemover(j.id));
    if (!j.porGuardar) return fazer();
    this.abrirFolha({
      tipo: "confirmar",
      titulo: "Perder o trabalho que falta gravar?",
      paragrafos: ["O Recap já fez esta parte da aula, mas não a conseguiu gravar no disco. Se fechares o trabalho, perde-se e tem de se fazer outra vez. \"Tentar de novo\" só a volta a gravar."],
      sim: "Fechar e perder",
      nao: "Cancelar",
      perde: true,
      aoSim: fazer,
    });
  }

  // MARK: Folhas

  abrirFolha(f: Folha): void {
    this.mudar({ folhas: [...this.e.folhas, f], escolha: null });
  }

  /** Fecha a de cima ou, com `tipo`, a desse tipo (outra pode ter aparecido por cima entretanto). */
  fecharFolha(tipo?: Folha["tipo"]): void {
    const { folhas } = this.e;
    const i = tipo ? folhas.findLastIndex((f) => f.tipo === tipo) : folhas.length - 1;
    if (i < 0) return;
    this.mudar({ folhas: folhas.filter((_, j) => j !== i), escolha: null });
    if (folhas[i].tipo === "importar") this.proximoVideo();
  }

  mudarFolha<T extends Folha["tipo"]>(tipo: T, m: Partial<Extract<Folha, { tipo: T }>>): void {
    this.mudar({ folhas: this.e.folhas.map((f) => (f.tipo === tipo ? ({ ...f, ...m } as Folha) : f)) });
  }

  preencher(m: Partial<FolhaImportar>): void {
    this.mudarFolha("importar", { erro: null, ...m });
  }

  private perguntarSeFecha(motivo: MotivoFecho): Promise<void> {
    const responder = (sim: boolean, aceites: string[]) =>
      void this.tentar(async () => {
        const outro = await this.api.fechar(sim, aceites);
        if (outro) await this.perguntarSeFecha(outro);
      });
    return this.antesDeSair(motivo.split("+"), { sim: "Fechar o Recap", perde: "Fechar e perder", responder });
  }

  /** Grava o que se está a editar e, se ainda houver porquê, pergunta antes de o Recap se fechar. "aEditar" sozinho é só gravar. */
  async antesDeSair(motivos: string[], s: Saida): Promise<void> {
    const motivo = motivos.join("+");
    const ditos = motivos.filter((m) => m !== "aEditar").map((m) => AO_FECHAR[m as keyof typeof AO_FECHAR]);
    const { edicao } = this;
    // "aEditar" vai sempre: ou ficou gravado, ou a pergunta diz que se perde.
    const responder = (sim: boolean) => () => s.responder(sim, [...new Set([...motivos, ...(edicao ? ["aEditar"] : [])])]);
    if (edicao) {
      // O Recap fica a saber que a página está a tratar do assunto.
      void this.tentar(() => this.api.fechoVisto());
      if (this.aFechar) return;
      this.aFechar = true;
      const jaAvisados = this.e.avisosNotas.length;
      // Se é só isto que falta, a edição acaba: não se escreve mais nada enquanto a janela fecha.
      const guardado = motivo === "aEditar" ? await this.tentarTerminar(edicao) : await edicao.gravarComPrazo();
      this.aFechar = false;
      if (!guardado) return this.perguntarSePerde(edicao, s.perde, responder(true), { motivo, tambem: ditos.map((d) => d.paragrafo), aoNao: responder(false) });
      if (motivo === "aEditar") this.acabouEdicao(edicao);
      // Um conflito que só agora se viu: fechada a janela, ninguém o dizia.
      const conflitos = this.e.avisosNotas.slice(jaAvisados).map((a) => a.texto);
      if (motivo === "aEditar" && conflitos.length) {
        return this.abrirFecho({
          tipo: "confirmar", fecho: motivo, titulo: "Ficaram duas versões dos apontamentos", paragrafos: conflitos, sim: s.sim, nao: "Ficar aqui",
          aoSim: responder(true), aoNao: responder(false),
        });
      }
    }
    if (motivo === "aEditar") return responder(true)();
    const perde = motivos.some((m) => m !== "aProcessar" && m !== "emEspera");
    const doEstudo = motivos.some((m) => m === "aEstudar" || m === "respostaPorGuardar");
    const soDosDois = doEstudo && !motivos.includes("aExportar");
    this.abrirFecho({
      tipo: "confirmar",
      fecho: motivo,
      titulo: ditos.length === 1 ? ditos[0].titulo : soDosDois ? "Há trabalho a meio na fila e no painel Estudo" : "Há trabalho a meio",
      paragrafos: ditos.map((d) => d.paragrafo),
      sim: doEstudo ? s.perde : s.sim,
      nao: "Ficar aqui",
      perde,
      aoSim: responder(true),
      aoNao: responder(false),
    });
  }

  /** A pergunta de fechar: uma só, e o Recap tem de saber que se vê (ver `app.ts`). */
  private abrirFecho(pergunta: FolhaConfirmar): void {
    this.fechoPorConfirmar = true;
    const aberta = this.e.folhas.find((f) => f.tipo === "confirmar" && f.fecho);
    // Já lá está: desenhar outra vez chega.
    if (aberta?.tipo === "confirmar" && aberta.fecho === pergunta.fecho && aberta.titulo === pergunta.titulo && aberta.sim === pergunta.sim) return this.mudou();
    if (aberta) this.mudar({ folhas: this.e.folhas.map((f) => (f === aberta ? pergunta : f)) });
    else this.abrirFolha(pergunta);
  }

  // MARK: Importar

  async escolherVideos(): Promise<void> {
    if (this.semPasta()) return;
    await this.tentar(async () => {
      const v = await this.api.escolherVideos();
      if (v) this.receberVideos(v);
    });
  }

  receberVideos(v: Videos): void {
    if (this.semPasta()) {
      this.mudar({ falha: "A pasta das aulas não está acessível. Quando ela voltar, larga o vídeo outra vez.", arrasto: null });
      return;
    }
    // Um PDF ou um Excel largado numa aula é um material dela.
    const aberta = this.e.folhas.length ? null : this.estudo.aula();
    const paraAAula = v.materiais !== null && aberta !== null;
    if (paraAAula) void this.estudo.juntarLargados(aberta, v.materiais!);
    const falha = v.ignorados && !paraAAula
      ? `Só são aceites vídeos .mp4, .mov, .m4v ou .mkv (${v.ignorados === 1 ? "1 ficheiro ignorado" : `${v.ignorados} ficheiros ignorados`}).`
      : this.e.falha;
    this.mudar({ videos: [...this.e.videos, ...v.videos], falha, arrasto: null });
    if (!this.e.folhas.some((f) => f.tipo === "importar")) this.proximoVideo();
  }

  private proximoVideo(): void {
    const [video, ...videos] = this.e.videos;
    if (!video) return;
    // A cadeira aberta, senão a última usada, senão a primeira.
    const { filtro } = this.e;
    const nomes = this.cadeiras().map((c) => c.nome);
    const aberta = filtro.tipo === "cadeira" ? this.cadeiraDe(filtro.chave)?.nome : this.e.selecao ? this.aulaDe(this.e.selecao)?.cadeira : undefined;
    const ultima = lembrar.ler("ultimaCadeira") ?? "";
    const cadeira = aberta ?? (this.todas().some((c) => c.nome === ultima) ? ultima : (nomes[0] ?? this.todas()[0]?.nome)) ?? null;
    const proposto = this.tituloPara(cadeira);
    this.mudar({ videos });
    this.abrirFolha({
      tipo: "importar", video, cadeira, nova: "", idioma: null, titulo: proposto, proposto, data: video.data,
      gerar: lembrar.ler("gerarApontamentos") !== "nao", aGuardar: false, erro: null,
    });
  }

  private tituloPara(cadeira: string | null): string {
    return this.todas().find((c) => c.nome === cadeira)?.proximoTitulo ?? "Aula 1";
  }

  escolherCadeira(f: FolhaImportar, cadeira: string | null): void {
    const proposto = this.tituloPara(cadeira);
    const livre = !f.titulo.trim() || f.titulo === f.proposto;
    this.preencher({ cadeira, proposto, titulo: livre ? proposto : f.titulo });
  }

  async importar(f: FolhaImportar): Promise<void> {
    if (faltaNaFolha(f) || f.aGuardar) return;
    this.preencher({ aGuardar: true });
    const pedido: PedidoImportar = {
      video: f.video.id, curso: this.e.curso, cadeira: f.cadeira ?? f.nova.trim(), nova: f.cadeira === null,
      idioma: f.cadeira === null ? f.idioma : null, titulo: f.titulo.trim(), data: f.data, gerar: f.gerar,
    };
    try {
      const feita = await this.api.importarVideo(pedido);
      lembrar.por("ultimaCadeira", feita.cadeira);
      lembrar.por("gerarApontamentos", f.gerar ? "sim" : "nao");
      await this.reler();
      // Com outra aula aberta, fica essa: a nova vê-se na fila.
      if (!this.e.selecao) this.abrirAula(feita.chave);
      this.fecharFolha("importar");
    } catch (e) {
      const { codigo, mensagem } = erroUi(e);
      // Se a cadeira nova chegou a ficar criada, a folha passa para ela: insistir dizia que já existe.
      let cadeira = f.cadeira;
      if (pedido.nova && codigo !== "cadeiraExiste") {
        await this.reler();
        cadeira = this.todas().find((c) => c.nome.normalize("NFC") === pedido.cadeira.normalize("NFC"))?.nome ?? null;
      }
      this.preencher({ aGuardar: false, cadeira, erro: mensagem });
    }
  }

  // MARK: Preparar o Recap

  readonly lerPreparacao = umDeCadaVez(async () => {
    const verificar = this.porVerificar;
    this.porVerificar = false;
    try {
      this.mudar({ preparacao: await this.api.preparacao(verificar) });
    } catch {
      // As definições não se leem: isso já se diz no sítio das aulas.
    }
  });

  abrirPreparar(): void {
    if (this.e.folhas.some((f) => f.tipo === "preparar")) return;
    this.abrirFolha({ tipo: "preparar", aVerificar: false, copia: null });
    void this.lerPreparacao();
  }

  async verificarClaude(): Promise<void> {
    this.mudarFolha("preparar", { aVerificar: true });
    this.porVerificar = true;
    await this.lerPreparacao();
    this.mudarFolha("preparar", { aVerificar: false });
  }

  async copiar(texto: string): Promise<void> {
    let ok = true;
    try {
      await navigator.clipboard.writeText(texto);
    } catch {
      ok = false;
    }
    this.mudarFolha("preparar", { copia: { texto, ok } });
  }
}

/** O que falta preencher na folha, ou `null`. */
export function faltaNaFolha(f: FolhaImportar): string | null {
  if (f.cadeira === null && !f.nova.trim()) return "Falta o nome da cadeira";
  if (f.cadeira === null && !f.idioma) return "Falta escolher a língua das aulas";
  if (!f.titulo.trim()) return "Falta o título da aula";
  return f.data ? null : "Falta a data";
}
