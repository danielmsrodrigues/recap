// O Recap a fingir, para ver e testar a interface num browser: aulas inventadas e os estados que é preciso desenhar.
// `?caso=…` escolhe um (ver `CASOS`). Nada disto corre na app.

import type { Api, Eventos } from "./api";
import type { Loja } from "./estado";
import { ancora } from "./notas/seccoes";
import { ajustesSimulados, CASOS_DOS_AJUSTES, type AjustesSimulados } from "./simulado-ajustes";
import { estudoSimulado } from "./simulado-estudo";
import { DERIVADAS, HTML_MAU, HTML_NO_TEXTO, SERIES, simples } from "./simulado-notas";
import type {
  Arranque, Aula, AulaAberta, Cadeira, Caminho, Chave, Curso, ErroUi, Etapa, Guardados, Job, Juntados, PedidoAula, PedidoGuardar, PedidoImportar, Pergunta, Preparacao, Resultado, Segmento, Semestre, Videos,
} from "./tipos";

export const CASOS = [
  { id: "normal", nome: "Um curso com aulas por rever, revistas, sem apontamentos e por transcrever" },
  { id: "vazia", nome: "Uma pasta sem aulas nenhumas" },
  { id: "revisto", nome: "Tudo revisto" },
  { id: "cursos", nome: "Vários cursos e semestres, com um trabalho noutro curso" },
  { id: "por-ler", nome: "Uma cadeira, aulas, uma transcrição e as definições do curso por ler" },
  { id: "a-transcrever", nome: "Uma aula a transcrever e outra em espera" },
  { id: "a-gerar", nome: "Uns apontamentos a chegar do Claude" },
  { id: "apontamentos", nome: "Uns apontamentos com tudo: fórmulas, tabela, esquema, slide e caixas" },
  { id: "editar", nome: "Os mesmos, já a editar" },
  { id: "mudou-por-fora", nome: "Apontamentos que mudam noutro sítio a cada 6 segundos, enquanto se leem" },
  { id: "conflito", nome: "A editar uns apontamentos que mudaram noutro sítio: escreve e espera" },
  { id: "nao-grava", nome: "A editar com o disco cheio: escreve, espera, e tenta sair da aula" },
  { id: "a-escrever", nome: "Os apontamentos a chegar do Claude, na aula aberta" },
  { id: "html-no-texto", nome: "Apontamentos com HTML que faz parte do texto: editar noutro sítio não muda nada dele" },
  { id: "por-registar", nome: "A editar, com o texto guardado e a data da edição por registar: escreve e espera" },
  { id: "html-mau", nome: "Apontamentos com HTML mau: nada pode acontecer" },
  { id: "conversa", nome: "O painel Estudo com uma conversa: trechos, fórmulas, tabela, esquema, links e um PDF" },
  { id: "a-responder", nome: "O painel Estudo com uma resposta a chegar" },
  { id: "pergunta-falhada", nome: "O painel Estudo com uma pergunta que falhou" },
  { id: "resposta-por-guardar", nome: "O painel Estudo com uma resposta feita que o disco não deixou guardar" },
  { id: "estudo-sem-sessao", nome: "O painel Estudo sem sessão no Claude" },
  { id: "exercicios", nome: "O painel Estudo com exercícios" },
  { id: "materiais", nome: "Uma aula com PDFs e outros materiais" },
  { id: "falhou", nome: "Um trabalho falhado, com o vídeo em falta" },
  { id: "pausa", nome: "O Claude sem sessão, com apontamentos à espera" },
  { id: "por-gravar", nome: "Uma transcrição feita que o disco não deixou gravar" },
  { id: "caminhos", nome: "Um trabalho com o caminho da aula escrito de outra forma" },
  { id: "concluido", nome: "Um trabalho concluído com avisos" },
  { id: "avisos", nome: "Avisos da fila e das definições do Recap" },
  { id: "guia", nome: "Uma cadeira com guia de estudo e uma aula do Mac que o usa" },
  { id: "mac", nome: "Aulas feitas no Mac, com os vídeos lá" },
  { id: "nomes", nome: "Nomes enormes, com HTML e sem espaços" },
  { id: "primeira-vez", nome: "Preparar o Recap: falta o Claude Code e o modelo" },
  { id: "sem-sessao", nome: "Preparar o Recap: falta só iniciar sessão no Claude" },
  { id: "claude-parado", nome: "Preparar o Recap: o Claude Code está lá, mas não responde ao verificar" },
  { id: "sem-modelo", nome: "Preparar o Recap: falta só o modelo, com uma transferência a meio" },
  { id: "modelo-erro", nome: "Preparar o Recap: a transferência do modelo falhou" },
  { id: "erro", nome: "A pasta das aulas não se lê" },
  { id: "sem-pasta", nome: "A pasta das aulas não está acessível (um disco que saiu)" },
  { id: "fecho", nome: "A pergunta ao fechar com uma aula a meio" },
  { id: "definicoes", nome: "As definições" },
  { id: "definicoes-chave", nome: "As definições, com uma chave da API guardada" },
  { id: "icloud", nome: "As aulas do Mac estão no iCloud Drive deste PC: o Início e as definições propõem a pasta" },
  { id: "pasta-recusada", nome: "As definições com uma aula a processar: não se muda de pasta" },
  { id: "preferencias-por-ler", nome: "As definições, com as do curso por ler" },
  { id: "editar-cadeira", nome: "Editar uma cadeira: cor, língua e glossário" },
  { id: "atualizacao", nome: "Uma versão nova: o botão na barra, e nas definições" },
  { id: "atualizacao-a-processar", nome: "Uma versão nova com uma aula a processar: pergunta antes de instalar" },
  { id: "atualizacao-falha", nome: "Uma versão nova que falha a descarregar: à segunda já resulta" },
  { id: "atualizacao-em-dia", nome: "Sem versão nova: procurar nas definições" },
  { id: "atualizacao-sem-rede", nome: "Procurar uma versão nova sem rede, nas definições" },
  { id: "a-exportar", nome: "Um PDF a ser criado" },
  { id: "exportar-falhou", nome: "Um PDF que falhou: \"Tentar de novo\" já resulta" },
] as const;

export interface Simulado extends Api, AjustesSimulados {
  /** O que a interface pediu, por ordem. */
  chamadas: { nome: string; pedido?: unknown }[];
  /** O próximo pedido deste comando falha assim. */
  falhar(comando: keyof Api, erro: ErroUi): void;
  /** Todos os pedidos deste comando falham assim, até `reparar`. */
  falharSempre(comando: keyof Api, erro: ErroUi): void;
  /** A próxima resposta deste comando, já com os dados de agora, só chega quando se chamar o que isto devolve. */
  adiar(comando: keyof Api): () => void;
  /** A próxima importação cria a cadeira nova e falha a criar a aula. */
  falharDepoisDaCadeira(): void;
  /** Passa um bocado do trabalho e do download em curso. */
  avancar(): void;
  acabar(avisos?: string[]): void;
  mudarPorFora(): void;
  reparar(): void;
  /** A pasta das aulas deixa de estar acessível; `calada`: sem a vigia avisar. */
  tirarPasta(calada?: boolean): void;
  instalarClaude(comSessao: boolean): void;
  pedirFecho(motivo: Eventos["fecho-pedido"]): void;
  /** O que o Recap responde a um "sim" que não fale disto: o motivo apareceu com a pergunta já aberta. */
  motivoParaNaoFechar(motivo: Eventos["fecho-pedido"]): void;
  fechou(): boolean;
  /** Os apontamentos de uma aula, pelo tema, como estão "no disco". */
  notasDe(tema: string): string;
  /** Os apontamentos mudam noutro sítio. */
  mudarNotas(tema: string, texto: string): void;
  /** As cópias das versões que entraram em conflito: nome e texto. */
  copias(tema: string): [string, string][];
  tirarAula(tema: string): void;
  /** A próxima gravação guarda o texto e não a data da edição, e diz isto. */
  falharRegisto(aviso: string): void;
  editadoEm(tema: string): string | null;
  /** A fila começa a gerar os apontamentos desta aula. */
  gerarPorFora(tema: string): void;
  perguntasDe(tema: string): Pergunta[];
  porPerguntas(tema: string, perguntas: { pergunta: string; resposta: string }[]): void;
  /** Chega mais um bocado do que o Claude escreve no painel Estudo; acaba; ou falha. */
  avancarEstudo(): void;
  acabarEstudo(): void;
  falharEstudo(erro: string): void;
  /** O que a próxima vez que se juntem materiais devolve, sem juntar nada. */
  proximosJuntados(j: Juntados): void;
  /** Larga ficheiros na janela. */
  largar(nomes: string[]): void;
  /** Os casos que se veem com uma aula já aberta: abre-a, e faz o que falta para o caso aparecer. */
  demonstrar(loja: Loja): Promise<void>;
}

const SEM2: Semestre = { ano: 2, numero: 1, nome: "2.º ano · 1.º semestre" };
const SEM1: Semestre = { ano: 1, numero: 2, nome: "1.º ano · 2.º semestre" };
const MODELO = 574_041_195;
const RAIZ = "C:\\Users\\Ana\\Aulas";

const FALAS = [
  "Bom dia. Hoje começamos pela definição de derivada, que é o que nos faltava depois dos limites.",
  "A derivada de uma função num ponto é o limite da razão incremental, quando o incremento tende para zero.",
  "Isto tem uma leitura geométrica: é o declive da reta tangente ao gráfico nesse ponto.",
  "E se o limite não existir?",
  "Boa pergunta. Se o limite não existir, a função não é derivável nesse ponto. O módulo em zero é o exemplo clássico.",
  "Reparem que ser contínua não chega. Toda a função derivável é contínua, mas o contrário falha.",
  "Vamos às regras. A da soma é a mais simples: a derivada da soma é a soma das derivadas.",
  "A do produto já engana muita gente, por isso vou escrevê-la devagar no quadro.",
  "Para a semana trazem feitos os exercícios três a nove da folha dois.",
];

function transcrever(voltas = 6): Segmento[] {
  const s: Segmento[] = [];
  let t = 0;
  for (let i = 0; i < FALAS.length * voltas; i++) {
    const texto = FALAS[i % FALAS.length];
    const fim = t + 4 + texto.length / 14;
    s.push({ inicio: t, fim, texto, aluno: i % FALAS.length === 3 });
    t = fim + 1.5;
  }
  return s;
}

interface Detalhe {
  video?: AulaAberta["video"];
  porLer?: string;
  gerar?: AulaAberta["gerar"];
  edicoesManuais?: boolean;
  /** Os apontamentos, se não forem os de sempre. */
  notas?: string;
  editadoEm?: string | null;
  copias?: [string, string][];
}

/** Como `chave_do_caminho` no Rust. */
const chaveDe = (pasta: string) => pasta.normalize("NFC").toLowerCase().replaceAll("/", "\\") as Chave;
const emCaminho = (...partes: string[]) => partes.join("\\") as Caminho;

export function criarSimulado(caso: string, opcoes: { vivo?: boolean; agora?: Date; cores?: Arranque["cores"] } = {}): Simulado {
  const agora = opcoes.agora ?? new Date();
  const ha = (dias: number, hora = 10) => new Date(agora.getFullYear(), agora.getMonth(), agora.getDate() - dias, hora, 7).toISOString();
  const ouvintes = new Map<string, Set<(d: never) => void>>();
  const emitir = <E extends keyof Eventos>(evento: E, dados: Eventos[E]) => ouvintes.get(evento)?.forEach((f) => f(dados as never));
  const falhas = new Map<string, ErroUi>();
  const falhasDeSempre = new Map<string, ErroUi>();
  const adiadas = new Map<string, Promise<void>>();
  let cadeiraSemAula = false;
  const chamadas: Simulado["chamadas"] = [];
  const detalhes = new Map<string, Detalhe>();
  let proximo = 1;

  // MARK: As aulas

  const aula = (cadeira: string, n: number, tema: string, dias: number, extra: Partial<Aula> = {}, d: Detalhe = {}): Aula => {
    const pasta = emCaminho(RAIZ, cadeira, `${ha(dias).slice(0, 10)}_${tema || `Aula ${n}`}`);
    detalhes.set(pasta, d);
    return {
      pasta, chave: chaveDe(pasta), cadeira, titulo: tema ? `Aula ${n} · ${tema}` : `Aula ${n}`, tema: tema || `Aula ${n}`, numero: n, data: ha(dias), criadaEm: ha(dias, 18),
      duracao: 5520, revista: false, temTranscricao: true, temApontamentos: true, temPdfs: false, ...extra,
    };
  };
  const cadeira = (nome: string, aulas: Aula[], extra: Partial<Cadeira> = {}): Cadeira => ({
    nome, pasta: emCaminho(RAIZ, nome), chave: chaveDe(emCaminho(RAIZ, nome)), idioma: "pt", cor: null, semestre: SEM2, temGuia: false, porLer: null, aulas, aulasPorLer: [],
    proximoTitulo: `Aula ${aulas.length + 1}`, ...extra,
  });
  const video = (nome: string, existe = true) => ({ nome, caminho: `D:\\Gravações\\${nome}`, existe });

  const calculo = () =>
    cadeira(
      "Cálculo",
      [
        aula("Cálculo", 5, "", 1, { temTranscricao: false, temApontamentos: false, duracao: null }, { video: video("aula 5.mp4") }),
        aula("Cálculo", 4, "Derivadas", 6, { temPdfs: true }, { video: video("aula 4.mp4"), edicoesManuais: true }),
        aula("Cálculo", 3, "Continuidade", 13),
        aula("Cálculo", 2, "Limites", 20, { revista: true }),
        aula("Cálculo", 1, "Números reais", 27, { revista: true }),
      ],
      { temGuia: true },
    );
  const algebra = () =>
    cadeira("Álgebra Linear", [
      aula("Álgebra Linear", 2, "Determinantes", 9, { revista: true }),
      aula("Álgebra Linear", 1, "Matrizes e sistemas de equações lineares", 16, { revista: true, temPdfs: true }),
    ]);
  const analise = () =>
    cadeira("Análise Numérica", [
      aula("Análise Numérica", 2, "Integrais aproximados", 0, { temApontamentos: false }, { video: video("integrais.mov") }),
      aula("Análise Numérica", 1, "Erros e arredondamentos", 7, { temPdfs: true }),
    ]);
  const programacao = () => cadeira("Programação", [aula("Programação", 1, "Ciclos", 250, { revista: true })], { semestre: SEM1 });
  const fisica = () =>
    cadeira(
      "Física",
      [aula("Física", 2, "Ondas", 8, {}, { porLer: "Esta aula já tem uma transcrição, mas não se consegue ler o ficheiro transcricao.json (o ficheiro está em uso). Se está a chegar da nuvem, tenta daqui a pouco; se está estragado, apaga-o para transcrever de novo." }), aula("Física", 1, "Cinemática", 15, { revista: true })],
      { aulasPorLer: [{ pasta: emCaminho(RAIZ, "Física", "2026-11-20_Aula 3"), nome: "2026-11-20_Aula 3", erro: "não se consegue ler o ficheiro: o acesso foi negado" }] },
    );
  const estruturas = () =>
    cadeira(
      "Estruturas de Dados",
      [
        aula("Estruturas de Dados", 2, "Filas", 3, { temApontamentos: false }, { gerar: { pode: true, aviso: "Esta cadeira tem guia de estudo, mas o Recap para Windows ainda não o usa: os apontamentos saem sem as citações do guia." } }),
        aula("Estruturas de Dados", 1, "Pilhas", 10, {}, { gerar: { pode: false, aviso: "Estes apontamentos usam o guia de estudo. Volta a gerá-los no Mac, para não perderes as citações do guia." } }),
      ],
      { temGuia: true },
    );

  const cursos: Curso[] = [{ id: "", nome: "O meu curso", concluido: false, porLer: null }];
  const porCurso = new Map<string, Cadeira[]>([["", [algebra(), analise(), calculo()]]]);
  const daRaiz = () => porCurso.get("")!;
  let preferenciasPorLer: string | null = null;
  let estragada = caso === "erro";
  let semPasta = caso === "sem-pasta";
  const precisaDaPasta = new Set<keyof Api>([
    "estudo", "perguntar", "gerarExercicios", "apagarPergunta", "juntarMateriais", "juntarLargados", "abrirMaterial", "removerMaterial",
    "cursos", "cadeiras", "aula", "guardarApontamentos", "marcarRevista", "mostrarPasta", "procurar", "criarAula", "importarVideo", "localizarVideo", "gerarApontamentos", "transcrever",
  ]);
  let avisosDoRecap: string[] = [];

  // MARK: A fila

  let jobs: Job[] = [];
  let pausa: string | null = null;
  let motivoDeFecho: Eventos["fecho-pedido"] | null = null;
  let fechou = false;
  let avisosDaFila: string[] = [];
  const etapas = (a: Partial<Etapa>, t: Partial<Etapa>, p: Partial<Etapa>): Etapa[] => [
    { etapa: "audio", nome: "Extrair áudio", fase: "pendente", progresso: null, detalhe: null, ...a },
    { etapa: "transcricao", nome: "Transcrever", fase: "pendente", progresso: null, detalhe: null, ...t },
    { etapa: "apontamentos", nome: "Gerar apontamentos", fase: "pendente", progresso: null, detalhe: null, ...p },
  ];
  const job = (a: Pick<Aula, "pasta" | "titulo">, estado: Job["estado"], x: Partial<Job> = {}): Job => ({
    id: `job-${proximo++}`, pasta: a.pasta, chave: chaveDe(a.pasta), curso: "", titulo: a.titulo, estado, erro: null, avisos: [], etapas: etapas({}, {}, {}), texto: "", porGuardar: false,
    gerarApontamentos: true, soApontamentos: false, ...x,
  });
  const saltadas = { fase: "saltada", detalhe: null } as const;
  const feitas = [{ fase: "concluida", progresso: 1, detalhe: "1 h 32 min de áudio" }, { fase: "concluida", progresso: 1, detalhe: "412 frases · Large v3 Turbo" }] as const;
  const encontrar = (tema: string): Aula => [...porCurso.values()].flat().flatMap((c) => c.aulas).find((a) => a.tema.startsWith(tema))!;
  const daAula = (pasta: string) => [...porCurso.values()].flat().flatMap((c) => c.aulas).find((a) => a.chave === chaveDe(pasta));

  // MARK: Os apontamentos

  const notasDa = (a: Aula): string => {
    const d = detalhes.get(a.pasta) ?? {};
    return (d.notas ??= a.tema === "Derivadas" ? DERIVADAS : simples(a.titulo, a.tema));
  };
  const porNotas = (a: Aula, notas: string) => void detalhes.set(a.pasta, { ...detalhes.get(a.pasta), notas });
  const versaoDe = (t: string) => `${t.length}-${[...t].reduce((n, c) => (n * 31 + c.codePointAt(0)!) | 0, 7)}`;
  let semRegisto: string | null = null;
  const guardar = (p: PedidoGuardar): Guardados => {
    const a = existe(p.aula);
    const atual = notasDa(a);
    const d = detalhes.get(a.pasta)!;
    let conflito: string | null = null;
    if (p.versao !== versaoDe(atual) && atual !== p.texto) {
      const q = new Date();
      const n = (x: number) => String(x).padStart(2, "0");
      conflito = `apontamentos.conflito-${q.getFullYear()}-${n(q.getMonth() + 1)}-${n(q.getDate())}-${n(q.getHours())}${n(q.getMinutes())}.md`;
      d.copias = [...(d.copias ?? []), [conflito, atual]];
    }
    const copia = p.copiar ? "apontamentos.antes-de-editar.md" : null;
    if (copia) d.copias = [...(d.copias ?? []), [copia, atual]];
    d.notas = p.texto;
    const aviso = semRegisto;
    semRegisto = null;
    if (!aviso) {
      d.editadoEm = p.repor ? p.editadoEm : new Date().toISOString();
      d.edicoesManuais = d.editadoEm !== null;
    }
    return { versao: versaoDe(p.texto), conflito, copia, aviso };
  };
  const mudarNotas = (tema: string, texto: string) => {
    porNotas(encontrar(tema), texto);
    emitir("pasta-mudou", null);
  };

  const doEstudo = estudoSimulado(caso, {
    mudou: () => emitir("estudo", null),
    aula: () => encontrar("Derivadas"),
    prefixo: () => ancora(encontrar("Limites").pasta.split("\\").at(-1)!),
  });

  // MARK: A preparação

  const preparacao: Preparacao = {
    claude: { pelaApi: false, instalado: true, sessao: true, versao: null, erro: null, pronto: true },
    modelo: { nome: "Large v3 Turbo", bytes: MODELO, descarregado: true, progresso: null, jaTransferidos: 0, pelaFila: false, erro: null, sugerido: false },
    completa: true,
  };
  let paradoAoVerificar = false;
  const semClaude = (instalado: boolean) => Object.assign(preparacao.claude, { instalado, sessao: false, pronto: false });
  const semModelo = (x: Partial<Preparacao["modelo"]> = {}) => Object.assign(preparacao.modelo, { descarregado: false, sugerido: true, ...x });

  // MARK: Os casos

  switch (caso) {
    case "vazia":
      porCurso.set("", []);
      break;
    case "revisto":
      daRaiz().forEach((c) => c.aulas.forEach((a) => (a.revista = true)));
      break;
    case "cursos": {
      cursos.splice(
        0, 1, { id: "", nome: "Engenharia Informática", concluido: false, porLer: null }, { id: "Mestrado", nome: "Mestrado em Dados", concluido: false, porLer: null },
        { id: "Antigo", nome: "Curso antigo", concluido: true, porLer: null },
      );
      daRaiz().push(programacao());
      const ml = cadeira("Aprendizagem Automática", [aula("Aprendizagem Automática", 1, "Regressão", 2, {}, { video: video("regressão.mp4") })]);
      porCurso.set("Mestrado", [ml]);
      porCurso.set("Antigo", []);
      jobs = [job(ml.aulas[0], "aCorrer", { curso: "Mestrado", etapas: etapas(feitas[0], { fase: "emCurso", progresso: 0.2 }, {}) })];
      break;
    }
    case "preferencias-por-ler":
      preferenciasPorLer = "o ficheiro está em uso";
      break;
    case "por-ler":
      daRaiz().push(fisica(), cadeira("Química", [], { porLer: "não se consegue ler o ficheiro: o acesso foi negado" }));
      jobs = [job({ pasta: emCaminho(RAIZ, "Física", "2026-11-20_Aula 3"), titulo: "Aula 3" }, "falhou", { erro: "Não foi possível ler esta aula: não se consegue ler o ficheiro: o acesso foi negado.", etapas: etapas({ fase: "falhou" }, {}, {}) })];
      preferenciasPorLer = "não se consegue ler o ficheiro: está em uso";
      break;
    case "a-transcrever":
    case "pasta-recusada":
    case "atualizacao-a-processar":
    case "fecho": {
      const a = encontrar("Aula 5");
      jobs = [
        job(a, "aCorrer", { etapas: etapas(feitas[0], { fase: "emCurso", progresso: 0.42, detalhe: "Placa gráfica · bloco 8 de 19" }, {}) }),
        job(encontrar("Integrais"), "emEspera", { soApontamentos: true, etapas: etapas(saltadas, saltadas, {}) }),
      ];
      break;
    }
    case "html-no-texto":
      porNotas(encontrar("Derivadas"), HTML_NO_TEXTO);
      break;
    case "html-mau":
      porNotas(encontrar("Derivadas"), HTML_MAU);
      break;
    case "a-escrever":
      jobs = [job(encontrar("Derivadas"), "aCorrer", { soApontamentos: true, texto: SERIES.slice(0, 60), etapas: etapas(saltadas, saltadas, { fase: "emCurso", detalhe: "Claude Code (subscrição) · claude-sonnet-5-5" }) })];
      break;
    case "a-gerar":
      jobs = [job(encontrar("Integrais"), "aCorrer", { texto: SERIES.slice(0, 300), etapas: etapas(...feitas, { fase: "emCurso", detalhe: "Claude Code (subscrição) · claude-sonnet-5-5" }) })];
      break;
    case "falhou": {
      const a = encontrar("Aula 5");
      detalhes.set(a.pasta, { video: video("aula 5.mp4", false) });
      jobs = [job(a, "falhou", { erro: "O vídeo desta aula não foi encontrado. Localiza-o na aula e tenta de novo.", etapas: etapas({ fase: "falhou" }, {}, {}) })];
      break;
    }
    case "pausa": {
      const m = "O Claude Code não tem sessão iniciada. Abre um terminal (o PowerShell, por exemplo), corre claude e faz login com a tua conta. (Not logged in)";
      pausa = `${m} Os apontamentos das outras aulas esperam até tentares de novo; as transcrições continuam.`;
      jobs = [
        job(encontrar("Integrais"), "falhou", { erro: m, etapas: etapas(...feitas, { fase: "falhou" }) }),
        job(encontrar("Continuidade"), "pausado", { soApontamentos: true, etapas: etapas(saltadas, saltadas, { detalhe: "À espera de que o Claude volte a estar disponível" }) }),
      ];
      semClaude(true);
      preparacao.completa = false;
      break;
    }
    case "concluido":
      jobs = [
        job(encontrar("Derivadas"), "concluido", {
          avisos: ["O vídeo diz ter 1 h 32 min, mas só se conseguiu ler 1 h 10 min de som. A transcrição pode estar incompleta.", "Não foi possível desenhar as páginas 3, 4 e 9 do PDF Tema 1: a página está estragada"],
          etapas: etapas(...feitas, { fase: "concluida", progresso: 1, detalhe: "subscrição · 12 400 + 6100 tokens" }),
        }),
      ];
      break;
    case "avisos":
      avisosDaFila = ['A aula "Aula 3 · Sucessões" já não está na pasta das aulas e saiu da fila.'];
      avisosDoRecap = ["As definições do Recap estavam estragadas e voltaram às de origem. O ficheiro antigo ficou em definicoes.por-ler.json."];
      break;
    case "por-gravar":
      jobs = [job(encontrar("Aula 5"), "falhou", {
        erro: 'Não foi possível guardar a transcrição: não se conseguiu gravar o ficheiro: o disco está cheio. A transcrição não se perdeu: enquanto este trabalho estiver na fila e o Recap aberto, "Tentar de novo" só a volta a gravar.',
        porGuardar: true, etapas: etapas(feitas[0], { fase: "falhou" }, {}),
      })];
      break;
    case "caminhos": {
      const a = encontrar("Derivadas");
      jobs = [job({ ...a, pasta: emCaminho(a.pasta.normalize("NFD").toUpperCase()) }, "aCorrer", { soApontamentos: true, texto: SERIES.slice(0, 200), etapas: etapas(saltadas, saltadas, { fase: "emCurso" }) })];
      break;
    }
    case "guia":
      daRaiz().push(estruturas());
      break;
    case "mac":
      daRaiz().flatMap((c) => c.aulas).forEach((a) => detalhes.set(a.pasta, { video: { nome: "aula.mov", caminho: "/Users/ana/Movies/aula.mov", existe: false } }));
      break;
    case "nomes": {
      const nome = "Fundamentos de Empresas e Economia Aplicada à Engenharia de Telecomunicações";
      daRaiz().push(
        cadeira(nome, [
          aula(nome, 12, "Introdução à microeconomia: oferta, procura, elasticidade e equilíbrio de mercado em concorrência perfeita", 0, { temPdfs: true }),
          aula(nome, 11, "<img src=x onerror=alert(1)><b>negrito</b>", 4, { temApontamentos: false }),
          aula(nome, 10, "Semespaçosnenhunsnumtítuloquenuncamaisacabaenãotemondepartir", 5, { revista: true }),
        ], { temGuia: true, aulasPorLer: [{ pasta: emCaminho(RAIZ, "x", "y"), nome: "2026-11-20_Umapastacomumnomeenormesemespaçosnenhuns", erro: "não se consegue ler o ficheiro: o acesso foi negado" }] }),
      );
      jobs = [job(encontrar("Introdução"), "falhou", { erro: `Não foi possível ler o áudio do vídeo: ${"C:\\Pasta\\".repeat(14)}aula.mp4`, etapas: etapas({ fase: "falhou" }, {}, {}) })];
      break;
    }
    case "primeira-vez":
      porCurso.set("", []);
      semClaude(false);
      semModelo();
      preparacao.completa = false;
      break;
    case "sem-sessao":
    case "estudo-sem-sessao":
      semClaude(true);
      preparacao.completa = false;
      break;
    case "claude-parado":
      paradoAoVerificar = true;
      semModelo();
      preparacao.completa = false;
      break;
    case "sem-modelo":
      semModelo({ jaTransferidos: 213_000_000 });
      preparacao.completa = false;
      break;
    case "modelo-erro":
      semModelo({ erro: "Falhou a ligação ao servidor dos modelos (não encontrei o servidor). Verifique a ligação à Internet: o que já foi transferido fica guardado e a transferência retoma de onde ficou." });
      preparacao.completa = false;
      break;
  }

  // MARK: O tempo a passar

  const mudar = (id: string, m: Partial<Job>) => {
    jobs = jobs.map((j) => (j.id === id ? { ...j, ...m } : j));
    emitir("fila", null);
  };
  const comecarProximo = () => {
    if (jobs.some((j) => j.estado === "aCorrer")) return;
    const j = jobs.find((x) => x.estado === "emEspera");
    if (j) mudar(j.id, { estado: "aCorrer", etapas: j.soApontamentos ? etapas(saltadas, saltadas, { fase: "emCurso" }) : etapas({ fase: "emCurso" }, {}, {}) });
  };
  const acabar = (avisos: string[] = []) => {
    const j = jobs.find((x) => x.estado === "aCorrer");
    if (!j) return;
    const a = daAula(j.pasta);
    if (a && j.gerarApontamentos) porNotas(a, SERIES);
    if (a) Object.assign(a, { temTranscricao: true, duracao: 5520, ...(j.gerarApontamentos ? { temApontamentos: true, revista: false } : {}) });
    mudar(j.id, { estado: "concluido", avisos, texto: "", etapas: j.etapas.map((x) => (x.fase === "saltada" ? x : { ...x, fase: "concluida", progresso: 1 })) });
  };
  const avancar = () => {
    ajustes.avancar();
    const m = preparacao.modelo;
    if (m.progresso !== null) {
      m.progresso = Math.min(1, m.progresso + 0.1);
      m.jaTransferidos = m.bytes * m.progresso;
      if (m.progresso >= 0.999) {
        Object.assign(m, { progresso: null, descarregado: true });
        preparacao.completa = preparacao.claude.pronto;
      }
      emitir("modelo", null);
    }
    const j = jobs.find((x) => x.estado === "aCorrer");
    if (!j) return comecarProximo();
    const i = j.etapas.findIndex((x) => x.fase === "emCurso");
    const agoraEtapa = j.etapas[i];
    if (!agoraEtapa) return;
    if (agoraEtapa.etapa === "apontamentos") {
      if (j.texto.length >= SERIES.length) return acabar();
      return mudar(j.id, { texto: SERIES.slice(0, j.texto.length + 40) });
    }
    const progresso = (agoraEtapa.progresso ?? 0) + 0.03;
    if (progresso < 1) return mudar(j.id, { etapas: j.etapas.map((x, k) => (k === i ? { ...x, progresso } : x)) });
    const seguinte = j.etapas[i + 1];
    if (seguinte.fase === "saltada") return acabar();
    mudar(j.id, { etapas: j.etapas.map((x, k) => (k === i ? { ...x, fase: "concluida", progresso: 1 } : k === i + 1 ? { ...x, fase: "emCurso" } : x)) });
  };
  if (opcoes.vivo) {
    setInterval(avancar, 350);
    setInterval(() => doEstudo.avancar(), 120);
    if (caso === "fecho") setTimeout(() => emitir("fecho-pedido", "aProcessar"), 600);
  }

  // MARK: Vídeos

  const oferecer = (ficheiros: { name: string; lastModified: number }[]): Videos => {
    const aceites = ficheiros.filter((f) => /\.(mp4|mov|m4v|mkv)$/i.test(f.name));
    const dia = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    return { videos: aceites.map((f) => ({ id: `v${proximo++}`, nome: f.name, data: dia(new Date(f.lastModified)) })), ignorados: ficheiros.length - aceites.length, materiais: null };
  };
  const largar = (ficheiros: { name: string; lastModified: number }[]) => {
    const v = oferecer(ficheiros);
    emitir("videos", { ...v, materiais: doEstudo.largar(ficheiros.map((f) => f.name).filter((n) => !/\.(mp4|mov|m4v|mkv)$/i.test(n))) });
  };
  // Na app quem recebe os ficheiros largados é o Rust; aqui é a página.
  const aArrastar = (e: DragEvent) => {
    e.preventDefault();
    if (e.type === "dragenter") emitir("arrasto", [...(e.dataTransfer?.items ?? [])].some((i) => i.type.startsWith("video/")) ? "videos" : "materiais");
    if (e.type === "dragleave" && !e.relatedTarget) emitir("arrasto", null);
    if (e.type === "drop") {
      emitir("arrasto", null);
      largar([...(e.dataTransfer?.files ?? [])]);
    }
  };
  const arrastos = ["dragenter", "dragover", "dragleave", "drop"] as const;
  let aOuvir = 0;

  // MARK: Os pedidos

  const pedido = <T>(nome: keyof Api, corpo: unknown, f: () => T): Promise<T> => {
    chamadas.push({ nome, pedido: corpo });
    const falha = falhas.get(nome) ?? falhasDeSempre.get(nome);
    if (falha) {
      falhas.delete(nome);
      return Promise.reject(falha);
    }
    if (semPasta && precisaDaPasta.has(nome)) {
      return Promise.reject({ codigo: "semPasta", mensagem: `Não se encontra ${RAIZ}. Se está num disco externo ou numa pasta de rede, liga-o: as aulas voltam a aparecer sozinhas.` });
    }
    try {
      // Cópias: a interface nunca vê o estado de cá a mudar.
      const resposta = structuredClone(f());
      const espera = adiadas.get(nome);
      adiadas.delete(nome);
      return espera ? espera.then(() => resposta) : Promise.resolve(resposta);
    } catch (e) {
      return Promise.reject(e);
    }
  };
  const criar = (p: PedidoAula, doVideo: string | null): Aula => {
    const lista = porCurso.get(p.curso)!;
    let c = lista.find((x) => x.nome === p.cadeira);
    if (p.nova && c) throw { codigo: "cadeiraExiste", mensagem: `Já tens a cadeira "${p.cadeira}". Escolhe-a na lista.` };
    if (!c) {
      c = cadeira(p.cadeira, [], { idioma: p.idioma ?? "es" });
      lista.push(c);
      lista.sort((a, b) => a.nome.localeCompare(b.nome, "pt"));
    }
    if (cadeiraSemAula) {
      cadeiraSemAula = false;
      throw { codigo: "disco", mensagem: "Não foi possível criar a aula: não se conseguiu gravar o ficheiro: o disco está cheio." };
    }
    const a = aula(p.cadeira, c.aulas.length + 1, "", 0, { titulo: p.titulo, tema: p.titulo, temTranscricao: false, temApontamentos: false, duracao: null, data: `${p.data}T12:00:00Z` }, { video: doVideo ? video(doVideo) : undefined });
    a.pasta = emCaminho(c.pasta, `${p.data}_${p.titulo}`);
    a.chave = chaveDe(a.pasta);
    detalhes.set(a.pasta, { video: doVideo ? video(doVideo) : undefined });
    c.aulas = [a, ...c.aulas].sort((x, y) => y.data.localeCompare(x.data));
    c.proximoTitulo = `Aula ${c.aulas.length + 1}`;
    return a;
  };
  const juntar = (a: Aula, x: Partial<Job>) => {
    const ativo = jobs.some((j) => j.chave === a.chave && ["emEspera", "aCorrer", "pausado"].includes(j.estado));
    if (ativo) return;
    jobs = [...jobs.filter((j) => j.chave !== a.chave), job(a, "emEspera", { ...x, etapas: x.soApontamentos ? etapas(saltadas, saltadas, {}) : etapas({}, {}, x.gerarApontamentos ? {} : saltadas) })];
    emitir("fila", null);
  };
  const existe = (pasta: string): Aula => {
    const a = daAula(pasta);
    if (!a) throw { codigo: "caminho", mensagem: "Esta pasta já não está na pasta das aulas. Carrega em F5 para atualizar a lista." };
    return a;
  };
  const segmentos = transcrever();
  const ajustes = ajustesSimulados({
    caso, raiz: RAIZ, pedido, preparacao, jobs: () => jobs, cadeiras: daRaiz, outras: () => [fisica()], aula: existe, porLer: () => preferenciasPorLer,
    trocarCadeiras: (c) => {
      semPasta = false;
      jobs = [];
      porCurso.set("", c);
    },
    mudouModelo: () => emitir("modelo", null),
  });

  return {
    ...ajustes.api,
    ...ajustes.controlo,
    chamadas,
    falhar: (comando, erro) => void falhas.set(comando, erro),
    falharSempre: (comando, erro) => void falhasDeSempre.set(comando, erro),
    adiar(comando) {
      const { promise, resolve } = Promise.withResolvers<void>();
      adiadas.set(comando, promise);
      return resolve;
    },
    falharDepoisDaCadeira: () => void (cadeiraSemAula = true),
    avancar,
    acabar,
    mudarPorFora() {
      const c = daRaiz()[0];
      c.aulas = [aula(c.nome, c.aulas.length + 1, "Chegou da nuvem", 0), ...c.aulas];
      emitir("pasta-mudou", null);
    },
    reparar() {
      estragada = semPasta = false;
      falhasDeSempre.clear();
    },
    tirarPasta(calada = false) {
      semPasta = true;
      if (!calada) emitir("pasta-mudou", null);
    },
    instalarClaude(comSessao) {
      paradoAoVerificar = false;
      Object.assign(preparacao.claude, { instalado: true, sessao: comSessao, pronto: comSessao, erro: null });
      preparacao.completa = comSessao && preparacao.modelo.descarregado;
    },
    notasDe: (tema) => notasDa(encontrar(tema)),
    mudarNotas,
    copias: (tema) => detalhes.get(encontrar(tema).pasta)?.copias ?? [],
    falharRegisto: (aviso) => void (semRegisto = aviso),
    editadoEm: (tema) => detalhes.get(encontrar(tema).pasta)?.editadoEm ?? null,
    tirarAula(tema) {
      const c = daRaiz().find((x) => x.aulas.some((a) => a.tema === tema))!;
      c.aulas = c.aulas.filter((a) => a.tema !== tema);
      emitir("pasta-mudou", null);
    },
    gerarPorFora(tema) {
      jobs = [job(encontrar(tema), "aCorrer", { soApontamentos: true, etapas: etapas(saltadas, saltadas, { fase: "emCurso" }) })];
      emitir("fila", null);
    },
    perguntasDe: (tema) => doEstudo.de(encontrar(tema)).perguntas,
    porPerguntas: (tema, perguntas) => doEstudo.porPerguntas(encontrar(tema), perguntas),
    avancarEstudo: doEstudo.avancar,
    acabarEstudo: doEstudo.acabar,
    falharEstudo: doEstudo.falhar,
    proximosJuntados: doEstudo.proximosJuntados,
    largar: (nomes) => largar(nomes.map((name) => ({ name, lastModified: agora.getTime() }))),
    async demonstrar(loja) {
      if (CASOS_DOS_AJUSTES.includes(caso)) return ajustes.demonstrar(loja, encontrar("Derivadas"));
      const comAula = ["apontamentos", "editar", "mudou-por-fora", "conflito", "nao-grava", "a-escrever", "html-mau", "html-no-texto", "por-registar"];
      const comPainel = ["conversa", "a-responder", "pergunta-falhada", "resposta-por-guardar", "estudo-sem-sessao", "exercicios"];
      if (caso === "estudo-sem-sessao") loja.fecharFolha();
      if (comPainel.includes(caso)) {
        loja.estudo.escolherSeparador(caso === "exercicios" ? "exercicios" : "perguntas");
        loja.estudo.abrir();
      }
      if (caso === "materiais") {
        loja.abrirAula(encontrar("Derivadas").chave);
        loja.escolherSeparador("materiais");
      }
      if (![...comAula, ...comPainel].includes(caso)) return;
      const a = encontrar("Derivadas");
      loja.abrirAula(a.chave);
      if (caso === "mudou-por-fora") {
        let n = 0;
        setInterval(() => mudarNotas("Derivadas", DERIVADAS.replace("## Definição", `## Juntado no Mac\n\n${"Uma frase escrita noutro computador. ".repeat(++n * 3)}\n\n## Definição`)), 6000);
      }
      if (!["editar", "conflito", "nao-grava", "por-registar"].includes(caso)) return;
      while (loja.e.desenhada !== a.chave) await new Promise((r) => setTimeout(r, 50));
      await loja.comecarEdicao();
      if (caso === "conflito") mudarNotas("Derivadas", `${DERIVADAS}\n- Escrito no Mac ao mesmo tempo.\n`);
      if (caso === "por-registar") semRegisto = "O texto ficou guardado, mas não o registo de que o mudaste à mão, em aula.json: não se conseguiu gravar o ficheiro: está em uso.";
      if (caso === "nao-grava") falhasDeSempre.set("guardarApontamentos", { codigo: "disco", mensagem: "Não foi possível guardar os apontamentos: não se conseguiu gravar o ficheiro: o disco está cheio." });
    },
    pedirFecho: (motivo) => emitir("fecho-pedido", motivo),
    motivoParaNaoFechar: (motivo) => void (motivoDeFecho = motivo),
    fechou: () => fechou,

    ouvir(evento, f) {
      if (aOuvir++ === 0) arrastos.forEach((a) => document.addEventListener(a, aArrastar));
      const deste = ouvintes.get(evento) ?? new Set();
      ouvintes.set(evento, deste.add(f as never));
      return Promise.resolve(() => {
        deste.delete(f as never);
        if (--aOuvir === 0) arrastos.forEach((a) => document.removeEventListener(a, aArrastar));
      });
    },
    arranque: () => pedido("arranque", undefined, () => ({ versao: "0.1.0", cores: opcoes.cores ?? null, pastaDasAulas: RAIZ, avisos: avisosDoRecap, atualizacoes: caso.startsWith("atualizacao") })),
    cursos: () =>
      pedido("cursos", undefined, () => {
        if (estragada) throw { codigo: "disco", mensagem: "Não foi possível ler a pasta das aulas: não se consegue ler o ficheiro: o acesso foi negado." };
        return cursos;
      }),
    cadeiras: (curso) => pedido("cadeiras", curso, () => ({ curso, cadeiras: porCurso.get(curso) ?? [], ...ajustes.organizacao(), preferenciasPorLer })),
    atualizar: () => pedido("atualizar", undefined, () => undefined),
    aula: (pasta) =>
      pedido("aula", pasta, (): AulaAberta => {
        const a = existe(pasta);
        const d = detalhes.get(pasta) ?? {};
        return {
          pasta, video: d.video ?? null, transcricaoPorLer: d.porLer ?? null,
          apontamentos: a.temApontamentos ? { texto: notasDa(a), versao: versaoDe(notasDa(a)), editadoEm: detalhes.get(a.pasta)?.editadoEm ?? null } : null, apontamentosPorLer: null, imagens: "/tests/dados/aula/",
          transcricao: a.temTranscricao && !d.porLer ? { idioma: "pt", modelo: "ggml-large-v3-turbo-q5_0.bin", duracao: 5520, segmentos } : null,
          gerar: d.gerar ?? { pode: true, aviso: null }, ultimaGeracao: a.temApontamentos ? "subscrição · 12 400 + 6100 tokens" : null,
          geradaEm: a.temApontamentos ? a.criadaEm : null, edicoesManuais: d.edicoesManuais ?? false,
        };
      }),
    marcarRevista: (pasta, revista) => pedido("marcarRevista", { pasta, revista }, () => void (existe(pasta).revista = revista)),
    guardarApontamentos: (p) => pedido("guardarApontamentos", p, () => guardar(p)),
    aEditar: (sim) => pedido("aEditar", sim, () => undefined),
    abrirLigacao: (url) =>
      pedido("abrirLigacao", url, () => {
        if (opcoes.vivo) window.open(url, "_blank", "noopener");
      }),
    mostrarPasta: (pasta) => pedido("mostrarPasta", pasta, () => undefined),
    procurar: (curso, termo) =>
      pedido("procurar", termo, () => {
        const dobrar = (t: string) => t.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
        const palavras = dobrar(termo).split(/\s+/).filter(Boolean);
        const tem = (t: string) => palavras.every((p) => dobrar(t).includes(p));
        const lista: Resultado[] = [];
        for (const a of (porCurso.get(curso) ?? []).flatMap((c) => c.aulas).sort((x, y) => y.data.localeCompare(x.data))) {
          const daqui = (r: Pick<Resultado, "origem" | "trecho" | "inicio">) => lista.push({ pasta: a.pasta, chave: a.chave, titulo: a.titulo, cadeira: a.cadeira, ...r });
          if (tem(a.titulo)) daqui({ origem: "titulo", trecho: a.titulo, inicio: null });
          if (a.temApontamentos) {
            const limpa = (l: string) => l.replace(/^[#>\-*+ \t]+/, "").replace(/\*\*|[${}_\\]/g, "");
            notasDa(a).split("\n").filter(tem).slice(0, 3).forEach((l) => daqui({ origem: "apontamentos", trecho: limpa(l), inicio: null }));
          }
          // Só algumas aulas têm a fala, para não serem todas iguais.
          if (a.temTranscricao && a.numero === 4) segmentos.filter((s) => tem(s.texto)).slice(0, 3).forEach((s) => daqui({ origem: "transcricao", trecho: s.texto, inicio: s.inicio }));
        }
        return lista;
      }),
    criarAula: (p) => pedido("criarAula", p, () => criar(p, null).pasta),
    escolherVideos: () => pedido("escolherVideos", undefined, () => oferecer([{ name: `${ha(1).slice(0, 10)} gravação da aula.mp4`, lastModified: new Date(ha(1)).getTime() }])),
    importarVideo: (p: PedidoImportar) =>
      pedido("importarVideo", p, () => {
        const a = criar(p, "gravação.mp4");
        juntar(a, { gerarApontamentos: p.gerar, curso: p.curso });
        return { pasta: a.pasta, chave: a.chave, cadeira: p.cadeira };
      }),
    localizarVideo: (pasta) =>
      pedido("localizarVideo", pasta, () => {
        const d = detalhes.get(pasta);
        if (d?.video) d.video = video("aula (mudada de sítio).mp4");
        const falhado = jobs.find((j) => j.pasta === pasta && j.estado === "falhou");
        if (falhado) mudar(falhado.id, { estado: "emEspera", erro: null, etapas: etapas({}, {}, {}) });
        return true;
      }),
    gerarApontamentos: (pasta) => pedido("gerarApontamentos", pasta, () => juntar(existe(pasta), { soApontamentos: true, gerarApontamentos: true })),
    transcrever: (pasta, gerar) => pedido("transcrever", { pasta, gerar }, () => juntar(existe(pasta), { gerarApontamentos: gerar })),
    filaEstado: (pasta) => pedido("filaEstado", pasta, () => ({ jobs: jobs.map((j) => (pasta !== null && j.chave === chaveDe(pasta) ? j : { ...j, texto: "" })), pausa, avisos: avisosDaFila })),
    filaCancelar: (id) => pedido("filaCancelar", id, () => mudar(id, { estado: "cancelado", texto: "", etapas: etapas({}, {}, {}) })),
    filaRepetir: (id) =>
      pedido("filaRepetir", id, () => {
        pausa = null;
        mudar(id, { estado: "emEspera", erro: null, porGuardar: false, avisos: [], etapas: etapas({}, {}, {}) });
      }),
    filaRemover: (id) =>
      pedido("filaRemover", id, () => {
        jobs = jobs.filter((j) => j.id !== id);
        emitir("fila", null);
      }),
    filaRetomar: () =>
      pedido("filaRetomar", undefined, () => {
        pausa = null;
        jobs = jobs.map((j) => (j.estado === "pausado" ? { ...j, estado: "emEspera" } : j));
        emitir("fila", null);
      }),
    filaEsquecerAvisos: () =>
      pedido("filaEsquecerAvisos", undefined, () => {
        avisosDaFila = [];
        emitir("fila", null);
      }),
    estudo: (pasta) => pedido("estudo", pasta, () => doEstudo.ler(existe(pasta))),
    estudoPedidos: (pasta) => pedido("estudoPedidos", pasta, () => (daAula(pasta) ? doEstudo.de(existe(pasta)).pedidos : [])),
    perguntar: (p) => pedido("perguntar", p, () => doEstudo.perguntar(existe(p.aula), p)),
    gerarExercicios: (pasta) => pedido("gerarExercicios", pasta, () => doEstudo.gerarExercicios(existe(pasta))),
    cancelarEstudo: (pasta, tipo) => pedido("cancelarEstudo", { pasta, tipo }, () => doEstudo.cancelar(existe(pasta), tipo)),
    repetirEstudo: (pasta, tipo) => pedido("repetirEstudo", { pasta, tipo }, () => doEstudo.repetir(existe(pasta), tipo)),
    esquecerEstudo: (pasta, tipo) => pedido("esquecerEstudo", { pasta, tipo }, () => doEstudo.esquecer(existe(pasta), tipo)),
    apagarPergunta: (pasta, id) => pedido("apagarPergunta", { pasta, id }, () => doEstudo.apagar(existe(pasta), id)),
    juntarMateriais: (pasta) => pedido("juntarMateriais", pasta, () => doEstudo.juntar(existe(pasta))),
    juntarLargados: (pasta, id) => pedido("juntarLargados", { pasta, id }, () => doEstudo.juntarLargados(existe(pasta), id)),
    abrirMaterial: (pasta, id) => pedido("abrirMaterial", { pasta, id }, () => undefined),
    removerMaterial: (pasta, id) => pedido("removerMaterial", { pasta, id }, () => doEstudo.remover(existe(pasta), id)),
    preparacao: (verificar) =>
      pedido("preparacao", verificar, () => {
        const c = preparacao.claude;
        if (verificar && c.instalado) {
          c.versao = paradoAoVerificar ? null : "2.1.40 (Claude Code)";
          c.erro = paradoAoVerificar ? "O Claude Code está em C:\\Users\\Ana\\.local\\bin\\claude.exe mas não respondeu. Volta a instalá-lo." : null;
          c.pronto = c.sessao && !c.erro;
          preparacao.completa = c.pronto && preparacao.modelo.descarregado;
        }
        return preparacao;
      }),
    modeloDescarregar: () =>
      pedido("modeloDescarregar", undefined, () => {
        Object.assign(preparacao.modelo, { progresso: preparacao.modelo.jaTransferidos / preparacao.modelo.bytes, erro: null });
        emitir("modelo", null);
      }),
    modeloCancelar: () =>
      pedido("modeloCancelar", undefined, () => {
        preparacao.modelo.progresso = null;
        ajustes.cancelar();
        emitir("modelo", null);
      }),
    fechoVisto: () => pedido("fechoVisto", undefined, () => undefined),
    fechar: (sim, aceites) =>
      pedido("fechar", sim, () => {
        if (!sim) return null;
        if (motivoDeFecho?.split("+").some((m) => !aceites.includes(m))) return motivoDeFecho;
        fechou = true;
        return null;
      }),
  };
}
