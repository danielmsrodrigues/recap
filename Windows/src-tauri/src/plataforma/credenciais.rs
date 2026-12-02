//! A chave da API da Anthropic no Gestor de Credenciais do Windows (no Mac, o Porta-chaves). O Windows guarda-a cifrada com a conta do
//! utilizador, e só neste PC. Não passa por mais lado nenhum: nem ficheiros, nem erros, nem registos.

use crate::servicos::Credenciais;
use windows::core::{w, Error, Result as Win, PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};

/// O nome com que aparece no Gestor de Credenciais.
const NOME: PCWSTR = w!("Recap: chave da API da Anthropic");

pub struct GestorDeCredenciais {
    nome: PCWSTR,
}

// SAFETY: o nome é um texto fixo do programa.
unsafe impl Send for GestorDeCredenciais {}
unsafe impl Sync for GestorDeCredenciais {}

impl Default for GestorDeCredenciais {
    fn default() -> Self {
        GestorDeCredenciais { nome: NOME }
    }
}

impl GestorDeCredenciais {
    /// Com outro nome, para os testes não mexerem na chave de ninguém.
    pub fn com_nome(nome: PCWSTR) -> Self {
        GestorDeCredenciais { nome }
    }

    /// Corre `f` com a credencial, ou `None` se não há nenhuma.
    fn ler<T>(&self, f: impl FnOnce(&[u8]) -> T) -> Win<Option<T>> {
        let mut c: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: o Windows enche `c` com memória sua, que se lê aqui dentro e se devolve com o `CredFree`.
        unsafe {
            match CredReadW(self.nome, CRED_TYPE_GENERIC, None, &mut c) {
                Ok(()) => {}
                Err(e) if nao_ha(&e) => return Ok(None),
                Err(e) => return Err(e),
            }
            let (dados, n) = ((*c).CredentialBlob, (*c).CredentialBlobSize as usize);
            let lido = f(if dados.is_null() { &[] } else { std::slice::from_raw_parts(dados, n) });
            CredFree(c.cast());
            Ok(Some(lido))
        }
    }
}

fn nao_ha(e: &Error) -> bool {
    e.code() == ERROR_NOT_FOUND.to_hresult()
}

fn dizer(e: Error) -> String {
    format!("o Gestor de Credenciais do Windows respondeu \"{}\"", e.message().trim().trim_end_matches('.'))
}

impl Credenciais for GestorDeCredenciais {
    fn chave_api(&self) -> Option<String> {
        let chave = self.ler(|b| String::from_utf8(b.to_vec()).ok()).ok()???;
        Some(chave).filter(|c| !c.is_empty())
    }

    fn tem_chave(&self) -> Result<bool, String> {
        self.ler(|b| !b.is_empty()).map(|r| r.unwrap_or(false)).map_err(dizer)
    }

    fn guardar(&self, chave: &str) -> Result<(), String> {
        let mut dados = chave.as_bytes().to_vec();
        let mut conta: Vec<u16> = "anthropic\0".encode_utf16().collect();
        let c = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(self.nome.0.cast_mut()),
            CredentialBlobSize: dados.len() as u32,
            CredentialBlob: dados.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(conta.as_mut_ptr()),
            ..Default::default()
        };
        // SAFETY: os textos e os dados vivem até ao fim da chamada, e o Windows só os lê.
        let r = unsafe { CredWriteW(&c, 0) };
        dados.fill(0);
        r.map_err(dizer)
    }

    fn apagar(&self) -> Result<(), String> {
        // SAFETY: o nome é um texto fixo.
        match unsafe { CredDeleteW(self.nome, CRED_TYPE_GENERIC, None) } {
            Err(e) if !nao_ha(&e) => Err(dizer(e)),
            _ => Ok(()),
        }
    }
}
