//! Login da conta do anfitrião: OAuth com PKCE, que dispensa client secret.
use crate::erro::Erro;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::Url;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

pub const URL_TOKEN: &str = "https://accounts.spotify.com/api/token";
const URL_AUTORIZAR: &str = "https://accounts.spotify.com/authorize";
pub const REDIRECT_URI: &str = "http://127.0.0.1:8888/callback";
/// Mudou aqui, o app pede autorização de novo (ver `login`).
pub const PERMISSOES: &str = "user-read-playback-state user-modify-playback-state \
    user-library-read user-library-modify user-top-read user-read-recently-played \
    playlist-read-private playlist-read-collaborative \
    playlist-modify-private playlist-modify-public";
const ESPERA_LOGIN: Duration = Duration::from_secs(300);

pub struct Token {
    pub acesso: String,
    pub renovacao: String,
    pub expira_em: Instant,
}

#[derive(Deserialize)]
struct RespostaToken {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

/// O que se pede ao Spotify num login, e para onde o navegador volta com a resposta.
pub struct Pedido<'a> {
    pub client_id: &'a str,
    pub permissoes: &'a str,
    pub volta: &'a str,
    /// Mostra a página até para quem já autorizou, para a pessoa ver com qual conta está.
    pub confirmar: bool,
}

/// Abre o navegador, espera a pessoa autorizar e devolve o token.
pub async fn entrar(http: &reqwest::Client, pedido: &Pedido<'_>) -> Result<Token, Erro> {
    let verificador = aleatorio();
    let estado = aleatorio();
    // Escuta antes de abrir o navegador, para não perder um retorno rápido.
    let volta = Url::parse(pedido.volta).expect("endereço fixo e válido");
    let endereco = volta.authority();
    let ouvinte = TcpListener::bind(endereco).await.map_err(|e| {
        Erro::Login(format!(
            "não consegui usar {endereco} (outra cópia do app aberta?): {e}"
        ))
    })?;

    let url = url_autorizar(pedido, &verificador, &estado);
    open::that_detached(url.as_str())
        .map_err(|e| Erro::Login(format!("não consegui abrir o navegador: {e}")))?;

    let codigo = timeout(
        ESPERA_LOGIN,
        esperar_codigo(&ouvinte, volta.path(), &estado),
    )
    .await
    .map_err(|_| Erro::Login("passaram 5 minutos sem autorização".into()))??;

    let dados = [
        ("grant_type", "authorization_code"),
        ("code", &codigo),
        ("redirect_uri", pedido.volta),
        ("client_id", pedido.client_id),
        ("code_verifier", &verificador),
    ];
    pedir_token(http, URL_TOKEN, &dados, None).await
}

pub async fn renovar(
    http: &reqwest::Client,
    url: &str,
    client_id: &str,
    renovacao: &str,
) -> Result<Token, Erro> {
    let dados = [
        ("grant_type", "refresh_token"),
        ("refresh_token", renovacao),
        ("client_id", client_id),
    ];
    pedir_token(http, url, &dados, Some(renovacao)).await
}

async fn pedir_token(
    http: &reqwest::Client,
    url: &str,
    dados: &[(&str, &str)],
    renovacao_atual: Option<&str>,
) -> Result<Token, Erro> {
    let resposta = http.post(url).form(dados).send().await?;
    let status = resposta.status();
    if !status.is_success() {
        let corpo: serde_json::Value = resposta.json().await.unwrap_or_default();
        let texto = |campo: &str| corpo[campo].as_str().unwrap_or_default().to_string();
        return Err(Erro::Api {
            status: status.as_u16(),
            motivo: texto("error"),
            mensagem: texto("error_description"),
        });
    }
    let r: RespostaToken = resposta.json().await?;
    // O Spotify nem sempre manda um refresh token novo; quando não manda, o atual continua valendo.
    let renovacao = r
        .refresh_token
        .or_else(|| renovacao_atual.map(str::to_string))
        .ok_or_else(|| Erro::Login("o Spotify não devolveu refresh token".into()))?;
    Ok(Token {
        acesso: r.access_token,
        renovacao,
        expira_em: Instant::now() + Duration::from_secs(r.expires_in),
    })
}

fn aleatorio() -> String {
    let mut bytes = [0u8; 48];
    getrandom::fill(&mut bytes).expect("o sistema não forneceu números aleatórios");
    URL_SAFE_NO_PAD.encode(bytes)
}

fn desafio(verificador: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verificador.as_bytes()))
}

fn url_autorizar(pedido: &Pedido, verificador: &str, estado: &str) -> Url {
    let desafio = desafio(verificador);
    let parametros = [
        ("client_id", pedido.client_id),
        ("response_type", "code"),
        ("redirect_uri", pedido.volta),
        ("scope", pedido.permissoes),
        ("state", estado),
        ("code_challenge_method", "S256"),
        ("code_challenge", &desafio),
        (
            "show_dialog",
            if pedido.confirmar { "true" } else { "false" },
        ),
    ];
    Url::parse_with_params(URL_AUTORIZAR, parametros).expect("URL fixa e válida")
}

#[derive(Debug, PartialEq)]
enum Retorno {
    Codigo(String),
    Recusado(String),
    /// Favicon, conexão vazia ou um `state` que não é o nosso.
    Ignorar,
}

fn ler_retorno(pedido: &str, caminho: &str, estado: &str) -> Retorno {
    let Some(alvo) = pedido
        .strip_prefix("GET ")
        .and_then(|r| r.split_whitespace().next())
    else {
        return Retorno::Ignorar;
    };
    let Ok(url) = Url::parse(&format!("http://127.0.0.1{alvo}")) else {
        return Retorno::Ignorar;
    };
    let valor = |nome: &str| {
        url.query_pairs()
            .find(|(n, _)| n == nome)
            .map(|(_, v)| v.into_owned())
    };
    if url.path() != caminho || valor("state").as_deref() != Some(estado) {
        return Retorno::Ignorar;
    }
    match (valor("code"), valor("error")) {
        (Some(codigo), _) => Retorno::Codigo(codigo),
        (None, Some(erro)) => Retorno::Recusado(erro),
        (None, None) => Retorno::Ignorar,
    }
}

async fn esperar_codigo(
    ouvinte: &TcpListener,
    caminho: &str,
    estado: &str,
) -> Result<String, Erro> {
    loop {
        let (mut conexao, _) = ouvinte.accept().await?;
        // Navegadores abrem conexões que não mandam nada; não dá para ficar preso nelas.
        let Ok(Ok(pedido)) = timeout(Duration::from_secs(3), ler_pedido(&mut conexao)).await else {
            continue;
        };
        match ler_retorno(&pedido, caminho, estado) {
            Retorno::Codigo(codigo) => {
                responder(
                    &mut conexao,
                    "200 OK",
                    "Pronto! Pode fechar esta aba e voltar ao app.",
                )
                .await;
                return Ok(codigo);
            }
            Retorno::Recusado(erro) => {
                responder(&mut conexao, "200 OK", "Login cancelado. Volte ao app.").await;
                return Err(Erro::Login(format!("autorização recusada ({erro})")));
            }
            Retorno::Ignorar => responder(&mut conexao, "404 Not Found", "Nada aqui.").await,
        }
    }
}

async fn ler_pedido(conexao: &mut TcpStream) -> std::io::Result<String> {
    let mut dados = Vec::new();
    let mut parte = [0u8; 2048];
    while dados.len() < 16 * 1024 && !dados.windows(4).any(|j| j == b"\r\n\r\n") {
        let lidos = conexao.read(&mut parte).await?;
        if lidos == 0 {
            break;
        }
        dados.extend_from_slice(&parte[..lidos]);
    }
    Ok(String::from_utf8_lossy(&dados).into_owned())
}

/// Melhor esforço: se o navegador já fechou a conexão, o login não depende disso.
async fn responder(conexao: &mut TcpStream, status: &str, texto: &str) {
    let corpo = format!("<!doctype html><meta charset=utf-8><title>Unjam</title><p>{texto}</p>");
    let resposta = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
        corpo.len()
    );
    let _ = conexao.write_all(resposta.as_bytes()).await;
    let _ = conexao.shutdown().await;
}
