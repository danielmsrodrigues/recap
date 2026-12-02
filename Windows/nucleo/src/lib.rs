//! Núcleo do Recap para Windows: lógica pura, testável em qualquer sistema.

pub mod anexos;
pub mod aula;
pub mod base64;
pub mod biblioteca;
pub mod claude;
pub mod disco;
pub mod estudo;
pub mod explicacoes;
pub mod ficha;
pub mod fila;
pub mod geracao;
pub mod lingua;
pub mod materiais;
pub mod modelos;
pub mod modelos_whisper;
pub mod motor;
pub mod office;
pub mod pdfs;
pub mod pedido;
pub mod pedido_textos;
pub mod pesquisa;
pub mod precos;
pub mod prompts;
pub mod seccoes;
pub mod servicos;
pub mod slides;
pub mod texto;
pub mod titulo;
pub mod transcricao;

pub use fila::{EstadoJob, Etapa, Fase, Fila, Job, JobVista};
pub use geracao::{gerar_apontamentos, pode_gerar, OpcoesGeracao, PodeGerar};
pub use lingua::LinguaApontamentos;
pub use servicos::{Motor, Servicos};
pub use pedido::ContextoAula;
pub use slides::PaginasPdf;
pub use claude::{Bloco, Claude, ClaudeApi, ClaudeCode, ErroClaude, Esforco, Evento};
pub use biblioteca::{Aula, AulaPorLer, Biblioteca, Cadeira, Curso, OrganizacaoCurso, Preferencias};
pub use modelos_whisper::{ErroDescarga, ModeloWhisper};
pub use motor::{ErroMotor, MotorProcesso, Reconhecedor};
pub use pesquisa::{procurar, Origem, Resultado};
pub use disco::{
    gravar, gravar_bytes, gravar_bytes_com, juntar_pergunta, juntar_pergunta_com, ler, ler_perguntas, nome_de_pasta,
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
