//! Segredos guardados no disco de um jeito que só este usuário do Windows, neste PC, consegue abrir.
use crate::erro::Erro;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

pub fn guardar(arquivo: &Path, segredo: &impl Serialize) -> Result<(), Erro> {
    let texto = serde_json::to_vec(segredo).expect("sempre vira JSON");
    let fechado = passar(&texto, true)
        .ok_or_else(|| Erro::Arquivo(std::io::Error::other("o Windows não guardou o segredo")))?;
    if let Some(pasta) = arquivo.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    Ok(std::fs::write(arquivo, fechado)?)
}

/// `None` se não há nada guardado, ou se é de outro usuário ou de outro PC.
pub fn abrir<T: DeserializeOwned>(arquivo: &Path) -> Option<T> {
    let texto = passar(&std::fs::read(arquivo).ok()?, false)?;
    serde_json::from_slice(&texto).ok()
}

/// Fecha ou abre os dados com a chave que o Windows tem para este usuário.
fn passar(dados: &[u8], fechar: bool) -> Option<Vec<u8>> {
    let entrada = CRYPT_INTEGER_BLOB {
        cbData: dados.len().try_into().ok()?,
        pbData: dados.as_ptr().cast_mut(),
    };
    let mut saida = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    let modo = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: a entrada só é lida, e a saída é copiada antes de voltar para o Windows.
    unsafe {
        let deu = match fechar {
            true => CryptProtectData(&entrada, null(), null(), null(), null(), modo, &mut saida),
            false => {
                let nada = null_mut();
                CryptUnprotectData(&entrada, nada, null(), null(), null(), modo, &mut saida)
            }
        };
        if deu == 0 || saida.pbData.is_null() {
            return None;
        }
        let copia = std::slice::from_raw_parts(saida.pbData, saida.cbData as usize).to_vec();
        LocalFree(saida.pbData.cast());
        Some(copia)
    }
}
