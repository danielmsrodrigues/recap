// A parte do Recap a fingir (`simulado.ts`) que trata das definições, da cadeira e de exportar.

import { abrirDefinicoes, editarCadeira, exportar } from "./ajustes";
import type { Api } from "./api";
import type { ApiAjustes } from "./api-ajustes";
import type { Loja } from "./estado";
import type { Definicoes, Modelo, Preferencias } from "./tipos-ajustes";
import type { Aula, Cadeira, Job, Preparacao } from "./tipos";

/** O que se fingiu guardar fora da página. */
export interface AjustesSimulados {
  /** A chave como ficou no Gestor de Credenciais. */
  chaveGuardada(): string | null;
  /** O que o Recap responde ao mandar instalar uma versão nova, enquanto não se disser que sim a isto. */
  motivosParaNaoInstalar(motivos: string[]): void;
  /** A próxima janela de guardar fecha-se sem se escolher nada. */
  desistirDeGuardar(): void;
}

interface Pecas {
  caso: string;
  raiz: string;
  pedido: <T>(nome: keyof Api, corpo: unknown, f: () => T) => Promise<T>;
  preparacao: Preparacao;
  jobs: () => Job[];
  cadeiras: () => Cadeira[];
  /** A pasta das aulas passa a ter estas cadeiras. */
  trocarCadeiras: (c: Cadeira[]) => void;
  outras: () => Cadeira[];
  aula: (pasta: string) => Aula;
  porLer: () => string | null;
  mudouModelo: () => void;
}

const ICLOUD = "C:\\Users\\Ana\\iCloudDrive\\iCloud~pt~danielrodrigues~Recap";

export const CASOS_DOS_AJUSTES = ["definicoes", "definicoes-chave", "pasta-recusada", "preferencias-por-ler", "editar-cadeira", "a-exportar", "exportar-falhou"];

export function ajustesSimulados(p: Pecas) {
  let chave: string | null = p.caso === "definicoes-chave" ? "sk-ant-a-fingir" : null;
  let desistir = false;
  let destinos = 0;
  let falhasDoPdf = p.caso === "exportar-falhou" ? 1 : 0;
  let proposta: string | null = null;
  let motivos = p.caso === "atualizacao-a-processar" ? ["aProcessar"] : [];
  let falhasDaAtualizacao = p.caso === "atualizacao-falha" ? 1 : 0;
  const daRaiz = p.cadeiras();
  const glossarios = new Map<string, string>([["Cálculo", "derivada = derivada\n"]]);
  const idiomas = new Map<string, string>();
  const prefs: Omit<Preferencias, "porLer"> = { contexto: "", idioma: "es", lingua: "pt-PT", organizacao: "anoESemestre", inicios: [9, 2], duracao: 4 };
  const modelo = (id: string, nome: string, bytes: number, descricao: string, x: Partial<Modelo>): Modelo => ({
    id, nome, bytes, descricao, escolhido: false, sugerido: false, descarregado: false, progresso: null, jaTransferidos: 0, pelaFila: false, erro: null, ...x,
  });
  const turbo = modelo("ggml-large-v3-turbo-q5_0.bin", "Large v3 Turbo", p.preparacao.modelo.bytes, "O mais preciso. Pede uma placa gráfica ou 8 GB de memória.", { escolhido: true, sugerido: true });
  const small = modelo("ggml-small-q5_1.bin", "Small", 190_085_487, "Mais leve e com mais erros. Para PCs com pouca memória e sem placa gráfica.", {});
  const d: Definicoes = {
    pasta: p.raiz, pastaPorDefeito: p.raiz, usaAPorDefeito: true, motor: chave ? "api" : "claudeCode", caminhoClaude: "", claudeEncontrado: null, modeloClaude: "claude-sonnet-5-5",
    modelosClaude: [
      { valor: "claude-sonnet-5-5", nome: "Sonnet 5.5 (recomendado)" }, { valor: "claude-opus-5-5", nome: "Opus 5.5 (mais cuidado, ~2× o preço)" },
      { valor: "claude-fable-5-1", nome: "Fable 5.1 (o mais capaz, ~5× o preço)" }, { valor: "claude-haiku-5-5", nome: "Haiku 5.5 (rápido e barato)" },
    ],
    esforco: "high",
    esforcos: [{ valor: "low", nome: "Baixo" }, { valor: "medium", nome: "Médio" }, { valor: "high", nome: "Alto" }, { valor: "xhigh", nome: "Muito alto" }, { valor: "max", nome: "Máximo" }],
    temChave: false, chavePorLer: null, modelos: [turbo, small], pastaDosModelos: "C:\\Users\\Ana\\AppData\\Local\\Recap\\modelos",
  };
  // O Turbo é o mesmo de "Preparar o Recap".
  const agora = (): Definicoes => {
    const { descarregado, progresso, jaTransferidos, pelaFila, erro } = p.preparacao.modelo;
    Object.assign(turbo, { descarregado, progresso, jaTransferidos, pelaFila, erro });
    const c = p.preparacao.claude;
    c.pelaApi = d.motor === "api";
    if (c.pelaApi) Object.assign(c, { pronto: !!chave, erro: chave ? null : "Falta a chave API da Anthropic. Adiciona-a em Definições → Claude." });
    d.claudeEncontrado = c.instalado ? d.caminhoClaude || "C:\\Users\\Ana\\.local\\bin\\claude.exe" : null;
    d.temChave = chave !== null;
    return d;
  };
  const preferencias = (): Preferencias => ({ ...prefs, porLer: p.porLer() });
  const cadeira = (pasta: string) => p.cadeiras().find((c) => c.pasta === pasta)!;

  const api: ApiAjustes = {
    definicoes: () => p.pedido("definicoes", undefined, agora),
    mudarDefinicoes: (m) =>
      p.pedido("mudarDefinicoes", m, () => {
        const { modeloWhisper, ...resto } = m;
        Object.assign(d, resto);
        if (modeloWhisper) d.modelos.forEach((x) => (x.escolhido = x.id === modeloWhisper));
        return agora();
      }),
    // A chave não fica nem no registo do que se pediu.
    guardarChave: (nova) => p.pedido("guardarChave", undefined, () => void (chave = nova.trim())),
    apagarChave: () => p.pedido("apagarChave", undefined, () => void (chave = null)),
    modeloDescarregarEste: (id) =>
      p.pedido("modeloDescarregarEste", id, () => {
        const m = id === turbo.id ? p.preparacao.modelo : small;
        Object.assign(m, { progresso: m.jaTransferidos / m.bytes, erro: null });
        p.mudouModelo();
      }),
    modeloApagar: (id) => p.pedido("modeloApagar", id, () => void Object.assign(id === turbo.id ? p.preparacao.modelo : small, { descarregado: false, jaTransferidos: 0 })),
    escolherPasta: () =>
      p.pedido("escolherPasta", undefined, () => {
        proposta = "D:\\Outras aulas";
        return { pasta: proposta, cadeiras: 1, aulas: 2, vazia: false };
      }),
    pastaDoIcloud: () => p.pedido("pastaDoIcloud", undefined, () => (p.caso === "icloud" && d.pasta !== ICLOUD ? ICLOUD : null)),
    proporPastaDoIcloud: () =>
      p.pedido("proporPastaDoIcloud", undefined, () => {
        proposta = ICLOUD;
        return { pasta: ICLOUD, cadeiras: 1, aulas: 2, vazia: false };
      }),
    mudarPasta: (porDefeito) =>
      p.pedido("mudarPasta", porDefeito, () => {
        if (p.jobs().some((j) => ["emEspera", "aCorrer", "pausado"].includes(j.estado))) throw { codigo: "ocupada", mensagem: "Espera que a aula em curso acabe para mudar de pasta, ou cancela o que está na fila." };
        d.pasta = porDefeito ? p.raiz : proposta!;
        d.usaAPorDefeito = porDefeito;
        p.trocarCadeiras(porDefeito ? daRaiz : p.outras());
      }),
    preferencias: (curso) => p.pedido("preferencias", curso, preferencias),
    mudarPreferencias: (curso, pedido) =>
      p.pedido("mudarPreferencias", { curso, pedido }, () => {
        Object.assign(prefs, pedido);
        return preferencias();
      }),
    cadeiraEditavel: (pasta) =>
      p.pedido("cadeiraEditavel", pasta, () => {
        const c = cadeira(pasta);
        return { glossario: glossarios.get(c.nome) ?? "", idioma: idiomas.get(c.nome) ?? "", cor: c.cor, idiomaDoCurso: prefs.idioma };
      }),
    guardarCadeira: (x) =>
      p.pedido("guardarCadeira", x, () => {
        const c = cadeira(x.pasta);
        if (x.glossario !== null) glossarios.set(c.nome, x.glossario);
        if (x.idioma !== null) idiomas.set(c.nome, x.idioma);
        if (x.cor !== null) c.cor = x.cor < 0 ? null : x.cor;
      }),
    escolherDestino: (pasta, pdf) =>
      p.pedido("escolherDestino", { pasta, pdf }, () => {
        const nao = desistir;
        desistir = false;
        return nao ? null : { id: `d${++destinos}`, nome: `${p.aula(pasta).titulo.replaceAll(" · ", " - ")}.${pdf ? "pdf" : "md"}` };
      }),
    escolherDestinoDaResposta: (pasta, pergunta) => p.pedido("escolherDestinoDaResposta", { pasta, pergunta }, () => ({ id: `d${++destinos}`, nome: "Regras de derivação.pdf" })),
    exportarMarkdown: (id) => p.pedido("exportarMarkdown", id, () => undefined),
    exportarPdf: (id) =>
      p.caso === "a-exportar"
        ? new Promise(() => undefined)
        : p.pedido("exportarPdf", id, () => {
            if (falhasDoPdf-- > 0) throw { codigo: "exportar", mensagem: "Não foi possível criar o PDF: os apontamentos demoraram demasiado a preparar-se. Tenta outra vez." };
          }),
    procurarAtualizacao: (manual) =>
      p.pedido("procurarAtualizacao", manual, () => {
        if (p.caso === "atualizacao-sem-rede" && manual) throw { codigo: "atualizacao", mensagem: "Não foi possível procurar atualizações. Vê a ligação à internet e tenta outra vez." };
        return ["atualizacao-em-dia", "atualizacao-sem-rede"].includes(p.caso) ? null : { versao: "0.2.0", notas: "As perguntas ao Claude ficam guardadas na aula.\nO PDF sai com os esquemas inteiros." };
      }),
    descarregarAtualizacao: () =>
      p.pedido("descarregarAtualizacao", undefined, () => {
        if (falhasDaAtualizacao-- > 0) throw { codigo: "atualizacao", mensagem: "O ficheiro que chegou não é o que foi publicado, por isso não se instalou nada. Tenta outra vez mais tarde." };
      }),
    // A app a sério acabava aqui.
    instalarAtualizacao: (aceites) => p.pedido("instalarAtualizacao", aceites, () => (motivos.every((m) => aceites.includes(m)) ? [] : motivos)),
    abrirExportado: (destino, naPasta) => p.pedido("abrirExportado", { destino, naPasta }, () => undefined),
  };

  return {
    api,
    /** A organização muda o que as cadeiras dizem de si. */
    organizacao: () => ({ organizacao: prefs.organizacao, periodo: { 2: "semestre", 3: "trimestre" }[prefs.inicios.length] ?? "período" }),
    avancar() {
      if (small.progresso === null) return;
      small.progresso = Math.min(1, small.progresso + 0.1);
      small.jaTransferidos = small.bytes * small.progresso;
      if (small.progresso >= 0.999) Object.assign(small, { progresso: null, descarregado: true });
      p.mudouModelo();
    },
    cancelar: () => void (small.progresso = null),
    controlo: { motivosParaNaoInstalar: (m) => void (motivos = m), chaveGuardada: () => chave, desistirDeGuardar: () => void (desistir = true) } satisfies AjustesSimulados,
    async demonstrar(loja: Loja, aula: Aula): Promise<void> {
      if (p.caso === "definicoes" || p.caso === "pasta-recusada" || p.caso === "preferencias-por-ler") abrirDefinicoes(loja);
      if (p.caso === "definicoes-chave") abrirDefinicoes(loja, "claude");
      if (p.caso === "editar-cadeira") {
        const c = loja.todas().find((x) => x.nome === "Cálculo")!;
        loja.filtrar({ tipo: "cadeira", chave: c.chave });
        await editarCadeira(loja, c);
      }
      if (p.caso !== "a-exportar" && p.caso !== "exportar-falhou") return;
      loja.abrirAula(aula.chave);
      // Nestes casos o PDF nunca acaba, ou falha da primeira vez.
      if (p.caso === "a-exportar") void exportar(loja, aula, true);
      else await exportar(loja, aula, true);
    },
  };
}
