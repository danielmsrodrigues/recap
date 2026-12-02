//! Os textos do pedido dos apontamentos, copiados de `NotesGenerator.swift` (`conteudo` e `materiais`) letra por
//! letra. Cada constante é a lista dos bocados fixos à volta das interpolações do Swift (`\(...)`): tem sempre um
//! bocado a mais do que valores a pôr entre eles (ver `montar`). `tests/pedido.rs` lê o Swift e falha, dizendo
//! qual, se algum destes textos mudar: nesse caso, muda-se aqui também.

/// Escreve os apontamentos desta aula (`conteudo`).
pub const BASE: &[&str] = &[
    "Escreve os apontamentos desta aula seguindo as instruções.",
];

/// A ficha da cadeira, no pedido (`conteudo`).
pub const FICHA_NO_PEDIDO: &[&str] = &[
    concat!(
        "\n",
        "\n",
        "A ficha da cadeira serve para situares esta aula no programa (o tema, a ordem, os nomes oficiais). Em \"Sobre a cadeira\" escreve só o que foi dito nesta aula, mesmo que a ficha já o tenha, e nada copiado da ficha.",
    ),
];

/// Marca de um slide de PDF (`conteudo`).
pub const MARCA_PDF: &[&str] = &[
    "`![Slide N — <título curto>](slide:P/N)` para a página N do PDF P (a primeira página de cada PDF é 1)",
];

/// Marca de uma captura (`conteudo`).
pub const MARCA_CAPTURA: &[&str] = &[
    "`![Slide N — <título curto>](slide:N)` para a ",
    " N da lista acima",
];

/// `conteudo`: a captura chama-se "imagem" quando não há PDFs.
pub const PALAVRA_IMAGEM: &[&str] = &[
    "imagem",
];

/// `conteudo`: a captura chama-se "captura" quando há PDFs.
pub const PALAVRA_CAPTURA_MARCA: &[&str] = &[
    "captura",
];

/// Slides dentro dos apontamentos (`conteudo`).
pub const SLIDES_INTRO: &[&str] = &[
    concat!(
        "\n",
        "\n",
        "Slides dentro dos apontamentos:\n",
        "- Para mostrar um slide, escreve numa linha própria ",
    ),
    ".",
];

/// `conteudo`: separador das marcas.
pub const SEPARADOR_MARCAS: &[&str] = &[
    ", ou ",
];

/// Com PDFs e capturas (`conteudo`).
pub const SLIDES_PREFERE_PDF: &[&str] = &[
    concat!(
        "\n",
        "- Prefere sempre a página do PDF. Usa uma captura só para o que foi projetado e não está em nenhum PDF.",
    ),
];

/// Regras dos slides (`conteudo`).
pub const SLIDES_REGRAS: &[&str] = &[
    concat!(
        "\n",
        "- Põe cada slide dado na aula logo a seguir ao título ou ao parágrafo do tema a que pertence. Cada slide entra uma vez só.\n",
        "- Deixa de fora capas, separadores de tema, índices, slides só com logótipos ou imagens decorativas, slides repetidos e slides que não foram dados nesta aula.\n",
        "- A imagem não substitui o texto: a matéria do slide continua escrita nos apontamentos, para se estudar e pesquisar sem a imagem.",
    ),
];

/// As páginas dadas de cada PDF (`conteudo`).
pub const SLIDES_PAGINAS_PDF: &[&str] = &[
    concat!(
        "\n",
        "- Em \"Sobre a cadeira\", diz de cada PDF que páginas foram dadas nesta aula e quais ficaram de fora (por exemplo \"PDF 2 (Tema 3): páginas 4–18; 19–30 ainda por dar\"), ou que o PDF não corresponde a esta aula e foi ignorado.",
    ),
];

/// Outros materiais do professor, no fim do pedido (`conteudo`).
pub const MATERIAIS_NO_PEDIDO: &[&str] = &[
    concat!(
        "\n",
        "\n",
        "Outros materiais do professor:\n",
        "- Usa-os onde a aula falou deles: os números, os exemplos e os enunciados vêm de lá.\n",
        "- Quando uma tabela pequena ajudar a estudar (um exemplo resolvido, um quadro de valores), põe-na nos apontamentos em Markdown. Uma tabela grande não se copia inteira: resume-a, ou fica só com as linhas que a aula usou.\n",
        "- As apresentações vêm só em texto: não há imagem dos slides delas, por isso não uses marcas de slide para eles.",
    ),
];

/// Um bocado com princípio e fim (`conteudo`).
pub const NAO_PERCEBI_ATE: &[&str] = &[
    "de [",
    "] a [",
    "]",
];

/// Um bocado ainda aberto (`conteudo`).
pub const NAO_PERCEBI_DESDE: &[&str] = &[
    "a partir de [",
    "]",
];

/// Separador dos bocados (`conteudo`).
pub const NAO_PERCEBI_SEPARADOR: &[&str] = &[
    "; ",
];

/// O que o aluno não percebeu (`conteudo`).
pub const NAO_PERCEBI: &[&str] = &[
    concat!(
        "\n",
        "\n",
        "Durante a aula, o aluno marcou que não estava a perceber nestes bocados: ",
    ),
    concat!(
        ".\n",
        "- Muitas vezes já se tinha perdido antes de carregar no botão: para cada bocado, vê na transcrição que tema estava a ser explicado e volta ao início desse tema, mesmo que seja antes do bocado marcado.\n",
        "- No sítio dos apontamentos onde está esse tema, põe uma caixa própria: `> 🤔 **Não percebeste aqui [mm:ss]:** ...`, com o minuto do início do bocado.\n",
        "- Na caixa, explica outra vez esse tema todo, do princípio ao fim do bocado: mais devagar, por outras palavras e passo a passo, com um exemplo simples e concreto. Se o professor saltou passos, mostra-os.\n",
        "- Escreve a caixa na mesma língua dos apontamentos. Não repitas a explicação que já está no texto; a caixa acrescenta.",
    ),
];

/// Cabeçalho da aula (`materiais`).
pub const CABECALHO: &[&str] = &[
    "Cadeira: ",
    concat!(
        "\n",
        "Aula: ",
    ),
    concat!(
        "\n",
        "Data: ",
    ),
    concat!(
        "\n",
        "Duração: ",
    ),
    "",
];

/// Glossário da cadeira (`materiais`).
pub const GLOSSARIO: &[&str] = &[
    concat!(
        "\n",
        "\n",
        "Glossário da cadeira (termos que costumam aparecer; usa-os para corrigir a transcrição):\n",
    ),
    "",
];

/// A ficha da cadeira (`materiais`).
pub const FICHA: &[&str] = &[
    concat!(
        "Ficha da cadeira até agora (programa, avaliação, datas e avisos, do programa oficial e das aulas anteriores):\n",
        "\n",
        "<ficha>\n",
    ),
    concat!(
        "\n",
        "</ficha>",
    ),
];

/// `materiais`: um PDF.
pub const UM_PDF: &[&str] = &[
    "1 PDF",
];

/// `materiais`: vários PDFs.
pub const VARIOS_PDFS: &[&str] = &[
    "",
    " PDFs",
];

/// `materiais`: sem capturas.
pub const PELA_TRANSCRICAO: &[&str] = &[
    "pela transcrição",
];

/// `materiais`: com capturas.
pub const PELA_TRANSCRICAO_E_CAPTURAS: &[&str] = &[
    "pela transcrição e pelas capturas do ecrã",
];

/// Os PDFs do professor (`materiais`).
pub const PDFS_INTRO: &[&str] = &[
    "Slides publicados pelo professor (",
    concat!(
        "). Usa-os como fonte principal para a notação, as fórmulas, os valores e a ordem dos temas; a transcrição diz o que foi explicado sobre eles.\n",
        "Cada PDF pode ter sido dado só em parte nesta aula, ou nada (pode trazer slides de outras aulas). Antes de escrever, identifica ",
    ),
    " que páginas de cada PDF o professor deu nesta aula, e usa só essas: as outras não entram, nem como matéria nem como imagem. Um PDF sem nenhuma página dada nesta aula fica de fora por completo.",
];

/// O nome de um PDF (`materiais`).
pub const NOME_DO_PDF: &[&str] = &[
    " \"",
    "\"",
];

/// A linha antes de cada PDF (`materiais`).
pub const PDF_LINHA: &[&str] = &[
    "PDF ",
    "",
    "",
    ":",
];

/// As páginas de um PDF (`materiais`).
pub const PAGINAS_DO_PDF: &[&str] = &[
    " (",
    " páginas)",
];

/// Os outros materiais (`materiais`).
pub const MATERIAIS_INTRO: &[&str] = &[
    "Outros materiais do professor para esta aula (folhas de cálculo, documentos, apresentações, imagens). São fonte, como os slides: dados, valores, exemplos e enunciados. As folhas de cálculo vêm em CSV, uma secção por folha; as apresentações, em texto, um slide de cada vez.",
];

/// Slides sem PDFs (`materiais`).
pub const SLIDES_PROJETADOS: &[&str] = &[
    "Slides projetados na aula (",
    "), cada um precedido do momento em que apareceu:",
];

/// Capturas com PDFs (`materiais`).
pub const CAPTURAS_DO_ECRA: &[&str] = &[
    "Capturas do ecrã durante a aula (",
    "), cada uma precedida do momento em que apareceu. Mostram que páginas dos PDFs foram projetadas e quando:",
];

/// A legenda de cada captura (`materiais`).
pub const LEGENDA: &[&str] = &[
    "[",
    "] ",
    " ",
    "",
];

/// `materiais`: legenda sem PDFs.
pub const PALAVRA_SLIDE: &[&str] = &[
    "Slide",
];

/// `materiais`: legenda com PDFs.
pub const PALAVRA_CAPTURA: &[&str] = &[
    "Captura",
];

/// `materiais`: a captura volta a aparecer.
pub const REAPARICOES_INICIO: &[&str] = &[
    " (volta a aparecer em ",
];

/// `materiais`: um momento em que volta.
pub const REAPARICAO: &[&str] = &[
    "[",
    "]",
];

/// `materiais`: separador dos momentos.
pub const REAPARICOES_SEPARADOR: &[&str] = &[
    ", ",
];

/// `materiais`: fim da lista.
pub const REAPARICOES_FIM: &[&str] = &[
    ")",
];

/// Transcrição com identificação de voz (`materiais`).
pub const VOZES_COM: &[&str] = &[
    "A identificação de voz marcou com (aluno) as linhas ditas por alunos; as restantes são do professor. Pode falhar.",
];

/// Transcrição sem identificação de voz (`materiais`).
pub const VOZES_SEM: &[&str] = &[
    "Esta transcrição não tem identificação de voz: deduz pelo contexto quem fala.",
];

/// A transcrição (`materiais`).
pub const TRANSCRICAO: &[&str] = &[
    "Transcrição automática da aula (",
    "), um segmento por linha com o seu timestamp. ",
    concat!(
        "\n",
        "\n",
        "<transcricao>\n",
    ),
    concat!(
        "\n",
        "</transcricao>",
    ),
];
