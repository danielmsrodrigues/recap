// Uma edição dos apontamentos, do "Editar" ao "Concluído": grava sozinha pouco depois de cada alteração, uma gravação de cada
// vez, e enquanto não conseguir não larga o texto. Há uma por edição; acabada, não volta a gravar nada.

import { erroUi, type Api } from "../api";
import type { Apontamentos, Aula } from "../tipos";
import type { Notas } from "./ponte";

export interface EstadoEdicao {
  aula: Aula;
  /** "Guarda automaticamente", "Guardado às 15:04", "Por guardar"… */
  dito: string;
  /** Porque é que o último que se escreveu não está no disco. Continua-se a tentar. */
  erro: string | null;
  /** O que falta pôr no disco é o original: quis-se descartar e não se conseguiu. */
  aDescartar: boolean;
  /** O texto está guardado, mas houve algo que não. */
  aviso: string | null;
}

interface Ouvintes {
  mudou(e: EstadoEdicao): void;
  /** O ficheiro tinha mudado por fora; a outra versão está neste. */
  conflito(ficheiro: string): void;
  /** Antes da primeira gravação, o que lá estava ficou neste ficheiro. */
  copia(ficheiro: string): void;
  /** Um "Descartar" que tinha falhado acabou por se fazer. */
  descartada(): void;
  agora(): Date;
}

/** No Mac é "Guarda automaticamente", que aqui não cabia ao lado dos botões. */
const DITO = "Grava sozinho";
/** Os sinais que a página usa por dentro (ver `html.js` e `blocos.js`): nenhum pode chegar ao disco. */
const SINAIS = /[\u{10FF24}-\u{10FF2D}]/gu;

/** Como no Mac. */
const DEPOIS_DE_ESCREVER = 1500;
const REPETIR = 5000;
const REPETIR_MAXIMO = 30_000;
/** Quanto se espera por uma gravação antes de perguntar a quem quer sair. */
const PARA_SAIR = 8000;

export class Edicao {
  estado: EstadoEdicao;
  private readonly original: string;
  private readonly editadoAntes: string | null;
  /** O original como a página o devolve: escrever e apagar dá isto, e então grava-se o original, não a volta pelo Turndown. */
  private inicial = "";
  private versao: string;
  /** O que está no disco. */
  private gravado: string;
  /** Há mudanças na página por gravar. */
  private alterado = false;
  /** Quis-se descartar e ainda não se conseguiu pôr o original no disco. */
  private porRepor = false;
  /** O texto está no disco, mas a data desta edição não ficou no aula.json. */
  private porRegistar = false;
  private reposto = false;
  /** A página vai devolver o documento todo refeito: a próxima gravação guarda antes uma cópia do que lá está. */
  private porCopiar = false;
  private copiado = false;
  private falhas = 0;
  private acabou = false;
  private aTerminar = false;
  private ciclo: Promise<boolean> | null = null;
  private relogio?: ReturnType<typeof setTimeout>;

  constructor(
    aula: Aula,
    lidos: Apontamentos,
    private readonly api: Api,
    private readonly notas: Notas,
    private readonly ouvintes: Ouvintes,
  ) {
    this.estado = { aula, dito: DITO, erro: null, aDescartar: false, aviso: null };
    this.original = this.gravado = lidos.texto;
    this.editadoAntes = lidos.editadoEm;
    this.versao = lidos.versao;
  }

  /** `false` se entretanto já se saiu: a página não chega a ficar aberta à escrita. */
  async comecar(): Promise<boolean> {
    let pedida = false;
    // Antes de se poder escrever: senão, as primeiras letras ficavam a contar como o original.
    try {
      const inicial = await this.markdown();
      // Já se está a sair: a página não chega a abrir-se à escrita.
      if (this.acabou || this.aTerminar) return false;
      this.inicial = inicial;
      pedida = true;
      await this.notas.editar(true, this.estado.aula.chave);
    } catch (e) {
      // Ao sair largam-se os pedidos: não é a página que falhou.
      if (!this.acabou) throw e;
    }
    // Saiu-se enquanto a ordem ia a caminho: a última que a página ouve é a de fechar.
    if (this.acabou && pedida) void this.fecharNaPagina();
    return !this.acabou;
  }

  /** O que a página devolver não vem por blocos (ver `blocos.js`). */
  semBlocos(): void {
    this.porCopiar = !this.copiado;
  }

  /** O que está no disco, para continuar a mostrar depois de acabar. */
  get guardados(): Apontamentos {
    return { texto: this.gravado, versao: this.versao, editadoEm: this.registada ? this.ouvintes.agora().toISOString() : this.editadoAntes };
  }

  get mudouAlgo(): boolean {
    return this.alterado || this.ciclo !== null || this.gravado !== this.original;
  }

  get registada(): boolean {
    return this.gravado !== this.original;
  }

  /** A página diz que se mexeu no texto. Se se estava a descartar, mudou-se de ideias. */
  alterou(): void {
    if (this.acabou) return;
    this.porRepor = this.reposto = false;
    this.alterado = true;
    this.marcar(DEPOIS_DE_ESCREVER);
  }

  /** Quer-se o que está na página, mesmo que antes se quisesse descartar. */
  ficarComOTexto(): void {
    if (!this.porRepor && !this.reposto) return;
    this.porRepor = this.reposto = false;
    this.alterado = true;
  }

  /** Grava já o que faltar. `false` se não conseguiu (e fica a tentar). Chamada a meio de uma gravação, é a mesma. */
  gravar(): Promise<boolean> {
    clearTimeout(this.relogio);
    this.ciclo ??= this.gravarTudo().finally(() => {
      this.ciclo = null;
      // Foi uma das tentativas que descartou: falta sair da edição.
      if (this.reposto && !this.aTerminar && !this.acabou) this.ouvintes.descartada();
    });
    return this.ciclo;
  }

  /** O mesmo, mas para quem quer sair: não se espera para sempre por um disco que não responde. */
  async gravarComPrazo(): Promise<boolean> {
    let relogio: ReturnType<typeof setTimeout>;
    const prazo = new Promise<null>((ok) => (relogio = setTimeout(() => ok(null), PARA_SAIR)));
    const feito = await Promise.race([this.gravar(), prazo]);
    clearTimeout(relogio!);
    if (feito === null) this.falhou("Guardar está a demorar mais do que devia.");
    return feito === true;
  }

  /** "Concluído", ou sair da aula. `false`: não se conseguiu gravar, e continua-se a editar. */
  async terminar(): Promise<boolean> {
    this.aTerminar = true;
    try {
      return await this.terminarJa();
    } finally {
      this.aTerminar = false;
    }
  }

  private async terminarJa(): Promise<boolean> {
    // A gravação a que se junta podia já estar no fim quando isto mudou.
    while (!this.acabou && (this.alterado || this.porRepor || this.ciclo)) {
      if (!(await this.gravarComPrazo())) return this.acabou;
    }
    if (this.acabou) return true;
    if (this.porRegistar) await this.gravarComPrazo();
    await this.fecharNaPagina();
    // O que se escreveu enquanto a ordem ia a caminho.
    if (!this.acabou && this.alterado && !(await this.gravarComPrazo())) {
      if (!this.acabou) await this.notas.editar(true, this.estado.aula.chave);
      return this.acabou;
    }
    this.acabar();
    return true;
  }

  /** Volta ao que estava quando se começou. `false`: ainda não se conseguiu; fica a tentar, e depois acaba sozinha. */
  async descartar(): Promise<boolean> {
    clearTimeout(this.relogio);
    this.alterado = false;
    this.porRepor = true;
    // A gravação que estivesse a meio acaba, e a seguir repõe-se o original.
    return this.terminar();
  }

  /** Sair sem o que falta gravar, porque a pessoa assim quis. */
  abandonar(): void {
    this.acabar();
    void this.fecharNaPagina();
  }

  // ---------------------------------------------------------------------------

  private markdown(): Promise<string> {
    return this.notas.markdown(this.estado.aula.chave);
  }

  /** Está tudo no disco: uma página que não responde abre-se de novo, em vez de prender quem quer sair. */
  private async fecharNaPagina(): Promise<void> {
    try {
      await this.notas.editar(false);
    } catch {
      this.notas.recarregar();
    }
  }

  /** Daqui para a frente, nada do que ainda chegue da página ou do disco grava seja o que for. */
  private acabar(): void {
    this.acabou = true;
    clearTimeout(this.relogio);
    this.notas.largar(this.estado.aula.chave);
  }

  private marcar(ms: number): void {
    clearTimeout(this.relogio);
    this.relogio = setTimeout(() => void this.gravar(), ms);
  }

  private dizer(m: Partial<EstadoEdicao>): void {
    this.estado = { ...this.estado, ...m };
    if (!this.acabou) this.ouvintes.mudou(this.estado);
  }

  private falhou(mensagem: string): void {
    this.dizer({ dito: this.porRepor ? "Por descartar" : "Por guardar", erro: mensagem, aDescartar: this.porRepor });
  }

  private async gravarTudo(): Promise<boolean> {
    const soRegistar = this.porRegistar && !this.alterado && !this.porRepor;
    while ((this.alterado || this.porRepor) && !this.acabou) {
      const repor = this.porRepor;
      this.alterado = false;
      try {
        let texto = this.original;
        if (!repor) {
          const md = await this.markdown();
          if (this.acabou) return false;
          const aMais = (md.match(SINAIS) ?? []).find((c) => !this.original.includes(c));
          if (aMais) throw new Error("a página devolveu o texto com marcas internas do Recap, e assim não se grava.");
          this.notas.assentar(md);
          if (md !== this.inicial) texto = md;
        }
        if (texto !== this.gravado) await this.escrever(texto);
        else if (this.estado.erro) this.dizer({ dito: DITO, erro: null, aDescartar: false });
        if (!this.porRegistar) this.falhas = 0;
        // Se entretanto se escreveu, já não se quer descartar.
        if (repor && this.porRepor) {
          this.porRepor = false;
          this.reposto = true;
        }
      } catch (e) {
        if (this.acabou) return false;
        if (!repor) this.alterado = true;
        this.falhou(e instanceof Error ? `Não foi possível guardar os apontamentos: ${e.message}` : erroUi(e).mensagem);
        this.marcar(this.daquiAPouco());
        return false;
      }
    }
    if (soRegistar) await this.registar();
    if (this.porRegistar && !this.acabou) this.marcar(this.daquiAPouco());
    return !this.acabou;
  }

  private daquiAPouco(): number {
    return Math.min(REPETIR * 2 ** this.falhas++, REPETIR_MAXIMO);
  }

  /** O texto já lá está: volta-se a mandar o mesmo, só para ficar a data. Nunca impede de sair. */
  private async registar(): Promise<void> {
    try {
      await this.escrever(this.gravado);
      if (!this.porRegistar) this.falhas = 0;
    } catch {
      // O aviso continua à vista.
    }
  }

  private async escrever(texto: string): Promise<void> {
    const { aula, dito } = this.estado;
    const aDemorar = setTimeout(() => this.dizer({ dito: "A guardar…" }), 500);
    try {
      const repor = texto === this.original;
      const g = await this.api.guardarApontamentos({ aula: aula.pasta, texto, versao: this.versao, repor, editadoEm: repor ? this.editadoAntes : null, copiar: this.porCopiar });
      const mudou = texto !== this.gravado;
      this.versao = g.versao;
      this.gravado = texto;
      this.porRegistar = g.aviso !== null;
      const hora = this.ouvintes.agora().toLocaleTimeString("pt-PT", { hour: "2-digit", minute: "2-digit" });
      this.dizer({ dito: mudou ? `Guardado às ${hora}` : dito, erro: null, aDescartar: false, aviso: g.aviso });
      if (g.conflito) this.ouvintes.conflito(g.conflito);
      if (g.copia) this.ouvintes.copia(g.copia);
      this.copiado ||= this.porCopiar;
      this.porCopiar = false;
    } catch (e) {
      this.dizer({ dito });
      throw e;
    } finally {
      clearTimeout(aDemorar);
    }
  }
}
