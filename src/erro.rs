use std::fmt;

#[derive(Debug)]
pub enum Erro {
    Rede(reqwest::Error),
    /// O Spotify respondeu com erro. `motivo` é o código dele (ex.: PREMIUM_REQUIRED), quando vem.
    Api {
        status: u16,
        motivo: String,
        mensagem: String,
    },
    Login(String),
    Arquivo(std::io::Error),
    Entrada(String),
    /// O `spotify_cli.exe` não existe, não respondeu ou recusou.
    Programa(String),
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::Rede(e) => write!(f, "falha de rede: {e}"),
            Erro::Api {
                status,
                motivo,
                mensagem,
            } => match motivo.as_str() {
                "PREMIUM_REQUIRED" => write!(f, "a conta precisa ser Spotify Premium"),
                "NO_ACTIVE_DEVICE" => {
                    write!(f, "nenhum aparelho ativo: dê play em algo no Spotify")
                }
                "QUOTA_EXCEEDED" => write!(f, "cota da API do Spotify esgotada, tente mais tarde"),
                "" | "UNKNOWN" if *status == 403 => {
                    write!(f, "o Spotify recusou o comando ({mensagem})")
                }
                _ if *status >= 500 => write!(
                    f,
                    "Spotify com problemas agora (erro {status}), tente daqui a pouco"
                ),
                "" if mensagem.is_empty() => write!(f, "Spotify respondeu {status}"),
                "" => write!(f, "Spotify respondeu {status}: {mensagem}"),
                m => write!(f, "Spotify respondeu {status} ({m}): {mensagem}"),
            },
            Erro::Login(m) => write!(f, "login: {m}"),
            Erro::Arquivo(e) => write!(f, "arquivo: {e}"),
            Erro::Entrada(m) | Erro::Programa(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Erro {}

impl From<reqwest::Error> for Erro {
    fn from(e: reqwest::Error) -> Self {
        Erro::Rede(e)
    }
}

impl From<std::io::Error> for Erro {
    fn from(e: std::io::Error) -> Self {
        Erro::Arquivo(e)
    }
}
