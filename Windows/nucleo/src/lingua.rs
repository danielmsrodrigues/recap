//! A língua em que o Claude escreve os apontamentos, as respostas e os exercícios (`LinguaApontamentos.swift`), e os
//! títulos e rótulos fixos que os prompts pedem em português (`RotulosApontamentos`). A interface da app continua
//! em português. Os textos são os do Mac, letra por letra (`tests/prompts.rs` compara-os com os Swift).

use crate::texto::montar;
use crate::transcricao::IdiomaAula;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LinguaApontamentos {
    #[default]
    PtPT,
    PtBR,
    Es,
    En,
}

impl LinguaApontamentos {
    pub const TODAS: [LinguaApontamentos; 4] =
        [LinguaApontamentos::PtPT, LinguaApontamentos::PtBR, LinguaApontamentos::Es, LinguaApontamentos::En];

    /// O `rawValue` do Swift, que é o que se guarda nas definições.
    pub fn texto(self) -> &'static str {
        match self {
            LinguaApontamentos::PtPT => "pt-PT",
            LinguaApontamentos::PtBR => "pt-BR",
            LinguaApontamentos::Es => "es",
            LinguaApontamentos::En => "en",
        }
    }

    pub fn de_texto(texto: &str) -> Option<LinguaApontamentos> {
        Self::TODAS.into_iter().find(|l| l.texto() == texto)
    }

    pub fn nome(self) -> &'static str {
        match self {
            LinguaApontamentos::PtPT => "Português de Portugal",
            LinguaApontamentos::PtBR => "Português do Brasil",
            LinguaApontamentos::Es => "Espanhol",
            LinguaApontamentos::En => "Inglês",
        }
    }

    /// Como aparece a meio de uma frase dos prompts.
    pub fn nome_no_prompt(self) -> &'static str {
        match self {
            LinguaApontamentos::PtPT => "português europeu (PT-PT)",
            LinguaApontamentos::PtBR => "português do Brasil (PT-BR)",
            LinguaApontamentos::Es => "espanhol de Espanha",
            LinguaApontamentos::En => "inglês",
        }
    }

    /// O código da língua, para a comparar com a das aulas.
    pub fn codigo(self) -> &'static str {
        match self {
            LinguaApontamentos::PtPT | LinguaApontamentos::PtBR => "pt",
            LinguaApontamentos::Es => "es",
            LinguaApontamentos::En => "en",
        }
    }

    /// O nome de uma língua escrito nesta língua (`Locale.localizedString(forLanguageCode:)` do Mac, para as seis
    /// línguas das aulas), em minúsculas como o CLDR as dá em português e espanhol.
    fn nome_de(self, codigo: &str) -> String {
        let (es, pt, en, fr, it, de) = match self {
            LinguaApontamentos::PtPT | LinguaApontamentos::PtBR => {
                ("espanhol", "português", "inglês", "francês", "italiano", "alemão")
            }
            LinguaApontamentos::Es => ("español", "portugués", "inglés", "francés", "italiano", "alemán"),
            LinguaApontamentos::En => ("Spanish", "Portuguese", "English", "French", "Italian", "German"),
        };
        match codigo {
            "es" => es,
            "pt" => pt,
            "en" => en,
            "fr" => fr,
            "it" => it,
            _ => de,
        }
        .to_string()
    }

    /// As regras de língua para os prompts (`{{regras_lingua}}`), em tópicos. Em PT-PT, as de sempre.
    pub fn regras(self) -> String {
        let fixas: &[&str] = match self {
            LinguaApontamentos::PtPT => REGRAS_PTPT,
            LinguaApontamentos::PtBR => REGRAS_PTBR,
            LinguaApontamentos::Es => REGRAS_ES,
            LinguaApontamentos::En => REGRAS_EN,
        };
        let mut regras: Vec<String> = fixas.iter().map(|r| r.to_string()).collect();
        if let Some(rotulos) = Rotulos::instrucao(self) {
            regras.push(rotulos);
        }
        regras.iter().map(|r| format!("- {r}")).collect::<Vec<_>>().join("\n")
    }

    /// A secção do glossário (`{{seccao_glossario}}`): de tradução quando a aula é noutra língua; na mesma língua
    /// dos apontamentos, só os termos com o significado.
    pub fn seccao_glossario(self, aulas: IdiomaAula) -> String {
        let r = |pt: &str| Rotulos::rotulo(pt, self);
        if aulas.codigo() == self.codigo() {
            return montar(GLOSSARIO_IGUAL, &[&r("Glossário"), &r("Termo"), &r("Significado"), LOGISTICA]);
        }
        let de = self.nome_de(aulas.codigo());
        let para = self.nome_de(self.codigo());
        let mut letras = para.chars();
        let para_maiuscula: String = letras.next().map(|c| c.to_uppercase().collect::<String>() + letras.as_str()).unwrap_or_default();
        montar(GLOSSARIO_TRADUCAO, &[&r("Glossário"), &de, &para, &r("Original"), &para_maiuscula, &r("Nota"), LOGISTICA])
    }
}

/// `logistica` de `seccaoGlossario`.
pub const LOGISTICA: &str = r#"(não os da logística, como "época de exames")"#;

/// `seccaoGlossario`, na língua das aulas igual à dos apontamentos: os bocados fixos à volta das interpolações.
pub const GLOSSARIO_IGUAL: &[&str] = &[
    "## ",
    "\n| ",
    " | ",
    " |\n|---|---|\nOs termos técnicos da matéria que apareceram na aula, cada um com uma definição curta ",
    ".",
];

/// `seccaoGlossario`, quando a aula é noutra língua: uma tabela de tradução.
pub const GLOSSARIO_TRADUCAO: &[&str] = &[
    "## ",
    " (",
    " → ",
    ")\n| ",
    " | ",
    " | ",
    " |\n|---|---|---|\nOs termos técnicos da matéria que apareceram na aula ",
    ".",
];

/// `RotulosApontamentos.instrucao`: um par «português» → «tradução», o separador entre pares e o texto à volta.
pub const INSTRUCAO_PAR: &[&str] = &["\"", "\" → \"", "\""];
pub const INSTRUCAO_SEPARADOR: &[&str] = &[", "];
pub const INSTRUCAO_INICIO: &[&str] = &["Os títulos e os rótulos que estas instruções indicam em português escrevem-se assim: ", ". "];
pub const INSTRUCAO_FIM: &[&str] =
    &["Os outros (Teorema, Propriedade, Fácil/Médio/Difícil, as secções da ficha…) traduzem-se da mesma maneira."];

pub const REGRAS_PTPT: &[&str] = &[
    r#"Escreve tudo em português europeu (PT-PT), nunca em português do Brasil: "ficheiro" (não "arquivo"), "ecrã" (não "tela"), "utilizador" (não "usuário"), "equipa" (não "time"), "registo", "facto", "secção", "objeto", "ótimo", "contacto", "controlo", "guardar"."#,
    r#"Usa a terminologia portuguesa: "valor próprio" e "vetor próprio" (não "autovalor"/"autovetor"), "derivada parcial", "descida do gradiente", "variável aleatória", "valor esperado", "desvio padrão", "função de custo", "receitas" (não "ingressos"), "análise SWOT"."#,
    r#"Mantém em inglês os termos que se usam assim em português ("overfitting", "batch", "dataset", "learning rate"), com a tradução entre parênteses na primeira vez, se ajudar."#,
];
pub const REGRAS_PTBR: &[&str] = &[
    r#"Escreve tudo em português do Brasil (PT-BR): "arquivo", "tela", "usuário", "equipe", "registro", "fato", "seção", "objeto", "contato", "controle", "salvar"."#,
    r#"Usa a terminologia brasileira: "autovalor" e "autovetor", "derivada parcial", "gradiente descendente", "variável aleatória", "valor esperado", "desvio padrão", "função de custo", "receitas", "análise SWOT"."#,
    r#"Mantém em inglês os termos que se usam assim em português ("overfitting", "batch", "dataset", "learning rate"), com a tradução entre parênteses na primeira vez, se ajudar."#,
];
pub const REGRAS_ES: &[&str] = &[
    r"Escreve tudo em espanhol de Espanha, embora estas instruções estejam em português.",
    r#"Usa a terminologia espanhola: "autovalor", "derivada parcial", "descenso del gradiente", "variable aleatoria", "esperanza", "desviación típica", "ingresos"."#,
    r#"Mantém em inglês os termos que se usam assim em espanhol ("overfitting", "batch", "dataset", "learning rate")."#,
];
pub const REGRAS_EN: &[&str] = &[
    r"Escreve tudo em inglês, embora estas instruções estejam em português.",
    r#"Usa a terminologia inglesa padrão: "eigenvalue", "partial derivative", "gradient descent", "random variable", "expected value", "standard deviation", "revenue"."#,
];
pub const TABELA: &[(&str, Option<&str>, &str, &str)] = &[
    ("Resumo", None, "Resumen", "Summary"),
    ("Sobre a cadeira", Some("Sobre a disciplina"), "Sobre la asignatura", "About the course"),
    ("Glossário", None, "Glosario", "Glossary"),
    ("Original", None, "Original", "Original"),
    ("Termo", None, "Término", "Term"),
    ("Significado", None, "Significado", "Meaning"),
    ("Nota", None, "Nota", "Note"),
    ("Dúvidas / pontos ambíguos", None, "Dudas / puntos ambiguos", "Open questions"),
    ("Perguntas de revisão", None, "Preguntas de repaso", "Review questions"),
    ("Resposta", None, "Respuesta", "Answer"),
    ("Em palavras simples", None, "En palabras sencillas", "In simple terms"),
    ("Definição", None, "Definición", "Definition"),
    ("Exemplo", None, "Ejemplo", "Example"),
    ("Importante", None, "Importante", "Important"),
    ("Erro comum", None, "Error común", "Common mistake"),
    ("inferido", None, "inferido", "inferred"),
    ("por confirmar", None, "por confirmar", "to be confirmed"),
    ("Só mencionado", None, "Solo mencionado", "Only mentioned"),
    ("Guia", None, "Guía", "Study guide"),
    ("Para estudar", None, "Para estudiar", "To study"),
    ("Segundo a guia", None, "Según la guía", "According to the study guide"),
    ("Segundo o slide", None, "Según el slide", "According to slide"),
    ("Exercícios", None, "Ejercicios", "Exercises"),
    ("Exercício", None, "Ejercicio", "Exercise"),
    ("Matéria da aula", None, "Materia de la clase", "Covered in class"),
    ("Resolução", None, "Resolución", "Solution"),
    ("Resultado", None, "Resultado", "Result"),
    ("Aula", None, "Clase", "Lecture"),
];

/// Os títulos e rótulos fixos que os prompts pedem em português, nas outras línguas dos apontamentos. A app lê
/// alguns deles nos apontamentos ("Sobre a cadeira", "Resumo", "Resolução"), por isso a tradução pedida ao Claude é
/// sempre a desta tabela, e a leitura aceita-as todas (a mesma pasta pode misturar línguas).
pub struct Rotulos;

impl Rotulos {
    /// O rótulo `pt` (tal como está na tabela) na língua dos apontamentos.
    pub fn rotulo(pt: &str, lingua: LinguaApontamentos) -> String {
        let Some(&(_, br, es, en)) = TABELA.iter().find(|l| l.0 == pt) else {
            return pt.to_string();
        };
        match lingua {
            LinguaApontamentos::PtPT => pt.to_string(),
            LinguaApontamentos::PtBR => br.unwrap_or(pt).to_string(),
            LinguaApontamentos::Es => es.to_string(),
            LinguaApontamentos::En => en.to_string(),
        }
    }

    /// O rótulo em todas as línguas, para o reconhecer nos apontamentos.
    pub fn todas(pt: &str) -> Vec<String> {
        let mut vistas: Vec<String> = Vec::new();
        for l in LinguaApontamentos::TODAS {
            let r = Self::rotulo(pt, l);
            if !vistas.contains(&r) {
                vistas.push(r);
            }
        }
        vistas
    }

    /// Para o prompt: como se escrevem os rótulos pedidos em português. `None` em PT-PT (não há nada a traduzir).
    pub fn instrucao(lingua: LinguaApontamentos) -> Option<String> {
        let pares: Vec<(&str, String)> = TABELA
            .iter()
            .map(|l| (l.0, Self::rotulo(l.0, lingua)))
            .filter(|(pt, traduzido)| pt != traduzido)
            .collect();
        if pares.is_empty() {
            return None;
        }
        let lista = pares.iter().map(|(pt, t)| montar(INSTRUCAO_PAR, &[pt, t])).collect::<Vec<_>>().join(INSTRUCAO_SEPARADOR[0]);
        Some(format!("{}{}", montar(INSTRUCAO_INICIO, &[&lista]), INSTRUCAO_FIM[0]))
    }
}
