//! O `spotify_cli.exe`, que vem com o Spotify para Windows. Faz o que a API da internet não faz:
//! tirar músicas da fila, dizer quais foram pedidas e cuidar da Jam.
use crate::bastidores;
use crate::erro::Erro;
use crate::registro::{Registro, Tipo};
use crate::spotify::{Faixa, Spotify};
use futures_util::future::join_all;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::time::{sleep, timeout};

const LIMITE: Duration = Duration::from_secs(8);
/// Quantas remoções pedir ao mesmo tempo. Cada uma abre um processo.
const JUNTAS: usize = 8;
const ENTRE_CONFERENCIAS: Duration = Duration::from_millis(50);
/// Depois que a primeira some da fila, quanto esperar pelas outras do mesmo pedido.
const GRACA: Duration = Duration::from_millis(500);
const LIMITE_JUNTAS: Duration = Duration::from_millis(2500);
const LIMITE_UMA: Duration = Duration::from_secs(3);
/// Remoções seguidas sem efeito até desistir.
const TENTATIVAS: u32 = 3;
/// Abrir o Spotify do zero e entrar na conta pode demorar num PC lento.
const LIMITE_ABRIR: Duration = Duration::from_secs(60);
/// Quanto esperar o Spotify mostrar que um pedido aconteceu.
const LIMITE_ACONTECER: Duration = Duration::from_secs(20);
const ENTRE_OLHADAS: Duration = Duration::from_millis(400);
/// Quanto esperar depois de uma recusa para pedir a música de novo.
const ENTRE_PEDIDOS: Duration = Duration::from_secs(1);
/// Parado, o Spotify pode não se dizer ativo mesmo depois de receber a música.
const LIMITE_ATIVAR: Duration = Duration::from_secs(5);
/// Quanto esperar o Spotify fechar por bem antes de encerrar o programa.
const LIMITE_FECHAR: Duration = Duration::from_secs(4);
/// Quantas vezes reler a fila atrás do nome de uma música que ainda não apareceu.
const RELEITURAS: u32 = 5;

/// Sem isto, cada consulta faria piscar uma janela preta (CREATE_NO_WINDOW).
const SEM_JANELA: u32 = 0x0800_0000;

pub struct Programa {
    /// O `spotify_cli.exe`.
    caminho: PathBuf,
    /// O Spotify já mostrou que não aceita remoções simultâneas.
    uma_por_vez: AtomicBool,
    /// Nome e artista por endereço: muitas leituras da fila vêm com eles em branco.
    nomes: Mutex<HashMap<String, (String, String)>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    pub uri: String,
    /// Identifica esta posição da fila, mesmo com a música repetida.
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub provider: String,
}

impl Item {
    /// Alguém pediu (em vez de vir da playlist que está tocando).
    pub fn pedida(&self) -> bool {
        self.provider == "queue"
    }

    /// Sem capa nem duração, que só a API da internet conta.
    pub fn faixa(&self) -> Faixa {
        Faixa {
            id: self.uri.rsplit(':').next().unwrap_or_default().into(),
            uri: self.uri.clone(),
            nome: self.name.clone(),
            artistas: self.artist.clone(),
            ..Default::default()
        }
    }
}

#[derive(Deserialize)]
pub struct Fila {
    pub currently_playing: Option<Item>,
    #[serde(default)]
    pub next_tracks: Vec<Item>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Membro {
    pub username: String,
    #[serde(default)]
    pub display_name: String,
    pub image_url: Option<String>,
    #[serde(default)]
    pub is_current_user: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Jam {
    #[serde(default)]
    active: bool,
    #[serde(default)]
    pub is_session_owner: bool,
    #[serde(default)]
    pub members: Vec<Membro>,
    #[serde(default, rename = "join_token")]
    convite: Segredo,
}

/// Quem tem isto entra na Jam: não pode parar num log.
#[derive(Clone, Default, Deserialize)]
struct Segredo(String);

impl std::fmt::Debug for Segredo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("(escondido)")
    }
}

impl Jam {
    /// O endereço que os amigos abrem para entrar.
    pub fn convite(&self) -> Option<String> {
        let codigo = &self.convite.0;
        let serve = !codigo.is_empty() && codigo.chars().all(|c| c.is_ascii_alphanumeric());
        serve.then(|| format!("https://open.spotify.com/socialsession/{codigo}"))
    }
}

#[derive(Default, Deserialize)]
struct Ligacao {
    #[serde(default)]
    running: bool,
    #[serde(default)]
    logged_in: bool,
}

#[derive(Deserialize)]
struct Aparelhos {
    #[serde(default)]
    devices: Vec<Vizinho>,
}

/// Um aparelho visto pelo Spotify deste PC.
#[derive(Deserialize)]
struct Vizinho {
    #[serde(default)]
    device_id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    is_active: bool,
    /// É o próprio Spotify deste PC.
    #[serde(default)]
    is_self: bool,
}

async fn pedir_pela_internet(spotify: &Spotify, v: &Vizinho) -> Result<(), Erro> {
    let aparelhos = spotify.aparelhos().await?;
    let mesmo_id = aparelhos.iter().find(|a| a.id == v.device_id);
    let mesmo_nome = || aparelhos.iter().find(|a| a.computador && a.nome == v.name);
    let Some(aparelho) = mesmo_id.or_else(mesmo_nome) else {
        let texto = "o Spotify deste PC ainda não aparece";
        return Err(Erro::Programa(texto.into()));
    };
    spotify.transferir(&aparelho.id).await
}

fn caminho_padrao() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").unwrap_or_default();
    PathBuf::from(base).join(r"Microsoft\WindowsApps\spotify_cli.exe")
}

pub fn spotify_instalado() -> bool {
    // É um atalho do Windows, que o `exists` comum não consegue seguir.
    std::fs::symlink_metadata(caminho_padrao()).is_ok()
}

impl Programa {
    pub fn instalado() -> Programa {
        Programa {
            caminho: caminho_padrao(),
            uma_por_vez: AtomicBool::new(false),
            nomes: Mutex::default(),
        }
    }

    async fn rodar(&self, args: &[&str]) -> Result<Vec<u8>, Erro> {
        let mut comando = Command::new(&self.caminho);
        comando
            .args(args)
            .args(["--format", "json"])
            .stdin(Stdio::null())
            .creation_flags(SEM_JANELA)
            .kill_on_drop(true);
        let r = timeout(LIMITE, comando.output())
            .await
            .map_err(|_| Erro::Programa("o Spotify deste PC não respondeu".into()))?
            .map_err(|e| match e.kind() {
                ErrorKind::NotFound => {
                    Erro::Programa("não achei o Spotify instalado neste PC".into())
                }
                _ => Erro::Arquivo(e),
            })?;
        let (saida, erro) = (r.stdout, r.stderr);
        if r.status.success() {
            return Ok(saida);
        }
        let texto = String::from_utf8_lossy(if erro.is_empty() { &saida } else { &erro });
        let linha = texto.lines().find(|l| !l.trim().is_empty());
        let motivo = linha.unwrap_or("sem explicação").trim();
        Err(Erro::Programa(format!(
            "o Spotify deste PC recusou: {motivo}"
        )))
    }

    async fn ler<T: DeserializeOwned>(&self, args: &[&str]) -> Result<T, Erro> {
        serde_json::from_slice(&self.rodar(args).await?)
            .map_err(|e| Erro::Programa(format!("não entendi a resposta do Spotify deste PC: {e}")))
    }

    pub async fn fila(&self) -> Result<Fila, Erro> {
        for _ in 0..RELEITURAS {
            let fila = self.fila_agora().await?;
            let nomes = self.nomes.lock().unwrap();
            if fila.next_tracks.iter().all(|i| nomes.contains_key(&i.uri)) {
                return Ok(fila);
            }
        }
        let fila = self.fila_agora().await?;
        // Quem segue sem nome fica anotado assim, para não atrasar todas as próximas leituras.
        let mut nomes = self.nomes.lock().unwrap();
        for i in &fila.next_tracks {
            nomes.entry(i.uri.clone()).or_default();
        }
        drop(nomes);
        Ok(fila)
    }

    /// Uma leitura só: música nunca vista pode vir sem nome.
    async fn fila_agora(&self) -> Result<Fila, Erro> {
        let mut fila: Fila = self.ler(&["queue", "list"]).await?;
        let mut nomes = self.nomes.lock().unwrap();
        for i in fila
            .next_tracks
            .iter_mut()
            .chain(&mut fila.currently_playing)
        {
            if !i.name.is_empty() {
                nomes.insert(i.uri.clone(), (i.name.clone(), i.artist.clone()));
            } else if let Some((nome, artista)) = nomes.get(&i.uri) {
                (i.name, i.artist) = (nome.clone(), artista.clone());
            }
        }
        drop(nomes);
        Ok(fila)
    }

    /// Nome da playlist, álbum ou artista que está tocando.
    pub async fn contexto(&self) -> Result<Option<String>, Erro> {
        let v: Value = self.ler(&["now-playing"]).await?;
        let nome = v["currently_playing"]["context_description"].as_str();
        Ok(nome.filter(|n| !n.is_empty()).map(str::to_string))
    }

    /// `None` se não há Jam aberta.
    pub async fn jam(&self) -> Result<Option<Jam>, Erro> {
        let jam: Jam = self.ler(&["jam", "status"]).await?;
        Ok(Some(jam).filter(|j| j.active))
    }

    async fn ligacao(&self) -> Ligacao {
        self.ler(&["status"]).await.unwrap_or_default()
    }

    /// O Spotify deste PC está aberto e com a conta dentro.
    pub async fn pronto(&self) -> bool {
        let ligacao = self.ligacao().await;
        ligacao.running && ligacao.logged_in
    }

    /// Abre o Spotify deste PC em segundo plano. `false` se já estava aberto: aí ele fica como a
    /// pessoa deixou.
    pub async fn abrir(&self) -> Result<bool, Erro> {
        let ligacao = self.ligacao().await;
        if ligacao.running && ligacao.logged_in {
            return Ok(false);
        }
        if !ligacao.running {
            tokio::spawn(bastidores::esconder());
        }
        let escondido = Command::new(self.caminho.with_file_name("Spotify.exe"))
            .arg("--minimized")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if escondido.is_err() {
            self.rodar(&["open"]).await?;
        }
        let desde = Instant::now();
        while !self.pronto().await {
            if desde.elapsed() > LIMITE_ABRIR {
                // A pessoa vai precisar dele para entrar na conta.
                bastidores::mostrar();
                let texto = "o Spotify não abriu, ou está sem a sua conta: abra ele e entre nela";
                return Err(Erro::Programa(texto.into()));
            }
            sleep(ENTRE_OLHADAS).await;
        }
        Ok(true)
    }

    /// Fecha o Spotify deste PC.
    pub async fn fechar(&self) {
        let encerrar = |forca: &'static [&str]| {
            let mut comando = Command::new("taskkill.exe");
            comando
                .args(["/IM", "Spotify.exe"])
                .args(forca)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(SEM_JANELA);
            async move { drop(timeout(LIMITE, comando.status()).await) }
        };
        encerrar(&[]).await;
        let desde = Instant::now();
        while self.pronto().await {
            // Ele costuma ir só para perto do relógio, e continuar aberto.
            if desde.elapsed() > LIMITE_FECHAR {
                return encerrar(&["/F"]).await;
            }
            sleep(ENTRE_OLHADAS).await;
        }
    }

    async fn vizinhos(&self) -> Result<Vec<Vizinho>, Erro> {
        let aparelhos: Aparelhos = self.ler(&["devices", "list"]).await?;
        Ok(aparelhos.devices)
    }

    /// Pede para a música ir para `v`. Pela internet, quando dá: pedido direto, o Spotify deste PC
    /// às vezes responde só "client unknown error".
    async fn pedir_musica(&self, v: &Vizinho, internet: Option<&Spotify>) -> Result<(), Erro> {
        let args = ["devices", "transfer", &v.name];
        let direto = self.rodar(&args);
        let Some(spotify) = internet else {
            return direto.await.map(drop);
        };
        let Err(falha) = pedir_pela_internet(spotify, v).await else {
            return Ok(());
        };
        let junto = |e| Erro::Programa(format!("{e}. Pela internet: {falha}"));
        direto.await.map(drop).map_err(junto)
    }

    /// Passa a música para o aparelho que `serve`, e espera ele assumir. Uma recusa não encerra:
    /// recém-aberto, o Spotify pode aceitar logo depois.
    async fn passar_para(
        &self,
        serve: impl Fn(&Vizinho) -> bool,
        internet: Option<&Spotify>,
    ) -> Result<(), Erro> {
        let desde = Instant::now();
        let mut pedido_em: Option<Instant> = None;
        let mut recusa: Option<(Instant, Erro)> = None;
        loop {
            let vizinhos = self.vizinhos().await?;
            if let Some(v) = vizinhos.iter().find(|v| serve(v)) {
                if v.is_active {
                    return Ok(());
                }
                let ha_pouco = |(quando, _): &(Instant, Erro)| quando.elapsed() < ENTRE_PEDIDOS;
                match pedido_em {
                    None if recusa.as_ref().is_some_and(ha_pouco) => {}
                    None => match self.pedir_musica(v, internet).await {
                        Ok(()) => pedido_em = Some(Instant::now()),
                        Err(e) => recusa = Some((Instant::now(), e)),
                    },
                    Some(quando) if quando.elapsed() > LIMITE_ATIVAR => return Ok(()),
                    Some(_) => {}
                }
            }
            if desde.elapsed() > LIMITE_ACONTECER {
                let texto = "o Spotify não achou o aparelho para onde passar a música";
                let sumido = || Erro::Programa(texto.into());
                return Err(recusa.map_or_else(sumido, |(_, e)| e));
            }
            sleep(ENTRE_OLHADAS).await;
        }
    }

    /// Passa a música para o Spotify deste PC.
    pub async fn assumir(&self, spotify: &Spotify) -> Result<(), Erro> {
        self.passar_para(|v| v.is_self, Some(spotify)).await
    }

    /// Passa a música para um aparelho pelo nome. Se ele ainda não tem conta, recebe esta.
    pub async fn entregar_a(&self, nome: &str) -> Result<(), Erro> {
        self.passar_para(|v| v.name == nome, None).await
    }

    /// Cria uma Jam e espera ela existir.
    pub async fn criar_jam(&self) -> Result<Jam, Erro> {
        self.rodar(&["jam", "create"]).await?;
        let desde = Instant::now();
        loop {
            if let Some(jam) = self.jam().await? {
                return Ok(jam);
            }
            if desde.elapsed() > LIMITE_ACONTECER {
                return Err(Erro::Programa("o Spotify não criou a Jam".into()));
            }
            sleep(ENTRE_OLHADAS).await;
        }
    }

    /// Quem abriu a Jam a encerra para todos; os outros só saem.
    pub async fn deixar_jam(&self, dono: bool) -> Result<(), Erro> {
        let como = if dono { "end" } else { "leave" };
        self.rodar(&["jam", como]).await.map(drop)
    }

    pub async fn expulsar(&self, username: &str) -> Result<(), Erro> {
        self.rodar(&["jam", "kick", username]).await.map(drop)
    }

    /// Tira da fila tudo o que foi pedido até agora. O que alguém pedir no meio da limpeza fica.
    /// `saiu` recebe cada música assim que some da fila, com a ordem que ela tinha, e quantas
    /// ainda faltam.
    ///
    /// O Spotify só remove por posição e demora quase um segundo para mostrar o resultado, então
    /// vale pedir várias juntas. Mas um pedido que chegue depois de outro já aplicado encontra a
    /// fila andada: com n músicas, só até a metade delas ninguém alcança as da playlist.
    pub async fn limpar_fila(
        &self,
        registro: &Registro,
        mut saiu: impl FnMut(usize, &Item, usize),
    ) -> Result<(), Erro> {
        let mut fila = self.fila().await?;
        let pedidas = fila.next_tracks.iter().filter(|i| i.pedida()).cloned();
        let mut alvos: Vec<(usize, Item)> = pedidas.enumerate().collect();
        let mut em_vao = 0;
        while !alvos.is_empty() {
            let e_alvo = |i: &Item| alvos.iter().any(|(_, a)| a.uid == i.uid);
            let posicoes = fila.next_tracks.iter().enumerate();
            let posicoes: Vec<usize> = posicoes
                .filter(|(_, i)| e_alvo(i))
                .map(|(p, _)| p)
                .collect();
            let quantas = match self.uma_por_vez.load(Ordering::Relaxed) {
                true => 1,
                false => posicoes.len().div_ceil(2).min(JUNTAS),
            };
            let (antes, inicio) = (alvos.len(), Instant::now());
            let pedidos = posicoes[..quantas].iter().map(|p| self.remover(*p));
            let erro = join_all(pedidos).await.into_iter().find_map(Result::err);

            let limite = match &erro {
                _ if quantas > 1 => LIMITE_JUNTAS,
                Some(_) => GRACA,
                None => LIMITE_UMA,
            };
            let mut primeira_em = None;
            loop {
                fila = self.fila_agora().await?;
                let atual = fila.currently_playing.as_ref().map(|i| &i.uid);
                let ainda =
                    |(_, a): &(usize, Item)| fila.next_tracks.iter().any(|i| i.uid == a.uid);
                let (ficaram, foram): (Vec<_>, Vec<_>) = alvos.into_iter().partition(ainda);
                alvos = ficaram;
                // A que começou a tocar também não está mais na fila, mas não foi tirada.
                for (ordem, a) in foram.iter().filter(|(_, a)| Some(&a.uid) != atual) {
                    saiu(*ordem, a, alvos.len());
                }
                let sairam = antes - alvos.len();
                if sairam > 0 {
                    primeira_em.get_or_insert_with(Instant::now);
                }
                let esperou = primeira_em.is_some_and(|p: Instant| p.elapsed() > GRACA);
                if sairam >= quantas || esperou || inicio.elapsed() > limite {
                    break;
                }
                sleep(ENTRE_CONFERENCIAS).await;
            }
            let sairam = antes - alvos.len();
            let levou = inicio.elapsed().as_millis();
            let texto = format!("limpeza: {quantas} juntas, {sairam} saíram em {levou} ms");
            registro.anotar(Tipo::Comando, texto);
            if quantas > 1 {
                if sairam < 2 {
                    self.uma_por_vez.store(true, Ordering::Relaxed);
                }
                continue;
            }
            em_vao = if sairam == 0 { em_vao + 1 } else { 0 };
            if em_vao == TENTATIVAS {
                let texto = "o Spotify não tirou as músicas da fila";
                return Err(erro.unwrap_or_else(|| Erro::Programa(texto.into())));
            }
        }
        Ok(())
    }

    async fn remover(&self, posicao: usize) -> Result<(), Erro> {
        let posicao = posicao.to_string();
        self.rodar(&["queue", "remove", &posicao]).await.map(drop)
    }
}
