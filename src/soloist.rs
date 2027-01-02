//! O Soloist, o player oficial do Spotify sem tela. É ele que faz o som quando o Unjam toca
//! sozinho, com o Spotify fechado: aqui ele é baixado, ligado, ouvido e mantido de pé.
use crate::erro::Erro;
use crate::instalar;
use crate::nucleo::Modos;
use crate::spotify::{Faixa, Referencia, Repetir};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Notify, mpsc, oneshot};
use tokio::time::{sleep, sleep_until, timeout};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

/// Como ele aparece na lista de aparelhos do Spotify.
pub const NOME: &str = "Unjam";
/// Onde a pessoa cria a chave dela.
pub const PAGINA_DA_CHAVE: &str = "https://developer.spotify.com/dashboard/soloist";

const VOLUME_INICIAL: u8 = 60;
const CACHE_MB: &str = "2048";
/// Quanto esperar ele abrir a porta por onde conversa.
const LIMITE_LIGAR: Duration = Duration::from_secs(20);
const LIMITE_RESPOSTA: Duration = Duration::from_secs(5);
/// Se cair sozinho, quanto esperar antes de cada nova tentativa.
const TENTATIVAS: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(10),
    Duration::from_secs(30),
];
/// Ficou de pé por este tempo: as quedas de antes não contam mais.
const FIRME: Duration = Duration::from_secs(60);
/// O programa saiu porque aquela versão venceu.
const VENCEU: i32 = 10;
/// Ao ligar, ele diz que está sem conta até terminar de entrar na que já conhece.
const LIMITE_ENTRAR: Duration = Duration::from_secs(8);
/// Quantas próximas pedir: a lista de uma playlist grande não acabaria nunca.
const PROXIMAS: u64 = 50;
const SEM_JANELA: u32 = 0x0800_0000;

/// O que falta para ele tocar.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Preparo {
    #[default]
    Ligando,
    /// A pessoa ainda não colou a chave dela.
    SemChave,
    /// De 0 a 100.
    Baixando(u8),
    /// Está de pé, mas ainda não foi ligado à conta.
    SemConta,
    Pronto,
    Falhou(String),
}

/// Até onde ele foi na última vez que tentaram ligá-lo à conta. Em ordem: uma tentativa só avança.
#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
pub enum Entrada {
    /// Nenhum Spotify entregou a conta.
    #[default]
    NaoChegou,
    /// A conta chegou, e ele não disse mais nada.
    Calou,
    /// O Spotify não deixou ele entrar.
    Recusada,
}

/// O que o player está fazendo agora.
#[derive(Debug, Clone, Default)]
pub struct Som {
    /// A conta está tocando aqui, e não em outro aparelho.
    pub ativo: bool,
    pub tocando: bool,
    pub faixa: Option<Faixa>,
    posicao_ms: u64,
    lido_em: Option<Instant>,
    pub volume: Option<u8>,
    pub modos: Modos,
    /// Nome da playlist, álbum ou artista de onde vêm as próximas.
    pub contexto: Option<String>,
    /// As próximas, e se cada uma foi pedida por alguém.
    pub fila: Vec<(Faixa, bool)>,
}

impl Som {
    /// A posição e quando ela valia.
    pub fn posicao(&self) -> (u64, Instant) {
        (self.posicao_ms, self.lido_em.unwrap_or_else(Instant::now))
    }
}

pub enum Evento {
    Preparo(Preparo),
    Som(Box<Som>),
}

struct Comando {
    texto: Value,
    resposta: oneshot::Sender<Result<(), Erro>>,
}

pub struct Soloist {
    /// Onde ficam o programa, os dados e a música guardada.
    pasta: PathBuf,
    /// Aberto só enquanto ele está de pé.
    comandos: Mutex<Option<mpsc::Sender<Comando>>>,
    eventos: mpsc::UnboundedSender<Evento>,
    /// Colada pela pessoa e ainda não entregue a ele. É um segredo: nunca vai para o log.
    chave: Mutex<Option<String>>,
    /// Acorda quem espera uma chave ou uma nova tentativa.
    acordar: Notify,
    volume: AtomicU8,
    entrada: Arc<Mutex<Entrada>>,
}

/// Por que ele parou.
enum Fim {
    Venceu,
    Caiu(String),
    /// A pessoa colou outra chave ou pediu para tentar de novo.
    Recomecar,
}

impl Soloist {
    pub fn instalado(pasta: PathBuf) -> (Arc<Soloist>, mpsc::UnboundedReceiver<Evento>) {
        let volume = std::fs::read_to_string(pasta.join("volume")).ok();
        let volume = volume.and_then(|v| v.trim().parse::<u8>().ok());
        let volume = volume.unwrap_or(VOLUME_INICIAL);
        let (eventos, ouvir) = mpsc::unbounded_channel();
        let soloist = Arc::new(Soloist {
            pasta,
            comandos: Mutex::default(),
            eventos,
            chave: Mutex::default(),
            acordar: Notify::new(),
            volume: AtomicU8::new(volume.min(100)),
            entrada: Arc::default(),
        });
        tokio::spawn(cuidar(soloist.clone()));
        (soloist, ouvir)
    }

    pub fn pasta_padrao() -> Option<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(base).join("Unjam").join("soloist"))
    }

    /// A pessoa já fez a parte dela uma vez: dá para contar com ele desde o começo.
    pub fn preparado(&self) -> bool {
        tem_chave(&self.pasta) && self.pasta.join("ligado").exists()
    }

    /// O nome dele para a API do Spotify.
    pub fn aparelho(&self) -> Option<String> {
        let id = std::fs::read_to_string(dados(&self.pasta).join(".device_id")).ok()?;
        Some(id.trim().to_string()).filter(|id| !id.is_empty())
    }

    /// Recebe a chave que a pessoa colou e começa a preparar tudo.
    pub fn usar_chave(&self, chave: &str) -> Result<(), Erro> {
        let chave = chave.trim();
        if !parece_chave(chave) {
            let texto = "isso não parece uma chave: copie de novo da página do Spotify";
            return Err(Erro::Entrada(texto.into()));
        }
        *self.chave.lock().unwrap() = Some(chave.to_string());
        self.acordar.notify_one();
        Ok(())
    }

    pub fn tentar_de_novo(&self) {
        self.acordar.notify_one();
    }

    /// Esquece a chave guardada, para a pessoa colar outra.
    pub fn trocar_chave(&self) {
        let _ = std::fs::remove_file(arquivo_da_chave(&self.pasta));
        self.acordar.notify_one();
    }

    /// Esquece a tentativa anterior de entrar na conta.
    pub fn nova_entrada(&self) {
        *self.entrada.lock().unwrap() = Entrada::default();
    }

    pub fn entrada(&self) -> Entrada {
        *self.entrada.lock().unwrap()
    }

    pub async fn mandar(&self, comando: &str, extras: Value) -> Result<(), Erro> {
        let desligado = || Erro::Programa("o player do Unjam ainda não está ligado".into());
        let enviar = self
            .comandos
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(desligado)?;
        let mut texto = json!({ "type": "command", "command": comando });
        for (campo, valor) in extras.as_object().into_iter().flatten() {
            texto[campo] = valor.clone();
        }
        let (resposta, ouvir) = oneshot::channel();
        let comando = Comando { texto, resposta };
        enviar.send(comando).await.map_err(|_| desligado())?;
        ouvir.await.map_err(|_| desligado())?
    }

    fn contar(&self, preparo: Preparo) {
        // Se ninguém ouve, a janela já fechou.
        let _ = self.eventos.send(Evento::Preparo(preparo));
    }

    fn guardar_volume(&self, volume: u8) {
        if self.volume.swap(volume, Ordering::Relaxed) != volume {
            // Só uma comodidade: sem isto, na próxima vez o volume volta ao padrão.
            let _ = std::fs::write(self.pasta.join("volume"), volume.to_string());
        }
    }

    /// Conversa com ele até a ligação cair.
    async fn conversar(&self, endereco: &str) -> Result<(), Erro> {
        let caiu = |e: String| Erro::Programa(format!("a conversa com o player caiu: {e}"));
        let (mut linha, _) = connect_async(endereco)
            .await
            .map_err(|e| caiu(e.to_string()))?;
        let (enviar, mut comandos) = mpsc::channel::<Comando>(16);
        *self.comandos.lock().unwrap() = Some(enviar);
        let mut som = Som::default();
        let mut ligado = false;
        // Quando desistir de esperar ele entrar sozinho na conta.
        let mut sem_conta_em: Option<Instant> = None;
        let abriu_em = Instant::now();
        // Ele responde pelo nome do comando, sem número: um de cada vez.
        let mut esperando: Option<(Comando, Instant)> = None;
        loop {
            let prazo = esperando
                .as_ref()
                .map(|(_, desde)| *desde + LIMITE_RESPOSTA);
            tokio::select! {
                mensagem = linha.next() => {
                    let texto = match mensagem {
                        Some(Ok(Message::Text(texto))) => texto,
                        Some(Ok(Message::Close(_))) | None => return Ok(()),
                        Some(Ok(_)) => continue,
                        Some(Err(e)) => return Err(caiu(e.to_string())),
                    };
                    let Ok(evento) = serde_json::from_str::<Value>(&texto) else { continue };
                    match evento["type"].as_str().unwrap_or_default() {
                        "auth_state" => {
                            let agora = evento["logged_in"] == true;
                            if agora && !ligado {
                                self.lembrar_que_ligou();
                                for pergunta in ["get_state", "get_queue"] {
                                    let p = perguntar(pergunta);
                                    linha.send(p).await.map_err(|e| caiu(e.to_string()))?;
                                }
                            }
                            ligado = agora;
                            sem_conta_em = None;
                            if agora {
                                self.contar(Preparo::Pronto);
                            } else if self.preparado() && abriu_em.elapsed() < LIMITE_ENTRAR {
                                sem_conta_em = Some(abriu_em + LIMITE_ENTRAR);
                            } else {
                                self.contar(Preparo::SemConta);
                            }
                        }
                        "command_result" => {
                            let e_ele = |(c, _): &mut (Comando, Instant)| {
                                c.texto["command"] == evento["command"]
                            };
                            if let Some((c, _)) = esperando.take_if(e_ele) {
                                let _ = c.resposta.send(Ok(()));
                            }
                        }
                        "error" => {
                            if let Some((c, _)) = esperando.take() {
                                let motivo = evento["message"].as_str().unwrap_or("sem explicação");
                                let texto = format!("o player recusou: {motivo}");
                                let _ = c.resposta.send(Err(Erro::Programa(texto)));
                            }
                        }
                        tipo => {
                            if som.ouvir(tipo, &evento) {
                                if let Some(volume) = som.volume.filter(|_| ligado) {
                                    self.guardar_volume(volume);
                                }
                                let _ = self.eventos.send(Evento::Som(Box::new(som.clone())));
                            }
                            if tipo == "track_changed" || tipo == "context_changed" {
                                let p = perguntar("get_queue");
                                linha.send(p).await.map_err(|e| caiu(e.to_string()))?;
                            }
                        }
                    }
                }
                () = sleep_until(sem_conta_em.unwrap_or(abriu_em).into()), if sem_conta_em.is_some() => {
                    sem_conta_em = None;
                    self.contar(Preparo::SemConta);
                }
                Some(comando) = comandos.recv(), if esperando.is_none() => {
                    let texto = Message::text(comando.texto.to_string());
                    linha.send(texto).await.map_err(|e| caiu(e.to_string()))?;
                    esperando = Some((comando, Instant::now()));
                }
                () = sleep_until(prazo.unwrap_or_else(Instant::now).into()), if prazo.is_some() => {
                    if let Some((c, _)) = esperando.take() {
                        let texto = "o player do Unjam não respondeu";
                        let _ = c.resposta.send(Err(Erro::Programa(texto.into())));
                    }
                }
            }
        }
    }

    fn lembrar_que_ligou(&self) {
        let _ = std::fs::write(self.pasta.join("ligado"), "");
    }

    /// Prepara, liga e conversa, até ele parar.
    async fn viver(&self, pasta: &Path, vencido: bool) -> Result<Fim, Erro> {
        let programa = instalar::programa(pasta, vencido, |parte| {
            self.contar(Preparo::Baixando(parte));
        })
        .await?;
        let chave = self.chave.lock().unwrap().take();
        if let Some(chave) = chave {
            entregar_chave(&programa, pasta, &chave).await?;
        }
        self.contar(Preparo::Ligando);
        let porta = dados(pasta).join("ws.port");
        // Sobra de uma vez em que ele não fechou direito.
        let _ = std::fs::remove_file(&porta);
        let mut filho = self.ligar(&programa, pasta)?;
        let _amarra = instalar::amarrar(&filho);
        let desde = Instant::now();
        let porta = loop {
            let lida = std::fs::read_to_string(&porta).ok();
            if let Some(n) = lida.and_then(|t| t.trim().parse::<u16>().ok()) {
                break n;
            }
            if let Some(saiu) = filho.try_wait()? {
                return Ok(fim(saiu.code()));
            }
            if desde.elapsed() > LIMITE_LIGAR {
                let _ = filho.kill().await;
                return Ok(Fim::Caiu("ele demorou demais para ligar".into()));
            }
            sleep(Duration::from_millis(100)).await;
        };
        let endereco = format!("ws://127.0.0.1:{porta}");
        let fim = tokio::select! {
            saiu = filho.wait() => return Ok(fim(saiu?.code())),
            fim = async {
                loop {
                    let comeco = Instant::now();
                    let caiu = self.conversar(&endereco).await;
                    self.comandos.lock().unwrap().take();
                    // Um tropeço na conversa não derruba a música; dois seguidos, sim.
                    if comeco.elapsed() < Duration::from_secs(5) {
                        let motivo = caiu.err().map(|e| e.to_string());
                        break Fim::Caiu(motivo.unwrap_or("ele parou de responder".into()));
                    }
                }
            } => fim,
            () = self.acordar.notified() => Fim::Recomecar,
        };
        // Se ele mesmo caiu, a conversa cai junto: o código de saída explica melhor.
        if let Ok(Ok(saiu)) = timeout(Duration::from_millis(500), filho.wait()).await {
            return Ok(self::fim(saiu.code()));
        }
        let _ = filho.kill().await;
        Ok(fim)
    }

    fn ligar(&self, programa: &Path, pasta: &Path) -> Result<Child, Erro> {
        let volume = self.volume.load(Ordering::Relaxed).to_string();
        let mut comando = Command::new(programa);
        comando.args(["--device-name", NOME]);
        comando.arg("--data-dir").arg(dados(pasta));
        comando.arg("--cache-dir").arg(pasta.join("guardadas"));
        comando.args(["--cache-size", CACHE_MB, "--ws", "127.0.0.1:0"]);
        comando.args(["--initial-volume", &volume]);
        // Sem conta, ele só explica no que escreve por que não entrou.
        let escutar = !self.preparado();
        let saida = || {
            if escutar {
                Stdio::piped()
            } else {
                Stdio::null()
            }
        };
        if escutar {
            comando.arg("--verbose");
        }
        let mut filho = comando
            .stdin(Stdio::null())
            .stdout(saida())
            .stderr(saida())
            .creation_flags(SEM_JANELA)
            .kill_on_drop(true)
            .spawn()?;
        if let Some(saida) = filho.stdout.take() {
            tokio::spawn(escutar_entrada(saida, self.entrada.clone()));
        }
        if let Some(saida) = filho.stderr.take() {
            tokio::spawn(escutar_entrada(saida, self.entrada.clone()));
        }
        Ok(filho)
    }
}

/// Só confere o jeito; quem diz se a chave vale é o player.
pub fn parece_chave(texto: &str) -> bool {
    let chave = texto.trim();
    (8..=4096).contains(&chave.len()) && chave.chars().all(|c| c.is_ascii_graphic())
}

/// Lê até ele fechar, mesmo depois de entrar: com a saída cheia, ele travaria. As linhas podem ter
/// dados da conta, então nenhuma é guardada.
async fn escutar_entrada(saida: impl AsyncRead + Unpin, entrada: Arc<Mutex<Entrada>>) {
    let mut linhas = BufReader::new(saida).split(b'\n');
    while let Ok(Some(linha)) = linhas.next_segment().await {
        if let Some(nova) = o_que_conta(&String::from_utf8_lossy(&linha)) {
            let mut entrada = entrada.lock().unwrap();
            if nova > *entrada {
                *entrada = nova;
            }
        }
    }
}

fn o_que_conta(linha: &str) -> Option<Entrada> {
    const RECUSAS: [&str; 3] = [
        "Access denied from backend",
        "session_access_denied",
        "login failed",
    ];
    if RECUSAS.iter().any(|r| linha.contains(r)) {
        return Some(Entrada::Recusada);
    }
    linha.contains("received addUser").then_some(Entrada::Calou)
}

fn dados(pasta: &Path) -> PathBuf {
    pasta.join("dados")
}

fn arquivo_da_chave(pasta: &Path) -> PathBuf {
    dados(pasta).join("credentials").join("api_key")
}

fn tem_chave(pasta: &Path) -> bool {
    arquivo_da_chave(pasta).exists()
}

fn perguntar(o_que: &str) -> Message {
    let texto = json!({ "type": "command", "command": o_que, "limit": PROXIMAS });
    Message::text(texto.to_string())
}

fn fim(codigo: Option<i32>) -> Fim {
    match codigo {
        Some(VENCEU) => Fim::Venceu,
        Some(codigo) => Fim::Caiu(format!("ele fechou sozinho (código {codigo:#x})")),
        None => Fim::Caiu("ele fechou sozinho".into()),
    }
}

/// O próprio Soloist guarda a chave. Vai pela entrada dele, para não aparecer na lista de
/// programas do Windows.
async fn entregar_chave(programa: &Path, pasta: &Path, chave: &str) -> Result<(), Erro> {
    std::fs::create_dir_all(dados(pasta))?;
    let mut filho = Command::new(programa)
        .arg("setup-api-key")
        .arg("--data-dir")
        .arg(dados(pasta))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(SEM_JANELA)
        .kill_on_drop(true)
        .spawn()?;
    let mut entrada = filho.stdin.take().expect("a entrada foi pedida acima");
    entrada.write_all(format!("{chave}\n").as_bytes()).await?;
    drop(entrada);
    let saiu = timeout(LIMITE_LIGAR, filho.wait()).await;
    match saiu {
        Ok(Ok(saiu)) if saiu.success() => Ok(()),
        _ => Err(Erro::Programa("o player não aceitou a chave".into())),
    }
}

/// Mantém o player de pé enquanto o app existir.
async fn cuidar(s: Arc<Soloist>) {
    let pasta = s.pasta.clone();
    let (mut quedas, mut vencido) = (0, false);
    loop {
        if !tem_chave(&pasta) && s.chave.lock().unwrap().is_none() {
            s.contar(Preparo::SemChave);
            s.acordar.notified().await;
            continue;
        }
        let desde = Instant::now();
        let fim = s.viver(&pasta, vencido).await;
        s.comandos.lock().unwrap().take();
        if desde.elapsed() > FIRME {
            (quedas, vencido) = (0, false);
        }
        let motivo = match fim {
            Ok(Fim::Recomecar) => {
                (quedas, vencido) = (0, false);
                continue;
            }
            // A versão nova já veio e também venceu: insistir baixaria a mesma para sempre.
            Ok(Fim::Venceu) if vencido => {
                "o Spotify ainda não publicou uma versão nova do player".to_string()
            }
            Ok(Fim::Venceu) => {
                vencido = true;
                continue;
            }
            Ok(Fim::Caiu(motivo)) => motivo,
            Err(e) => e.to_string(),
        };
        // Sem a chave, tentar de novo não adianta: ela não foi aceita.
        let sem_chave = !tem_chave(&pasta) && s.chave.lock().unwrap().is_none();
        if let Some(espera) = TENTATIVAS.get(quedas).filter(|_| !vencido && !sem_chave) {
            quedas += 1;
            s.contar(Preparo::Ligando);
            let _ = timeout(*espera, s.acordar.notified()).await;
            continue;
        }
        s.contar(Preparo::Falhou(motivo));
        s.acordar.notified().await;
        (quedas, vencido) = (0, false);
    }
}

impl Som {
    /// Atualiza com um evento; `false` se ele não muda nada do que interessa.
    fn ouvir(&mut self, tipo: &str, e: &Value) -> bool {
        match tipo {
            "playback_state" => {
                self.ativo = e["is_active"] == true;
                self.estado(&e["status"]);
                self.faixa = faixa(&e["item"]);
                self.contexto = contexto(&e["context"]);
                self.posicao_de(&e["position"]);
                self.volume = volume(&e["volume"]);
                self.modos = modos(&e["options"]);
            }
            "track_changed" => {
                self.faixa = faixa(&e["item"]);
                (self.posicao_ms, self.lido_em) = (0, Some(Instant::now()));
            }
            "playback_changed" => {
                (self.posicao_ms, self.lido_em) = (self.agora_ms(), Some(Instant::now()));
                self.estado(&e["status"]);
            }
            "position_sync" => self.posicao_de(&e["position"]),
            "volume_changed" => self.volume = volume(&e["volume"]),
            "device_changed" => self.ativo = e["is_active"] == true,
            "context_changed" => self.contexto = contexto(&e["context"]),
            "options_changed" => self.modos = modos(&e["options"]),
            "queue_changed" => {
                let proximas = e["upcoming"].as_array().map(Vec::as_slice);
                let uma = |p: &Value| Some((faixa(&p["item"])?, p["source"] == "queue"));
                let proximas = proximas.unwrap_or_default().iter().filter_map(uma);
                self.fila = proximas.take(PROXIMAS as usize).collect();
            }
            _ => return false,
        }
        true
    }

    fn estado(&mut self, status: &Value) {
        // Carregando conta como tocando: senão o botão piscaria a cada troca de música.
        self.tocando = matches!(status.as_str(), Some("playing" | "buffering"));
    }

    fn agora_ms(&self) -> u64 {
        let (posicao, desde) = self.posicao();
        match self.tocando {
            true => posicao + desde.elapsed().as_millis() as u64,
            false => posicao,
        }
    }

    /// Ele diz onde a música estava numa certa hora; daqui sai onde ela está agora.
    fn posicao_de(&mut self, p: &Value) {
        let quando = p["timestamp_ms"].as_u64().unwrap_or(0);
        let agora = SystemTime::now().duration_since(UNIX_EPOCH);
        let agora = agora.map_or(0, |d| d.as_millis() as u64);
        let passou = if quando == 0 {
            0
        } else {
            agora.saturating_sub(quando)
        };
        let andou = passou as f64 * p["speed"].as_f64().unwrap_or(0.0).clamp(0.0, 4.0);
        let posicao = p["position_ms"].as_u64().unwrap_or(0);
        (self.posicao_ms, self.lido_em) = (posicao + andou as u64, Some(Instant::now()));
    }
}

fn volume(v: &Value) -> Option<u8> {
    v.as_u64().map(|v| v.min(100) as u8)
}

fn modos(v: &Value) -> Modos {
    Modos {
        aleatorio: v["shuffle"] == true,
        repetir: match v["repeat"].as_str() {
            Some("context") => Repetir::Tudo,
            Some("track") => Repetir::Uma,
            _ => Repetir::Nada,
        },
    }
}

fn nome(entidade: &Value) -> Option<String> {
    let nome = entidade["decorations"]["identity"]["name"].as_str()?;
    Some(nome.to_string()).filter(|n| !n.is_empty())
}

fn contexto(v: &Value) -> Option<String> {
    // Uma música sozinha é o próprio contexto dela: repetir o nome não diz nada.
    nome(v).filter(|_| !matches!(v["entity_type"].as_str(), Some("track" | "episode")))
}

fn id(entidade: &Value) -> Option<String> {
    let id = entidade["uri"].as_str()?.rsplit(':').next()?;
    Some(id.to_string()).filter(|id| !id.is_empty())
}

/// As últimas da lista podem vir só com o endereço; o nome fica vazio até alguém contar.
fn faixa(v: &Value) -> Option<Faixa> {
    if !matches!(v["entity_type"].as_str(), Some("track" | "episode")) {
        return None;
    }
    let enfeites = &v["decorations"];
    let criadores = enfeites["creators"].as_array().map(Vec::as_slice);
    let criadores = criadores.unwrap_or_default();
    let artistas: Vec<String> = criadores
        .iter()
        .filter_map(|c| nome(&c["entity"]))
        .collect();
    let artista = criadores.first().and_then(|c| {
        let (id, nome) = (id(&c["entity"])?, nome(&c["entity"])?);
        Some(Referencia { id, nome })
    });
    let album = &enfeites["parent"]["entity"];
    Some(Faixa {
        id: id(v)?,
        uri: v["uri"].as_str()?.to_string(),
        nome: nome(v).unwrap_or_default(),
        artistas: artistas.join(", "),
        album: nome(album),
        album_id: id(album),
        duracao_ms: enfeites["playback"]["duration_ms"].as_u64().unwrap_or(0),
        capa: capa(&enfeites["visual_identity"]["cover"]),
        artista,
        ..Default::default()
    })
}

fn capa(v: &Value) -> Option<String> {
    let capas = v.as_array()?;
    let de_tamanho = |t: &str| capas.iter().find(|c| c["size"] == t);
    let melhor = ["large", "default", "xlarge"]
        .into_iter()
        .find_map(de_tamanho);
    let url = melhor.or(capas.first())?["url"].as_str()?;
    Some(url.to_string()).filter(|u| u.starts_with("http"))
}
