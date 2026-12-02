//! Núcleo do Recap para Windows: lógica pura, testável em qualquer sistema.

pub mod biblioteca;
pub mod claude;
pub mod disco;
pub mod modelos;
pub mod modelos_whisper;
pub mod motor;
pub mod pesquisa;
pub mod precos;
pub mod texto;
pub mod transcricao;

pub use claude::{Bloco, Claude, ClaudeApi, ClaudeCode, ErroClaude, Esforco, Evento};
pub use biblioteca::{Aula, AulaPorLer, Biblioteca, Cadeira, Curso, OrganizacaoCurso, Preferencias};
pub use modelos_whisper::{ErroDescarga, ModeloWhisper};
pub use motor::{ErroMotor, MotorProcesso, Reconhecedor};
pub use pesquisa::{procurar, Origem, Resultado};
pub use disco::{
    gravar, gravar_bytes, gravar_bytes_com, juntar_pergunta, ler, ler_perguntas, nome_de_pasta,
    nome_pasta_aula, pasta_livre, criar_pasta_livre, criar_pasta_livre_com, Documento, ErroDisco, PERGUNTAS_JSON,
};
pub use modelos::{
    formatar_duracao, formatar_timestamp, AulaMeta, CadeiraMeta, CitacaoPergunta, CursoMeta,
    DefinicoesPartilhadas, Geracao, IntervaloNaoPercebi, PerguntaAula, Segmento, Semestre, Slide,
    Transcricao, VideoRef,
};

/// Versão do Recap para Windows.
pub const VERSAO: &str = "0.1.0";

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn versao_acompanha_o_pacote() {
        assert_eq!(VERSAO, env!("CARGO_PKG_VERSION"));
    }
}
