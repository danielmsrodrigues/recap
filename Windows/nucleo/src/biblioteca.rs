//! A pasta das aulas: cursos, cadeiras e aulas lidos das pastas, como a app do Mac. Não há índice nem base de
//! dados: cada leitura volta ao disco. Os nomes que se mostram vêm em NFC (o disco pode ter NFD, vindo do Mac)
//! e os caminhos devolvidos são os que lá estão, para se poder voltar a abri-los.
//!
//! Nada aqui apaga ou substitui um ficheiro que não se consegue ler (a chegar da nuvem, em uso, estragado): fica
//! à vista (`aulas_por_ler`, `meta_por_ler`, `Preferencias::por_ler`) e quem escreve recusa.

use crate::disco::{
    caminho_fs, criar_pasta_livre, criar_pastas, e_ficheiro, existe, filha_equivalente, gravar, insistir, ler, listar, nome_de_pasta, nome_pasta_aula,
    remover_pasta_vazia, Documento, Entrada, ErroDisco,
};
use crate::modelos::{AulaMeta, CadeiraMeta, CursoMeta, DefinicoesPartilhadas, Extra, Semestre, VideoRef};
use crate::texto::{comparar_natural, nfc};
use chrono::{DateTime, Datelike, Local, Utc};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

const PASTA_SISTEMA: &str = "_recap";
const PASTA_CURSOS: &str = "cursos";
const AULA_JSON: &str = "aula.json";
const CADEIRA_JSON: &str = "cadeira.json";
const CURSO_JSON: &str = "curso.json";
const DEFINICOES_JSON: &str = "definicoes.json";
const PROGRAMA_PDF: &str = "programa.pdf";
/// Meses em que começam os períodos, na falta de outros (semestres de setembro e fevereiro).
const INICIOS_POR_DEFEITO: [i64; 2] = [9, 2];

// ---------------------------------------------------------------------------
// Modelos
// ---------------------------------------------------------------------------

/// Um curso: o da raiz (`id` vazio, as cadeiras estão logo na pasta das aulas) ou um de `_recap/cursos/<pasta>`.
#[derive(Debug, Clone, PartialEq)]
pub struct Curso {
    /// "" para o curso da raiz; nos outros, o nome da pasta (em NFC).
    pub id: String,
    pub pasta: PathBuf,
    pub meta: CursoMeta,
    /// O `curso.json` existe mas não se leu: `meta` é o vazio e o nome e o estado podem estar errados.
    pub meta_por_ler: Option<ErroDisco>,
    /// O nome a mostrar: o do `curso.json`, ou "O meu curso" na raiz, ou o da pasta.
    pub nome: String,
    pub concluido: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Aula {
    pub pasta: PathBuf,
    /// O nome da cadeira (em NFC).
    pub cadeira: String,
    pub meta: AulaMeta,
    pub tem_transcricao: bool,
    pub tem_apontamentos: bool,
    pub tem_slides: bool,
    /// Há `slides-professor.pdf` ou `slides-professor-N.pdf` (N de 2 para cima). O `apontamentos.pdf` e os
    /// materiais não contam.
    pub tem_pdfs: bool,
}

/// Uma pasta de aula cujo `aula.json` existe mas não se leu (a chegar da nuvem, em uso, estragado). Ainda não se
/// sabe o título nem a data, por isso não entra em `aulas`; a interface deve dizê-lo em vez de a esquecer.
#[derive(Debug, Clone, PartialEq)]
pub struct AulaPorLer {
    pub pasta: PathBuf,
    pub erro: ErroDisco,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cadeira {
    /// O nome a mostrar (em NFC); a pasta em disco pode escrevê-lo de outra forma.
    pub nome: String,
    pub pasta: PathBuf,
    pub meta: CadeiraMeta,
    /// O `cadeira.json` existe mas não se leu: `meta` é a de recurso.
    pub meta_por_ler: Option<ErroDisco>,
    /// Da mais recente para a mais antiga (a data da aula, e no empate a da criação).
    pub aulas: Vec<Aula>,
    pub aulas_por_ler: Vec<AulaPorLer>,
    /// A pasta da cadeira não se consegue listar: `aulas` e `aulas_por_ler` estão vazias por isso, não por não haver aulas.
    pub por_listar: Option<ErroDisco>,
    /// O grupo da barra lateral: o escolhido à mão ou o deduzido das datas, conforme a organização do curso.
    pub semestre: Semestre,
    /// Há `programa.pdf` na pasta da cadeira.
    pub tem_guia: bool,
}

/// Como se arrumam as cadeiras: por ano e período, só por ano, ou sem divisão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrganizacaoCurso {
    AnoESemestre,
    Ano,
    Nenhuma,
}

impl OrganizacaoCurso {
    /// Um texto que não se conheça lê-se como por ano e semestre (mas não se perde: ver `DefinicoesPartilhadas`).
    pub fn de_texto(texto: &str) -> Self {
        match texto {
            "ano" => OrganizacaoCurso::Ano,
            "nenhuma" => OrganizacaoCurso::Nenhuma,
            _ => OrganizacaoCurso::AnoESemestre,
        }
    }
}

/// As preferências de um curso, em `_recap/definicoes.json`. Uma transcrição na língua errada é para sempre, por
/// isso um ficheiro que existe mas não se leu não se confunde com a falta dele.
#[derive(Debug, Clone, PartialEq)]
pub struct Preferencias {
    /// As lidas; sem ficheiro, ou com ele por ler, as de uma instalação nova.
    pub definicoes: DefinicoesPartilhadas,
    /// O ficheiro existe mas não se leu (por descarregar, em uso, estragado): `definicoes` são as de recurso e não
    /// se pode transcrever nem gravar por cima enquanto isto durar.
    pub por_ler: Option<ErroDisco>,
}

impl Preferencias {
    pub fn organizacao(&self) -> OrganizacaoCurso {
        OrganizacaoCurso::de_texto(&self.definicoes.organizacao)
    }

    /// Os meses em que começa cada período; uns que não sirvam leem-se como os de setembro e fevereiro.
    pub fn inicios(&self) -> Vec<i64> {
        if periodos_validos(&self.definicoes.inicios_periodos) {
            self.definicoes.inicios_periodos.clone()
        } else {
            INICIOS_POR_DEFEITO.to_vec()
        }
    }

    /// Anos do curso, pelo menos 1.
    pub fn duracao(&self) -> i64 {
        self.definicoes.duracao_curso.max(1)
    }
}

// ---------------------------------------------------------------------------
// Semestres
// ---------------------------------------------------------------------------

impl Semestre {
    /// O grupo da barra lateral. `deduzido` é o das datas das aulas e dá o período a uma escolha só de ano.
    pub fn grupo(escolhido: Option<&Semestre>, deduzido: Semestre, organizacao: OrganizacaoCurso) -> Semestre {
        let (ano, mut numero) = match escolhido {
            Some(s) => (s.ano, s.numero),
            None => (deduzido.ano, deduzido.numero),
        };
        if numero == 0 {
            numero = deduzido.numero;
        }
        let novo = |ano, numero| Semestre { ano, numero, extra: Extra::new() };
        match organizacao {
            OrganizacaoCurso::AnoESemestre => novo(ano, numero),
            OrganizacaoCurso::Ano => novo(ano, 0),
            OrganizacaoCurso::Nenhuma => novo(0, 0),
        }
    }
}

/// Meses de 1 a 12, sem repetidos, pela ordem do ano letivo (o 1.º é o início do ano).
pub fn periodos_validos(inicios: &[i64]) -> bool {
    let Some(&primeiro) = inicios.first() else { return false };
    if !inicios.iter().all(|m| (1..=12).contains(m)) {
        return false;
    }
    let desde: Vec<i64> = inicios.iter().map(|m| (m - primeiro + 12) % 12).collect();
    desde.windows(2).all(|j| j[0] < j[1])
}

/// Ano letivo (o ano civil em que começa) e período de uma data, pela hora local. `inicios` são os meses em que
/// começa cada período: com `[9, 2]`, setembro a janeiro é o 1.º semestre e fevereiro a agosto o 2.º.
pub fn semestre_letivo(data: DateTime<Local>, inicios: &[i64]) -> (i64, i64) {
    let inicios = if periodos_validos(inicios) { inicios } else { &INICIOS_POR_DEFEITO };
    let (ano, mes) = (data.year() as i64, data.month() as i64);
    // Meses desde o início do ano letivo, para os períodos que atravessam a passagem de ano.
    let desde = |m: i64| (m - inicios[0] + 12) % 12;
    let numero = inicios.iter().rposition(|&i| desde(i) <= desde(mes)).map_or(1, |i| i as i64 + 1);
    (if mes >= inicios[0] { ano } else { ano - 1 }, numero)
}

// ---------------------------------------------------------------------------
// Ficheiros das aulas
// ---------------------------------------------------------------------------

/// O número do PDF do professor pelo nome do ficheiro na pasta da aula, ou `None` se não é um: `slides-professor.pdf`
/// é o 1 e `slides-professor-N.pdf` o N, de 2 para cima e escrito sem zeros à esquerda.
pub fn numero_pdf_professor(nome: &str) -> Option<u32> {
    if nome == "slides-professor.pdf" {
        return Some(1);
    }
    let meio = nome.strip_prefix("slides-professor-")?.strip_suffix(".pdf")?;
    let n: u32 = meio.parse().ok()?;
    (n >= 2 && n.to_string() == meio).then_some(n)
}

fn e_escondida(nome: &str) -> bool {
    nome.starts_with('.')
}

/// As pastas de `pai` que não estão escondidas.
fn subpastas(pai: &Path) -> Result<Vec<Entrada>, ErroDisco> {
    Ok(listar(pai)?.into_iter().filter(|e| e.pasta && !e_escondida(&e.nome)).collect())
}

/// O ficheiro lido (ou o vazio) e porque não se leu. Um ficheiro que não existe não é um erro.
fn ler_ou_vazio<T: serde::de::DeserializeOwned + Default>(caminho: &Path) -> (T, Option<ErroDisco>) {
    match ler::<T>(caminho) {
        Ok(d) => (d.valor, None),
        Err(ErroDisco::NaoExiste) => (T::default(), None),
        Err(e) => (T::default(), Some(e)),
    }
}

/// As aulas de uma cadeira. Uma pasta sem `aula.json` não é uma aula; com ele mas sem se ler, fica em `por_ler`.
/// Se a própria pasta não se lista, é erro (e não "sem aulas").
fn ler_aulas(pasta_cadeira: &Path, nome_cadeira: &str) -> Result<(Vec<Aula>, Vec<AulaPorLer>), ErroDisco> {
    let mut aulas = Vec::new();
    let mut por_ler = Vec::new();
    for sub in subpastas(pasta_cadeira)? {
        match ler::<AulaMeta>(&sub.caminho.join(AULA_JSON)) {
            Ok(d) => {
                // Uma aula que se lê mas cuja pasta não se lista não se sabe se tem PDFs: fica por ler.
                let ficheiros: Vec<Entrada> = match listar(&sub.caminho) {
                    Ok(l) => l.into_iter().filter(|e| !e.pasta).collect(),
                    Err(erro) => {
                        por_ler.push(AulaPorLer { pasta: sub.caminho, erro });
                        continue;
                    }
                };
                let tem = |nome: &str| ficheiros.iter().any(|f| f.nome == nome);
                aulas.push(Aula {
                    pasta: sub.caminho.clone(),
                    cadeira: nome_cadeira.to_string(),
                    meta: d.valor,
                    tem_transcricao: tem("transcricao.json"),
                    tem_apontamentos: tem("apontamentos.md"),
                    tem_slides: tem("slides.json"),
                    tem_pdfs: ficheiros.iter().any(|f| numero_pdf_professor(&f.nome).is_some()),
                });
            }
            Err(ErroDisco::NaoExiste) => {}
            Err(erro) => por_ler.push(AulaPorLer { pasta: sub.caminho, erro }),
        }
    }
    // A mais recente primeiro; a pasta desempata para a ordem não depender do disco.
    aulas.sort_by(|a, b| (b.meta.data, b.meta.criada_em).cmp(&(a.meta.data, a.meta.criada_em)).then_with(|| a.pasta.cmp(&b.pasta)));
    por_ler.sort_by(|a, b| a.pasta.cmp(&b.pasta));
    Ok((aulas, por_ler))
}

// ---------------------------------------------------------------------------
// Biblioteca
// ---------------------------------------------------------------------------

/// A pasta das aulas.
#[derive(Debug, Clone)]
pub struct Biblioteca {
    raiz: PathBuf,
}

impl Biblioteca {
    /// Não lê nem cria nada: a pasta pode ainda não existir.
    pub fn abrir(raiz: PathBuf) -> Self {
        Biblioteca { raiz }
    }

    /// A pasta das aulas.
    pub fn raiz(&self) -> &Path {
        &self.raiz
    }

    /// O curso (o `id` dele) da aula que está nesta pasta, pelo caminho: `<curso>/<cadeira>/<aula>`. `None` se a pasta
    /// não está onde uma aula desta biblioteca pode estar.
    pub fn curso_da_aula(&self, aula: &Path) -> Option<String> {
        let curso = aula.parent()?.parent()?;
        if mesmo_caminho(curso, &self.raiz) {
            return Some(String::new());
        }
        mesmo_caminho(curso.parent()?, &self.pasta_dos_cursos()).then(|| nfc(&curso.file_name().unwrap_or_default().to_string_lossy()))
    }

    fn pasta_dos_cursos(&self) -> PathBuf {
        self.raiz.join(PASTA_SISTEMA).join(PASTA_CURSOS)
    }

    /// A pasta de um curso que já existe: a raiz para "", ou a de `_recap/cursos` com esse nome (em NFC ou NFD).
    /// Um `curso` que não é o nome de uma pasta (`..`, com separadores) não é nenhum. `Err` se não se consegue
    /// listar `_recap/cursos` (não se sabe se o curso existe).
    fn pasta_do_curso(&self, curso: &str) -> Result<Option<PathBuf>, ErroDisco> {
        if curso.is_empty() {
            return Ok(Some(self.raiz.clone()));
        }
        if curso == "." || curso == ".." || curso.contains(['/', '\\', ':', '\0']) {
            return Ok(None);
        }
        Ok(filha_equivalente(&self.pasta_dos_cursos(), curso)?.filter(|p| crate::disco::e_pasta(p)))
    }

    /// Para escrever: a raiz cria-se se faltar; um curso novo tem de existir, senão voltava como curso fantasma
    /// (apagado noutro aparelho) por uma escrita.
    fn pasta_do_curso_para_escrever(&self, curso: &str) -> Result<PathBuf, ErroDisco> {
        if curso.is_empty() {
            criar_pastas(&self.raiz)?;
            return Ok(self.raiz.clone());
        }
        self.pasta_do_curso(curso)?.ok_or_else(|| ErroDisco::Escrita(format!("o curso \"{curso}\" não existe")))
    }

    // MARK: Cursos

    /// Os cursos: cada pasta de `_recap/cursos` (mesmo com o `curso.json` ainda por chegar), e o da raiz se tiver
    /// cadeiras, nome, ou se não houver mais nenhum (nunca fica vazio). Os que estão a decorrer vêm primeiro, por nome.
    pub fn cursos(&self) -> Result<Vec<Curso>, ErroDisco> {
        let novos: Vec<Curso> = subpastas(&self.pasta_dos_cursos())?.into_iter().map(|e| curso_de(nfc(&e.nome), e.caminho, false)).collect();
        let tem_nome = existe(&self.raiz.join(PASTA_SISTEMA).join(CURSO_JSON));
        let tem_cadeiras = subpastas(&self.raiz)?.iter().any(|e| e.nome != PASTA_SISTEMA);
        let mut cursos = Vec::new();
        if tem_cadeiras || tem_nome || novos.is_empty() {
            cursos.push(curso_de(String::new(), self.raiz.clone(), true));
        }
        cursos.extend(novos);
        cursos.sort_by(|a, b| a.concluido.cmp(&b.concluido).then_with(|| comparar_natural(&a.nome, &b.nome)));
        Ok(cursos)
    }

    // MARK: Cadeiras e aulas

    /// As cadeiras de um curso, por nome, com as aulas da mais recente para a mais antiga. Um curso que não existe
    /// não tem cadeiras.
    pub fn cadeiras(&self, curso: &str) -> Result<Vec<Cadeira>, ErroDisco> {
        self.cadeiras_em(curso, Local::now())
    }

    /// O mesmo, com o dia de "hoje" à escolha: uma cadeira ainda sem aulas fica no período desse dia.
    pub fn cadeiras_em(&self, curso: &str, hoje: DateTime<Local>) -> Result<Vec<Cadeira>, ErroDisco> {
        let Some(pasta) = self.pasta_do_curso(curso)? else { return Ok(Vec::new()) };
        let prefs = preferencias_de(&pasta);
        let (organizacao, inicios) = (prefs.organizacao(), prefs.inicios());

        let lidas: Vec<_> = subpastas(&pasta)?
            .into_iter()
            .filter(|e| e.nome != PASTA_SISTEMA)
            .map(|e| {
                let nome = nfc(&e.nome);
                let (aulas, aulas_por_ler, por_listar) = match ler_aulas(&e.caminho, &nome) {
                    Ok((a, p)) => (a, p, None),
                    Err(erro) => (Vec::new(), Vec::new(), Some(erro)),
                };
                let (meta, meta_por_ler) = ler_ou_vazio::<CadeiraMeta>(&e.caminho.join(CADEIRA_JSON));
                // O período vem da aula mais antiga; sem aulas, de hoje.
                let data = aulas.last().map_or(hoje, |a| a.meta.data.with_timezone(&Local));
                let letivo = semestre_letivo(data, &inicios);
                (nome, e.caminho, meta, meta_por_ler, aulas, aulas_por_ler, por_listar, letivo)
            })
            .collect();
        // O 1.º ano é o ano letivo da aula mais antiga.
        let primeiro = lidas.iter().map(|l| l.7 .0).min().unwrap_or(0);
        let mut cadeiras: Vec<Cadeira> = lidas
            .into_iter()
            .map(|(nome, pasta, meta, meta_por_ler, aulas, aulas_por_ler, por_listar, letivo)| {
                let deduzido = Semestre { ano: letivo.0 - primeiro + 1, numero: letivo.1, extra: Extra::new() };
                Cadeira {
                    semestre: Semestre::grupo(meta.semestre.as_ref(), deduzido, organizacao),
                    tem_guia: e_ficheiro(&pasta.join(PROGRAMA_PDF)),
                    nome,
                    pasta,
                    meta,
                    meta_por_ler,
                    aulas,
                    aulas_por_ler,
                    por_listar,
                }
            })
            .collect();
        cadeiras.sort_by(|a, b| comparar_natural(&a.nome, &b.nome));
        Ok(cadeiras)
    }

    /// Número da aula dentro da cadeira, pela ordem das datas (a primeira é 1). Uma pasta que não é uma aula
    /// que se leia conta como a primeira. Erro se a cadeira não se lista: contar mal dava um número errado.
    pub fn numero_da_aula(&self, aula: &Path) -> Result<usize, ErroDisco> {
        let (Some(pasta_cadeira), Some(nome)) = (aula.parent(), aula.file_name()) else { return Ok(1) };
        let nome = nfc(&nome.to_string_lossy());
        let (aulas, _) = ler_aulas(pasta_cadeira, "")?;
        let Some(esta) = aulas.iter().find(|a| nfc(&a.pasta.file_name().unwrap_or_default().to_string_lossy()) == nome) else { return Ok(1) };
        let chave = (esta.meta.data, esta.meta.criada_em);
        Ok(1 + aulas.iter().filter(|a| !std::ptr::eq(*a, esta) && (a.meta.data, a.meta.criada_em) < chave).count())
    }

    // MARK: Preferências

    /// As preferências do curso. Ler nunca escreve: só quem as muda grava o ficheiro.
    pub fn preferencias(&self, curso: &str) -> Preferencias {
        match self.pasta_do_curso(curso) {
            Ok(Some(pasta)) => preferencias_de(&pasta),
            Ok(None) => Preferencias { definicoes: DefinicoesPartilhadas::por_defeito(), por_ler: None },
            Err(e) => Preferencias { definicoes: DefinicoesPartilhadas::por_defeito(), por_ler: Some(e) },
        }
    }

    /// Muda as preferências do curso e grava-as, com os campos que não conhecemos, só se algo ficou diferente. Devolve o ficheiro,
    /// se se gravou. Se existe e não se lê, falha sem lhe tocar.
    pub fn alterar_preferencias(&self, curso: &str, alterar: impl FnOnce(&mut DefinicoesPartilhadas)) -> Result<Option<PathBuf>, ErroDisco> {
        let pasta = self.pasta_do_curso_para_escrever(curso)?.join(PASTA_SISTEMA);
        let ficheiro = pasta.join(DEFINICOES_JSON);
        let mudou = alterar_json(&ficheiro, DefinicoesPartilhadas::por_defeito, alterar, || criar_pastas(&pasta))?;
        Ok(mudou.then_some(ficheiro))
    }

    // MARK: Alterações

    /// A pasta da cadeira, criada (com o seu `cadeira.json`) se ainda não existir. Uma que já exista, escrita
    /// com os acentos de outra forma, é a mesma.
    pub fn criar_cadeira(&self, curso: &str, nome: &str) -> Result<PathBuf, ErroDisco> {
        let pasta_curso = self.pasta_do_curso_para_escrever(curso)?;
        pasta_da_cadeira(&pasta_curso, nome)
    }

    /// Cria a pasta da aula (`aaaa-mm-dd_título`, com " (2)" se já houver) e o seu `aula.json`, e a cadeira se
    /// ainda não existir. Sem vídeo, é uma aula direta. O dia da pasta é o da hora local.
    pub fn criar_aula(&self, curso: &str, cadeira: &str, titulo: &str, data: DateTime<Local>, video: Option<&Path>) -> Result<PathBuf, ErroDisco> {
        let pasta_curso = self.pasta_do_curso_para_escrever(curso)?;
        let pasta_cadeira = pasta_da_cadeira(&pasta_curso, cadeira)?;
        let pasta = self.criar_pasta_da_aula(&nfc(&nome_pasta_aula(titulo, data.date_naive())), &pasta_cadeira)?;
        let video = video.map(|v| VideoRef { caminho: v.to_string_lossy().into_owned(), bookmark: None, extra: Extra::new() });
        let direta = video.is_none();
        let mut meta = AulaMeta::nova(titulo, data.with_timezone(&Utc), video);
        if direta {
            meta.origem = Some("direto".to_string());
        }
        if let Err(e) = gravar(&pasta.join(AULA_JSON), &Documento::novo(meta)) {
            remover_pasta_vazia(&pasta);
            return Err(e);
        }
        Ok(pasta)
    }

    /// Cria a pasta da aula: uma que apareça entretanto com o mesmo nome não é nossa, passa-se ao nome seguinte.
    fn criar_pasta_da_aula(&self, nome: &str, pasta_cadeira: &Path) -> Result<PathBuf, ErroDisco> {
        criar_pasta_livre(nome, pasta_cadeira)
    }

    /// Marca (ou desmarca) a aula como revista. Só muda esse campo; se o `aula.json` não se lê, falha sem lhe tocar.
    pub fn marcar_revista(&self, aula: &Path, revista: bool) -> Result<(), ErroDisco> {
        alterar_aula(aula, |m| m.revista = revista)
    }
}

/// Um caminho escrito de outra forma (acentos em NFC ou NFD e, no Windows, maiúsculas, `/` e o prefixo dos caminhos longos) é o mesmo.
pub fn mesmo_caminho(a: &Path, b: &Path) -> bool {
    chave_do_caminho(a) == chave_do_caminho(b)
}

/// A forma única de um caminho, só para comparar (nunca para abrir): dois caminhos são o mesmo se e só se têm a mesma
/// chave. As partes separam-se por `/`, por isso o que está dentro de uma pasta começa pela chave dela e `/`.
pub fn chave_do_caminho(p: &Path) -> String {
    let texto = p.to_string_lossy();
    let sem_prefixo = match texto.strip_prefix(r"\\?\UNC\") {
        Some(resto) => format!(r"\\{resto}"),
        None => texto.strip_prefix(r"\\?\").unwrap_or(&texto).to_string(),
    };
    let dobrar = |s: &str| if cfg!(windows) { nfc(s).to_lowercase() } else { nfc(s) };
    let partes = Path::new(&sem_prefixo).components().filter(|c| *c != Component::CurDir);
    partes.map(|c| dobrar(&c.as_os_str().to_string_lossy())).collect::<Vec<_>>().join("/")
}

/// Quem lê o `aula.json` para o voltar a gravar tem de ter isto na mão: a fila e a interface mexem nele em threads
/// diferentes, e a segunda a gravar apagava o que a primeira pôs.
pub(crate) fn trinco_das_aulas() -> MutexGuard<'static, ()> {
    static TRINCO: Mutex<()> = Mutex::new(());
    TRINCO.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lê o `aula.json`, muda-o e grava-o (se mudou), sem perder o que outros lá puseram nem os campos que não conhecemos.
/// Se não se lê, falha sem lhe tocar.
pub fn alterar_aula(aula: &Path, alterar: impl FnOnce(&mut AulaMeta)) -> Result<(), ErroDisco> {
    let _trinco = trinco_das_aulas();
    let ficheiro = aula.join(AULA_JSON);
    let antes = ler::<AulaMeta>(&ficheiro)?;
    let mut depois = antes.clone();
    alterar(&mut depois.valor);
    if depois == antes {
        return Ok(());
    }
    gravar(&ficheiro, &depois)
}

/// Muda o `cadeira.json` e grava-o, se algo ficou diferente, sem perder os campos que não conhecemos. Sem ficheiro (uma pasta feita
/// à mão), cria-o; se existe e não se lê, falha sem lhe tocar.
pub fn alterar_cadeira(cadeira: &Path, alterar: impl FnOnce(&mut CadeiraMeta)) -> Result<(), ErroDisco> {
    alterar_json(&cadeira.join(CADEIRA_JSON), CadeiraMeta::default, alterar, || Ok(())).map(drop)
}

/// `true` se gravou. `antes_de_gravar` só corre se houver o que gravar.
fn alterar_json<T: serde::de::DeserializeOwned + serde::Serialize + Clone + PartialEq>(
    ficheiro: &Path,
    sem_ficheiro: impl FnOnce() -> T,
    alterar: impl FnOnce(&mut T),
    antes_de_gravar: impl FnOnce() -> Result<(), ErroDisco>,
) -> Result<bool, ErroDisco> {
    let _trinco = trinco_das_aulas();
    let antes = match insistir(|| ler::<T>(ficheiro)) {
        Err(ErroDisco::NaoExiste) => Documento::novo(sem_ficheiro()),
        lido => lido?,
    };
    let mut depois = antes.clone();
    alterar(&mut depois.valor);
    if depois == antes {
        return Ok(false);
    }
    antes_de_gravar()?;
    gravar(ficheiro, &depois).map(|_| true)
}

fn curso_de(id: String, pasta: PathBuf, na_raiz: bool) -> Curso {
    let (meta, meta_por_ler) = ler_ou_vazio::<CursoMeta>(&pasta.join(PASTA_SISTEMA).join(CURSO_JSON));
    let nome = match meta.nome.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => nfc(n),
        None if na_raiz => "O meu curso".to_string(),
        None => id.clone(),
    };
    let concluido = meta.estado.as_deref() == Some("concluido");
    Curso { id, pasta, meta, meta_por_ler, nome, concluido }
}

fn preferencias_de(pasta_curso: &Path) -> Preferencias {
    match ler::<DefinicoesPartilhadas>(&pasta_curso.join(PASTA_SISTEMA).join(DEFINICOES_JSON)) {
        Ok(d) => Preferencias { definicoes: d.valor, por_ler: None },
        Err(ErroDisco::NaoExiste) => Preferencias { definicoes: DefinicoesPartilhadas::por_defeito(), por_ler: None },
        Err(e) => Preferencias { definicoes: DefinicoesPartilhadas::por_defeito(), por_ler: Some(e) },
    }
}

fn pasta_da_cadeira(pasta_curso: &Path, nome: &str) -> Result<PathBuf, ErroDisco> {
    let nome = nfc(&nome_de_pasta(nome));
    if nome.to_lowercase() == PASTA_SISTEMA {
        return Err(ErroDisco::Escrita(format!("\"{PASTA_SISTEMA}\" é o nome da pasta do sistema")));
    }
    if let Some(existente) = filha_equivalente(pasta_curso, &nome)? {
        return Ok(existente);
    }
    let pasta = pasta_curso.join(&nome);
    match std::fs::create_dir(caminho_fs(&pasta)) {
        Ok(()) => {}
        // Apareceu entretanto (a nuvem, outro programa): é de quem a criou, e o `cadeira.json` também.
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(pasta),
        Err(e) => return Err(ErroDisco::Escrita(e.to_string())),
    }
    if let Err(e) = gravar(&pasta.join(CADEIRA_JSON), &Documento::novo(CadeiraMeta::default())) {
        remover_pasta_vazia(&pasta);
        return Err(e);
    }
    Ok(pasta)
}
