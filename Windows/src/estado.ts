// O estado da janela e o que se pode fazer nela. As vistas só leem `loja.e` e chamam estas funções; cada mudança volta a
// desenhar a janela (ver `app.ts`).

import { erroUi, type Api } from "./api";
import { chaveDoSemestre, proximaPorRever, semestres } from "./revisao";
import type {
  Arranque, Aula, AulaAberta, Cadeira, Cadeiras, Caminho, Chave, Curso, ErroUi, EstadoFila, Job, MotivoFecho, PedidoImportar, Preparacao,
  Resultado, Semestre, VideoOferecido, Videos,
} from "./tipos";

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
  /** É a pergunta de fechar o Recap, por este motivo. */
  fecho?: MotivoFecho;
}

export type Folha = FolhaImportar | FolhaConfirmar | { tipo: "preparar"; aVerificar: boolean; copia: { texto: string; ok: boolean } | null };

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
  /** Onde ir na aula aberta (um resultado da procura). */
  destino: { chave: Chave; tempo: number } | null;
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
  private vez = { aula: 0, procura: 0 };
  /** Sobe quando se muda aqui o que uma leitura a caminho ainda não viu (uma aula marcada, outro curso). */
  private mudancas = 0;
  private porVerificar = false;
  /** O Recap perguntou se pode fechar e ainda não sabe que a pergunta está à vista (ver `app.ts`). */
  fechoPorConfirmar = false;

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
          this.mudar({ cadeiras: null, selecao: null, aberta: null, erroDaAberta: null, destino: null, filtro: { tipo: "inicio" }, pesquisa: "", resultados: null, revista: null });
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

  async atualizar(): Promise<void> {
    await this.api.atualizar().catch(() => undefined);
    await Promise.all([this.reler(), this.lerFila()]);
  }

  /** A aula aberta ou a cadeira escolhida podem ter desaparecido. */
  private acertarSelecao(): void {
    const { filtro, selecao } = this.e;
    if (filtro.tipo === "cadeira" && !this.cadeiraDe(filtro.chave)) this.mudar({ filtro: { tipo: "todas" } });
    if (selecao && !this.aulaDe(selecao) && !this.jobDe(selecao)) this.mudar({ selecao: null, aberta: null, erroDaAberta: null });
  }

  async abrirCurso(id: string): Promise<void> {
    if (id === this.e.curso) return;
    this.mudancas++;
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

  filtrar(filtro: Filtro): void {
    // "Início" fecha a aula aberta.
    this.mudar({ filtro, ...(filtro.tipo === "inicio" ? { selecao: null, aberta: null, erroDaAberta: null } : {}) });
  }

  // MARK: A aula aberta

  abrirAula(chave: Chave, tempo?: number): void {
    const aula = this.aulaDe(chave);
    const destino = tempo === undefined ? null : { chave, tempo };
    const mesma = chave === this.e.selecao;
    const { filtro } = this.e;
    // Uma aula aberta pela procura, ou pela fila, traz o semestre dela e sai do Início.
    const cadeira = aula && this.todas().find((c) => c.aulas.includes(aula));
    this.mudar({
      selecao: chave, destino, ...(mesma ? {} : { aberta: null, erroDaAberta: null }),
      ...(cadeira ? { semestre: chaveDoSemestre(cadeira.semestre) } : {}),
      // Outra cadeira escolhida deixava a aula aberta fora da lista.
      ...(filtro.tipo === "inicio" || (filtro.tipo === "cadeira" && cadeira && cadeira.chave !== filtro.chave) ? { filtro: { tipo: "todas" } as Filtro } : {}),
    });
    if (!mesma) void this.lerAula(chave);
    void this.lerFila();
  }

  private async lerAula(chave: Chave): Promise<void> {
    const pasta = this.pastaDe(chave);
    // Já se abriu outra: pedir esta tirava a vez à dela.
    if (!pasta || this.e.selecao !== chave) return;
    const vez = ++this.vez.aula;
    try {
      const aberta = await this.api.aula(pasta);
      if (vez === this.vez.aula && this.e.selecao === chave) this.mudar({ aberta, erroDaAberta: null });
    } catch (e) {
      if (vez === this.vez.aula && this.e.selecao === chave) this.mudar({ aberta: null, erroDaAberta: erroUi(e).mensagem });
    }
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
      this.mudar({ fila });
    } catch {
      // A app está a fechar: fica o que estava.
      return;
    }
    // Um trabalho que deixou de correr mudou a aula: o título, a transcrição, os apontamentos.
    const parou = this.e.fila.jobs.some((j) => j.estado !== "aCorrer" && j.estado !== "emEspera" && antes.some((a) => a.id === j.id && a.estado === "aCorrer"));
    if (parou) void this.reler();
    else this.acertarSelecao();
  });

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

  private mudarFolha<T extends Folha["tipo"]>(tipo: T, m: Partial<Extract<Folha, { tipo: T }>>): void {
    this.mudar({ folhas: this.e.folhas.map((f) => (f.tipo === tipo ? ({ ...f, ...m } as Folha) : f)) });
  }

  preencher(m: Partial<FolhaImportar>): void {
    this.mudarFolha("importar", { erro: null, ...m });
  }

  private perguntarSeFecha(motivo: MotivoFecho): void {
    this.fechoPorConfirmar = true;
    const aberta = this.e.folhas.find((f) => f.tipo === "confirmar" && f.fecho);
    // Já lá está: desenhar outra vez chega para o Recap saber que se vê.
    if (aberta?.tipo === "confirmar" && aberta.fecho === motivo) return this.mudou();
    const responder = (sim: boolean) => () => void this.tentar(() => this.api.fechar(sim));
    const aProcessar = motivo === "aProcessar";
    const pergunta: Folha = {
      tipo: "confirmar",
      fecho: motivo,
      titulo: aProcessar ? "Há uma aula a ser processada" : "Há trabalho feito por guardar",
      paragrafos: aProcessar
        ? ["Se fechares o Recap agora, ela fica na fila e continua quando voltares a abrir. O que estiver a meio recomeça."]
        : ["O Recap acabou uma aula, mas não a conseguiu gravar no disco. Se fechares agora, esse trabalho perde-se: abre-a na fila e carrega em \"Tentar de novo\"."],
      sim: "Fechar o Recap",
      nao: "Ficar aqui",
      aoSim: responder(true),
      aoNao: responder(false),
    };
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
      this.mudar({ falha: "A pasta das aulas não está acessível. Quando ela voltar, larga o vídeo outra vez.", arrasto: false });
      return;
    }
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
