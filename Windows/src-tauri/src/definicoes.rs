//! As definições deste PC, em `%APPDATA%\Recap\definicoes.json`, com os valores por defeito do Mac (`Definicoes.swift`).
//! As de cada curso (a língua, o contexto) são do núcleo e vivem com as aulas.
//!
//! Só a app escreve este ficheiro e só há uma app aberta, por isso fica em memória depois de lido. Enquanto existir e não
//! se conseguir ler, não há definições: trabalhar com as de recurso era usar a pasta errada.

use nucleo::biblioteca::mesmo_caminho;
use nucleo::disco::{criar_pastas, falta, gravar, insistir, ler, Documento, ErroDisco};
use nucleo::{Esforco, ModeloWhisper};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Os textos desconhecidos (de uma versão mais nova) não se perdem: só contam como o valor por defeito.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Definicoes {
    /// "claudeCode" (a subscrição) ou "api" (uma chave).
    pub motor: String,
    /// Vazio = procurar o `claude` nos sítios habituais.
    pub caminho_claude: String,
    pub modelo_claude: String,
    pub esforco: String,
    /// O nome do ficheiro do modelo. Vazio = o sugerido para este PC.
    pub modelo_whisper: String,
    /// A pasta das aulas, com todos os cursos. Vazio = `%USERPROFILE%\Aulas`.
    pub pasta_aulas: String,
    /// As pastas das aulas em que já se viram cadeiras. Se uma delas faltar, não é uma primeira vez: é um disco que saiu.
    pub pastas_com_aulas: Vec<String>,
    /// O último dia em que se procurou uma versão nova ("2026-12-02").
    pub procurou_atualizacoes: String,
    /// A versão em que se mandou instalar outra, até se voltar a abrir.
    pub a_atualizar_de: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Definicoes {
    fn default() -> Self {
        Definicoes {
            motor: "claudeCode".into(),
            caminho_claude: String::new(),
            modelo_claude: "claude-sonnet-5-5".into(),
            esforco: Esforco::default().como_texto().into(),
            modelo_whisper: String::new(),
            pasta_aulas: String::new(),
            pastas_com_aulas: Vec::new(),
            procurou_atualizacoes: String::new(),
            a_atualizar_de: String::new(),
            extra: Map::new(),
        }
    }
}

impl Definicoes {
    pub fn pela_api(&self) -> bool {
        self.motor == "api"
    }

    /// `MotorTipo.nome` do Mac.
    pub fn nome_do_motor(&self) -> &'static str {
        if self.pela_api() {
            "API da Anthropic"
        } else {
            "Claude Code (subscrição)"
        }
    }

    pub fn esforco(&self) -> Esforco {
        Esforco::de_texto(&self.esforco).unwrap_or_default()
    }

    pub fn modelo_escolhido(&self) -> Option<ModeloWhisper> {
        ModeloWhisper::TODOS.into_iter().find(|m| m.ficheiro() == self.modelo_whisper)
    }
}

#[derive(Default)]
struct Estado {
    atuais: Definicoes,
    lidas: bool,
    aviso: Option<String>,
}

pub struct DefinicoesGuardadas {
    ficheiro: PathBuf,
    raiz_por_defeito: PathBuf,
    estado: Mutex<Estado>,
}

impl DefinicoesGuardadas {
    /// Não lê nada: ver `carregar`.
    pub fn nova(ficheiro: PathBuf, raiz_por_defeito: PathBuf) -> Self {
        DefinicoesGuardadas { ficheiro, raiz_por_defeito, estado: Mutex::default() }
    }

    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lê-as, se ainda não se leram. Estragadas, põem-se de lado (e diz-se em `aviso`); se só não se deixam ler agora, é
    /// um erro e tenta-se outra vez da próxima.
    pub fn carregar(&self) -> Result<(), ErroDisco> {
        self.carregar_em(&mut self.estado())
    }

    fn carregar_em(&self, e: &mut Estado) -> Result<(), ErroDisco> {
        if e.lidas {
            return Ok(());
        }
        match insistir(|| ler::<Definicoes>(&self.ficheiro)) {
            Ok(d) => e.atuais = d.valor,
            Err(ErroDisco::NaoExiste) => {}
            Err(ErroDisco::Json(m)) => {
                let nome = self.por_de_lado()?;
                e.aviso = Some(format!("As definições do Recap estavam estragadas e voltaram às de origem. O ficheiro antigo ficou em {nome}. ({m})"));
            }
            Err(erro) => return Err(erro),
        }
        e.lidas = true;
        Ok(())
    }

    fn por_de_lado(&self) -> Result<String, ErroDisco> {
        let nome = (1..1000)
            .map(|n| if n == 1 { "definicoes.por-ler.json".to_string() } else { format!("definicoes.por-ler-{n}.json") })
            .find(|n| falta(&self.ficheiro.with_file_name(n)))
            .ok_or_else(|| ErroDisco::Escrita("não há um nome livre para guardar as definições antigas".into()))?;
        std::fs::rename(&self.ficheiro, self.ficheiro.with_file_name(&nome)).map_err(|e| ErroDisco::Escrita(e.to_string()))?;
        Ok(nome)
    }

    /// As de agora (as de origem, se ainda não se conseguiu lê-las: quem decide por elas chama antes `carregar`).
    pub fn atuais(&self) -> Definicoes {
        let mut e = self.estado();
        let _ = self.carregar_em(&mut e);
        e.atuais.clone()
    }

    pub fn aviso(&self) -> Option<String> {
        self.estado().aviso.clone()
    }

    pub fn raiz(&self) -> PathBuf {
        let pasta = self.atuais().pasta_aulas;
        #[cfg(debug_assertions)]
        if let Some(p) = std::env::var_os("RECAP_RAIZ") {
            return PathBuf::from(p);
        }
        if pasta.trim().is_empty() {
            self.raiz_por_defeito.clone()
        } else {
            // Sempre escrito da mesma maneira (`C:/Aulas/` é `C:\\Aulas`): é pelo caminho que a interface reconhece uma aula.
            PathBuf::from(pasta).components().collect()
        }
    }

    pub fn raiz_por_defeito(&self) -> &Path {
        &self.raiz_por_defeito
    }

    /// Ninguém escolheu outra pasta das aulas.
    pub fn usa_a_por_defeito(&self) -> bool {
        mesmo_caminho(&self.raiz(), &self.raiz_por_defeito)
    }

    pub fn ja_teve_aulas(&self, raiz: &Path) -> bool {
        let d = self.atuais();
        // As primeiras versões só lembravam uma, neste campo.
        let antiga = d.extra.get("pastaComAulas").and_then(Value::as_str);
        d.pastas_com_aulas.iter().map(String::as_str).chain(antiga).any(|p| !p.is_empty() && mesmo_caminho(Path::new(p), raiz))
    }

    /// Viram-se cadeiras nesta pasta. Não se conseguir gravar isto não estraga nada: fica para a próxima leitura.
    pub fn lembrar_que_tem_aulas(&self, raiz: &Path) {
        if !self.ja_teve_aulas(raiz) {
            let _ = self.alterar(|d| d.pastas_com_aulas.push(raiz.to_string_lossy().into_owned()));
        }
    }

    /// Muda-as e grava-as. Se não se conseguir gravar, ficam as anteriores.
    pub fn alterar(&self, alterar: impl FnOnce(&mut Definicoes)) -> Result<(), ErroDisco> {
        let mut e = self.estado();
        self.carregar_em(&mut e)?;
        let mut novas = e.atuais.clone();
        alterar(&mut novas);
        if novas == e.atuais {
            return Ok(());
        }
        if let Some(pasta) = self.ficheiro.parent() {
            criar_pastas(pasta)?;
        }
        gravar(&self.ficheiro, &Documento::novo(novas.clone()))?;
        e.atuais = novas;
        Ok(())
    }
}
