// O painel Estudo (perguntas e exercícios) e os materiais da aula aberta: o estado e o que se pode fazer. Os pedidos ao Claude
// vivem no Recap; aqui só se pergunta por eles.

import { exportar } from "./ajustes";
import { erroUi } from "./api";
import { markdownDaConversa, PERGUNTA_SOBRE_TRECHO } from "./conversa";
import { ativo, lembrar, umDeCadaVez, type Loja } from "./estado";
import { Notas, type Ligacao } from "./notas/ponte";
import { ancora } from "./notas/seccoes";
import type { Aula, Chave, Citacao, ErroUi, Estudo, Juntados, Material, PedidoEstudo, TipoDePedido } from "./tipos";

export type SeparadorEstudo = "perguntas" | "exercicios";

export interface EstadoEstudo {
  aberto: boolean;
  /** Já se abriu uma vez: daí em diante a página da conversa fica na janela. */
  montado: boolean;
  separador: SeparadorEstudo;
  /** O que está na pasta da última aula lida. */
  lido: { chave: Chave; dados: Estudo } | null;
  erro: string | null;
  pedidos: { chave: Chave; lista: PedidoEstudo[] } | null;
  /** O documento que está na página da conversa. */
  desenhada: string | null;
  /** O que se está a escrever, e o trecho escolhido, em cada aula. */
  rascunhos: { [chave: string]: string };
  citacoes: { [chave: string]: Citacao | undefined };
  /** O Recap não aceitou um pedido (não chegou ao Claude). */
  recusa: { chave: Chave; tipo: TipoDePedido; erro: ErroUi } | null;
  aMandar: boolean;
  /** Uma seleção na transcrição, e onde pôr o botão. */
  selecao: { citacao: Citacao; x: number; y: number } | null;
  aJuntar: boolean;
}

export const estudoVazio = (): EstadoEstudo => {
  const aberto = lembrar.ler("estudo") === "aberto";
  return {
    aberto, montado: aberto, separador: lembrar.ler("separadorEstudo") === "exercicios" ? "exercicios" : "perguntas", lido: null, erro: null, pedidos: null, desenhada: null,
    rascunhos: {}, citacoes: {}, recusa: null, aMandar: false, selecao: null, aJuntar: false,
  };
};

/** Abaixo disto o painel fica por cima dos apontamentos, em vez de os apertar (o mesmo de estilo.css). */
const ESTREITA = "(max-width: 1199px)";

/** Para onde leva um link de uma resposta: uma secção desta aula ou, com `<aula>/`, de outra da cadeira (`Estudo.destino`). */
export function destinoDe(l: Ligacao, aulas: Aula[]): { aula: Aula | null; seccao: Ligacao } {
  let a = l.ancora.replace(/^#/, "");
  try {
    a = decodeURIComponent(a);
  } catch {
    // fica como está
  }
  const barra = a.indexOf("/");
  if (barra < 0) return { aula: null, seccao: { ...l, ancora: a } };
  const prefixo = ancora(a.slice(0, barra));
  const aula = aulas.find((x) => ancora(x.pasta.split(/[\\/]/).at(-1)!) === prefixo) ?? null;
  return { aula, seccao: { ...l, ancora: a.slice(barra + 1) } };
}

export class PainelEstudo {
  readonly pagina = new Notas("conversa");
  /** O cursor deve ir para o campo no próximo desenho. */
  private porFocar = false;

  constructor(private readonly loja: Loja) {
    const n = this.pagina;
    n.em("desenhada", (desenhada) => desenhada !== this.e.desenhada && this.mudar({ desenhada }));
    n.em("ligacao", (url) => void loja.tentar(() => loja.api.abrirLigacao(url)));
    n.em("timestamp", (tempo) => this.mostrarNaAula((chave) => loja.abrirAula(chave, { tempo })));
    n.em("seccao", (l) => this.mostrarNaAula((chave) => loja.abrirLigacaoDaAula(chave, l)));
    n.em("apagar", (id) => this.apagar(id));
    n.em("guardarPDF", (i) => {
      const [aula, p] = [this.aula(), this.dados()?.perguntas[i]];
      if (aula && p) void exportar(loja, aula, true, p.id);
    });
  }

  get e(): EstadoEstudo {
    return this.loja.e.estudo;
  }

  private mudar(m: Partial<EstadoEstudo>): void {
    this.loja.mudar({ estudo: { ...this.e, ...m } });
  }

  // MARK: O painel

  /** Há uma aula aberta de que se possa falar. */
  aula(): Aula | null {
    return (this.loja.e.selecao && this.loja.aulaDe(this.loja.e.selecao)) || null;
  }

  aVista(): boolean {
    return this.e.aberto && !!this.aula() && !this.loja.semPasta();
  }

  porCima(): boolean {
    return window.matchMedia?.(ESTREITA).matches ?? false;
  }

  abrir(): void {
    lembrar.por("estudo", "aberto");
    this.porFocar = true;
    this.mudar({ aberto: true, montado: true });
    void this.ler();
  }

  fechar(): void {
    lembrar.por("estudo", "fechado");
    this.mudar({ aberto: false });
  }

  escolherSeparador(separador: SeparadorEstudo): void {
    lembrar.por("separadorEstudo", separador);
    this.mudar({ separador });
  }

  /** O que se pediu para ver está na aula: com o painel por cima dela, sai da frente. */
  private mostrarNaAula(f: (chave: Chave) => void): void {
    const { selecao } = this.loja.e;
    if (!selecao) return;
    if (this.porCima()) this.mudar({ aberto: false });
    this.loja.gravarEdicao();
    f(selecao);
  }

  // MARK: Ler

  dados(): Estudo | null {
    const { lido } = this.e;
    return lido && lido.chave === this.loja.e.selecao ? lido.dados : null;
  }

  pedido(tipo: TipoDePedido): PedidoEstudo | undefined {
    const { pedidos } = this.e;
    return pedidos && pedidos.chave === this.loja.e.selecao ? pedidos.lista.find((p) => p.tipo === tipo) : undefined;
  }

  /** O que está na pasta da aula aberta e os pedidos dela. */
  readonly ler = umDeCadaVez(async () => {
    const { selecao: chave } = this.loja.e;
    const pasta = this.loja.pastaDaAberta();
    if (!chave || !pasta) return;
    try {
      // Os pedidos primeiro: um que acabe pelo meio vê-se duas vezes por um instante, e nunca desaparece.
      const lista = await this.loja.api.estudoPedidos(pasta);
      const dados = await this.loja.api.estudo(pasta);
      if (this.loja.e.selecao === chave) this.mudar({ lido: { chave, dados }, pedidos: { chave, lista }, erro: null });
    } catch (e) {
      if (this.loja.e.selecao === chave) this.mudar({ erro: erroUi(e).mensagem });
    }
  });

  readonly lerPedidos = umDeCadaVez(async () => {
    const { selecao: chave } = this.loja.e;
    const pasta = this.loja.pastaDaAberta();
    if (!chave || !pasta) return;
    const lista = await this.loja.api.estudoPedidos(pasta).catch(() => null);
    if (!lista || this.loja.e.selecao !== chave) return;
    const antes = this.e.pedidos?.chave === chave ? this.e.pedidos.lista : [];
    // Um que saiu deixou a resposta na pasta: lê-se antes de o tirar da vista.
    if (antes.some((a) => !lista.some((p) => p.tipo === a.tipo))) return this.ler();
    if (antes.length || lista.length) this.mudar({ pedidos: { chave, lista } });
  });

  // MARK: A página

  /** O que deve estar na página da conversa, ou `null` se não há nada para lá pôr. */
  documento(): { md: string; emStreaming: boolean; documento: string } | null {
    const { selecao } = this.loja.e;
    const dados = this.dados();
    if (!selecao || !dados) return null;
    const documento = `${selecao}#${this.e.separador}`;
    if (this.e.separador === "perguntas") {
      const p = this.pedido("pergunta");
      return dados.perguntas.length || p ? { md: markdownDaConversa(dados.perguntas, p), emStreaming: p?.estado === "aCorrer", documento } : null;
    }
    const p = this.pedido("exercicios");
    if (p && p.estado !== "falhou") return p.texto ? { md: p.texto, emStreaming: p.estado === "aCorrer", documento } : null;
    return dados.exercicios ? { md: dados.exercicios, emStreaming: false, documento } : null;
  }

  paginaAVista(): boolean {
    const d = this.documento();
    return !!d && this.e.desenhada === d.documento;
  }

  /** Corre a cada desenho da janela. */
  acertarPagina(): void {
    const d = this.aVista() ? this.documento() : null;
    if (d) this.pagina.mostrar(d.md, this.loja.e.aberta?.imagens ?? "", { emStreaming: d.emStreaming, documento: d.documento });
  }

  mudouTema(): void {
    if (this.documento()?.md.includes("```mermaid")) this.pagina.recarregar();
  }

  // MARK: Perguntar

  rascunho(): string {
    return this.e.rascunhos[this.loja.e.selecao ?? ""] ?? "";
  }

  citacao(): Citacao | null {
    return this.e.citacoes[this.loja.e.selecao ?? ""] ?? null;
  }

  private porRascunho(chave: Chave, texto: string): void {
    this.mudar({ rascunhos: { ...this.e.rascunhos, [chave]: texto } });
  }

  private porCitacao(chave: Chave, citacao: Citacao | undefined): void {
    this.mudar({ citacoes: { ...this.e.citacoes, [chave]: citacao } });
  }

  escrever(texto: string): void {
    if (!this.loja.e.selecao) return;
    this.porRascunho(this.loja.e.selecao, texto);
    if (this.e.recusa) this.mudar({ recusa: null });
  }

  /** Um trecho escolhido: fica à espera da pergunta, no painel. */
  citar(citacao: Citacao): void {
    const { selecao } = this.loja.e;
    if (!selecao) return;
    this.porCitacao(selecao, citacao);
    this.mudar({ selecao: null });
    this.escolherSeparador("perguntas");
    this.abrir();
  }

  tirarCitacao(): void {
    if (this.loja.e.selecao) this.porCitacao(this.loja.e.selecao, undefined);
    this.porFocar = true;
  }

  selecionar(selecao: EstadoEstudo["selecao"]): void {
    if (selecao || this.e.selecao) this.mudar({ selecao });
  }

  /** Depois de cada desenho do campo. */
  focar(campo: HTMLElement): void {
    if (!this.porFocar || !this.aVista()) return;
    this.porFocar = false;
    campo.focus();
  }

  /** O que impede qualquer pedido ao Claude, e o que fazer. Diz-se antes de se enviar. */
  impedimento(): { texto: string; acao: string | null; ao: () => void } | null {
    const { preparacao, fila } = this.loja.e;
    const claude = preparacao?.claude;
    if (claude && (!claude.instalado || (claude.pelaApi && !claude.pronto))) {
      return { texto: claude.erro ?? "Falta instalar o Claude Code: é ele que responde.", acao: "Preparar o Recap", ao: () => this.loja.abrirPreparar() };
    }
    if (fila.pausa) return { texto: fila.pausa, acao: "Tentar de novo", ao: () => void this.loja.tentar(() => this.loja.api.filaRetomar()) };
    if (this.aula()?.temTranscricao === false) return { texto: "Esta aula ainda não tem transcrição, e é dela que vêm as respostas.", acao: null, ao: () => undefined };
    return null;
  }

  /** Pode não haver sessão no Claude, mas também podemos não a ver: avisa-se, e o pedido segue. */
  duvida(): string | null {
    const claude = this.loja.e.preparacao?.claude;
    if (!claude || claude.pronto || this.impedimento()) return null;
    return claude.erro ?? "Parece que falta iniciar sessão no Claude. Podes perguntar na mesma: se faltar, o Claude diz.";
  }

  podePerguntar(): boolean {
    return !this.e.aMandar && !this.impedimento() && !this.dados()?.perguntasPorLer && (this.pedido("pergunta")?.estado ?? "falhou") === "falhou";
  }

  podeEnviar(): boolean {
    return this.podePerguntar() && (!!this.rascunho().trim() || !!this.citacao());
  }

  /** `sugestao`: uma das perguntas feitas, que são sobre a aula toda e não sobre o trecho escolhido. */
  async enviar(sugestao?: string): Promise<void> {
    const { selecao: chave } = this.loja.e;
    const pasta = this.loja.pastaDaAberta();
    if (!chave || !pasta || !(sugestao ? this.podePerguntar() : this.podeEnviar())) return;
    const [pergunta, citacao] = sugestao ? [sugestao, null] : [this.rascunho(), this.citacao()];
    await this.mandar(chave, "pergunta", async () => {
      await this.loja.api.perguntar({ aula: pasta, pergunta, citacao });
      // O botão onde se carregou já não é o mesmo.
      this.porFocar = true;
      if (sugestao) return;
      // Só o que seguiu: entretanto pode ter-se escrito outra coisa.
      if (this.e.rascunhos[chave] === pergunta) this.porRascunho(chave, "");
      if (this.e.citacoes[chave] === citacao) this.porCitacao(chave, undefined);
    });
  }

  private async mandar(chave: Chave, tipo: TipoDePedido, f: () => Promise<void>): Promise<void> {
    this.mudar({ aMandar: true, recusa: null });
    try {
      await f();
      await this.lerPedidos();
    } catch (e) {
      const erro = erroUi(e);
      this.mudar({ recusa: { chave, tipo, erro } });
      if (erro.codigo === "semClaude") void this.loja.lerPreparacao();
      if (erro.codigo === "pausa") void this.loja.lerFila();
      if (erro.codigo === "semPasta") void this.loja.reler();
    } finally {
      this.mudar({ aMandar: false });
    }
  }

  /** Uma pergunta que não seguiu em frente volta ao campo, se ele estiver livre. */
  private devolver(chave: Chave, p: PedidoEstudo): void {
    if (p.pergunta === null) return;
    const doTrecho = p.citacao !== null && p.pergunta === PERGUNTA_SOBRE_TRECHO;
    if (!this.e.rascunhos[chave]?.trim() && !doTrecho) this.porRascunho(chave, p.pergunta);
    if (p.citacao && !this.e.citacoes[chave]) this.porCitacao(chave, p.citacao);
    this.porFocar = true;
  }

  private async comPedido(tipo: TipoDePedido, f: (pasta: NonNullable<ReturnType<Loja["pastaDaAberta"]>>, chave: Chave, p: PedidoEstudo) => Promise<void>): Promise<void> {
    const p = this.pedido(tipo);
    const { selecao: chave } = this.loja.e;
    const pasta = this.loja.pastaDaAberta();
    if (!p || !chave || !pasta) return;
    await this.mandar(chave, tipo, () => f(pasta, chave, p));
  }

  parar(tipo: TipoDePedido): Promise<void> {
    return this.comPedido(tipo, async (pasta, chave, p) => {
      if (await this.loja.api.cancelarEstudo(pasta, tipo)) this.devolver(chave, p);
    });
  }

  /** "Tentar de novo", ou "Guardar agora". */
  repetir(tipo: TipoDePedido): Promise<void> {
    return this.comPedido(tipo, async (pasta) => {
      await this.loja.api.repetirEstudo(pasta, tipo);
      this.porFocar = tipo === "pergunta";
    });
  }

  /** Larga um pedido falhado; a pergunta volta ao campo. */
  largar(tipo: TipoDePedido): Promise<void> {
    return this.comPedido(tipo, async (pasta, chave, p) => {
      await this.loja.api.esquecerEstudo(pasta, tipo);
      this.devolver(chave, p);
    });
  }

  deitarFora(tipo: TipoDePedido): void {
    const resposta = tipo === "pergunta";
    this.loja.abrirFolha({
      tipo: "confirmar",
      titulo: resposta ? "Deitar fora esta resposta?" : "Deitar fora estes exercícios?",
      paragrafos: [`O Claude já ${resposta ? "a escreveu" : "os escreveu"}, mas o Recap ainda não ${resposta ? "a" : "os"} conseguiu guardar. Se ${resposta ? "a deitares fora, perde-se" : "os deitares fora, perdem-se"}.`],
      sim: "Deitar fora",
      nao: "Cancelar",
      perde: true,
      aoSim: () => void this.comPedido(tipo, (pasta) => this.loja.api.esquecerEstudo(pasta, tipo)),
    });
  }

  apagar(id: string): void {
    const p = this.dados()?.perguntas.find((x) => x.id === id);
    const pasta = this.loja.pastaDaAberta();
    if (!p || !pasta) return;
    this.loja.abrirFolha({
      tipo: "confirmar",
      titulo: "Apagar esta pergunta?",
      paragrafos: [`"${p.pergunta.length > 160 ? `${p.pergunta.slice(0, 160)}…` : p.pergunta}"`, "A pergunta e a resposta saem desta aula, aqui e nos outros dispositivos."],
      sim: "Apagar",
      nao: "Cancelar",
      perde: true,
      aoSim: () => void this.loja.tentar(() => this.loja.api.apagarPergunta(pasta, id)).then(() => this.ler()),
    });
  }

  // MARK: Exercícios

  gerarExercicios(): void {
    const { selecao: chave } = this.loja.e;
    const pasta = this.loja.pastaDaAberta();
    if (!chave || !pasta || this.impedimento()) return;
    const fazer = () => void this.mandar(chave, "exercicios", () => this.loja.api.gerarExercicios(pasta));
    if (!this.dados()?.exercicios) return fazer();
    this.loja.abrirFolha({
      tipo: "confirmar",
      titulo: "Gerar outros exercícios?",
      paragrafos: ["Os exercícios atuais são substituídos e ficam guardados em exercicios.anterior.md."],
      sim: "Gerar outros",
      nao: "Cancelar",
      aoSim: fazer,
    });
  }

  // MARK: Materiais

  juntar(aula: Aula): Promise<void> {
    return this.juntarA(aula, () => this.loja.api.juntarMateriais(aula.pasta));
  }

  juntarLargados(aula: Aula, id: string): Promise<void> {
    return this.juntarA(aula, () => this.loja.api.juntarLargados(aula.pasta, id));
  }

  private async juntarA(aula: Aula, f: () => Promise<Juntados | null>): Promise<void> {
    if (this.e.aJuntar) return;
    this.mudar({ aJuntar: true });
    let r: Juntados | null = null;
    await this.loja.tentar(async () => void (r = await f()));
    this.mudar({ aJuntar: false });
    if (r) await this.depoisDeJuntar(aula, r);
  }

  private async depoisDeJuntar(aula: Aula, { pdfs, outros, total, erro }: Juntados): Promise<void> {
    // A lista das aulas também mostra quais têm PDFs.
    await this.loja.reler();
    await this.ler();
    if (erro) this.loja.mudar({ falha: erro });
    else if (!pdfs && !outros) return this.loja.mudar({ falha: total === 1 ? "Este ficheiro já está nesta aula." : "Estes ficheiros já estão nesta aula." });
    // A aula aberta pode já ser outra.
    if (this.loja.e.selecao !== aula.chave) return;
    this.loja.escolherSeparador("materiais");
    const job = this.loja.jobDe(aula.chave);
    const podeGerar = aula.temApontamentos && aula.temTranscricao && !(job && ativo(job)) && !this.loja.e.edicao && this.loja.e.aberta?.gerar.pode && !this.impedimento();
    if (erro || !podeGerar) return;
    // Com apontamentos já feitos sem estes materiais, propõe refazê-los para entrarem.
    const so = outros
      ? `Os apontamentos atuais foram feitos sem ${pdfs + outros === 1 ? "este material. Ao gerar de novo, o que ele traz" : "estes materiais. Ao gerar de novo, o que eles trazem"} entra nos apontamentos.`
      : `Os apontamentos atuais foram feitos sem ${pdfs === 1 ? "este PDF" : "estes PDFs"}. Ao gerar de novo, os slides dados na aula entram nos tópicos certos.`;
    this.loja.gerar(aula, so);
  }

  abrirMaterial(aula: Aula, m: Material): void {
    void this.loja.tentar(() => this.loja.api.abrirMaterial(aula.pasta, m.id));
  }

  removerMaterial(aula: Aula, m: Material): void {
    this.loja.abrirFolha({
      tipo: "confirmar",
      titulo: `Remover "${m.nome}"?`,
      paragrafos: [
        "O ficheiro vai para a Reciclagem, de onde o podes recuperar. Num disco sem Reciclagem (uma pasta de rede, por exemplo), o Windows pergunta se é para o apagar de vez.",
        ...(m.tipo === "pdf" && aula.temApontamentos && !m.id.startsWith("materiais/") ? ["As páginas dele que aparecem nos apontamentos deixam de se ver."] : []),
      ],
      sim: "Remover",
      nao: "Cancelar",
      perde: true,
      aoSim: () =>
        void this.loja.tentar(() => this.loja.api.removerMaterial(aula.pasta, m.id)).then(async (feito) => {
          if (feito) await this.loja.reler();
          await this.ler();
        }),
    });
  }
}
