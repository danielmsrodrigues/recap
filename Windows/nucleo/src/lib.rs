//! Núcleo do Recap para Windows: lógica pura, testável em qualquer sistema.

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
