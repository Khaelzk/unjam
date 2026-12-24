//! Pergunta ao Windows quem assinou um programa.
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Security::Cryptography::{
    CERT_CONTEXT, CERT_NAME_ATTR_TYPE, CertGetNameStringW, szOID_ORGANIZATION_NAME,
};
use windows_sys::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData,
    WinVerifyTrust,
};

/// A empresa que assinou o programa. `None` se não tem assinatura, se o Windows não confia nela ou
/// se o arquivo mudou depois de assinado. Pode demorar: o Windows às vezes consulta a internet.
pub fn quem_assinou(programa: &Path) -> Option<String> {
    let caminho: Vec<u16> = programa.as_os_str().encode_wide().chain([0]).collect();
    let mut arquivo = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: caminho.as_ptr(),
        ..Default::default()
    };
    let mut pedido = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &raw mut arquivo,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut acao = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let mut perguntar = |pedido: &mut WINTRUST_DATA| {
        // SAFETY: `pedido`, `arquivo` e `caminho` vivem até o fim da função, e cada estrutura diz o
        // próprio tamanho.
        unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut acao, (&raw mut *pedido).cast()) }
    };
    let confiavel = perguntar(&mut pedido) == 0;
    // SAFETY: o resultado só é solto no pedido abaixo, depois que o nome já foi copiado.
    let empresa = confiavel.then(|| unsafe { empresa(&pedido) }).flatten();
    // Mesmo quando a resposta é não, o Windows guarda o resultado até alguém o soltar.
    pedido.dwStateAction = WTD_STATEACTION_CLOSE;
    perguntar(&mut pedido);
    empresa
}

/// SAFETY: `pedido` tem que ter o resultado de uma conferência que ainda não foi solta.
unsafe fn empresa(pedido: &WINTRUST_DATA) -> Option<String> {
    // SAFETY: cada ponteiro sai do anterior, e só é seguido se o Windows o preencheu.
    unsafe {
        let resultado = WTHelperProvDataFromStateData(pedido.hWVTStateData);
        if resultado.is_null() {
            return None;
        }
        let quem = WTHelperGetProvSignerFromChain(resultado, 0, 0, 0);
        if quem.is_null() {
            return None;
        }
        let certificado = WTHelperGetProvCertFromChain(quem, 0).as_ref()?;
        nome_da_empresa(certificado.pCert)
    }
}

/// SAFETY: `certificado` tem que ser nulo ou um certificado ainda aberto.
unsafe fn nome_da_empresa(certificado: *const CERT_CONTEXT) -> Option<String> {
    if certificado.is_null() {
        return None;
    }
    let mut nome = [0u16; 256];
    // SAFETY: o tamanho passado é o do próprio `nome`, e o campo pedido é um texto fixo.
    let escrito = unsafe {
        CertGetNameStringW(
            certificado,
            CERT_NAME_ATTR_TYPE,
            0,
            szOID_ORGANIZATION_NAME.cast::<c_void>(),
            nome.as_mut_ptr(),
            nome.len() as u32,
        )
    };
    // A conta inclui o zero do fim; sem o campo, o Windows devolve só ele.
    let letras = nome.get(..(escrito as usize).checked_sub(1)?)?;
    (!letras.is_empty()).then(|| String::from_utf16_lossy(letras))
}
