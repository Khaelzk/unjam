//! O gênero de cada artista, pela busca da Apple (iTunes): sem login e sem chave. O Spotify deixou
//! de contar. Ela recebe só o nome do artista, e só quando alguém abre o filtro de gêneros.
use crate::config;
use crate::erro::Erro;
use reqwest::header;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::OnceCell;

const API: &str = "https://itunes.apple.com/search";
const NOME: &str = "music-player/1.0";
/// Em que país procurar: é o que faz os nomes dos gêneros virem em português.
const PAIS: &str = "BR";
/// Quantos parecidos olhar até achar um com o mesmo nome.
const PARECIDOS: &str = "5";
/// Quando ela pede calma sem dizer quanto, em segundos.
const ESPERA: u64 = 20;

/// Não deu para perguntar; vale tentar de novo depois de `espera` segundos.
#[derive(Debug)]
pub struct Falha {
    pub erro: Erro,
    pub espera: u64,
}

impl From<reqwest::Error> for Falha {
    fn from(e: reqwest::Error) -> Falha {
        Falha {
            erro: e.into(),
            espera: ESPERA,
        }
    }
}

/// O que já foi respondido, também das outras vezes que o app abriu.
#[derive(Default)]
pub struct Generos {
    http: OnceCell<reqwest::Client>,
    arquivo: Option<PathBuf>,
    /// `None` para quem ela não conhece, e aí não adianta perguntar de novo.
    lidos: Mutex<HashMap<String, Option<String>>>,
}

impl Generos {
    pub fn em(arquivo: Option<PathBuf>) -> Generos {
        let texto = arquivo
            .as_ref()
            .and_then(|a| std::fs::read_to_string(a).ok());
        let lidos = texto.and_then(|t| serde_json::from_str(&t).ok());
        Generos {
            arquivo,
            lidos: Mutex::new(lidos.unwrap_or_default()),
            ..Default::default()
        }
    }

    /// `None` se ainda não perguntou; `Some(None)` se ninguém sabe.
    pub fn de(&self, artista: &str) -> Option<Option<String>> {
        let lidos = self.lidos.lock().unwrap_or_else(|e| e.into_inner());
        lidos.get(&chave(artista)).cloned()
    }

    pub async fn buscar(&self, artista: &str) -> Result<(), Falha> {
        let montar = || async {
            reqwest::Client::builder()
                .user_agent(NOME)
                .timeout(Duration::from_secs(10))
                .build()
        };
        let http = self.http.get_or_try_init(montar).await?;
        let filtros = [
            ("term", artista),
            ("country", PAIS),
            ("media", "music"),
            ("entity", "musicArtist"),
            ("limit", PARECIDOS),
        ];
        let resposta = http.get(API).query(&filtros).send().await?;
        let espera = resposta.headers().get(header::RETRY_AFTER);
        let espera = espera.and_then(|v| v.to_str().ok()?.parse().ok());
        let resposta = resposta.error_for_status().map_err(|e| Falha {
            erro: e.into(),
            espera: espera.unwrap_or(0).max(ESPERA),
        })?;
        let genero = genero(&resposta.json().await?, artista);
        let mut lidos = self.lidos.lock().unwrap_or_else(|e| e.into_inner());
        lidos.insert(chave(artista), genero);
        Ok(())
    }

    /// Só uma comodidade: sem isto, na próxima vez ele pergunta de novo.
    pub fn guardar(&self) {
        if let Some(arquivo) = &self.arquivo {
            let lidos = self.lidos.lock().unwrap_or_else(|e| e.into_inner());
            let _ = config::gravar(arquivo, &*lidos);
        }
    }
}

/// Pontos, espaços e acentos mudam de um serviço para o outro.
fn chave(artista: &str) -> String {
    let nome = crate::janela::simples(artista);
    let letras: String = nome.chars().filter(|c| c.is_alphanumeric()).collect();
    // Há nomes só de símbolos.
    if letras.is_empty() { nome } else { letras }
}

/// O do artista com o mesmo nome: um parecido traria o gênero de outra pessoa.
fn genero(resposta: &Value, artista: &str) -> Option<String> {
    let achados = resposta["results"].as_array()?;
    let mesmo = |a: &&Value| {
        a["artistName"]
            .as_str()
            .is_some_and(|n| chave(n) == chave(artista))
    };
    let genero = achados.iter().find(mesmo)?["primaryGenreName"].as_str()?;
    Some(genero.to_string())
}
