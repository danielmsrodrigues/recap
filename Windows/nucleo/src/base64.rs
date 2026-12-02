//! Base64 (o alfabeto normal, com `=`), que é como os PDFs e as imagens vão no pedido ao Claude.

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn codificar(dados: &[u8]) -> String {
    let mut saida = Vec::with_capacity(dados.len().div_ceil(3) * 4);
    for grupo in dados.chunks(3) {
        let b = [grupo[0], *grupo.get(1).unwrap_or(&0), *grupo.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        saida.push(ALFABETO[(n >> 18) as usize & 63]);
        saida.push(ALFABETO[(n >> 12) as usize & 63]);
        saida.push(if grupo.len() > 1 { ALFABETO[(n >> 6) as usize & 63] } else { b'=' });
        saida.push(if grupo.len() > 2 { ALFABETO[n as usize & 63] } else { b'=' });
    }
    // Só tem caracteres ASCII.
    String::from_utf8(saida).unwrap_or_default()
}

#[cfg(test)]
mod testes {
    use super::codificar;

    #[test]
    fn os_exemplos_do_rfc_4648() {
        assert_eq!(codificar(b""), "");
        assert_eq!(codificar(b"f"), "Zg==");
        assert_eq!(codificar(b"fo"), "Zm8=");
        assert_eq!(codificar(b"foo"), "Zm9v");
        assert_eq!(codificar(b"foob"), "Zm9vYg==");
        assert_eq!(codificar(b"fooba"), "Zm9vYmE=");
        assert_eq!(codificar(b"foobar"), "Zm9vYmFy");
        assert_eq!(codificar(&[0xFB, 0xFF, 0xFE]), "+//+");
    }
}
