//! "Está ouvindo": o que as pessoas que você segue ouvem no Spotify.
//!
//! O Spotify não oferece essa lista a outros programas. Ela é a mesma que os aplicativos dele leem,
//! por uma segunda conexão que a pessoa autoriza à parte, e pode parar de funcionar sem aviso. Por
//! isso fica desligada até alguém pedir, e só se conecta com o painel aberto.
//!
//! O caminho até a lista veio do Spotifast, de Carmine Paolino (licença MIT):
//! https://github.com/crmne/spotifast
use crate::auth::{self, Pedido};
use crate::cofre;
use crate::erro::Erro;
use crate::spotify::{Cartao, Faixa, Referencia, Tipo};
use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use futures_util::stream;
use http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use http::{Method, Request};
use librespot_core::authentication::Credentials;
use librespot_core::error::ErrorKind;
use librespot_core::spclient::CLIENT_TOKEN;
use librespot_core::{FileId, Session, SessionConfig, SpotifyId};
use librespot_protocol::authentication::AuthenticationType;
use librespot_protocol::extended_metadata::{BatchedEntityRequest, EntityRequest, ExtensionQuery};
use librespot_protocol::extension_kind::ExtensionKind;
use librespot_protocol::metadata::{Track, image::Size};
use librespot_protocol::playlist4_external::SelectedListContent;
use protobuf::Message;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tokio::time::timeout;

/// Como o Spotify para computador se apresenta; é a única identidade que pode ler a lista.
const PEDIDO: Pedido = Pedido {
    client_id: "65b708073fc0480ea92a077233ca87bd",
    permissoes: "streaming",
    volta: "http://127.0.0.1:8898/login",
    confirmar: true,
};
const LIMITE: Duration = Duration::from_secs(20);
const QUANTOS: u32 = 100;
/// Quantos nomes perguntar ao mesmo tempo.
const JUNTOS: usize = 4;
const FOTOS: &str = "https://i.scdn.co/image/";

/// Alguém que você segue, com a música de agora ou a última.
#[derive(Debug, Clone, PartialEq)]
pub struct Amigo {
    pub id: String,
    pub nome: String,
    pub foto: Option<String>,
    pub faixa: Faixa,
    /// A playlist, o álbum ou o artista de onde a música toca.
    pub origem: Option<Cartao>,
    pub agora: bool,
    pub quando: DateTime<Utc>,
}

/// O que fica guardado para a segunda conexão não pedir autorização toda vez.
#[derive(Serialize, Deserialize)]
struct Chave {
    aparelho: String,
    credencial: Credentials,
}

/// Uma linha da lista, ainda só com endereços.
#[derive(Debug, Clone, PartialEq)]
struct Escuta {
    pessoa: String,
    faixa: String,
    origem: Option<String>,
    agora: bool,
    quando: DateTime<Utc>,
}

/// O que já foi perguntado. `None` é o que o Spotify não soube dizer: só se insiste ao reabrir.
#[derive(Default)]
struct Conhecidos {
    pessoas: HashMap<String, Option<(String, Option<String>)>>,
    playlists: HashMap<String, Option<String>>,
    faixas: HashMap<String, Option<Faixa>>,
}

pub struct Ouvindo {
    /// Onde a autorização fica guardada.
    arquivo: Option<PathBuf>,
    conexao: tokio::sync::Mutex<Option<Session>>,
    conhecidos: Mutex<Conhecidos>,
}

impl Ouvindo {
    pub fn em(arquivo: Option<PathBuf>) -> Ouvindo {
        Ouvindo {
            arquivo,
            conexao: Default::default(),
            conhecidos: Default::default(),
        }
    }

    pub fn ligado(&self) -> bool {
        self.arquivo.as_ref().is_some_and(|a| a.exists())
    }

    /// Abre o navegador para a pessoa autorizar a segunda conexão. `conta` é a que o Unjam já usa.
    pub async fn ligar(&self, conta: &str) -> Result<(), Erro> {
        let token = auth::entrar(&reqwest::Client::new(), &PEDIDO).await?;
        let aparelho = SessionConfig::default().device_id;
        let entrada = Credentials::with_access_token(token.acesso);
        let sessao = conectar(&aparelho, entrada).await?;
        if !sessao.username().eq_ignore_ascii_case(conta) {
            sessao.shutdown();
            let texto = "essa é outra conta do Spotify: entre com a mesma que o Unjam usa";
            return Err(Erro::Login(texto.into()));
        }
        let credencial = Credentials {
            username: Some(sessao.username()),
            auth_type: AuthenticationType::AUTHENTICATION_STORED_SPOTIFY_CREDENTIALS,
            auth_data: sessao.auth_data(),
        };
        let chave = Chave {
            aparelho,
            credencial,
        };
        let mut conexao = self.conexao.lock().await;
        if let Some(arquivo) = &self.arquivo {
            cofre::guardar(arquivo, &chave)?;
        }
        if let Some(velha) = conexao.replace(sessao) {
            velha.shutdown();
        }
        Ok(())
    }

    /// Esquece a autorização.
    pub async fn desligar(&self) -> Result<(), Erro> {
        if let Some(arquivo) = self.arquivo.as_ref().filter(|a| a.exists()) {
            std::fs::remove_file(arquivo)?;
        }
        self.descansar().await;
        Ok(())
    }

    /// Fecha a conexão, sem esquecer a autorização.
    pub async fn descansar(&self) {
        if let Some(sessao) = self.conexao.lock().await.take() {
            sessao.shutdown();
        }
        let mut conhecidos = self.conhecidos.lock().unwrap();
        conhecidos.pessoas.retain(|_, achada| achada.is_some());
        conhecidos.playlists.retain(|_, achada| achada.is_some());
        conhecidos.faixas.retain(|_, achada| achada.is_some());
    }

    async fn sessao(&self) -> Result<Session, Erro> {
        let mut conexao = self.conexao.lock().await;
        if let Some(sessao) = conexao.as_ref().filter(|s| !s.is_invalid()) {
            return Ok(sessao.clone());
        }
        let de_novo = || Erro::Login("ligue o “Está ouvindo” de novo".into());
        let chave = self.arquivo.as_ref().and_then(|a| cofre::abrir(a));
        let chave: Chave = chave.ok_or_else(de_novo)?;
        let sessao = conectar(&chave.aparelho, chave.credencial).await?;
        *conexao = Some(sessao.clone());
        Ok(sessao)
    }

    /// Quem está ouvindo primeiro, e depois quem ouviu há menos tempo.
    pub async fn amigos(&self) -> Result<Vec<Amigo>, Erro> {
        let sessao = self.sessao().await?;
        timeout(LIMITE, self.ler(&sessao)).await.map_err(demorou)?
    }

    async fn ler(&self, sessao: &Session) -> Result<Vec<Amigo>, Erro> {
        let corpo = json!({ "unused": true, "resultLimit": QUANTOS });
        let nova = pedir(sessao, "/listening-activity/v1/feed", &corpo).await;
        let escutas = match nova.map(|l| ler(&serde_json::from_slice(&l).unwrap_or_default())) {
            Ok(Some(escutas)) => escutas,
            // A lista antiga ainda serve, mas só conta as músicas que já terminaram.
            _ => {
                let rota = "/presence-view/v1/buddylist";
                let antiga = sessao
                    .spclient()
                    .request_as_json(&Method::GET, rota, None, None);
                let antiga = antiga.await.map_err(falha)?;
                ler_antiga(&serde_json::from_slice(&antiga).unwrap_or_default())
                    .ok_or_else(|| Erro::Programa("o Spotify mudou a lista de amigos".into()))?
            }
        };
        self.conhecer(sessao, &escutas).await?;
        let conhecidos = self.conhecidos.lock().unwrap();
        Ok(escutas.iter().filter_map(|e| conhecidos.amigo(e)).collect())
    }

    /// Pergunta os nomes e as fotos que ainda faltam.
    async fn conhecer(&self, sessao: &Session, escutas: &[Escuta]) -> Result<(), Erro> {
        let (pessoas, playlists, faixas) = self.conhecidos.lock().unwrap().faltam(escutas);
        if !faixas.is_empty() {
            let mut achadas = ler_faixas(sessao, &faixas).await.map_err(falha)?;
            let mut conhecidos = self.conhecidos.lock().unwrap();
            for uri in faixas {
                let achada = achadas.remove(&uri);
                conhecidos.faixas.insert(uri, achada);
            }
        }
        let perfis = pessoas.into_iter().map(|id| async move {
            let perfil = sessao.spclient().get_user_profile(&id, Some(0), Some(0));
            let perfil = perfil.await.ok().and_then(|p| ler_perfil(&p));
            (id, perfil)
        });
        let perfis: Vec<_> = stream::iter(perfis)
            .buffer_unordered(JUNTOS)
            .collect()
            .await;
        let nomes = playlists.into_iter().map(|id| async move {
            let rota = format!(
                "/playlist/v2/playlist/{id}?decorate=revision,length,attributes,owner&from=0&length=0"
            );
            let lista = sessao.spclient().request(&Method::GET, &rota, None, None);
            let lista = lista.await.ok();
            let lista = lista.and_then(|l| SelectedListContent::parse_from_bytes(&l).ok());
            let nome = lista.map(|l| l.attributes.name().to_string());
            (id, nome.filter(|n| !n.is_empty()))
        });
        let nomes: Vec<_> = stream::iter(nomes).buffer_unordered(JUNTOS).collect().await;
        let mut conhecidos = self.conhecidos.lock().unwrap();
        conhecidos.pessoas.extend(perfis);
        conhecidos.playlists.extend(nomes);
        Ok(())
    }
}

async fn conectar(aparelho: &str, credencial: Credentials) -> Result<Session, Erro> {
    let ajustes = SessionConfig {
        device_id: aparelho.into(),
        ..Default::default()
    };
    let sessao = Session::new(ajustes, None);
    let conexao = timeout(LIMITE, sessao.connect(credencial, false));
    match conexao.await.map_err(demorou)? {
        Ok(()) => Ok(sessao),
        Err(e) if e.kind == ErrorKind::PermissionDenied => Err(Erro::Login(format!(
            "o Spotify não aceitou a autorização ({e}). Ligue o “Está ouvindo” de novo"
        ))),
        Err(e) => Err(falha(e)),
    }
}

/// Um pedido como o dos aplicativos do Spotify. O da biblioteca põe na rota uns extras que esta
/// lista não aceita.
async fn pedir(
    sessao: &Session,
    rota: &str,
    corpo: &Value,
) -> Result<Bytes, librespot_core::Error> {
    let url = format!("{}{rota}", sessao.spclient().base_url().await?);
    let token = sessao.login5().auth_token().await?;
    let mut pedido = Request::post(url)
        .header(ACCEPT, "application/json")
        .header(CONTENT_TYPE, "application/json")
        .header(AUTHORIZATION, format!("Bearer {}", token.access_token));
    if let Ok(cliente) = sessao.spclient().client_token().await {
        pedido = pedido.header(CLIENT_TOKEN, cliente);
    }
    let pedido = pedido.body(Bytes::from(corpo.to_string()))?;
    sessao.http_client().request_body(pedido).await
}

fn demorou(_: tokio::time::error::Elapsed) -> Erro {
    Erro::Programa("o Spotify demorou para responder".into())
}

fn falha(e: librespot_core::Error) -> Erro {
    Erro::Programa(format!("o Spotify não mandou a lista de amigos: {e}"))
}

/// As músicas todas num pedido só, por endereço.
async fn ler_faixas(
    sessao: &Session,
    uris: &[String],
) -> Result<HashMap<String, Faixa>, librespot_core::Error> {
    let entidade = |uri: &String| EntityRequest {
        entity_uri: uri.clone(),
        query: vec![ExtensionQuery {
            extension_kind: ExtensionKind::TRACK_V4.into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pedido = BatchedEntityRequest {
        entity_request: uris.iter().map(entidade).collect(),
        ..Default::default()
    };
    let resposta = sessao.spclient().get_extended_metadata(pedido).await?;
    let dados = resposta.extended_metadata.into_iter();
    let dados = dados.flat_map(|grupo| grupo.extension_data);
    let faixas = dados.filter_map(|d| {
        let faixa = Track::parse_from_bytes(&d.extension_data.value).ok()?;
        let faixa = descrever(&d.entity_uri, &faixa)?;
        Some((d.entity_uri, faixa))
    });
    Ok(faixas.collect())
}

fn descrever(uri: &str, t: &Track) -> Option<Faixa> {
    let id = |gid: &[u8]| SpotifyId::from_raw(gid).ok()?.to_base62().ok();
    let artistas: Vec<&str> = t.artist.iter().map(|a| a.name()).collect();
    let capas = &t.album.cover_group.image;
    let media = capas.iter().find(|c| c.size() == Size::DEFAULT);
    let capa = media.or(capas.first()).map(|c| {
        let arquivo = FileId::from_raw(c.file_id());
        format!("{FOTOS}{arquivo}")
    });
    Some(Faixa {
        id: uri.strip_prefix("spotify:track:")?.into(),
        uri: uri.into(),
        nome: Some(t.name()).filter(|n| !n.is_empty())?.into(),
        artistas: artistas.join(", "),
        album: Some(t.album.name().to_string()).filter(|n| !n.is_empty()),
        duracao_ms: t.duration().try_into().unwrap_or_default(),
        capa,
        album_id: id(t.album.gid()),
        artista: t.artist.first().and_then(|a| {
            Some(Referencia {
                id: id(a.gid())?,
                nome: a.name().into(),
            })
        }),
        explicita: t.explicit(),
        ..Default::default()
    })
}

/// O nome e a foto. Quem não tem nome aparece pelo código da conta.
fn ler_perfil(dados: &[u8]) -> Option<(String, Option<String>)> {
    let v: Value = serde_json::from_slice(dados).ok()?;
    let texto = |campo: &str| v[campo].as_str().filter(|t| !t.is_empty());
    Some((texto("name")?.into(), texto("image_url").map(Into::into)))
}

/// A mais nova de cada pessoa. `None` se a resposta não tem mais o formato conhecido.
fn ler(v: &Value) -> Option<Vec<Escuta>> {
    let mut vistas: HashMap<String, Escuta> = HashMap::new();
    for item in v["entities"].as_array()? {
        let quem = match &item["userEntity"] {
            Value::Null => &item["followEntity"],
            quem => quem,
        };
        let Some(e) = ler_uma(quem) else { continue };
        let velha = vistas.get(&e.pessoa).is_some_and(|v| v.quando >= e.quando);
        if !velha {
            vistas.insert(e.pessoa.clone(), e);
        }
    }
    Some(em_ordem(vistas.into_values().collect()))
}

fn em_ordem(mut escutas: Vec<Escuta>) -> Vec<Escuta> {
    escutas.sort_by_key(|e| std::cmp::Reverse((e.agora, e.quando)));
    escutas
}

/// A lista de antes, que não diz quem está ouvindo agora.
fn ler_antiga(v: &Value) -> Option<Vec<Escuta>> {
    let uma = |amigo: &Value| {
        let (quem, faixa) = (&amigo["user"]["uri"], &amigo["track"]);
        let origem = faixa["context"]["uri"].as_str();
        Some(Escuta {
            pessoa: pessoa(quem)?,
            faixa: musica(&faixa["uri"])?,
            origem: origem.map(Into::into),
            agora: false,
            quando: DateTime::from_timestamp_millis(amigo["timestamp"].as_i64()?)?,
        })
    };
    let amigos = v["friends"].as_array()?;
    Some(em_ordem(amigos.iter().filter_map(uma).collect()))
}

fn pessoa(uri: &Value) -> Option<String> {
    Some(uri.as_str()?.strip_prefix("spotify:user:")?.into())
}

/// Só músicas: podcasts não têm como ir para a fila.
fn musica(uri: &Value) -> Option<String> {
    let uri = uri.as_str()?;
    uri.starts_with("spotify:track:").then(|| uri.into())
}

fn ler_uma(quem: &Value) -> Option<Escuta> {
    let atividade = &quem["activity"];
    let origem = atividade["contextUri"].as_str().filter(|o| !o.is_empty());
    Some(Escuta {
        pessoa: pessoa(&quem["uri"])?,
        faixa: musica(&atividade["entityUri"])?,
        // As populares de um artista vêm como uma lista à parte; é a página dele.
        origem: origem.map(|o| {
            let populares = "spotify:list:popular-release-segments-main-roles:artist_";
            match o.strip_prefix(populares) {
                Some(id) => format!("spotify:artist:{id}"),
                None => o.into(),
            }
        }),
        agora: atividade["isPlaying"] == true,
        quando: atividade["timestamp"].as_str()?.parse().ok()?,
    })
}

/// Também nas antigas, que trazem o dono: `spotify:user:fulano:playlist:…`.
fn playlist(uri: &str) -> Option<&str> {
    let (_, id) = uri.split_once(":playlist:")?;
    let valido = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric());
    valido.then_some(id)
}

impl Conhecidos {
    /// As pessoas, as playlists e as músicas que ainda não têm nome.
    fn faltam(&self, escutas: &[Escuta]) -> (Vec<String>, Vec<String>, Vec<String>) {
        let (mut pessoas, mut playlists, mut faixas) =
            (HashSet::new(), HashSet::new(), HashSet::new());
        for e in escutas {
            if !self.pessoas.contains_key(&e.pessoa) {
                pessoas.insert(e.pessoa.clone());
            }
            if !self.faixas.contains_key(&e.faixa) {
                faixas.insert(e.faixa.clone());
            }
            if let Some(id) = e.origem.as_deref().and_then(playlist)
                && !self.playlists.contains_key(id)
            {
                playlists.insert(id.to_string());
            }
        }
        let lista = |c: HashSet<String>| c.into_iter().collect();
        (lista(pessoas), lista(playlists), lista(faixas))
    }

    fn amigo(&self, e: &Escuta) -> Option<Amigo> {
        let faixa = self.faixas.get(&e.faixa)?.clone()?;
        let perfil = self.pessoas.get(&e.pessoa).cloned().flatten();
        let (nome, foto) = perfil.unwrap_or_else(|| (e.pessoa.clone(), None));
        Some(Amigo {
            id: e.pessoa.clone(),
            nome,
            foto,
            origem: self.origem(e.origem.as_deref(), &faixa),
            faixa,
            agora: e.agora,
            quando: e.quando,
        })
    }

    /// Sem uma lista de origem conhecida, vale o álbum da música, como no Spotify.
    fn origem(&self, uri: Option<&str>, faixa: &Faixa) -> Option<Cartao> {
        let cartao = |tipo, id: &str, nome: &str| Cartao {
            tipo,
            id: id.into(),
            nome: nome.into(),
            detalhe: String::new(),
            capa: None,
        };
        let uri = uri.unwrap_or_default();
        if let Some(id) = playlist(uri)
            && let Some(Some(nome)) = self.playlists.get(id)
        {
            return Some(cartao(Tipo::Playlist, id, nome));
        }
        if let Some(artista) = &faixa.artista
            && uri.strip_prefix("spotify:artist:") == Some(&artista.id)
        {
            return Some(cartao(Tipo::Artista, &artista.id, &artista.nome));
        }
        let (id, nome) = (faixa.album_id.as_ref()?, faixa.album.as_ref()?);
        Some(Cartao {
            detalhe: faixa.artistas.clone(),
            capa: faixa.capa.clone(),
            ..cartao(Tipo::Album, id, nome)
        })
    }
}
