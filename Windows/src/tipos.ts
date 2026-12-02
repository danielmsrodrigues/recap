// O que vem do Rust (`src-tauri/src/dto.rs`), campo por campo.

/**
 * Uma pasta tem duas formas, e o compilador não deixa usar uma no lugar da outra: o `Caminho` é o que se manda ao Recap; a
 * `Chave` é a que se compara e identifica a aula ou a cadeira na página. Só o Recap (e o simulado) as faz.
 */
export type Caminho = string & { readonly __tipo: "caminho" };
export type Chave = string & { readonly __tipo: "chave" };

export interface ErroUi {
  codigo: string;
  mensagem: string;
}

export interface Arranque {
  versao: string;
  cores: { claro: string; escuro: string } | null;
  pastaDasAulas: string;
  avisos: string[];
  /** Este Recap sabe procurar versões novas. */
  atualizacoes: boolean;
}

export interface Curso {
  /** "" para o da raiz. */
  id: string;
  nome: string;
  concluido: boolean;
  porLer: string | null;
}

export interface Semestre {
  ano: number;
  numero: number;
  nome: string;
}

export interface Cadeiras {
  curso: string;
  cadeiras: Cadeira[];
  organizacao: string;
  periodo: string;
  preferenciasPorLer: string | null;
}

export interface Cadeira {
  nome: string;
  pasta: Caminho;
  chave: Chave;
  idioma: string;
  cor: number | null;
  semestre: Semestre;
  temGuia: boolean;
  porLer: string | null;
  /** Da mais recente para a mais antiga. */
  aulas: Aula[];
  aulasPorLer: AulaPorLer[];
  proximoTitulo: string;
}

export interface AulaPorLer {
  pasta: Caminho;
  nome: string;
  erro: string;
}

export interface Aula {
  /** O caminho da pasta, para os pedidos. */
  pasta: Caminho;
  /** O mesmo caminho na forma em que se compara: duas chaves iguais são a mesma pasta. Os caminhos nunca se comparam. */
  chave: Chave;
  cadeira: string;
  titulo: string;
  tema: string;
  numero: number;
  data: string;
  criadaEm: string;
  duracao: number | null;
  revista: boolean;
  temTranscricao: boolean;
  temApontamentos: boolean;
  temPdfs: boolean;
}

export interface AulaAberta {
  pasta: Caminho;
  video: { nome: string; caminho: string; existe: boolean } | null;
  transcricao: Transcricao | null;
  transcricaoPorLer: string | null;
  apontamentos: Apontamentos | null;
  apontamentosPorLer: string | null;
  /** O início do endereço das imagens da aula, para `Notas.mostrar`. */
  imagens: string;
  gerar: { pode: boolean; aviso: string | null };
  ultimaGeracao: string | null;
  geradaEm: string | null;
  edicoesManuais: boolean;
}

export interface Apontamentos {
  texto: string;
  /** Devolve-se ao gravar: diz se o ficheiro mudou entretanto. */
  versao: string;
  /** Quando se editaram à mão pela última vez, para o repor se se descartar uma edição. */
  editadoEm: string | null;
}

export interface PedidoGuardar {
  aula: Caminho;
  texto: string;
  versao: string | null;
  /** `texto` é o original, e a data da última edição volta a ser `editadoEm`. */
  repor: boolean;
  editadoEm: string | null;
  /** Guardar antes, ao lado, o que está no ficheiro. */
  copiar: boolean;
}

export interface Guardados {
  versao: string;
  /** O ficheiro tinha mudado por fora: a outra versão está na pasta da aula, com este nome. */
  conflito: string | null;
  /** O que estava no ficheiro antes de se gravar ficou na pasta da aula, com este nome. */
  copia: string | null;
  /** O texto ficou guardado, mas houve algo que não. */
  aviso: string | null;
}

export interface Transcricao {
  idioma: string;
  modelo: string;
  duracao: number;
  segmentos: Segmento[];
}

export interface Segmento {
  inicio: number;
  fim: number;
  texto: string;
  aluno: boolean;
}

export interface Videos {
  videos: VideoOferecido[];
  ignorados: number;
  /** Os que não eram vídeos, largados na janela: com este `id` juntam-se à aula aberta. */
  materiais: string | null;
}

export interface VideoOferecido {
  id: string;
  nome: string;
  /** `aaaa-mm-dd`. */
  data: string;
}

export interface PedidoAula {
  curso: string;
  cadeira: string;
  nova: boolean;
  idioma: string | null;
  titulo: string;
  data: string;
}

export interface PedidoImportar extends PedidoAula {
  video: string;
  gerar: boolean;
}

export interface Importada {
  pasta: Caminho;
  chave: Chave;
  cadeira: string;
}

export interface Resultado {
  pasta: Caminho;
  chave: Chave;
  titulo: string;
  cadeira: string;
  origem: "titulo" | "apontamentos" | "transcricao";
  trecho: string;
  inicio: number | null;
}

export interface EstadoFila {
  jobs: Job[];
  pausa: string | null;
  avisos: string[];
}

export type EstadoJob = "emEspera" | "aCorrer" | "pausado" | "concluido" | "cancelado" | "falhou";
export type Fase = "pendente" | "emCurso" | "concluida" | "saltada" | "falhou";

export interface Job {
  id: string;
  pasta: Caminho;
  /** A da aula (ver `Aula.chave`). */
  chave: Chave;
  /** O curso da aula; `null` se já não está na pasta das aulas. */
  curso: string | null;
  titulo: string;
  estado: EstadoJob;
  erro: string | null;
  avisos: string[];
  etapas: Etapa[];
  texto: string;
  gerarApontamentos: boolean;
  soApontamentos: boolean;
  /** Há trabalho feito que o disco não deixou gravar: fechá-lo perde-o. */
  porGuardar: boolean;
}

export interface Etapa {
  etapa: "audio" | "transcricao" | "apontamentos";
  nome: string;
  fase: Fase;
  progresso: number | null;
  detalhe: string | null;
}

export interface Preparacao {
  claude: { pelaApi: boolean; instalado: boolean; sessao: boolean; versao: string | null; erro: string | null; pronto: boolean };
  modelo: {
    nome: string;
    bytes: number;
    descarregado: boolean;
    progresso: number | null;
    jaTransferidos: number;
    pelaFila: boolean;
    erro: string | null;
    sugerido: boolean;
  };
  completa: boolean;
}

/** O que há na pasta de uma aula para o painel Estudo e para os materiais. */
export interface Estudo {
  perguntas: Pergunta[];
  /** Há perguntas, mas não se leem. */
  perguntasPorLer: string | null;
  exercicios: string | null;
  exerciciosPorLer: string | null;
  materiais: Material[];
  materiaisPorLer: string | null;
}

export interface Pergunta {
  id: string;
  pergunta: string;
  resposta: string;
  citacao: Citacao | null;
  /** Os nomes dos ficheiros que se lhe juntaram no Mac. */
  anexos: string[];
}

export interface Citacao {
  /** Nos apontamentos em Markdown; na transcrição tal como foi dito. */
  texto: string;
  origem: string;
  /** Segundos (só na transcrição). */
  inicio: number | null;
}

export interface Material {
  id: string;
  nome: string;
  bytes: number;
  /** "pdf", "imagem", "folha", "documento", "apresentacao", "texto" ou "outro". */
  tipo: string;
}

export interface PedidoPergunta {
  aula: Caminho;
  pergunta: string;
  citacao: Citacao | null;
}

export type TipoDePedido = "pergunta" | "exercicios";

/** Um pedido ao Claude que corre, falhou ou está por guardar. */
export interface PedidoEstudo {
  tipo: TipoDePedido;
  estado: "aCorrer" | "porGuardar" | "falhou";
  pergunta: string | null;
  citacao: Citacao | null;
  /** O que já chegou. */
  texto: string;
  erro: string | null;
}

export interface Juntados {
  pdfs: number;
  outros: number;
  total: number;
  /** Porque é que se parou; o que entrou antes fica. */
  erro: string | null;
}

/** "aEditar": só falta a página gravar os apontamentos que se estão a editar. */
type DaFila = "aProcessar" | "porGuardar";
type DoEstudo = "aEstudar" | "respostaPorGuardar";
export type MotivoFecho = DaFila | DoEstudo | `${DaFila}+${DoEstudo}` | "aEditar";
