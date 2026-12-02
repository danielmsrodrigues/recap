// Uma edição dos apontamentos, do "Editar" ao "Concluído": grava sozinha pouco depois de cada alteração, uma gravação de cada
// vez, e enquanto não conseguir não larga o texto. Há uma por edição; acabada, não volta a gravar nada.

import { erroUi, type Api } from "../api";
import type { Apontamentos, Aula } from "../tipos";
import type { Notas } from "./ponte";

export interface EstadoEdicao {
  aula: Aula;
  /** "Guarda automaticamente", "Guardado às 15:04"… */
  dito: string;
  /** Porque é que o último que se escreveu não está guardado. */
  erro: string | null;
}

interface Ouvintes {
  mudou(e: EstadoEdicao): void;
  /** O ficheiro tinha mudado por fora; a outra versão está neste. */
  conflito(ficheiro: string): void;
  agora(): Date;
}

/** Como no Mac. */
const DEPOIS_DE_ESCREVER = 1500;
const REPETIR = 5000;
const REPETIR_MAXIMO = 30_000;
/** Quanto se espera por uma gravação antes de perguntar a quem quer sair. */
const PARA_SAIR = 8000;

export class Edicao {
  estado: EstadoEdicao;
  private readonly original: string;
  /** O original como a página o devolve: escrever e apagar dá isto, e então grava-se o original, não a volta pelo Turndown. */
  private inicial = "";
  private versao: string;
  /** O que está no disco. */
  private gravado: string;
  private houve = false;
  private editadoAntes: string | null = null;
  private alterado = false;
  private falhas = 0;
  private acabou = false;
  private ciclo: Promise<boolean> | null = null;
  private relogio?: ReturnType<typeof setTimeout>;

  constructor(
    aula: Aula,
    lidos: Apontamentos,
    private readonly api: Api,
    private readonly notas: Notas,
    private readonly ouvintes: Ouvintes,
  ) {
    this.estado = { aula, dito: "Guarda automaticamente", erro: null };
    this.original = this.gravado = lidos.texto;
    this.versao = lidos.versao;
  }

  async comecar(): Promise<void> {
    // Antes de se poder escrever: senão, as primeiras letras ficavam a contar como o original.
    this.inicial = await this.notas.markdown();
    await this.notas.editar(true);
  }

  /** O que está no disco, para continuar a mostrar depois de acabar. */
  get guardados(): Apontamentos {
    return { texto: this.gravado, versao: this.versao };
  }

  get mudouAlgo(): boolean {
    return this.alterado || this.ciclo !== null || this.gravado !== this.original;
  }

  get registada(): boolean {
    return this.houve && this.gravado !== this.original;
  }

  /** A página diz que se mexeu no texto. */
  alterou(): void {
    if (this.acabou) return;
    this.alterado = true;
    this.marcar(DEPOIS_DE_ESCREVER);
  }

  /** Grava já o que faltar. `false` se não conseguiu (e fica a tentar). Chamada a meio de uma gravação, é a mesma. */
  gravar(): Promise<boolean> {
    clearTimeout(this.relogio);
    this.ciclo ??= this.gravarTudo().finally(() => (this.ciclo = null));
    return this.ciclo;
  }

  /** O mesmo, mas para quem quer sair: não se espera para sempre por um disco que não responde. */
  async gravarComPrazo(): Promise<boolean> {
    let relogio: ReturnType<typeof setTimeout>;
    const prazo = new Promise<null>((ok) => (relogio = setTimeout(() => ok(null), PARA_SAIR)));
    const feito = await Promise.race([this.gravar(), prazo]);
    clearTimeout(relogio!);
    if (feito === null) this.dizer({ erro: "Guardar está a demorar mais do que devia." });
    return feito === true;
  }

  /** "Concluído", ou sair da aula. `false`: não se conseguiu gravar, e continua-se a editar. */
  async terminar(): Promise<boolean> {
    if (!(await this.gravarComPrazo())) return false;
    await this.fecharNaPagina();
    // O que se escreveu enquanto a ordem ia a caminho.
    if (this.alterado && !(await this.gravarComPrazo())) {
      await this.notas.editar(true);
      return false;
    }
    this.acabar();
    return true;
  }

  /** Volta ao que estava quando se começou. */
  async descartar(): Promise<boolean> {
    clearTimeout(this.relogio);
    this.alterado = false;
    if (this.ciclo && !(await this.gravarComPrazo())) return false;
    this.alterado = false;
    if (this.gravado !== this.original) {
      try {
        await this.escrever(this.original);
      } catch (e) {
        this.dizer({ erro: erroUi(e).mensagem });
        return false;
      }
    }
    await this.fecharNaPagina();
    this.acabar();
    return true;
  }

  /** Sair sem o que falta gravar, porque a pessoa assim quis. */
  abandonar(): void {
    this.acabar();
    void this.fecharNaPagina();
  }

  // ---------------------------------------------------------------------------

  /** Está tudo no disco: uma página que não responde abre-se de novo, em vez de prender quem quer sair. */
  private async fecharNaPagina(): Promise<void> {
    try {
      await this.notas.editar(false);
    } catch {
      this.notas.recarregar();
    }
  }

  private acabar(): void {
    this.acabou = true;
    clearTimeout(this.relogio);
  }

  private marcar(ms: number): void {
    clearTimeout(this.relogio);
    this.relogio = setTimeout(() => void this.gravar(), ms);
  }

  private dizer(m: Partial<EstadoEdicao>): void {
    this.estado = { ...this.estado, ...m };
    if (!this.acabou) this.ouvintes.mudou(this.estado);
  }

  private async gravarTudo(): Promise<boolean> {
    while (this.alterado && !this.acabou) {
      this.alterado = false;
      try {
        const md = await this.notas.markdown();
        this.notas.assentar(md);
        const texto = md === this.inicial ? this.original : md;
        if (texto !== this.gravado) await this.escrever(texto);
        else if (this.estado.erro) this.dizer({ erro: null });
        this.falhas = 0;
      } catch (e) {
        this.alterado = true;
        const mensagem = e instanceof Error ? `Não foi possível guardar os apontamentos: ${e.message}` : erroUi(e).mensagem;
        this.dizer({ erro: mensagem });
        if (!this.acabou) this.marcar(Math.min(REPETIR * 2 ** this.falhas++, REPETIR_MAXIMO));
        return false;
      }
    }
    return true;
  }

  private async escrever(texto: string): Promise<void> {
    const { aula, dito } = this.estado;
    const aDemorar = setTimeout(() => this.dizer({ dito: "A guardar…" }), 500);
    try {
      const repor = texto === this.original;
      const g = await this.api.guardarApontamentos({ aula: aula.pasta, texto, versao: this.versao, repor, editadoEm: repor ? this.editadoAntes : null });
      if (!this.houve) this.editadoAntes = g.editadoAntes;
      this.houve = true;
      this.versao = g.versao;
      this.gravado = texto;
      const hora = this.ouvintes.agora().toLocaleTimeString("pt-PT", { hour: "2-digit", minute: "2-digit" });
      this.dizer({ dito: `Guardado às ${hora}`, erro: g.aviso });
      if (g.conflito) this.ouvintes.conflito(g.conflito);
    } catch (e) {
      this.dizer({ dito });
      throw e;
    } finally {
      clearTimeout(aDemorar);
    }
  }
}
