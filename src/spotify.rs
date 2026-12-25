//! Os poucos comandos da API do Spotify de que o app precisa.
use crate::auth::{self, Token};
use crate::config::{self, Config};
use crate::erro::Erro;
use crate::nucleo::{Modos, Pedido};
use reqwest::{Method, Response, StatusCode, header};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const API: &str = "https://api.spotify.com/v1";
const FOLGA_TOKEN: Duration = Duration::from_secs(60);
const MAX_TENTATIVAS: u32 = 3;
/// Acima disso não vale esperar calado: melhor mostrar o erro.
const ESPERA_MAXIMA: u64 = 10;
pub const PAGINA: u64 = 50;
/// O máximo que o Spotify entrega por vez numa busca, para um app como este.
const LIMITE_DA_BUSCA: &str = "10";
const MAX_PLAYLISTS: u64 = 200;
/// Até que lugar ler as mais ouvidas de cada período.
const FUNDO_DO_RANKING: u64 = 200;
/// Capas menores que isso ficam borradas no mural.
const LARGURA_CAPA: u64 = 300;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Faixa {
    pub id: String,
    pub uri: String,
    pub nome: String,
    pub artistas: String,
    #[serde(default)]
    pub album: Option<String>,
    pub duracao_ms: u64,
    pub capa: Option<String>,
    #[serde(default)]
    pub album_id: Option<String>,
    /// O primeiro dos artistas.
    #[serde(default)]
    pub artista: Option<Referencia>,
    /// Tem letra explícita.
    #[serde(default)]
    pub explicita: bool,
    /// Quando entrou na playlist ou nas curtidas, como o Spotify escreve.
    #[serde(skip)]
    pub adicionada: Option<String>,
    /// O Spotify às vezes troca a faixa por outra versão disponível no país; este é o id pedido.
    #[serde(skip)]
    pub id_original: Option<String>,
}

/// O bastante para abrir a página de um artista.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Referencia {
    pub id: String,
    pub nome: String,
}

impl Faixa {
    fn de_json(v: &Value) -> Option<Faixa> {
        let artistas: Vec<&str> = v["artists"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect())
            .unwrap_or_default();
        Some(Faixa {
            id: v["id"].as_str()?.to_string(),
            uri: v["uri"].as_str()?.to_string(),
            nome: v["name"].as_str()?.to_string(),
            artistas: artistas.join(", "),
            album: v["album"]["name"].as_str().map(str::to_string),
            duracao_ms: v["duration_ms"].as_u64()?,
            capa: capa(&v["album"]["images"]),
            album_id: v["album"]["id"].as_str().map(str::to_string),
            artista: v["artists"][0]["id"].as_str().map(|id| Referencia {
                id: id.to_string(),
                nome: artistas.first().copied().unwrap_or_default().to_string(),
            }),
            explicita: v["explicit"].as_bool().unwrap_or(false),
            adicionada: None,
            id_original: v["linked_from"]["id"].as_str().map(str::to_string),
        })
    }

    /// Compara também por nome: em videoclipe ou versão regional, o Spotify muda o id e a duração.
    pub fn mesma_que(&self, outra: &Faixa) -> bool {
        self.id == outra.id
            || self.id_original.as_ref() == Some(&outra.id)
            || outra.id_original.as_ref() == Some(&self.id)
            || (!self.nome.is_empty() && self.nome == outra.nome && self.artistas == outra.artistas)
    }

    pub fn titulo(&self) -> String {
        format!("{} - {}", self.nome, self.artistas)
    }

    pub fn primeiro_artista(&self) -> &str {
        match &self.artista {
            Some(artista) => &artista.nome,
            None => self.artistas.split(", ").next().unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Estado {
    pub tocando: bool,
    pub progresso_ms: u64,
    pub faixa: Option<Faixa>,
    pub aparelho: String,
    /// De 0 a 100. `None` se o aparelho não deixa mudar o volume por aqui.
    pub volume: Option<u8>,
    /// URI da playlist, álbum ou artista de onde a música veio.
    pub contexto: Option<String>,
    pub modos: Modos,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Repetir {
    #[default]
    Nada,
    Tudo,
    Uma,
}

impl Repetir {
    /// O do próximo clique.
    pub fn proximo(self) -> Repetir {
        match self {
            Repetir::Nada => Repetir::Tudo,
            Repetir::Tudo => Repetir::Uma,
            Repetir::Uma => Repetir::Nada,
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Repetir::Nada => "desligado",
            Repetir::Tudo => "a lista",
            Repetir::Uma => "esta música",
        }
    }

    fn na_api(self) -> &'static str {
        match self {
            Repetir::Nada => "off",
            Repetir::Tudo => "context",
            Repetir::Uma => "track",
        }
    }

    fn da_api(texto: Option<&str>) -> Repetir {
        match texto {
            Some("context") => Repetir::Tudo,
            Some("track") => Repetir::Uma,
            _ => Repetir::Nada,
        }
    }
}

/// Onde a música pode tocar: este PC, o celular, uma caixa de som.
#[derive(Debug, Clone, PartialEq)]
pub struct Aparelho {
    pub id: String,
    pub nome: String,
    pub computador: bool,
    pub ativo: bool,
}

impl Estado {
    /// Quanto falta para a música atual acabar.
    pub fn falta_ms(&self) -> Option<u64> {
        self.faixa
            .as_ref()
            .map(|f| f.duracao_ms.saturating_sub(self.progresso_ms))
    }
}

#[derive(Debug, Clone)]
pub struct Pagina<T = Faixa> {
    pub itens: Vec<T>,
    /// De onde continuar, se houver mais.
    pub proximo: Option<u64>,
    /// Quantas existem ao todo, quando o Spotify informa.
    pub total: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Playlist {
    pub id: String,
    pub nome: String,
    pub capa: Option<String>,
    pub total: u64,
    pub dono: String,
    /// É da pessoa conectada ou ela pode mexer: dá para acrescentar músicas.
    pub dono_id: String,
    pub colaborativa: bool,
}

impl Playlist {
    fn de_json(v: &Value) -> Option<Playlist> {
        let texto = |v: &Value| v.as_str().unwrap_or_default().to_string();
        Some(Playlist {
            id: v["id"].as_str()?.to_string(),
            nome: v["name"].as_str()?.to_string(),
            capa: capa(&v["images"]),
            // O campo mudou de nome em 2026; aceita os dois.
            total: v["items"]["total"]
                .as_u64()
                .or_else(|| v["tracks"]["total"].as_u64())
                .unwrap_or(0),
            dono: texto(&v["owner"]["display_name"]),
            dono_id: texto(&v["owner"]["id"]),
            colaborativa: v["collaborative"].as_bool().unwrap_or(false),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tipo {
    Album,
    Artista,
    Playlist,
}

impl Tipo {
    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Album => "Álbum",
            Tipo::Artista => "Artista",
            Tipo::Playlist => "Playlist",
        }
    }
}

/// Álbum, artista ou playlist, como aparece numa busca.
#[derive(Debug, Clone, PartialEq)]
pub struct Cartao {
    pub tipo: Tipo,
    pub id: String,
    pub nome: String,
    /// Artista e ano do álbum, ou o dono da playlist.
    pub detalhe: String,
    pub capa: Option<String>,
}

impl Cartao {
    pub fn uri(&self) -> String {
        let tipo = match self.tipo {
            Tipo::Album => "album",
            Tipo::Artista => "artist",
            Tipo::Playlist => "playlist",
        };
        format!("spotify:{tipo}:{}", self.id)
    }

    fn de_json(tipo: Tipo, v: &Value) -> Option<Cartao> {
        let detalhe = match tipo {
            Tipo::Album => {
                let ano = v["release_date"].as_str().and_then(|d| d.get(..4));
                let artista = v["artists"][0]["name"].as_str();
                let partes: Vec<&str> = [artista, ano].into_iter().flatten().collect();
                partes.join(" · ")
            }
            Tipo::Artista => String::new(),
            Tipo::Playlist => v["owner"]["display_name"].as_str().unwrap_or("").into(),
        };
        Some(Cartao {
            tipo,
            id: v["id"].as_str()?.to_string(),
            nome: v["name"].as_str()?.to_string(),
            detalhe,
            capa: capa(&v["images"]),
        })
    }
}

fn cartoes(tipo: Tipo, lista: &Value) -> Vec<Cartao> {
    let itens = lista.as_array().map(Vec::as_slice).unwrap_or_default();
    itens
        .iter()
        .filter_map(|v| Cartao::de_json(tipo, v))
        .collect()
}

#[derive(Debug, Clone)]
pub struct Pessoa {
    pub id: String,
    pub nome: String,
    pub foto: Option<String>,
}

pub struct Spotify {
    http: reqwest::Client,
    client_id: String,
    token: Mutex<Token>,
    arquivo: Option<PathBuf>,
}

impl Spotify {
    /// Usa o login salvo. `Ok(None)` quando é preciso logar de novo.
    pub async fn do_login_salvo(arquivo: PathBuf) -> Result<Option<Spotify>, Erro> {
        let Some(salvo) = config::carregar(&arquivo) else {
            return Ok(None);
        };
        let http = cliente_http()?;
        match auth::renovar(
            &http,
            auth::URL_TOKEN,
            &salvo.client_id,
            &salvo.refresh_token,
        )
        .await
        {
            Ok(token) => Self::montar(http, salvo.client_id, token, arquivo).map(Some),
            // Permissão revogada ou vencida.
            Err(Erro::Api {
                status: 400 | 401, ..
            }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub async fn novo_login(client_id: &str, arquivo: PathBuf) -> Result<Spotify, Erro> {
        let http = cliente_http()?;
        let pedido = auth::Pedido {
            client_id,
            permissoes: auth::PERMISSOES,
            volta: auth::REDIRECT_URI,
            confirmar: false,
        };
        let token = auth::entrar(&http, &pedido).await?;
        Self::montar(http, client_id.to_string(), token, arquivo)
    }

    fn montar(
        http: reqwest::Client,
        client_id: String,
        token: Token,
        arquivo: PathBuf,
    ) -> Result<Spotify, Erro> {
        salvar(&arquivo, &client_id, &token)?;
        Ok(Spotify {
            http,
            client_id,
            token: Mutex::new(token),
            arquivo: Some(arquivo),
        })
    }

    async fn acesso(&self) -> Result<String, Erro> {
        let mut token = self.token.lock().await;
        if Instant::now() + FOLGA_TOKEN >= token.expira_em {
            self.trocar(&mut token).await?;
        }
        Ok(token.acesso.clone())
    }

    /// Troca o token recusado, a não ser que outro pedido já tenha trocado enquanto este esperava.
    async fn renovar(&self, recusado: &str) -> Result<String, Erro> {
        let mut token = self.token.lock().await;
        if token.acesso == recusado {
            self.trocar(&mut token).await?;
        }
        Ok(token.acesso.clone())
    }

    async fn trocar(&self, token: &mut Token) -> Result<(), Erro> {
        *token = auth::renovar(
            &self.http,
            auth::URL_TOKEN,
            &self.client_id,
            &token.renovacao,
        )
        .await?;
        match &self.arquivo {
            Some(arquivo) => salvar(arquivo, &self.client_id, token),
            None => Ok(()),
        }
    }

    /// `None` quando não há nenhum aparelho ativo.
    pub async fn estado(&self) -> Result<Option<Estado>, Erro> {
        let Some(v) = self.consultar("/me/player", &[]).await? else {
            return Ok(None);
        };
        Ok(Some(Estado {
            tocando: v["is_playing"].as_bool().unwrap_or(false),
            progresso_ms: v["progress_ms"].as_u64().unwrap_or(0),
            faixa: Faixa::de_json(&v["item"]),
            aparelho: v["device"]["name"]
                .as_str()
                .unwrap_or("aparelho sem nome")
                .to_string(),
            volume: v["device"]["volume_percent"]
                .as_u64()
                .filter(|_| v["device"]["supports_volume"] != false)
                .map(|p| p.min(100) as u8),
            contexto: v["context"]["uri"].as_str().map(str::to_string),
            modos: Modos {
                aleatorio: v["shuffle_state"].as_bool().unwrap_or(false),
                repetir: Repetir::da_api(v["repeat_state"].as_str()),
            },
        }))
    }

    /// O que a API enxerga na fila do Spotify.
    pub async fn fila(&self) -> Result<Vec<Faixa>, Erro> {
        let v = self
            .consultar("/me/player/queue", &[])
            .await?
            .unwrap_or_default();
        Ok(faixas(&v["queue"]))
    }

    /// Procura no Spotify inteiro.
    pub async fn buscar(&self, texto: &str, inicio: u64) -> Result<Pagina, Erro> {
        let desde = inicio.to_string();
        let v = self.procurar(texto, "track", &desde).await?;
        let v = &v["tracks"];
        Ok(Pagina {
            itens: faixas(&v["items"]),
            proximo: proximo(v, inicio),
            total: None,
        })
    }

    pub async fn buscar_cartoes(
        &self,
        tipo: Tipo,
        texto: &str,
        inicio: u64,
    ) -> Result<Pagina<Cartao>, Erro> {
        let (nome, campo) = match tipo {
            Tipo::Album => ("album", "albums"),
            Tipo::Artista => ("artist", "artists"),
            Tipo::Playlist => ("playlist", "playlists"),
        };
        let desde = inicio.to_string();
        let v = self.procurar(texto, nome, &desde).await?;
        let v = &v[campo];
        Ok(Pagina {
            itens: cartoes(tipo, &v["items"]),
            proximo: proximo(v, inicio),
            total: None,
        })
    }

    async fn procurar(&self, texto: &str, tipo: &str, desde: &str) -> Result<Value, Erro> {
        let filtros = [
            ("q", texto),
            ("type", tipo),
            ("limit", LIMITE_DA_BUSCA),
            ("offset", desde),
        ];
        let v = self.consultar("/search", &filtros).await?;
        Ok(v.unwrap_or_default())
    }

    /// Os álbuns que a pessoa salvou.
    pub async fn albuns(&self, inicio: u64) -> Result<Pagina<Cartao>, Erro> {
        let (v, proximo) = self.lote("/me/albums", &[], inicio).await?;
        let itens = v["items"].as_array().map(Vec::as_slice).unwrap_or_default();
        Ok(Pagina {
            itens: itens
                .iter()
                .filter_map(|i| Cartao::de_json(Tipo::Album, &i["album"]))
                .collect(),
            proximo,
            total: v["total"].as_u64(),
        })
    }

    /// As músicas de um álbum. O Spotify não repete nelas o nome e a capa do disco.
    pub async fn musicas_do_album(&self, album: &Cartao, inicio: u64) -> Result<Pagina, Erro> {
        let rota = format!("/albums/{}/tracks", id_valido(&album.id)?);
        let mut pagina = self.pagina(&rota, &[], inicio).await?;
        for f in &mut pagina.itens {
            f.album = Some(album.nome.clone());
            f.album_id = Some(album.id.clone());
            f.capa.clone_from(&album.capa);
        }
        Ok(pagina)
    }

    pub async fn artista(&self, id: &str) -> Result<Cartao, Erro> {
        let rota = format!("/artists/{}", id_valido(id)?);
        let v = self.consultar(&rota, &[]).await?.unwrap_or_default();
        Cartao::de_json(Tipo::Artista, &v)
            .ok_or_else(|| Erro::Entrada("o Spotify não achou esse artista".into()))
    }

    /// Discos e singles do artista, do mais novo para o mais antigo.
    pub async fn albuns_do_artista(&self, id: &str, inicio: u64) -> Result<Pagina<Cartao>, Erro> {
        let desde = inicio.to_string();
        let filtros = [
            ("include_groups", "album,single"),
            ("limit", LIMITE_DA_BUSCA),
            ("offset", &desde),
        ];
        let rota = format!("/artists/{}/albums", id_valido(id)?);
        let v = self.consultar(&rota, &filtros).await?.unwrap_or_default();
        Ok(Pagina {
            itens: cartoes(Tipo::Album, &v["items"]),
            proximo: proximo(&v, inicio),
            total: v["total"].as_u64(),
        })
    }

    /// A conta conectada, que é quem abriu a Jam.
    pub async fn eu(&self) -> Result<Pessoa, Erro> {
        let v = self.consultar("/me", &[]).await?.unwrap_or_default();
        let nome = v["display_name"].as_str().or_else(|| v["id"].as_str());
        Ok(Pessoa {
            id: v["id"].as_str().unwrap_or_default().to_string(),
            nome: nome.unwrap_or("Você").to_string(),
            foto: capa(&v["images"]),
        })
    }

    pub async fn curtidas(&self, inicio: u64) -> Result<Pagina, Erro> {
        self.pagina("/me/tracks", &[], inicio).await
    }

    pub async fn mais_ouvidas(&self, inicio: u64) -> Result<Pagina, Erro> {
        let filtros = [("time_range", "short_term")];
        self.pagina("/me/top/tracks", &filtros, inicio).await
    }

    /// O que a pessoa mais ouve, da primeira para baixo: as das últimas semanas antes das dos
    /// últimos meses, e estas antes das do último ano.
    pub async fn ranking(&self) -> Result<Vec<Faixa>, Erro> {
        let (semanas, meses, ano) = tokio::try_join!(
            self.mais_ouvidas_de("short_term"),
            self.mais_ouvidas_de("medium_term"),
            self.mais_ouvidas_de("long_term")
        )?;
        Ok(semanas.into_iter().chain(meses).chain(ano).collect())
    }

    async fn mais_ouvidas_de(&self, periodo: &str) -> Result<Vec<Faixa>, Erro> {
        let filtros = [("time_range", periodo)];
        let (mut todas, mut inicio) = (Vec::new(), Some(0));
        while let Some(desde) = inicio.filter(|i| *i < FUNDO_DO_RANKING) {
            let pagina = match self.pagina("/me/top/tracks", &filtros, desde).await {
                Ok(pagina) => pagina,
                // As primeiras são as que mais importam.
                Err(_) if desde > 0 => break,
                Err(e) => return Err(e),
            };
            todas.extend(pagina.itens);
            inicio = pagina.proximo;
        }
        Ok(todas)
    }

    pub async fn artistas_mais_ouvidos(&self, inicio: u64) -> Result<Pagina<Cartao>, Erro> {
        let (v, proximo) = self.lote("/me/top/artists", &[], inicio).await?;
        Ok(Pagina {
            itens: cartoes(Tipo::Artista, &v["items"]),
            proximo,
            total: v["total"].as_u64(),
        })
    }

    pub async fn recentes(&self) -> Result<Pagina, Erro> {
        let v = self
            .consultar("/me/player/recently-played", &[("limit", "50")])
            .await?
            .unwrap_or_default();
        let mut itens: Vec<Faixa> = Vec::new();
        for f in faixas(&v["items"]) {
            if !itens.iter().any(|x| x.id == f.id) {
                itens.push(f);
            }
        }
        Ok(Pagina {
            itens,
            proximo: None,
            total: None,
        })
    }

    pub async fn musicas_da_playlist(&self, id: &str, inicio: u64) -> Result<Pagina, Erro> {
        let rota = format!("/playlists/{}/items", id_valido(id)?);
        self.pagina(&rota, &[], inicio).await
    }

    pub async fn playlists(&self) -> Result<Vec<Playlist>, Erro> {
        let mut todas = Vec::new();
        let mut inicio = 0;
        while inicio < MAX_PLAYLISTS {
            let (v, proximo) = self.lote("/me/playlists", &[], inicio).await?;
            let lista = v["items"].as_array().map(Vec::as_slice).unwrap_or_default();
            todas.extend(lista.iter().filter_map(Playlist::de_json));
            match proximo {
                Some(p) => inicio = p,
                None => break,
            }
        }
        Ok(todas)
    }

    async fn pagina(
        &self,
        rota: &str,
        filtros: &[(&str, &str)],
        inicio: u64,
    ) -> Result<Pagina, Erro> {
        let (v, proximo) = self.lote(rota, filtros, inicio).await?;
        Ok(Pagina {
            itens: faixas(&v["items"]),
            proximo,
            total: v["total"].as_u64(),
        })
    }

    /// Uma página crua e onde começa a seguinte.
    async fn lote(
        &self,
        rota: &str,
        filtros: &[(&str, &str)],
        inicio: u64,
    ) -> Result<(Value, Option<u64>), Erro> {
        let (limite, desde) = (PAGINA.to_string(), inicio.to_string());
        let mut todos = vec![("limit", limite.as_str()), ("offset", desde.as_str())];
        todos.extend_from_slice(filtros);
        let v = self.consultar(rota, &todos).await?.unwrap_or_default();
        let proximo = proximo(&v, inicio);
        Ok((v, proximo))
    }

    /// `aparelho` só é preciso quando nenhum está ativo.
    pub async fn tocar_agora(&self, pedido: &Pedido, aparelho: Option<&str>) -> Result<(), Erro> {
        let mut corpo = match &pedido.contexto {
            Some(uri) => json!({ "context_uri": uri }),
            None => json!({ "uris": pedido.faixas }),
        };
        if let (Some(_), Some(uri)) = (&pedido.contexto, &pedido.comecar_em) {
            corpo["offset"] = json!({ "uri": uri });
        }
        let filtros: Vec<(&str, &str)> = aparelho.map(|a| ("device_id", a)).into_iter().collect();
        self.enviar(Method::PUT, "/me/player/play", &filtros, Some(&corpo))
            .await
            .map(drop)
    }

    pub async fn aparelhos(&self) -> Result<Vec<Aparelho>, Erro> {
        let v = self.consultar("/me/player/devices", &[]).await?;
        let v = v.unwrap_or_default();
        let lista = v["devices"].as_array().map(Vec::as_slice);
        let aparelho = |a: &Value| {
            let tipo = a["type"].as_str().unwrap_or_default();
            // Sem id, ou com controle bloqueado, não dá para mandar tocar nele.
            if a["is_restricted"] == true {
                return None;
            }
            Some(Aparelho {
                id: a["id"].as_str()?.to_string(),
                nome: a["name"].as_str()?.to_string(),
                computador: tipo.eq_ignore_ascii_case("computer"),
                ativo: a["is_active"].as_bool().unwrap_or(false),
            })
        };
        let lista = lista.unwrap_or_default();
        Ok(lista.iter().filter_map(aparelho).collect())
    }

    /// Passa a tocar em outro aparelho, sem parar a música.
    pub async fn transferir(&self, aparelho: &str) -> Result<(), Erro> {
        let corpo = json!({ "device_ids": [aparelho] });
        self.enviar(Method::PUT, "/me/player", &[], Some(&corpo))
            .await
            .map(drop)
    }

    /// Se a música, o álbum ou o artista está salvo na biblioteca.
    pub async fn salvo(&self, uri: &str) -> Result<bool, Erro> {
        let v = self
            .consultar("/me/library/contains", &[("uris", uri)])
            .await?;
        Ok(v.unwrap_or_default()[0].as_bool().unwrap_or(false))
    }

    /// O mesmo para várias de uma vez, na ordem. O Spotify aceita até 40.
    pub async fn salvos(&self, uris: &[String]) -> Result<Vec<bool>, Erro> {
        let v = self
            .consultar("/me/library/contains", &[("uris", &uris.join(","))])
            .await?;
        let respostas = v.as_ref().and_then(Value::as_array);
        let respostas = respostas.map(Vec::as_slice).unwrap_or_default();
        Ok(respostas.iter().map(|r| r == true).collect())
    }

    pub async fn salvar(&self, uri: &str, salvar: bool) -> Result<(), Erro> {
        let metodo = if salvar { Method::PUT } else { Method::DELETE };
        self.enviar(metodo, "/me/library", &[("uris", uri)], None)
            .await
            .map(drop)
    }

    /// Só a pessoa vê a playlist nova, até ela mudar isso no Spotify.
    pub async fn criar_playlist(&self, nome: &str, descricao: &str) -> Result<Playlist, Erro> {
        let mut corpo = json!({ "name": nome, "public": false });
        if !descricao.is_empty() {
            corpo["description"] = json!(descricao);
        }
        let resposta = self
            .enviar(Method::POST, "/me/playlists", &[], Some(&corpo))
            .await?;
        Playlist::de_json(&resposta.json().await?)
            .ok_or_else(|| Erro::Entrada("o Spotify não confirmou a playlist nova".into()))
    }

    pub async fn por_na_playlist(&self, id: &str, uri: &str) -> Result<(), Erro> {
        let rota = format!("/playlists/{}/items", id_valido(id)?);
        let corpo = json!({ "uris": [uri] });
        self.enviar(Method::POST, &rota, &[], Some(&corpo))
            .await
            .map(drop)
    }

    pub async fn enfileirar(&self, faixa: &Faixa) -> Result<(), Erro> {
        let filtros = [("uri", faixa.uri.as_str())];
        self.enviar(Method::POST, "/me/player/queue", &filtros, None)
            .await
            .map(drop)
    }

    /// Continua de onde parou, sem escolher música.
    pub async fn continuar(&self) -> Result<(), Erro> {
        self.enviar(Method::PUT, "/me/player/play", &[], None)
            .await
            .map(drop)
    }

    /// De 0 a 100.
    pub async fn mudar_volume(&self, volume: u8) -> Result<(), Erro> {
        let volume = volume.to_string();
        let filtros = [("volume_percent", volume.as_str())];
        self.enviar(Method::PUT, "/me/player/volume", &filtros, None)
            .await
            .map(drop)
    }

    pub async fn mudar_aleatorio(&self, ligado: bool) -> Result<(), Erro> {
        let filtros = [("state", if ligado { "true" } else { "false" })];
        self.enviar(Method::PUT, "/me/player/shuffle", &filtros, None)
            .await
            .map(drop)
    }

    pub async fn mudar_repetir(&self, repetir: Repetir) -> Result<(), Erro> {
        let filtros = [("state", repetir.na_api())];
        self.enviar(Method::PUT, "/me/player/repeat", &filtros, None)
            .await
            .map(drop)
    }

    pub async fn ir_para(&self, ms: u64) -> Result<(), Erro> {
        let filtros = [("position_ms", ms.to_string())];
        let filtros = filtros.each_ref().map(|(c, v)| (*c, v.as_str()));
        self.enviar(Method::PUT, "/me/player/seek", &filtros, None)
            .await
            .map(drop)
    }

    pub async fn pausar(&self) -> Result<(), Erro> {
        self.enviar(Method::PUT, "/me/player/pause", &[], None)
            .await
            .map(drop)
    }

    pub async fn pular(&self) -> Result<(), Erro> {
        self.enviar(Method::POST, "/me/player/next", &[], None)
            .await
            .map(drop)
    }

    pub async fn voltar(&self) -> Result<(), Erro> {
        self.enviar(Method::POST, "/me/player/previous", &[], None)
            .await
            .map(drop)
    }

    /// Baixa uma capa. O endereço vem do próprio Spotify e não leva o login junto.
    pub async fn baixar(&self, url: &str) -> Result<Vec<u8>, Erro> {
        let resposta = self.http.get(url).send().await?.error_for_status()?;
        Ok(resposta.bytes().await?.to_vec())
    }

    async fn consultar(&self, rota: &str, filtros: &[(&str, &str)]) -> Result<Option<Value>, Erro> {
        let resposta = self.enviar(Method::GET, rota, filtros, None).await?;
        if resposta.status() == StatusCode::NO_CONTENT {
            return Ok(None);
        }
        Ok(Some(resposta.json().await?))
    }

    /// Envia, renovando o token quando vence e tentando de novo quando o Spotify pede calma ou
    /// falha ao ler.
    async fn enviar(
        &self,
        metodo: Method,
        rota: &str,
        filtros: &[(&str, &str)],
        corpo: Option<&Value>,
    ) -> Result<Response, Erro> {
        let mut acesso = self.acesso().await?;
        let mut renovou = false;
        let mut tentativa = 1;
        loop {
            let mut pedido = self
                .http
                .request(metodo.clone(), format!("{API}{rota}"))
                .query(filtros)
                .bearer_auth(&acesso);
            pedido = match corpo {
                Some(c) => pedido.json(c),
                // Sem isto, PUT/POST vazio pode voltar com 411 (Length Required).
                None if metodo != Method::GET => pedido.header(header::CONTENT_LENGTH, "0"),
                None => pedido,
            };
            let resposta = pedido.send().await?;
            let status = resposta.status();
            if status.is_success() {
                return Ok(resposta);
            }
            if status == StatusCode::UNAUTHORIZED && !renovou {
                renovou = true;
                acesso = self.renovar(&acesso).await?;
                continue;
            }
            let espera = resposta
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                .unwrap_or(tentativa.into());
            let v: Value = resposta.json().await.unwrap_or_default();
            let texto = |campo: &str| v["error"][campo].as_str().unwrap_or_default().to_string();
            let motivo = texto("reason");
            let pediu_calma = status == StatusCode::TOO_MANY_REQUESTS && motivo != "QUOTA_EXCEEDED";
            // Costuma passar em segundos. Um comando não se repete: ele pode ter valido.
            let falhou_ao_ler = status.is_server_error() && metodo == Method::GET;
            let vale_repetir = (pediu_calma || falhou_ao_ler)
                && espera <= ESPERA_MAXIMA
                && tentativa < MAX_TENTATIVAS;
            if !vale_repetir {
                return Err(Erro::Api {
                    status: status.as_u16(),
                    motivo,
                    mensagem: texto("message"),
                });
            }
            tentativa += 1;
            tokio::time::sleep(Duration::from_secs(espera)).await;
        }
    }
}

/// O id entra no endereço do pedido: só letras e números passam.
fn id_valido(id: &str) -> Result<&str, Erro> {
    match !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()) {
        true => Ok(id),
        false => Err(Erro::Entrada("endereço do Spotify inválido".into())),
    }
}

fn cliente_http() -> Result<reqwest::Client, Erro> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?)
}

fn salvar(arquivo: &Path, client_id: &str, token: &Token) -> Result<(), Erro> {
    let config = Config {
        client_id: client_id.to_string(),
        refresh_token: token.renovacao.clone(),
        permissoes: auth::PERMISSOES.to_string(),
    };
    config::salvar(arquivo, &config)
}

/// De onde continuar, se a página diz que há mais.
fn proximo(pagina: &Value, inicio: u64) -> Option<u64> {
    let vieram = pagina["items"].as_array().map_or(0, Vec::len) as u64;
    (pagina["next"].is_string() && vieram > 0).then_some(inicio + vieram)
}

/// Aceita a faixa direto ou embrulhada, como vem nas curtidas (`track`) e playlists (`item`).
/// Fica só com o que dá para pôr na fila: sai podcast e arquivo local.
fn faixas(lista: &Value) -> Vec<Faixa> {
    let itens = lista.as_array().map(Vec::as_slice).unwrap_or_default();
    itens
        .iter()
        .map(|v| match (&v["item"], &v["track"]) {
            (dentro @ Value::Object(_), _) | (_, dentro @ Value::Object(_)) => (v, dentro),
            _ => (v, v),
        })
        // Faixa indisponível na conta entraria na fila e falharia ao tocar.
        .filter(|(_, dentro)| dentro["is_playable"].as_bool() != Some(false))
        .filter_map(|(v, dentro)| {
            Some(Faixa {
                adicionada: v["added_at"].as_str().map(str::to_string),
                ..Faixa::de_json(dentro)?
            })
        })
        .filter(|f| f.uri.starts_with("spotify:track:"))
        .collect()
}

/// A menor capa que ainda fica nítida; o Spotify manda da maior para a menor.
fn capa(imagens: &Value) -> Option<String> {
    let lista = imagens.as_array()?;
    let nitida = |i: &&Value| i["width"].as_u64().is_some_and(|l| l >= LARGURA_CAPA);
    let escolhida = lista.iter().rev().find(nitida).or_else(|| lista.first())?;
    escolhida["url"].as_str().map(str::to_string)
}
