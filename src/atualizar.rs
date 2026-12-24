//! Procura uma versão nova do Unjam no GitHub, baixa e põe no lugar da atual.
use crate::erro::Erro;
use reqwest::StatusCode;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

pub const VERSAO: &str = env!("CARGO_PKG_VERSION");
/// Onde ficam todas as versões, para quem quiser baixar à mão.
pub const PAGINA: &str = "https://github.com/Khaelzk/unjam/releases/latest";

const API: &str = "https://api.github.com/repos/Khaelzk/unjam/releases/latest";
const ARQUIVOS: &str = "https://github.com/Khaelzk/unjam/releases/download/";
/// O nome do programa em cada versão publicada.
const PROGRAMA: &str = "Unjam.exe";
const MAXIMO: u64 = 200 << 20;
const LIMITE_SEM_DADOS: Duration = Duration::from_secs(20);

/// O programa que deve abrir quando este fechar.
static REABRIR: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq)]
pub struct Nova {
    pub versao: String,
    /// O que mudou, como foi escrito no GitHub.
    pub notas: String,
    endereco: String,
    /// O SHA-256 que o GitHub calculou do arquivo.
    resumo: String,
    tamanho: u64,
}

/// `None` se a versão deste programa já é a mais nova.
pub async fn procurar() -> Result<Option<Nova>, Erro> {
    let pedido = cliente()?
        .get(API)
        .header("Accept", "application/vnd.github+json");
    let resposta = pedido.send().await?;
    match resposta.status() {
        StatusCode::OK => ler(&resposta.json().await?, VERSAO),
        // Ainda não tem nenhuma versão publicada.
        StatusCode::NOT_FOUND => Ok(None),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            let texto = "o GitHub pediu para esperar um pouco: tente de novo mais tarde";
            Err(Erro::Programa(texto.into()))
        }
        outro => Err(Erro::Programa(format!(
            "o GitHub respondeu {}",
            outro.as_u16()
        ))),
    }
}

fn cliente() -> Result<reqwest::Client, Erro> {
    Ok(reqwest::Client::builder()
        .https_only(true)
        // O GitHub só responde a quem diz um nome.
        .user_agent("Unjam")
        .connect_timeout(LIMITE_SEM_DADOS)
        .read_timeout(LIMITE_SEM_DADOS)
        .build()?)
}

fn ler(publicada: &Value, atual: &str) -> Result<Option<Nova>, Erro> {
    let texto = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let versao = texto(&publicada["tag_name"]);
    let versao = versao.trim_start_matches('v');
    let estranha = || Erro::Programa("a versão publicada no GitHub veio incompleta".into());
    if numeros(versao).ok_or_else(estranha)? <= numeros(atual).ok_or_else(estranha)? {
        return Ok(None);
    }
    let arquivos = publicada["assets"].as_array().ok_or_else(estranha)?;
    let arquivo = arquivos.iter().find(|a| a["name"] == PROGRAMA);
    let arquivo = arquivo.ok_or_else(estranha)?;
    let endereco = texto(&arquivo["browser_download_url"]);
    let resumo = texto(&arquivo["digest"]).to_lowercase();
    let resumo = resumo.strip_prefix("sha256:").ok_or_else(estranha)?;
    let tamanho = arquivo["size"].as_u64().unwrap_or(0);
    if !endereco.starts_with(ARQUIVOS) || resumo.len() != 64 || !(1..=MAXIMO).contains(&tamanho) {
        return Err(estranha());
    }
    Ok(Some(Nova {
        versao: versao.to_string(),
        notas: texto(&publicada["body"]).trim().to_string(),
        endereco,
        resumo: resumo.to_string(),
        tamanho,
    }))
}

fn numeros(versao: &str) -> Option<[u32; 3]> {
    let mut partes = versao.split('.').map(|p| p.parse().ok());
    let numeros = [partes.next()??, partes.next()??, partes.next()??];
    partes.next().is_none().then_some(numeros)
}

/// Baixa a versão nova e a põe no lugar deste programa. Ela só passa a valer quando ele reabre.
pub async fn instalar(nova: &Nova, andou: impl Fn(u8)) -> Result<(), Erro> {
    let programa = std::env::current_exe()?;
    let pacote = baixar(nova, andou).await?;
    trocar(&programa, &pacote)?;
    *REABRIR.lock().unwrap() = Some(programa);
    Ok(())
}

async fn baixar(nova: &Nova, andou: impl Fn(u8)) -> Result<Vec<u8>, Erro> {
    let resposta = cliente()?.get(&nova.endereco).send().await?;
    let mut resposta = resposta.error_for_status()?;
    let mut pacote = Vec::with_capacity(nova.tamanho as usize);
    while let Some(pedaco) = resposta.chunk().await? {
        pacote.extend_from_slice(&pedaco);
        if pacote.len() as u64 > nova.tamanho {
            break;
        }
        andou((pacote.len() as u64 * 100 / nova.tamanho) as u8);
    }
    conferir(&pacote, nova)?;
    Ok(pacote)
}

fn conferir(pacote: &[u8], nova: &Nova) -> Result<(), Erro> {
    let resumo = Sha256::digest(pacote);
    let resumo: String = resumo.iter().map(|b| format!("{b:02x}")).collect();
    if pacote.len() as u64 != nova.tamanho || resumo != nova.resumo {
        let texto = "a versão nova veio estragada: tente de novo";
        return Err(Erro::Programa(texto.into()));
    }
    Ok(())
}

fn ao_lado(programa: &Path, fim: &str) -> PathBuf {
    let mut nome = OsString::from(programa);
    nome.push(fim);
    nome.into()
}

/// O Windows não deixa escrever por cima de um programa aberto, mas deixa mudar o nome dele.
fn trocar(programa: &Path, pacote: &[u8]) -> Result<(), Erro> {
    let (nova, velha) = (ao_lado(programa, ".nova"), ao_lado(programa, ".velha"));
    let trocado = std::fs::write(&nova, pacote).and_then(|()| {
        let _ = std::fs::remove_file(&velha);
        std::fs::rename(programa, &velha)?;
        std::fs::rename(&nova, programa).inspect_err(|_| {
            // Sem a nova no lugar, a de antes volta.
            let _ = std::fs::rename(&velha, programa);
        })
    });
    trocado.map_err(|e| {
        let _ = std::fs::remove_file(&nova);
        let texto = format!("não deu para trocar o programa nesta pasta: {e}");
        Erro::Programa(texto)
    })
}

/// Chamado quando a janela já fechou: abre a versão nova, se uma acabou de ser instalada.
pub fn reabrir() {
    if let Some(programa) = REABRIR.lock().unwrap().take() {
        let _ = std::process::Command::new(programa).spawn();
    }
}

/// Apaga a versão de antes, que ainda pode estar fechando.
pub fn limpar() {
    let Ok(programa) = std::env::current_exe() else {
        return;
    };
    let velha = ao_lado(&programa, ".velha");
    if !velha.exists() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..30 {
            if std::fs::remove_file(&velha).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}
