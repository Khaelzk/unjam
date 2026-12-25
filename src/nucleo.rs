//! O coração do app: acompanha a música, guarda o que está acontecendo e executa os comandos.
//! O som vem do próprio Unjam (`sozinho`) ou, na Jam, do Spotify deste PC.
//! Não sabe nada de tela; quem desenha pede um retrato (`Visao`) e é avisado quando ele muda.
mod jam;
mod sozinho;

use crate::acompanhar::{Acompanhamento, Enviada, Situacao};
use crate::erro::Erro;
use crate::programa::{Item, Jam, Programa};
use crate::registro::{Observador, Registro, Tipo, tempo};
use crate::soloist::{Evento, NOME, Preparo, Soloist};
use crate::spotify::{Aparelho, Faixa, PAGINA, Pessoa, Repetir, Spotify};
use futures_util::future::join_all;
use serde_json::{Value, json};
use sozinho::Sozinho;
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::{Notify, OnceCell};
use tokio::time::{sleep, timeout};

const RITMO: Duration = Duration::from_secs(5);
const RITMO_NA_SUSPEITA: Duration = Duration::from_secs(2);
/// Ler menos a fila pela internet poupa a cota da API.
const RITMO_FILA: Duration = Duration::from_secs(10);
const RITMO_COM_ERRO: Duration = Duration::from_secs(10);
const RITMO_SEM_COTA: Duration = Duration::from_secs(120);
/// O Spotify leva um instante para refletir um comando.
const APOS_COMANDO: Duration = Duration::from_millis(1200);
/// Logo depois de um comando é quando os problemas aparecem: olhar mais de perto.
const DE_PERTO: Duration = Duration::from_secs(20);
const RITMO_JAM: Duration = Duration::from_secs(10);
/// Reconectando, o Spotify demora a falar da Jam: uma falha só não quer dizer que ela fechou.
const FALHAS_SEM_JAM: u8 = 3;
/// Por quanto tempo oferecer para desfazer a limpeza da fila.
const PRAZO_DESFAZER: Duration = Duration::from_secs(60);
/// O máximo de músicas que vão juntas numa lista solta.
pub const EM_SEQUENCIA: usize = 500;
/// Quantas páginas das curtidas ler para misturar.
const PAGINAS_SORTEADAS: usize = 6;
/// Quanto esperar uma lista começar.
const LIMITE_COMECAR: Duration = Duration::from_millis(2500);
const ENTRE_OLHADAS: Duration = Duration::from_millis(50);
/// Folga depois do fim previsto da música, para a troca aparecer logo na tela.
const APOS_O_FIM: Duration = Duration::from_millis(300);
/// Logo depois de mudar o volume, o aleatório ou o repetir, o Spotify ainda conta o antigo.
const ASSENTA: Duration = Duration::from_secs(3);
/// A partir daqui, "voltar" recomeça a música em vez de ir para a anterior.
const RECOMECA_APOS_MS: u64 = 3000;
const TELA_FECHADA: Duration = Duration::from_secs(15);

pub struct Nucleo {
    pub spotify: Spotify,
    pub programa: Programa,
    /// O player do próprio Unjam. Sem ele, o app só controla o Spotify.
    pub soloist: Option<Arc<Soloist>>,
    pub registro: Registro,
    /// Quem entrega músicas ao player ou pula: um de cada vez.
    mao: tokio::sync::Mutex<()>,
    quadro: Mutex<Quadro>,
    /// Acorda a vigia antes da hora.
    olhar_ja: Notify,
    eu: OnceCell<Pessoa>,
    versao: AtomicU64,
    ao_mudar: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

/// Quem está fazendo o som.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Fonte {
    /// O Spotify, neste PC ou em outro aparelho.
    #[default]
    Spotify,
    /// O próprio Unjam, sem o Spotify aberto.
    Sozinho,
}

#[derive(Debug, Clone)]
pub struct Proxima {
    pub faixa: Faixa,
    /// Foi mandada por este app.
    pub minha: bool,
    /// Alguém pediu, em vez de vir da playlist.
    pub pedida: bool,
    /// Está na fila do próprio Unjam: por este número dá para tirar ou mudar de lugar.
    pub numero: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Tocando {
    pub faixa: Faixa,
    pub tocando: bool,
    progresso_ms: u64,
    lido_em: Instant,
}

impl Tocando {
    /// Uma inventada, parada no primeiro terço.
    pub fn de_exemplo(nome: &str, artistas: &str) -> Tocando {
        let faixa = Faixa {
            nome: nome.into(),
            artistas: artistas.into(),
            duracao_ms: 180_000,
            ..Default::default()
        };
        Tocando {
            faixa,
            tocando: false,
            progresso_ms: 60_000,
            lido_em: Instant::now(),
        }
    }

    /// Onde a música está agora, contando o tempo desde a última leitura.
    pub fn posicao_ms(&self) -> u64 {
        let andou = match self.tocando {
            true => self.lido_em.elapsed().as_millis() as u64,
            false => 0,
        };
        (self.progresso_ms + andou).min(self.faixa.duracao_ms)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Modos {
    pub aleatorio: bool,
    pub repetir: Repetir,
}

/// Retrato do que está acontecendo, para desenhar.
#[derive(Clone, Default)]
pub struct Visao {
    pub fonte: Fonte,
    /// Como está o player do Unjam. `None` se este app não tem um.
    pub preparo: Option<Preparo>,
    /// O que está sendo feito agora, enquanto a Jam ou a conta é ligada ou desligada.
    pub etapa: Option<String>,
    /// Já houve ao menos uma leitura de quem faz o som.
    pub leu: bool,
    pub tocando: Option<Tocando>,
    pub aparelho: Option<String>,
    pub volume: Option<u8>,
    pub modos: Modos,
    pub proximas: Vec<Proxima>,
    /// De onde vêm as próximas que ninguém pediu.
    pub contexto: Option<String>,
    pub enviadas: Vec<Enviada>,
    /// Quantas saíram na última limpeza e ainda podem voltar.
    pub tiradas: usize,
    pub limpando: Option<(usize, usize)>,
    pub jam: Option<Jam>,
    /// O Spotify deste PC respondeu na última leitura.
    pub programa_ok: Option<bool>,
    pub aviso: Option<String>,
}

#[derive(Default)]
struct Quadro {
    fonte: Fonte,
    preparo: Option<Preparo>,
    sozinho: Sozinho,
    etapa: Option<String>,
    /// Foi o Unjam que abriu o Spotify, então é ele que fecha.
    abriu_spotify: bool,
    leu: bool,
    tocando: Option<Tocando>,
    aparelho: Option<String>,
    volume: Option<u8>,
    volume_mudou_em: Option<Instant>,
    modos: Modos,
    modos_mudaram_em: Option<Instant>,
    /// As próximas, e se cada uma foi pedida por alguém.
    fila: Vec<(Faixa, bool)>,
    fila_lida_em: Option<Instant>,
    /// Capa e duração, que só a API da internet conta, por URI.
    conhecidas: HashMap<String, Faixa>,
    capas_lidas_em: Option<Instant>,
    /// De onde vem a sequência. `None` enquanto não foi perguntado.
    contexto: Option<Option<String>>,
    jam: Option<Jam>,
    jam_lida_em: Option<Instant>,
    jam_falhas: u8,
    /// O `spotify_cli.exe` respondeu na última leitura.
    programa_ok: Option<bool>,
    /// As que a última limpeza tirou, com a ordem que tinham na fila, para poder desfazer.
    tiradas: Vec<(usize, Faixa)>,
    tiradas_em: Option<Instant>,
    enviadas: Acompanhamento,
    aviso: Option<String>,
    tela_vista_em: Option<Instant>,
    /// Com a janela fechada, os painéis flutuantes ainda querem saber quando a música troca.
    espiar: bool,
    comando_em: Option<Instant>,
    /// Um comando mudou isto aqui: uma leitura começada antes já nasceu velha.
    tocando_mudou_em: Option<Instant>,
    fila_mudou_em: Option<Instant>,
    /// Quantas já saíram e quantas são, enquanto a fila é limpa.
    limpando: Option<(usize, usize)>,
    observador: Observador,
}

impl Quadro {
    fn proximas(&self) -> Vec<Proxima> {
        if self.fonte == Fonte::Sozinho {
            return self.sozinho.proximas(&self.fila);
        }
        let faixas: Vec<Faixa> = self.fila.iter().map(|(f, _)| f.clone()).collect();
        let minhas = self.enviadas.minhas(&faixas);
        let origens = self.fila.iter().map(|(_, pedida)| *pedida).zip(minhas);
        faixas
            .into_iter()
            .zip(origens)
            .map(|(faixa, (pedida, minha))| Proxima {
                faixa,
                minha,
                pedida,
                numero: None,
            })
            .collect()
    }
}

/// O quadro trancado. Quem mexe nele faz a tela se redesenhar ao soltar.
struct Guarda<'a> {
    quadro: MutexGuard<'a, Quadro>,
    nucleo: &'a Nucleo,
    mexeu: bool,
}

impl Deref for Guarda<'_> {
    type Target = Quadro;
    fn deref(&self) -> &Quadro {
        &self.quadro
    }
}

impl DerefMut for Guarda<'_> {
    fn deref_mut(&mut self) -> &mut Quadro {
        self.mexeu = true;
        &mut self.quadro
    }
}

impl Drop for Guarda<'_> {
    fn drop(&mut self) {
        if self.mexeu {
            self.nucleo.versao.fetch_add(1, Ordering::Release);
            if let Some(avisar) = self.nucleo.ao_mudar.get() {
                avisar();
            }
        }
    }
}

impl Nucleo {
    /// Com um player próprio, o Unjam toca sozinho e só usa o Spotify deste PC na Jam. Precisa ser
    /// chamado dentro do tokio.
    pub fn iniciar(
        spotify: Spotify,
        programa: Programa,
        soloist: Option<(Arc<Soloist>, UnboundedReceiver<Evento>)>,
        registro: Registro,
    ) -> Arc<Nucleo> {
        let (soloist, eventos) = soloist.unzip();
        let quadro = Quadro {
            fonte: match soloist.as_ref().is_some_and(|s| s.preparado()) {
                true => Fonte::Sozinho,
                false => Fonte::Spotify,
            },
            preparo: soloist.as_ref().map(|_| Preparo::Ligando),
            ..Default::default()
        };
        let nucleo = Arc::new(Nucleo {
            spotify,
            programa,
            soloist,
            registro,
            mao: Default::default(),
            quadro: Mutex::new(quadro),
            olhar_ja: Notify::new(),
            eu: OnceCell::new(),
            versao: AtomicU64::new(0),
            ao_mudar: OnceLock::new(),
        });
        tokio::spawn(vigiar(nucleo.clone()));
        tokio::spawn(vigiar_jam(nucleo.clone()));
        if let Some(eventos) = eventos {
            tokio::spawn(sozinho::ouvir(nucleo.clone(), eventos));
            tokio::spawn(sozinho::cuidar_da_fila(nucleo.clone()));
        }
        nucleo
    }

    /// `avisar` é chamado de outra linha de execução a cada mudança.
    pub fn ao_mudar(&self, avisar: impl Fn() + Send + Sync + 'static) {
        let _ = self.ao_mudar.set(Box::new(avisar));
    }

    /// Aumenta a cada mudança: enquanto for o mesmo, o retrato anterior ainda vale.
    pub fn versao(&self) -> u64 {
        self.versao.load(Ordering::Acquire)
    }

    fn quadro(&self) -> Guarda<'_> {
        Guarda {
            // Nada entra em pânico segurando a trava, e o quadro continua utilizável de todo modo.
            quadro: self.quadro.lock().unwrap_or_else(|e| e.into_inner()),
            nucleo: self,
            mexeu: false,
        }
    }

    /// Com a janela à vista, o Spotify é lido em ritmo constante; sem ela, descansa.
    pub fn janela_a_vista(&self) {
        let mut q = self.quadro();
        let estava_fechada = q.tela_vista_em.is_none_or(|v| v.elapsed() > TELA_FECHADA);
        // Direto no quadro: isto não muda nada do que se vê.
        q.quadro.tela_vista_em = Some(Instant::now());
        if estava_fechada {
            self.olhar_ja.notify_one();
        }
    }

    pub fn espiar(&self, sim: bool) {
        self.quadro().quadro.espiar = sim;
    }

    pub fn visao(&self) -> Visao {
        let q = self.quadro();
        Visao {
            fonte: q.fonte,
            preparo: q.preparo.clone(),
            etapa: q.etapa.clone(),
            leu: q.leu,
            tocando: q.tocando.clone(),
            aparelho: q.aparelho.clone(),
            volume: q.volume,
            modos: q.modos,
            proximas: q.proximas(),
            contexto: q.contexto.clone().flatten(),
            enviadas: q.enviadas.itens().to_vec(),
            tiradas: match q.tiradas_em {
                Some(t) if t.elapsed() < PRAZO_DESFAZER => q.tiradas.len(),
                _ => 0,
            },
            limpando: q.limpando,
            jam: q.jam.clone(),
            programa_ok: q.programa_ok,
            aviso: q.aviso.clone(),
        }
    }

    /// Olha o Spotify agora, sem esperar a próxima leitura.
    pub fn olhar_ja(&self) {
        self.olhar_ja.notify_one();
    }

    pub async fn eu(&self) -> Result<Pessoa, Erro> {
        self.eu.get_or_try_init(|| self.spotify.eu()).await.cloned()
    }

    /// O mesmo comando, para quem estiver fazendo o som: o Spotify ou o player do Unjam.
    async fn a_quem_toca(
        &self,
        spotify: impl Future<Output = Result<(), Erro>>,
        comando: &str,
        extras: Value,
    ) -> Result<(), Erro> {
        match self.soloist_em_uso() {
            Some(s) => s.mandar(comando, extras).await,
            None => spotify.await,
        }
    }

    /// Executa um comando e anota a resposta que ele teve.
    async fn comandar<T>(
        &self,
        o_que: &str,
        comando: impl Future<Output = Result<T, Erro>>,
    ) -> Result<T, Erro> {
        let inicio = Instant::now();
        let resposta = comando.await;
        let levou = inicio.elapsed().as_millis();
        match &resposta {
            Ok(_) => {
                let texto = format!("{o_que}: aceito em {levou} ms");
                self.registro.anotar(Tipo::Comando, texto);
            }
            Err(e) => {
                let texto = format!("{o_que}: falhou em {levou} ms: {e}");
                self.registro.anotar(Tipo::Erro, texto);
            }
        }
        self.quadro().comando_em = Some(Instant::now());
        resposta
    }

    /// Um comando que troca de música: o log sabe que foi o app, e a leitura seguinte é logo.
    async fn trocar(
        &self,
        o_que: &str,
        comando: impl Future<Output = Result<(), Erro>>,
    ) -> Result<(), Erro> {
        self.quadro()
            .observador
            .vai_pular("botão do app", Instant::now());
        let resposta = self.comandar(o_que, comando).await;
        if resposta.is_err() {
            self.quadro().observador.nao_pulou();
        }
        self.olhar_ja.notify_one();
        resposta
    }

    pub async fn pular(&self) -> Result<(), Erro> {
        if let Some(s) = self.soloist_em_uso() {
            return self.pular_sozinho(s).await;
        }
        self.trocar("pular", self.spotify.pular()).await
    }

    /// Volta para a anterior; passados uns segundos, recomeça a atual, como no Spotify.
    pub async fn voltar(&self) -> Result<(), Erro> {
        let posicao = self.quadro().tocando.as_ref().map(Tocando::posicao_ms);
        if posicao.is_some_and(|ms| ms > RECOMECA_APOS_MS) {
            return self.ir_para(0).await;
        }
        let volta = self.a_quem_toca(self.spotify.voltar(), "skip_prev", json!({}));
        self.trocar("voltar", volta).await
    }

    /// Toca já, sem passar pela fila: uma playlist ou álbum (`contexto`), ou uma lista solta.
    /// Se nenhum aparelho estiver ativo, usa o Spotify deste PC ou o primeiro que houver.
    pub async fn tocar(&self, pedido: Pedido) -> Result<(), Erro> {
        if let Some(s) = self.soloist_em_uso() {
            return self.tocar_sozinho(s, &pedido).await;
        }
        let o_que = format!("tocar agora {}", pedido.nome);
        let toca = async {
            match self.spotify.tocar_agora(&pedido, None).await {
                // Sem nenhum aparelho ativo.
                Err(Erro::Api { status: 404, .. }) => {}
                outra => return outra,
            }
            let aparelho = escolher_aparelho(self.spotify.aparelhos().await?);
            let aparelho = aparelho.ok_or_else(|| {
                Erro::Programa("abra o Spotify neste PC para a música ter onde tocar".into())
            })?;
            self.spotify.tocar_agora(&pedido, Some(&aparelho.id)).await
        };
        self.trocar(&o_que, toca).await?;
        // A lista de baixo muda toda: as capas novas não esperam a vez.
        self.quadro().capas_lidas_em = None;
        Ok(())
    }

    /// Toca fora de ordem. Uma lista solta desliga o aleatório ao começar: ela já vai misturada
    /// daqui, e ele só é ligado depois.
    pub async fn tocar_misturado(&self, mut pedido: Pedido) -> Result<(), Erro> {
        if pedido.contexto.is_none() {
            embaralhar(&mut pedido.faixas);
            pedido.faixas.truncate(EM_SEQUENCIA);
            let antes = self.uri_tocando();
            self.tocar(pedido).await?;
            self.esperar_trocar(antes).await;
            // A lista já saiu misturada; o botão aceso é só para combinar.
            let _ = self.mudar_aleatorio(true).await;
            return Ok(());
        }
        // Ligado antes, a primeira também sai misturada. Sem nada tocando, só dá depois.
        let ligou = self.mudar_aleatorio(true).await.is_ok();
        let antes = self.uri_tocando();
        self.tocar(pedido).await?;
        self.esperar_trocar(antes).await;
        // Trocar de lista pode ter desligado, e o player demora a contar.
        let religou = self.mudar_aleatorio(true).await;
        if ligou { Ok(()) } else { religou }
    }

    /// Ler todas as curtidas demoraria, e misturar só as que a janela já leu traria sempre as
    /// mesmas: sorteia algumas páginas das que faltam, de `desde` até `total`.
    pub async fn sortear_curtidas(&self, desde: u64, total: u64) -> Vec<String> {
        let mut paginas: Vec<u64> = (desde..total).step_by(PAGINA as usize).collect();
        embaralhar(&mut paginas);
        paginas.truncate(PAGINAS_SORTEADAS);
        let ler = paginas.into_iter().map(|p| self.spotify.curtidas(p));
        let lidas = join_all(ler).await.into_iter().flatten();
        lidas.flat_map(|p| p.itens).map(|f| f.uri).collect()
    }

    fn uri_tocando(&self) -> Option<String> {
        let q = self.quadro();
        q.tocando.as_ref().map(|t| t.faixa.uri.clone())
    }

    /// Ligar o aleatório antes de a lista nova começar valeria só para a antiga.
    async fn esperar_trocar(&self, antes: Option<String>) {
        let desde = Instant::now();
        while self.uri_tocando() == antes && desde.elapsed() < LIMITE_COMECAR {
            sleep(ENTRE_OLHADAS).await;
        }
    }

    /// Guarda as capas do que a janela já listou: a fila as mostra sem perguntar de novo.
    pub fn lembrar(&self, faixas: &[Faixa]) {
        let novas = faixas.iter().map(|f| (f.uri.clone(), f.clone()));
        self.quadro().conhecidas.extend(novas);
    }

    pub async fn usar_aparelho(&self, aparelho: &Aparelho) -> Result<(), Erro> {
        if aparelho.nome == NOME && self.soloist_pronto().is_some() {
            return match self.soloist_em_uso() {
                Some(s) => self.puxar_musica(s).await,
                None => self.trazer_para_o_unjam().await,
            };
        }
        let o_que = format!("tocar em {}", aparelho.nome);
        self.comandar(&o_que, self.spotify.transferir(&aparelho.id))
            .await?;
        if self.soloist_em_uso().is_some() {
            // Dali em diante a fila é a do Spotify.
            let (herdadas, faltam) = self.seguir_spotify(None);
            self.levar_fila(herdadas, faltam).await;
        }
        self.olhar_ja.notify_one();
        Ok(())
    }

    /// Põe na fila. Na do Spotify, passa a conferir se ela ficou lá. Devolve o número do envio.
    pub async fn enviar(&self, faixa: Faixa) -> Result<u64, Erro> {
        if self.soloist_em_uso().is_some() {
            return Ok(self.enviar_sozinho(faixa));
        }
        let o_que = format!("mandar para a fila {}", faixa.titulo());
        self.comandar(&o_que, self.spotify.enfileirar(&faixa))
            .await?;
        let n = {
            let mut q = self.quadro();
            q.conhecidas.insert(faixa.uri.clone(), faixa.clone());
            q.enviadas.adicionar(faixa, Instant::now())
        };
        self.olhar_ja.notify_one();
        Ok(n)
    }

    /// Manda de novo a que sumiu; ela passa a ser um envio novo.
    pub async fn reenviar(&self, n: u64) -> Result<u64, Erro> {
        let faixa = self.quadro().enviadas.faixa(n);
        let faixa =
            faixa.ok_or_else(|| Erro::Entrada("essa música não está mais na lista".into()))?;
        let o_que = format!("mandar de novo {}", faixa.titulo());
        self.comandar(&o_que, self.spotify.enfileirar(&faixa))
            .await?;
        let novo = {
            let mut q = self.quadro();
            q.enviadas.remover(n);
            q.enviadas.adicionar(faixa, Instant::now())
        };
        self.olhar_ja.notify_one();
        Ok(novo)
    }

    /// Esquece a que sumiu.
    pub fn esquecer(&self, n: u64) {
        self.quadro().enviadas.remover(n);
    }

    /// Tira da fila tudo o que foi pedido e diz quantas saíram.
    pub async fn limpar(self: Arc<Self>) -> Result<usize, Erro> {
        if self.soloist_em_uso().is_some() {
            return Ok(self.limpar_sozinho());
        }
        {
            let mut q = self.quadro();
            if q.limpando.is_some() {
                return Err(Erro::Entrada("a fila já está sendo limpa".into()));
            }
            q.limpando = Some((0, 0));
            (q.tiradas, q.tiradas_em) = (Vec::new(), None);
        }
        let saiu = |ordem: usize, item: &Item, faltam: usize| {
            let q = &mut *self.quadro();
            let conhecida = q.conhecidas.get(&item.uri).cloned();
            let faixa = conhecida.unwrap_or_else(|| item.faixa());
            let texto = format!("saiu da fila: {}", faixa.titulo());
            self.registro.anotar(Tipo::Pedido, texto);
            q.enviadas.tirar(&faixa);
            let na_tela = |(f, pedida): &(Faixa, bool)| *pedida && f.mesma_que(&faixa);
            if let Some(i) = q.fila.iter().position(na_tela) {
                q.fila.remove(i);
            }
            q.fila_mudou_em = Some(Instant::now());
            let lugar = q.tiradas.partition_point(|(o, _)| *o < ordem);
            q.tiradas.insert(lugar, (ordem, faixa));
            q.limpando = Some((q.tiradas.len(), q.tiradas.len() + faltam));
        };
        let limpeza = self.programa.limpar_fila(&self.registro, saiu);
        let resposta = self.comandar("limpar a fila", limpeza).await;
        let quantas = {
            let mut q = self.quadro();
            (q.limpando, q.tiradas_em) = (None, Some(Instant::now()));
            q.tiradas.len()
        };
        self.olhar_ja.notify_one();
        resposta.map(|()| quantas)
    }

    /// Manda de novo, na mesma ordem, o que a última limpeza tirou.
    pub async fn desfazer(&self) -> Result<(), Erro> {
        if self.soloist_em_uso().is_some() {
            self.desfazer_sozinho();
            return Ok(());
        }
        // Tira da lista antes de mandar: um segundo clique não manda tudo em dobro.
        let mut voltando = std::mem::take(&mut self.quadro().tiradas).into_iter();
        while let Some((ordem, faixa)) = voltando.next() {
            let o_que = format!("devolver à fila {}", faixa.titulo());
            let devolver = self.spotify.enfileirar(&faixa);
            if let Err(e) = self.comandar(&o_que, devolver).await {
                let faltam = std::iter::once((ordem, faixa)).chain(voltando).collect();
                self.quadro().tiradas = faltam;
                return Err(e);
            }
            self.quadro().enviadas.adicionar(faixa, Instant::now());
        }
        self.olhar_ja.notify_one();
        Ok(())
    }

    pub async fn expulsar(&self, id: &str) -> Result<(), Erro> {
        let pessoa = self.quadro().jam.as_ref().and_then(|j| {
            let mut outras = j.members.iter().filter(|m| !m.is_current_user);
            outras.find(|m| m.username == id).cloned()
        });
        let pessoa =
            pessoa.ok_or_else(|| Erro::Entrada("essa pessoa não está mais na Jam".into()))?;
        let o_que = format!("expulsar {} da Jam", pessoa.display_name);
        self.comandar(&o_que, self.programa.expulsar(&pessoa.username))
            .await?;
        if let Some(jam) = &mut self.quadro().jam {
            jam.members.retain(|m| m.username != pessoa.username);
        }
        Ok(())
    }

    pub async fn tocar_ou_pausar(&self, tocar: bool) -> Result<(), Erro> {
        if !tocar {
            let pausa = self.a_quem_toca(self.spotify.pausar(), "pause", json!({}));
            self.comandar("pausar", pausa).await?;
        } else if let Some(s) = self.soloist_em_uso() {
            self.comandar("tocar", self.continuar_sozinho(s)).await?;
        } else {
            self.comandar("tocar", self.spotify.continuar()).await?;
        }
        {
            // Sem isto, a tela mostraria o estado antigo e o próximo clique repetiria o comando.
            let q = &mut *self.quadro();
            q.tocando_mudou_em = Some(Instant::now());
            if let Some(t) = &mut q.tocando {
                t.progresso_ms = t.posicao_ms();
                (t.tocando, t.lido_em) = (tocar, Instant::now());
            }
        }
        self.olhar_ja.notify_one();
        Ok(())
    }

    pub async fn ir_para(&self, ms: u64) -> Result<(), Erro> {
        let o_que = format!("ir para {}", tempo(Duration::from_millis(ms)));
        let lugar = json!({ "position_ms": ms });
        let vai = self.a_quem_toca(self.spotify.ir_para(ms), "seek", lugar);
        self.comandar(&o_que, vai).await?;
        {
            let q = &mut *self.quadro();
            let agora = Instant::now();
            q.tocando_mudou_em = Some(agora);
            if let Some(t) = &mut q.tocando {
                (t.progresso_ms, t.lido_em) = (ms, agora);
            }
            q.observador.mudou_posicao(Duration::from_millis(ms), agora);
        }
        self.olhar_ja.notify_one();
        Ok(())
    }

    /// De 0 a 100.
    pub async fn mudar_volume(&self, volume: u8) -> Result<(), Erro> {
        let volume = volume.min(100);
        let o_que = format!("volume em {volume}%");
        let novo = json!({ "volume": volume });
        let muda = self.a_quem_toca(self.spotify.mudar_volume(volume), "set_volume", novo);
        self.comandar(&o_que, muda).await?;
        let mut q = self.quadro();
        (q.volume, q.volume_mudou_em) = (Some(volume), Some(Instant::now()));
        Ok(())
    }

    pub async fn mudar_aleatorio(&self, ligado: bool) -> Result<(), Erro> {
        let o_que = format!("aleatório {}", if ligado { "ligado" } else { "desligado" });
        let novo = json!({ "enabled": ligado });
        let muda = self.a_quem_toca(self.spotify.mudar_aleatorio(ligado), "set_shuffle", novo);
        self.comandar(&o_que, muda).await?;
        let mut q = self.quadro();
        (q.modos.aleatorio, q.modos_mudaram_em) = (ligado, Some(Instant::now()));
        self.olhar_ja.notify_one();
        Ok(())
    }

    pub async fn mudar_repetir(&self, repetir: Repetir) -> Result<(), Erro> {
        let o_que = format!("repetir: {}", repetir.nome());
        let muda = async {
            match self.soloist_em_uso() {
                Some(s) => self.repetir_sozinho(s, repetir).await,
                None => self.spotify.mudar_repetir(repetir).await,
            }
        };
        self.comandar(&o_que, muda).await?;
        let mut q = self.quadro();
        (q.modos.repetir, q.modos_mudaram_em) = (repetir, Some(Instant::now()));
        Ok(())
    }

    pub fn marcar_bug(&self) {
        self.registro
            .anotar(Tipo::Bug, "======== BUG MARCADO AQUI ========");
        self.quadro().comando_em = Some(Instant::now());
        self.olhar_ja.notify_one();
    }
}

/// O que tocar já, fora da fila.
#[derive(Debug, Clone, Default)]
pub struct Pedido {
    /// Para o log.
    pub nome: String,
    /// Playlist ou álbum, por URI.
    pub contexto: Option<String>,
    /// Músicas soltas, quando não há contexto.
    pub faixas: Vec<String>,
    /// Por qual música do contexto começar.
    pub comecar_em: Option<String>,
}

/// Troca tudo de lugar, com a mesma chance para cada ordem.
fn embaralhar<T>(lista: &mut [T]) {
    for i in (1..lista.len()).rev() {
        // Sem números aleatórios do sistema, a ordem fica como está.
        let Ok(sorte) = getrandom::u64() else { return };
        lista.swap(i, (sorte % (i as u64 + 1)) as usize);
    }
}

/// Prefere o que já está ativo, depois um computador.
fn escolher_aparelho(mut aparelhos: Vec<Aparelho>) -> Option<Aparelho> {
    aparelhos.sort_by_key(|a| (!a.ativo, !a.computador));
    aparelhos.into_iter().next()
}

/// Lê o Spotify em ritmo constante, mas só com a tela aberta ou música pendente. Fora isso, os
/// painéis flutuantes pedem uma leitura no fim de cada música.
async fn vigiar(app: Arc<Nucleo>) {
    let mut pediram = false;
    loop {
        let (ativo, mut espera) = {
            let q = app.quadro();
            let olhando = q.tela_vista_em.is_some_and(|v| v.elapsed() < TELA_FECHADA);
            let toca = q.tocando.as_ref().filter(|t| q.espiar && t.tocando);
            let falta = toca.map(|t| t.faixa.duracao_ms.saturating_sub(t.posicao_ms()));
            let ler = olhando || q.enviadas.ha_pendentes() || falta == Some(0);
            let ate_trocar = falta.map(|ms| Duration::from_millis(ms) + APOS_O_FIM);
            (
                q.fonte == Fonte::Spotify && ler,
                ate_trocar.map_or(RITMO, |t| t.min(RITMO)),
            )
        };
        if ativo {
            let resultado = ler(&app, pediram).await;
            espera = match &resultado {
                Ok(espera) => *espera,
                Err(Erro::Api { status: 429, .. }) => RITMO_SEM_COTA,
                Err(_) => RITMO_COM_ERRO,
            };
            let aviso = resultado.err().map(|e| e.to_string());
            let mut q = app.quadro();
            if q.fonte != Fonte::Spotify {
                // Trocou no meio da leitura: ela já não interessa.
                continue;
            }
            q.leu = true;
            if q.aviso != aviso {
                match &aviso {
                    Some(e) => app
                        .registro
                        .anotar(Tipo::Erro, format!("ler o Spotify: {e}")),
                    None => app
                        .registro
                        .anotar(Tipo::Musica, "o Spotify voltou a responder"),
                }
            }
            q.aviso = aviso;
        }
        pediram = timeout(espera, app.olhar_ja.notified()).await.is_ok();
        if pediram {
            sleep(APOS_COMANDO).await;
        }
    }
}

/// Atualiza o quadro e diz quanto esperar até a próxima leitura.
async fn ler(app: &Nucleo, pediram: bool) -> Result<Duration, Erro> {
    let lido_em = Instant::now();
    let (estado, lista) = tokio::join!(app.spotify.estado(), app.programa.fila());
    let recebido_em = Instant::now();
    let vale = |mudou_em: Option<Instant>| mudou_em.is_none_or(|m| m < lido_em);
    let Some(estado) = estado? else {
        // Nada tocando: a fila aparece, mas as enviadas ficam como estavam até dar para conferir.
        let fila = match &lista {
            Ok(lista) => com_capas(app, &lista.next_tracks).await,
            Err(_) => Vec::new(),
        };
        let mut q = app.quadro();
        if q.fonte != Fonte::Spotify {
            return Ok(RITMO);
        }
        (q.tocando, q.aparelho, q.volume) = (None, None, None);
        if vale(q.fila_mudou_em) {
            q.fila = fila;
        }
        if let Some((tipo, texto)) = q.observador.sem_aparelho() {
            app.registro.anotar(tipo, texto);
        }
        return Ok(RITMO);
    };
    let progresso = Duration::from_millis(estado.progresso_ms);
    let comecou_em = lido_em.checked_sub(progresso).filter(|_| estado.tocando);
    let trocou = {
        let q = &mut *app.quadro();
        let trocou = match (&q.tocando, &estado.faixa) {
            (Some(antes), Some(agora)) => !antes.faixa.mesma_que(agora),
            (None, None) => false,
            _ => true,
        };
        if q.programa_ok != Some(lista.is_ok()) {
            q.programa_ok = Some(lista.is_ok());
            match &lista {
                Ok(_) => app
                    .registro
                    .anotar(Tipo::Fila, "lendo a fila direto do Spotify deste PC"),
                Err(e) => app
                    .registro
                    .anotar(Tipo::Alerta, format!("lendo a fila só pela internet: {e}")),
            }
        }
        trocou
    };

    let mut contexto = None;
    let leitura = match lista {
        Ok(lista) => {
            if trocou || app.quadro().contexto.is_none() {
                // Só enfeita o título: se falhar, fica sem nome.
                contexto = Some(app.programa.contexto().await.unwrap_or(None));
            }
            let atual = lista.currently_playing.as_ref().map(Item::faixa);
            let fila = com_capas(app, &lista.next_tracks).await;
            Some((atual.or(estado.faixa.clone()), fila))
        }
        Err(_) => {
            let quer_fila = {
                let q = app.quadro();
                pediram
                    || trocou
                    || q.enviadas.ha_pendentes()
                    || q.fila_lida_em.is_none_or(|l| l.elapsed() >= RITMO_FILA)
            };
            match quer_fila {
                true => {
                    let fila = app.spotify.fila().await?;
                    let fila: Vec<_> = fila.into_iter().map(|f| (f, false)).collect();
                    Some((estado.faixa.clone(), fila))
                }
                false => None,
            }
        }
    };

    // Tudo de uma vez: a tela nunca vê a música nova com a fila antiga.
    let q = &mut *app.quadro();
    if q.fonte != Fonte::Spotify {
        return Ok(RITMO);
    }
    let falta = estado.falta_ms().filter(|_| estado.tocando);
    if vale(q.tocando_mudou_em) {
        for (tipo, texto) in q.observador.olhar(&estado, lido_em) {
            app.registro.anotar(tipo, texto);
        }
        q.tocando = estado.faixa.clone().map(|faixa| Tocando {
            faixa,
            tocando: estado.tocando,
            progresso_ms: estado.progresso_ms,
            lido_em: recebido_em,
        });
    }
    q.aparelho = Some(estado.aparelho);
    let assentou = |mudou_em: Option<Instant>| {
        mudou_em.is_none_or(|m| lido_em.saturating_duration_since(m) > ASSENTA)
    };
    if assentou(q.volume_mudou_em) {
        q.volume = estado.volume;
    }
    if assentou(q.modos_mudaram_em) {
        q.modos = estado.modos;
    }
    q.contexto = contexto.or(q.contexto.take());
    if let Some((atual, fila)) = leitura
        && vale(q.fila_mudou_em)
    {
        let antes = q.enviadas.itens().to_vec();
        q.fila = fila;
        q.fila_lida_em = Some(Instant::now());
        let faixas: Vec<Faixa> = q.fila.iter().map(|(f, _)| f.clone()).collect();
        if let Some(atual) = &atual {
            // As duas fontes podem estar em músicas diferentes por um instante.
            let mesma = estado.faixa.as_ref().is_some_and(|f| f.mesma_que(atual));
            let comecou_em = comecou_em.filter(|_| mesma);
            q.enviadas.atualizar(atual, comecou_em, &faixas, lido_em);
        }
        if q.programa_ok == Some(false) {
            // O Spotify toca os pedidos antes do resto: até o último seu, tudo foi pedido.
            let minhas = q.enviadas.minhas(&faixas);
            let pedidas = minhas.iter().rposition(|m| *m).map_or(0, |i| i + 1);
            q.fila[..pedidas].iter_mut().for_each(|p| p.1 = true);
        }
        anotar_leitura(&app.registro, q, &antes);
    }
    let de_perto = q.comando_em.is_some_and(|c| c.elapsed() < DE_PERTO);
    let ritmo = match q.enviadas.ha_suspeita() || de_perto {
        true => RITMO_NA_SUSPEITA,
        false => RITMO,
    };
    let ate_trocar = falta.map(|ms| Duration::from_millis(ms) + APOS_O_FIM);
    Ok(ate_trocar.map_or(ritmo, |t| ritmo.min(t.max(Duration::from_secs(1)))))
}

async fn com_capas(app: &Nucleo, itens: &[Item]) -> Vec<(Faixa, bool)> {
    conhecer(app, itens).await;
    let q = app.quadro();
    let faixa = |i: &Item| {
        let conhecida = q.conhecidas.get(&i.uri).cloned();
        conhecida.unwrap_or_else(|| i.faixa())
    };
    itens.iter().map(|i| (faixa(i), i.pedida())).collect()
}

/// Busca na internet a capa das músicas que ainda não apareceram, sem insistir.
async fn conhecer(app: &Nucleo, itens: &[Item]) {
    {
        let q = app.quadro();
        let faltam = itens.iter().any(|i| !q.conhecidas.contains_key(&i.uri));
        let ha_pouco = q.capas_lidas_em.is_some_and(|l| l.elapsed() < RITMO_FILA);
        if !faltam || ha_pouco {
            return;
        }
    }
    let fila = app.spotify.fila().await.unwrap_or_default();
    let mut q = app.quadro();
    q.capas_lidas_em = Some(Instant::now());
    for i in itens {
        // O endereço pode mudar de uma fonte para a outra (videoclipe, versão regional).
        if let Some(f) = fila.iter().find(|f| f.mesma_que(&i.faixa())) {
            q.conhecidas.insert(i.uri.clone(), f.clone());
        }
    }
}

/// Separada da outra vigia: quando o Spotify demora a falar da Jam, a fila não espera.
async fn vigiar_jam(app: Arc<Nucleo>) {
    loop {
        let olhar = {
            let q = app.quadro();
            let olhando = q.tela_vista_em.is_some_and(|v| v.elapsed() < TELA_FECHADA);
            // No meio de uma mudança, a Jam pode não estar mais como a leitura a viu.
            olhando && q.fonte == Fonte::Spotify && q.etapa.is_none()
        };
        if olhar {
            ler_jam(&app).await;
        }
        sleep(Duration::from_secs(1)).await;
    }
}

async fn ler_jam(app: &Nucleo) {
    let recente = |l: Instant| l.elapsed() < RITMO_JAM;
    if app.quadro().jam_lida_em.is_some_and(recente) {
        return;
    }
    let pediu_em = Instant::now();
    let resposta = app.programa.jam().await;
    let mut q = app.quadro();
    let mudou = q.jam_lida_em.is_some_and(|l| l > pediu_em);
    if q.fonte != Fonte::Spotify || q.etapa.is_some() || mudou {
        return;
    }
    q.jam_lida_em = Some(Instant::now());
    q.jam_falhas = match resposta {
        Ok(_) => 0,
        Err(_) => q.jam_falhas.saturating_add(1),
    };
    let jam = match resposta {
        Ok(jam) => jam,
        Err(_) if q.jam_falhas < FALHAS_SEM_JAM => return,
        Err(_) => None,
    };
    let nomes = |j: &Option<Jam>| -> Vec<String> {
        let membros = j.iter().flat_map(|j| &j.members);
        membros.map(|m| m.display_name.clone()).collect()
    };
    let (antes, agora) = (nomes(&q.jam), nomes(&jam));
    if antes != agora {
        let texto = match agora.is_empty() {
            true => "nenhuma Jam aberta".into(),
            false => format!("na Jam: {}", agora.join(", ")),
        };
        app.registro.anotar(Tipo::Musica, texto);
    }
    q.jam = jam;
}

/// A fila como ela ficou, se mudou.
fn anotar_fila(registro: &Registro, q: &mut Quadro) {
    let proximas = q.proximas();
    let fila: Vec<(&Faixa, &str)> = proximas
        .iter()
        .map(|p| match (p.minha, p.pedida) {
            (true, _) => (&p.faixa, "sua"),
            (_, true) => (&p.faixa, "pedida"),
            _ => (&p.faixa, ""),
        })
        .collect();
    if let Some((tipo, texto)) = q.observador.olhar_fila(&fila) {
        registro.anotar(tipo, texto);
    }
}

/// O que mudou na fila e em cada pedido desde a leitura passada.
fn anotar_leitura(registro: &Registro, q: &mut Quadro, antes: &[Enviada]) {
    anotar_fila(registro, q);
    for (a, e) in antes.iter().zip(q.enviadas.itens()) {
        let quem = format!("nº {} {}", e.n, e.faixa.nome);
        if a.situacao != e.situacao {
            let texto = format!("{quem}: {} → {}", a.situacao.nome(), e.situacao.nome());
            let tipo = match e.situacao {
                Situacao::Sumiu => Tipo::Alerta,
                _ => Tipo::Pedido,
            };
            registro.anotar(tipo, texto);
        } else if e.faltas > a.faltas {
            registro.anotar(
                Tipo::Pedido,
                format!("{quem}: não veio nesta leitura da fila"),
            );
        }
    }
}
