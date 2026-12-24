//! Login salvo fora da pasta do projeto (%APPDATA%\spotirust), para o token nunca ir junto com o código.
//! A pasta ficou com o nome antigo do app: trocar obrigaria a entrar no Spotify de novo.
use crate::erro::Erro;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Config {
    pub client_id: String,
    pub refresh_token: String,
    /// O que foi autorizado neste login.
    #[serde(default)]
    pub permissoes: String,
}

pub fn caminho_padrao() -> Result<PathBuf, Erro> {
    let base = std::env::var_os("APPDATA")
        .ok_or_else(|| Erro::Login("a variável APPDATA não existe".into()))?;
    Ok(PathBuf::from(base).join("spotirust").join("config.json"))
}

/// `None` se ainda não há login salvo ou se o arquivo está ilegível (aí basta logar de novo).
pub fn carregar(caminho: &Path) -> Option<Config> {
    serde_json::from_str(&std::fs::read_to_string(caminho).ok()?).ok()
}

pub fn salvar(caminho: &Path, config: &Config) -> Result<(), Erro> {
    gravar(caminho, config)
}

/// Guarda como JSON, criando a pasta se precisar.
pub fn gravar(caminho: &Path, valor: &impl Serialize) -> Result<(), Erro> {
    if let Some(pasta) = caminho.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    let texto = serde_json::to_string_pretty(valor).expect("sempre vira JSON");
    // Grava ao lado e renomeia: se o app cair no meio, o arquivo antigo continua inteiro.
    let temporario = caminho.with_extension("tmp");
    std::fs::write(&temporario, texto)?;
    std::fs::rename(&temporario, caminho)?;
    Ok(())
}
