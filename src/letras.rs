//! As letras, do LRCLIB (<https://lrclib.net>): uma base livre, sem login e sem chave.
//! Ele recebe só o nome da música, o artista, o álbum e a duração, nada da conta.
use crate::erro::Erro;
use crate::spotify::Faixa;
use reqwest::{StatusCode, header};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::OnceCell;

const API: &str = "https://lrclib.net/api";
/// O LRCLIB pede que cada programa diga um nome.
const NOME: &str = "music-player/1.0";
/// Acima desta diferença de duração, em segundos, os tempos são de outra gravação.
const MESMA_GRAVACAO: f64 = 3.0;
/// Se não der para perguntar, quanto esperar antes de tentar de novo, em segundos.
const ESPERA: u64 = 30;

#[derive(Debug, Clone, PartialEq)]
pub struct Letra {
    pub linhas: Vec<String>,
    /// Quando cada linha começa, em milésimos. Vazio se a letra não acompanha a música.
    pub tempos: Vec<u64>,
}

impl Letra {
    /// A linha que está sendo cantada.
    pub fn atual(&self, ms: u64) -> Option<usize> {
        self.tempos.partition_point(|t| *t <= ms).checked_sub(1)
    }

    /// Quanto falta para a próxima linha.
    pub fn falta_ms(&self, ms: u64) -> Option<u64> {
        let proxima = self.tempos.iter().find(|t| **t > ms)?;
        Some(proxima - ms)
    }

    fn com_tempos(texto: &str) -> Option<Letra> {
        let mut linhas: Vec<(u64, String)> = Vec::new();
        for linha in texto.lines() {
            // A mesma linha pode vir com vários tempos, um para cada vez que é cantada.
            let (mut resto, mut tempos) = (linha.trim(), Vec::new());
            while let Some((dentro, depois)) =
                resto.strip_prefix('[').and_then(|r| r.split_once(']'))
            {
                let Some(ms) = em_ms(dentro) else { break };
                tempos.push(ms);
                resto = depois.trim_start();
            }
            linhas.extend(tempos.into_iter().map(|ms| (ms, resto.trim().to_string())));
        }
        linhas.sort_by_key(|(ms, _)| *ms);
        // Uma pausa vale uma nota só, e nenhuma no fim.
        linhas.dedup_by(|b, a| a.1.is_empty() && b.1.is_empty());
        if linhas.last().is_some_and(|(_, l)| l.is_empty()) {
            linhas.pop();
        }
        let (tempos, linhas): (Vec<u64>, Vec<String>) = linhas.into_iter().unzip();
        (!linhas.is_empty()).then_some(Letra { linhas, tempos })
    }

    fn sem_tempos(texto: &str) -> Option<Letra> {
        let linhas: Vec<String> = texto.trim().lines().map(|l| l.trim().into()).collect();
        let tempos = Vec::new();
        (!linhas.is_empty()).then_some(Letra { linhas, tempos })
    }

    /// `mesma` diz se é a mesma gravação: só então os tempos servem.
    fn de_json(v: &Value, mesma: bool) -> Option<Letra> {
        let com_tempos = v["syncedLyrics"].as_str().filter(|_| mesma);
        com_tempos
            .and_then(Letra::com_tempos)
            .or_else(|| Letra::sem_tempos(v["plainLyrics"].as_str()?))
    }
}

/// `02:31.50` em milésimos.
fn em_ms(tempo: &str) -> Option<u64> {
    let (minutos, segundos) = tempo.split_once(':')?;
    let minutos: u64 = minutos.parse().ok()?;
    let segundos: f64 = segundos.replace(':', ".").parse().ok()?;
    (0.0..60.0)
        .contains(&segundos)
        .then(|| minutos * 60_000 + (segundos * 1000.0).round() as u64)
}

/// Sem o que só o Spotify escreve no nome: quem participa e o ano da remasterização.
fn nome_limpo(nome: &str) -> &str {
    let minusculo = nome.to_ascii_lowercase();
    let participa = ["(feat", "[feat", "(with ", "(part.", "(ft"];
    let mut fim = participa
        .iter()
        .filter_map(|p| minusculo.find(p))
        .min()
        .unwrap_or(nome.len());
    if let Some(traco) = minusculo.find(" - ")
        && minusculo[traco..].contains("remaster")
    {
        fim = fim.min(traco);
    }
    match nome[..fim].trim() {
        "" => nome,
        limpo => limpo,
    }
}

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

#[derive(Default)]
pub struct Letras {
    http: OnceCell<reqwest::Client>,
}

impl Letras {
    /// `Ok(None)` quando ninguém escreveu a letra ainda, ou a música é só instrumental.
    pub async fn buscar(&self, faixa: &Faixa) -> Result<Option<Letra>, Falha> {
        let nome = nome_limpo(&faixa.nome);
        let artista = match &faixa.artista {
            Some(artista) => artista.nome.as_str(),
            None => faixa.artistas.split(", ").next().unwrap_or_default(),
        };
        let duracao = faixa.duracao_ms as f64 / 1000.0;
        let segundos = duracao.round().to_string();
        let mut filtros = vec![
            ("track_name", nome),
            ("artist_name", artista),
            ("duration", &segundos),
        ];
        filtros.extend(faixa.album.as_deref().map(|album| ("album_name", album)));
        let exata = self.consultar("/get", &filtros).await?;
        if exata["instrumental"] == true {
            return Ok(None);
        }
        let exata = Letra::de_json(&exata, true);
        if exata.as_ref().is_some_and(|l| !l.tempos.is_empty()) {
            return Ok(exata);
        }
        // Em outro disco, a mesma gravação pode estar com os tempos.
        let filtros = [("track_name", nome), ("artist_name", artista)];
        let achadas = self.consultar("/search", &filtros).await?;
        let achadas = achadas.as_array().map(Vec::as_slice).unwrap_or_default();
        let longe = |v: &Value| (v["duration"].as_f64().unwrap_or(f64::MAX) - duracao).abs();
        let mut achadas: Vec<&Value> = achadas.iter().collect();
        achadas.sort_by(|a, b| longe(a).total_cmp(&longe(b)));
        let letras = achadas
            .iter()
            .filter_map(|v| Letra::de_json(v, longe(v) <= MESMA_GRAVACAO));
        let (com_tempos, sem): (Vec<_>, Vec<_>) = letras.partition(|l| !l.tempos.is_empty());
        let melhor = com_tempos.into_iter().next().or(exata);
        Ok(melhor.or_else(|| sem.into_iter().next()))
    }

    /// Devolve vazio quando ele não tem a música.
    async fn consultar(&self, rota: &str, filtros: &[(&str, &str)]) -> Result<Value, Falha> {
        let montar = || async {
            reqwest::Client::builder()
                .user_agent(NOME)
                .timeout(Duration::from_secs(15))
                .build()
        };
        let http = self.http.get_or_try_init(montar).await?;
        let pedido = http.get(format!("{API}{rota}")).query(filtros);
        let resposta = pedido.send().await?;
        if resposta.status() == StatusCode::NOT_FOUND {
            return Ok(Value::Null);
        }
        let espera = resposta.headers().get(header::RETRY_AFTER);
        let espera = espera.and_then(|v| v.to_str().ok()?.parse().ok());
        match resposta.error_for_status() {
            Ok(resposta) => Ok(resposta.json().await?),
            Err(e) => Err(Falha {
                erro: e.into(),
                espera: espera.unwrap_or(0).max(ESPERA),
            }),
        }
    }
}
