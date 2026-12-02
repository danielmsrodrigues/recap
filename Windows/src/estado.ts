// O estado da janela e o que se pode fazer nela. As vistas só leem `loja.e` e chamam estas funções; cada mudança volta a
// desenhar a janela (ver `app.ts`).

import { erroUi, type Api } from "./api";
import { chaveDoSemestre, proximaPorRever, semestres } from "./revisao";
import type {
  Arranque, Aula, AulaAberta, Cadeira, Cadeiras, Curso, ErroUi, EstadoFila, Job, MotivoFecho, PedidoImportar, Preparacao,
  Resultado, Semestre, VideoOferecido, Videos,
} from "./tipos";

export type Filtro = { tipo: "inicio" | "todas" | "porRever" | "semana" } | { tipo: "cadeira"; pasta: string };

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
  /** Só a pergunta de fechar o Recap precisa de saber que não. */
  aoNao?: () => void;
}

export type Folha = FolhaImportar | FolhaConfirmar | { tipo: "preparar"; aVerificar: boolean };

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
  /** A pasta da aula aberta. */
  selecao: string | null;
  aberta: AulaAberta | null;
  erroDaAberta: string | null;
  /** Onde ir na aula aberta (um resultado da procura). */
  destino: { pasta: string; tempo: number } | null;
  pesquisa: string;
  /** `null` enquanto se procura. */
  resultados: Resultado[] | null;
  fila: EstadoFila;
  preparacao: Preparacao | null;
  /** As folhas abertas, umas por cima das outras. */
  folhas: Folha[];
  /** Vídeos à espera da vez na folha de importar. */
  videos: VideoOferecido[];
  arrasto: boolean;
  /** A caixa de escolha aberta e a opção onde se está. */
  escolha: { id: string; ativa: number } | null;
  revista: { aula: Aula; proxima: Aula | null } | null;
  /** O último erro de uma ação (marcar, gerar…). */
  falha: string | null;
}

const PARA_REVISTA = 5000;
const PARA_PROCURAR = 250;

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

export const ativo = (j: Job): boolean => j.estado === "emEspera" || j.estado === "aCorrer" || j.estado === "pausado";

export class Loja {
  e: Estado = {
    pronto: false, erro: null, arranque: null, cursos: [], curso: "", cadeiras: null, semestre: null, filtro: { tipo: "inicio" },
    selecao: null, aberta: null, erroDaAberta: null, destino: null, pesquisa: "", resultados: null,
    fila: { jobs: [], pausa: null, avisos: [] }, preparacao: null, folhas: [], videos: [], arrasto: false, escolha: null, revista: null, falha: null,
  };
  private relogioRevista?: ReturnType<typeof setTimeout>;
  private relogioProcura?: ReturnType<typeof setTimeout>;
  private deixarDeOuvir: (() => void)[] = [];
  /** Sobe a cada pedido: uma resposta que chegue depois de outro pedido já não conta. */
  private vez = { cadeiras: 0, aula: 0, procura: 0 };
  private filaAPedir = false;
  private filaOutraVez = false;

  constructor(
    readonly api: Api,
    private readonly mudou: () => void,
    readonly agora: () => Date,
  ) {}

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
      ouvir(this.api.ouvir("videos", (v) => this.receberVideos(v))),
      ouvir(this.api.ouvir("arrasto", (arrasto) => this.mudar({ arrasto }))),
      ouvir(this.api.ouvir("fecho-pedido", (m) => this.perguntarSeFecha(m))),
    ]);
    try {
      this.mudar({ arranque: await this.api.arranque(), curso: lembrar.ler("curso") ?? "" });
    } catch (e) {
      this.mudar({ erro: erroUi(e) });
    }
    await Promise.all([this.reler(), this.lerFila(), this.lerPreparacao()]);
    if (this.e.preparacao && !this.e.preparacao.completa) this.abrirPreparar();
  }

  fechar(): void {
    this.deixarDeOuvir.forEach((f) => f());
    clearTimeout(this.relogioRevista);
    clearTimeout(this.relogioProcura);
  }

  // MARK: Os cursos e as cadeiras

  /** Volta a ler tudo o que está à vista. */
  async reler(): Promise<void> {
    const vez = ++this.vez.cadeiras;
    try {
      const cursos = await this.api.cursos();
      const curso = (cursos.find((c) => c.id === this.e.curso) ?? cursos.find((c) => !c.concluido) ?? cursos[0])?.id ?? "";
      const cadeiras = await this.api.cadeiras(curso);
      if (vez !== this.vez.cadeiras) return;
      this.mudar({ cursos, curso, cadeiras, pronto: true, erro: null });
      this.acertarSelecao();
    } catch (e) {
      if (vez === this.vez.cadeiras) this.mudar({ erro: erroUi(e), pronto: true });
      return;
    }
    if (this.e.selecao) await this.lerAula(this.e.selecao);
    if (this.e.pesquisa.trim()) this.procurar(this.e.pesquisa);
  }

  async atualizar(): Promise<void> {
    await this.api.atualizar().catch(() => undefined);
    await Promise.all([this.reler(), this.lerFila()]);
  }

  /** A aula aberta ou a cadeira escolhida podem ter desaparecido. */
  private acertarSelecao(): void {
    const { filtro, selecao } = this.e;
    if (filtro.tipo === "cadeira" && !this.cadeiraDe(filtro.pasta)) this.mudar({ filtro: { tipo: "todas" } });
    if (selecao && !this.aulaDe(selecao) && !this.jobDe(selecao)) this.mudar({ selecao: null, aberta: null, erroDaAberta: null });
  }

  async abrirCurso(id: string): Promise<void> {
    if (id === this.e.curso) return;
    lembrar.por("curso", id);
    this.mudar({ curso: id, cadeiras: null, semestre: null, filtro: { tipo: "inicio" }, selecao: null, aberta: null, pesquisa: "", resultados: null });
    await this.reler();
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

  aulaDe(pasta: string): Aula | undefined {
    for (const c of this.todas()) {
      const a = c.aulas.find((x) => x.pasta === pasta);
      if (a) return a;
    }
    return undefined;
  }

  cadeiraDe(pasta: string): Cadeira | undefined {
    return this.todas().find((c) => c.pasta === pasta);
  }

  jobDe(pasta: string): Job | undefined {
    return this.e.fila.jobs.find((j) => j.pasta === pasta);
  }

  filtrar(filtro: Filtro): void {
    // "Início" fecha a aula aberta.
    this.mudar({ filtro, ...(filtro.tipo === "inicio" ? { selecao: null, aberta: null, erroDaAberta: null } : {}) });
  }

  // MARK: A aula aberta

  abrirAula(pasta: string, tempo?: number): void {
    const aula = this.aulaDe(pasta);
    const destino = tempo === undefined ? null : { pasta, tempo };
    const mesma = pasta === this.e.selecao;
    // Uma aula aberta pela procura, ou pela fila, traz o semestre dela e sai do Início.
    const cadeira = aula && this.todas().find((c) => c.aulas.includes(aula));
    this.mudar({
      selecao: pasta, destino, ...(mesma ? {} : { aberta: null, erroDaAberta: null }),
      ...(cadeira ? { semestre: chaveDoSemestre(cadeira.semestre) } : {}),
      ...(this.e.filtro.tipo === "inicio" ? { filtro: { tipo: "todas" } as Filtro } : {}),
    });
    if (!mesma) void this.lerAula(pasta);
    void this.lerFila();
  }

  private async lerAula(pasta: string): Promise<void> {
    const vez = ++this.vez.aula;
    try {
      const aberta = await this.api.aula(pasta);
      if (vez === this.vez.aula && this.e.selecao === pasta) this.mudar({ aberta, erroDaAberta: null });
    } catch (e) {
      if (vez === this.vez.aula && this.e.selecao === pasta) this.mudar({ aberta: null, erroDaAberta: erroUi(e).mensagem });
    }
  }

  /** Uma ação que pode falhar: o erro aparece por baixo da janela, e nada do que está à vista se perde. */
  async tentar(f: () => Promise<unknown>): Promise<boolean> {
    try {
      await f();
      return true;
    } catch (e) {
      this.mudar({ falha: erroUi(e).mensagem });
      return false;
    }
  }

  async marcarRevista(aula: Aula, revista: boolean): Promise<void> {
    const feito = await this.tentar(() => this.api.marcarRevista(aula.pasta, revista));
    if (!feito) return;
    const cadeiras = this.e.cadeiras && {
      ...this.e.cadeiras,
      cadeiras: this.todas().map((c) => ({ ...c, aulas: c.aulas.map((a) => (a.pasta === aula.pasta ? { ...a, revista } : a)) })),
    };
    this.mudar({ cadeiras, revista: null });
    if (revista) {
      this.mudar({ revista: { aula, proxima: proximaPorRever(aula.pasta, this.cadeiras()) ?? null } });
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

  gerar(aula: Aula): void {
    const { aberta } = this.e;
    const fazer = () => void this.tentar(() => this.api.gerarApontamentos(aula.pasta));
    const paragrafos: string[] = [];
    if (aula.temApontamentos) {
      paragrafos.push("Os apontamentos atuais são substituídos e ficam guardados em apontamentos.anterior.md. A transcrição e os slides são reutilizados.");
      if (aberta?.edicoesManuais) paragrafos.push("Atenção: fizeste alterações à mão depois da última geração.");
    }
    if (aberta?.gerar.aviso) paragrafos.push(aberta.gerar.aviso);
    if (!paragrafos.length) return fazer();
    this.abrirFolha({
      tipo: "confirmar",
      titulo: aula.temApontamentos ? "Gerar de novo os apontamentos?" : "Gerar os apontamentos sem o guia?",
      paragrafos,
      sim: aula.temApontamentos ? "Gerar de novo" : "Gerar apontamentos",
      nao: "Cancelar",
      aoSim: fazer,
    });
  }

  async localizarVideo(aula: string): Promise<void> {
    await this.tentar(async () => {
      if (await this.api.localizarVideo(aula)) await this.lerAula(aula);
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

  /** Um pedido de cada vez: com avisos a chegar depressa, o último faz-se sempre. */
  async lerFila(): Promise<void> {
    if (this.filaAPedir) {
      this.filaOutraVez = true;
      return;
    }
    this.filaAPedir = true;
    try {
      do {
        this.filaOutraVez = false;
        const antes = this.e.fila.jobs;
        const fila = await this.api.filaEstado(this.e.selecao);
        this.mudar({ fila });
        // Um trabalho que deixou de correr mudou a aula: o título, a transcrição, os apontamentos.
        const parou = fila.jobs.some((j) => j.estado !== "aCorrer" && j.estado !== "emEspera" && antes.some((a) => a.id === j.id && a.estado === "aCorrer"));
        if (parou) void this.reler();
        else this.acertarSelecao();
      } while (this.filaOutraVez);
    } catch {
      // A app está a fechar: fica o que estava.
    } finally {
      this.filaAPedir = false;
    }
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

  private mudarFolha<T extends Folha["tipo"]>(tipo: T, m: Partial<Extract<Folha, { tipo: T }>>): void {
    this.mudar({ folhas: this.e.folhas.map((f) => (f.tipo === tipo ? ({ ...f, ...m } as Folha) : f)) });
  }

  preencher(m: Partial<FolhaImportar>): void {
    this.mudarFolha("importar", { erro: null, ...m });
  }

  private perguntarSeFecha(motivo: MotivoFecho): void {
    if (this.e.folhas.some((f) => f.tipo === "confirmar" && f.aoNao)) return;
    const responder = (sim: boolean) => () => void this.tentar(() => this.api.fechar(sim));
    const aProcessar = motivo === "aProcessar";
    this.abrirFolha({
      tipo: "confirmar",
      titulo: aProcessar ? "Há uma aula a ser processada" : "Há trabalho feito por guardar",
      paragrafos: aProcessar
        ? ["Se fechares o Recap agora, ela fica na fila e continua quando voltares a abrir. O que estiver a meio recomeça."]
        : ["O Recap acabou uma aula, mas não a conseguiu gravar no disco. Se fechares agora, esse trabalho perde-se: abre-a na fila e carrega em \"Tentar de novo\"."],
      sim: "Fechar o Recap",
      nao: "Ficar aqui",
      aoSim: responder(true),
      aoNao: responder(false),
    });
  }

  // MARK: Importar

  async escolherVideos(): Promise<void> {
    await this.tentar(async () => {
      const v = await this.api.escolherVideos();
      if (v) this.receberVideos(v);
    });
  }

  receberVideos(v: Videos): void {
    const falha = v.ignorados
      ? `Só são aceites vídeos .mp4, .mov, .m4v ou .mkv (${v.ignorados === 1 ? "1 ficheiro ignorado" : `${v.ignorados} ficheiros ignorados`}).`
      : this.e.falha;
    this.mudar({ videos: [...this.e.videos, ...v.videos], falha, arrasto: false });
    if (!this.e.folhas.some((f) => f.tipo === "importar")) this.proximoVideo();
  }

  private proximoVideo(): void {
    const [video, ...videos] = this.e.videos;
    if (!video) return;
    // A cadeira aberta, senão a última usada, senão a primeira.
    const { filtro } = this.e;
    const nomes = this.cadeiras().map((c) => c.nome);
    const aberta = filtro.tipo === "cadeira" ? this.cadeiraDe(filtro.pasta)?.nome : this.e.selecao ? this.aulaDe(this.e.selecao)?.cadeira : undefined;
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
      if (!this.e.selecao) this.abrirAula(feita.pasta);
      this.fecharFolha("importar");
    } catch (e) {
      this.preencher({ aGuardar: false, erro: erroUi(e).mensagem });
    }
  }

  // MARK: Preparar o Recap

  async lerPreparacao(verificar = false): Promise<void> {
    try {
      const preparacao = await this.api.preparacao(verificar);
      this.mudar({ preparacao });
    } catch {
      // As definições não se leem: isso já se diz no sítio das aulas.
    }
  }

  abrirPreparar(): void {
    if (this.e.folhas.some((f) => f.tipo === "preparar")) return;
    this.abrirFolha({ tipo: "preparar", aVerificar: false });
    void this.lerPreparacao();
  }

  async verificarClaude(): Promise<void> {
    this.mudarFolha("preparar", { aVerificar: true });
    await this.lerPreparacao(true);
    this.mudarFolha("preparar", { aVerificar: false });
  }
}

/** O que falta preencher na folha, ou `null`. */
export function faltaNaFolha(f: FolhaImportar): string | null {
  if (f.cadeira === null && !f.nova.trim()) return "Falta o nome da cadeira";
  if (f.cadeira === null && !f.idioma) return "Falta escolher a língua das aulas";
  if (!f.titulo.trim()) return "Falta o título da aula";
  return f.data ? null : "Falta a data";
}
