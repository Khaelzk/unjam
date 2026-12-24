//! O Unjam tocando sozinho: quem faz o som é o Soloist, e a fila é daqui.
//!
//! O Soloist não sabe tirar nem trocar músicas de lugar na fila dele. Por isso ele só recebe a
//! próxima quando está quase na hora; até lá, mexer na fila é só mexer numa lista nossa.
use super::{Fonte, Nucleo, Pedido, Proxima, Quadro, Tocando, anotar_fila};
use crate::erro::Erro;
use crate::registro::Tipo;
use crate::soloist::{Evento, NOME, Preparo, Soloist, Som};
use crate::spotify::{Estado, Faixa, Repetir};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::sleep;

/// Quanto antes do fim da música entregar a próxima: tempo de ela carregar sem silêncio no meio.
const ENTREGA_ANTES: u64 = 10_000;
const ENTRE_CONFERENCIAS: Duration = Duration::from_millis(500);
/// Quanto esperar o player mostrar na fila dele a música entregue.
const LIMITE_APARECER: Duration = Duration::from_millis(2500);
/// Entregue e nunca vista: ele a perdeu, e ela pode ser entregue de novo.
const PERDEU: Duration = Duration::from_secs(6);
const APOS_ERRO: Duration = Duration::from_secs(3);
/// Recém-ligado, o player demora um pouco a existir para o Spotify.
const PROCURAS: u32 = 8;
const ENTRE_PROCURAS: Duration = Duration::from_secs(1);
/// Quantas vezes pedir a música de volta, e quanto esperar ela chegar a cada pedido.
const PUXADAS: u32 = 3;
const LIMITE_PUXAR: Duration = Duration::from_secs(2);
const ENTRE_OLHADAS: Duration = Duration::from_millis(100);
const ENTRE_NOMES: Duration = Duration::from_secs(10);
const ESTE_PC: &str = "Este PC";

struct Minha {
    n: u64,
    faixa: Faixa,
}

/// Já está na fila do Soloist, de onde não dá mais para tirar.
struct Entregue {
    n: u64,
    faixa: Faixa,
    quando: Instant,
    /// Já apareceu na fila dele.
    vista: bool,
    /// A pessoa desistiu dela depois da entrega: pula assim que começar.
    cancelada: bool,
    /// O player já obedeceu a um pulo que leva a ela; só falta ele contar que começou.
    comecando: bool,
}

#[derive(Default)]
pub(super) struct Sozinho {
    pub(super) som: Som,
    minhas: Vec<Minha>,
    entregues: Vec<Entregue>,
    ultimo_n: u64,
    /// Já tocou alguma vez desde que o app abriu.
    pub(super) estreou: bool,
}

impl Sozinho {
    fn guardar(&mut self, faixa: Faixa) -> u64 {
        self.ultimo_n += 1;
        let n = self.ultimo_n;
        self.minhas.push(Minha { n, faixa });
        n
    }

    /// Põe na frente de todas, na mesma ordem.
    pub(super) fn devolver(&mut self, faixas: impl IntoIterator<Item = Faixa>) {
        let depois = std::mem::take(&mut self.minhas);
        for faixa in faixas {
            let n = self.guardar(faixa);
            // Foi tirada depois de entregue e voltou antes de tocar: é a mesma, basta não pular.
            let mut entregues = self.entregues.iter_mut();
            let mesma = |e: &&mut Entregue| {
                e.cancelada
                    && self
                        .minhas
                        .last()
                        .is_some_and(|m| m.faixa.mesma_que(&e.faixa))
            };
            if let Some(e) = entregues.find(mesma) {
                (e.n, e.cancelada) = (n, false);
            }
        }
        self.minhas.extend(depois);
    }

    /// Esvazia a fila; o que já foi entregue é pulado quando chegar a vez.
    fn esvaziar(&mut self) -> Vec<Faixa> {
        let (ficam, saem): (Vec<_>, Vec<_>) = std::mem::take(&mut self.minhas)
            .into_iter()
            .partition(|m| self.entregues.iter().any(|e| e.n == m.n && e.comecando));
        self.minhas = ficam;
        for e in self.entregues.iter_mut().filter(|e| !e.comecando) {
            e.cancelada = true;
        }
        saem.into_iter().map(|m| m.faixa).collect()
    }

    fn tirar(&mut self, n: u64) -> Option<Faixa> {
        if let Some(e) = self.entregues.iter_mut().find(|e| e.n == n) {
            if e.comecando {
                return None;
            }
            e.cancelada = true;
        }
        let i = self.minhas.iter().position(|m| m.n == n)?;
        Some(self.minhas.remove(i).faixa)
    }

    /// O player pulou para a próxima da fila dele.
    fn pulou(&mut self) {
        let primeira = self.som.fila.iter().find(|(_, pedida)| *pedida);
        if let Some((faixa, _)) = primeira
            && let Some(e) = self.entregues.iter_mut().find(|e| !e.cancelada)
            && e.faixa.mesma_que(faixa)
        {
            e.comecando = true;
        }
    }

    /// As que outro aparelho deve receber. As que ele já herda da fila do player vêm à parte.
    pub(super) fn levar(&mut self) -> (Vec<Faixa>, Vec<Faixa>) {
        let entregues = std::mem::take(&mut self.entregues);
        let foi = |n: u64| entregues.iter().any(|e| e.n == n && e.vista);
        let minhas = std::mem::take(&mut self.minhas).into_iter();
        let (foram, faltam): (Vec<_>, Vec<_>) = minhas.partition(|m| foi(m.n));
        let faixas = |v: Vec<Minha>| v.into_iter().map(|m| m.faixa).collect();
        (faixas(foram), faixas(faltam))
    }

    /// O player foi ligado de novo e a fila dele está vazia.
    fn recomecar(&mut self) {
        self.entregues.clear();
        self.som = Som::default();
    }

    fn a_entregar(&self) -> Option<&Minha> {
        let entregue = |m: &&Minha| self.entregues.iter().any(|e| e.n == m.n);
        self.minhas.iter().find(|m| !entregue(m))
    }

    pub(super) fn proximas(&self, fila: &[(Faixa, bool)]) -> Vec<Proxima> {
        let nossa = |f: &Faixa| self.entregues.iter().any(|e| e.faixa.mesma_que(f));
        let proxima = |faixa: &Faixa, numero: Option<u64>, pedida| Proxima {
            faixa: faixa.clone(),
            minha: numero.is_some(),
            pedida,
            numero,
        };
        // Pedidas por outro aparelho da conta: o player toca antes das nossas.
        let de_fora = fila.iter().filter(|(f, pedida)| *pedida && !nossa(f));
        let minhas = self.minhas.iter();
        // As do fim da lista chegam sem nome; não há o que mostrar delas.
        let resto = fila
            .iter()
            .filter(|(f, pedida)| !pedida && !f.nome.is_empty());
        (de_fora.map(|(f, _)| proxima(f, None, true)))
            .chain(minhas.map(|m| proxima(&m.faixa, Some(m.n), true)))
            .chain(resto.map(|(f, _)| proxima(f, None, false)))
            .collect()
    }

    /// Vê o que aconteceu com as entregues. `true` se começou uma que a pessoa já tinha tirado.
    fn conferir_entregues(&mut self, trocou: bool) -> bool {
        let (som, minhas) = (&self.som, &mut self.minhas);
        let (mut comecou, mut pular) = (trocou, false);
        self.entregues.retain_mut(|e| {
            let na_fila = som.fila.iter().any(|(f, p)| *p && f.mesma_que(&e.faixa));
            let atual = som.faixa.as_ref().is_some_and(|f| f.mesma_que(&e.faixa));
            let (toca, saiu) = (comecou && atual, e.vista && !na_fila);
            // Saiu da fila dele, mas a música ainda não trocou: pular agora pularia a errada.
            let espera = e.cancelada && saiu && !atual && !trocou;
            if espera || (!toca && !saiu) {
                e.vista |= na_fila;
                return true;
            }
            // A mesma música pode ter sido entregue duas vezes: esta troca foi de uma só.
            comecou &= !toca;
            pular |= e.cancelada && atual;
            minhas.retain(|m| m.n != e.n);
            false
        });
        pular
    }
}

impl Nucleo {
    /// O player do Unjam, se é ele que está fazendo o som.
    pub(super) fn soloist_em_uso(&self) -> Option<&Arc<Soloist>> {
        let sozinho = self.quadro().fonte == Fonte::Sozinho;
        self.soloist.as_ref().filter(|_| sozinho)
    }

    /// O player do Unjam, se ele está pronto para tocar.
    pub(super) fn soloist_pronto(&self) -> Option<&Arc<Soloist>> {
        let pronto = self.quadro().preparo == Some(Preparo::Pronto);
        self.soloist.as_ref().filter(|_| pronto)
    }

    /// Passa a seguir o Soloist ou o Spotify. O que a tela mostrava era do outro.
    pub(super) fn mudar_fonte(&self, q: &mut Quadro, fonte: Fonte) {
        if q.fonte == fonte {
            return;
        }
        q.fonte = fonte;
        (q.tocando, q.fila, q.contexto) = (None, Vec::new(), None);
        (q.jam, q.jam_lida_em, q.jam_falhas) = (None, None, 0);
        (q.aviso, q.programa_ok, q.aparelho) = (None, None, None);
        (q.tiradas, q.tiradas_em) = (Vec::new(), None);
        q.enviadas.limpar();
        q.leu = false;
        let texto = match fonte {
            Fonte::Sozinho => "agora quem toca é o próprio Unjam",
            Fonte::Spotify => "agora quem toca é o Spotify",
        };
        self.registro.anotar(Tipo::Musica, texto);
        if fonte == Fonte::Sozinho && q.preparo == Some(Preparo::Pronto) {
            self.mostrar_som(q, true);
        }
        self.olhar_ja.notify_one();
    }

    async fn mudou_preparo(&self, preparo: Preparo) {
        let estreia = preparo == Preparo::Pronto && !self.quadro().sozinho.estreou;
        // O app foi fechado no meio de uma Jam e aberto de novo: ela continua lá.
        let na_jam = estreia
            && self.programa.pronto().await
            && matches!(self.programa.jam().await, Ok(Some(_)));
        let q = &mut *self.quadro();
        if q.preparo.as_ref() == Some(&preparo) {
            return;
        }
        let texto = match &preparo {
            Preparo::Ligando => Some("ligando o player do Unjam".to_string()),
            Preparo::SemChave => Some("o player do Unjam espera a chave".into()),
            Preparo::SemConta => Some("o player do Unjam espera a sua conta".into()),
            Preparo::Pronto => Some("o player do Unjam está pronto".into()),
            Preparo::Baixando(0) => Some("baixando o player do site do Spotify".into()),
            Preparo::Baixando(_) => None,
            Preparo::Falhou(motivo) => Some(format!("o player do Unjam não ligou: {motivo}")),
        };
        if let Some(texto) = texto {
            let tipo = match preparo {
                Preparo::Falhou(_) => Tipo::Erro,
                _ => Tipo::Musica,
            };
            self.registro.anotar(tipo, texto);
        }
        let livre = q.etapa.is_none() && q.jam.is_none();
        match &preparo {
            Preparo::Pronto => {
                q.sozinho.estreou = true;
                q.preparo = Some(preparo);
                if livre && !na_jam {
                    self.mudar_fonte(q, Fonte::Sozinho);
                } else if na_jam {
                    self.mudar_fonte(q, Fonte::Spotify);
                }
                if q.fonte == Fonte::Sozinho {
                    self.mostrar_som(q, true);
                }
                return;
            }
            Preparo::Ligando => q.sozinho.recomecar(),
            // Enquanto a pessoa não prepara o player, o app segue o Spotify, como sempre fez.
            Preparo::SemChave | Preparo::SemConta | Preparo::Falhou(_) => {
                if livre && !q.sozinho.estreou {
                    self.mudar_fonte(q, Fonte::Spotify);
                }
            }
            Preparo::Baixando(_) => {}
        }
        q.preparo = Some(preparo);
        if q.fonte == Fonte::Sozinho {
            (q.tocando, q.fila, q.leu) = (None, Vec::new(), false);
        }
    }

    /// `true` se é para pular: começou uma música que a pessoa já tinha tirado da fila.
    fn receber(&self, som: Som) -> bool {
        let q = &mut *self.quadro();
        let antes = std::mem::replace(&mut q.sozinho.som, som);
        let som = &q.sozinho.som;
        if q.fonte == Fonte::Spotify {
            // Outro aparelho da conta passou a música para cá.
            let chegou = som.ativo && !antes.ativo && q.jam.is_none() && q.etapa.is_none();
            if chegou && q.sozinho.estreou {
                self.mudar_fonte(q, Fonte::Sozinho);
            }
            return false;
        }
        let trocou = match (&antes.faixa, &som.faixa) {
            (Some(antes), Some(agora)) => !antes.mesma_que(agora),
            (None, None) => false,
            _ => true,
        };
        let mudou = trocou || (antes.tocando, antes.ativo) != (som.tocando, som.ativo);
        // Tocando em outro aparelho, a fila daqui não anda.
        let pular = som.ativo && q.sozinho.conferir_entregues(trocou);
        self.mostrar_som(q, mudou);
        pular
    }

    /// Põe no quadro o que o Soloist contou.
    fn mostrar_som(&self, q: &mut Quadro, mudou: bool) {
        let som = q.sozinho.som.clone();
        let conhecidas = &q.conhecidas;
        let completa = |f: Faixa| completar(f, conhecidas);
        let (progresso_ms, lido_em) = som.posicao();
        let tocando = som.tocando && som.ativo;
        q.tocando = som.faixa.map(|f| Tocando {
            faixa: completa(f),
            tocando,
            progresso_ms,
            lido_em,
        });
        q.fila = (som.fila.into_iter())
            .map(|(f, p)| (completa(f), p))
            .collect();
        q.contexto = Some(som.contexto.clone());
        (q.volume, q.modos) = (som.volume, som.modos);
        (q.leu, q.aparelho) = (true, Some(ESTE_PC.into()));
        if mudou {
            let estado = Estado {
                tocando,
                progresso_ms,
                faixa: q.tocando.as_ref().map(|t| t.faixa.clone()),
                aparelho: ESTE_PC.into(),
                volume: som.volume,
                contexto: som.contexto,
                modos: som.modos,
            };
            if estado.faixa.is_some() {
                for (tipo, texto) in q.observador.olhar(&estado, lido_em) {
                    self.registro.anotar(tipo, texto);
                }
            }
        }
        anotar_fila(&self.registro, q);
    }

    /// Mexe na fila daqui e anota como ela ficou.
    fn na_minha_fila<T>(&self, mexer: impl FnOnce(&mut Quadro) -> T) -> T {
        let q = &mut *self.quadro();
        let resposta = mexer(q);
        anotar_fila(&self.registro, q);
        resposta
    }

    pub(super) fn enviar_sozinho(&self, faixa: Faixa) -> u64 {
        let texto = format!("entrou na fila: {}", faixa.titulo());
        self.registro.anotar(Tipo::Pedido, texto);
        self.na_minha_fila(|q| {
            q.conhecidas.insert(faixa.uri.clone(), faixa.clone());
            q.sozinho.guardar(faixa)
        })
    }

    pub(super) fn limpar_sozinho(&self) -> usize {
        self.na_minha_fila(|q| {
            q.tiradas = q.sozinho.esvaziar().into_iter().enumerate().collect();
            q.tiradas_em = Some(Instant::now());
            let texto = format!("limpar a fila: {} saíram", q.tiradas.len());
            self.registro.anotar(Tipo::Comando, texto);
            q.tiradas.len()
        })
    }

    pub(super) fn desfazer_sozinho(&self) {
        self.na_minha_fila(|q| {
            let tiradas = std::mem::take(&mut q.tiradas);
            q.sozinho.devolver(tiradas.into_iter().map(|(_, f)| f));
        });
        self.registro.anotar(Tipo::Comando, "desfazer a limpeza");
    }

    /// Tira uma música da fila do Unjam, pelo número dela.
    pub fn tirar(&self, n: u64) {
        self.na_minha_fila(|q| {
            if let Some(faixa) = q.sozinho.tirar(n) {
                let texto = format!("saiu da fila: {}", faixa.titulo());
                self.registro.anotar(Tipo::Pedido, texto);
            }
        });
    }

    /// Muda uma música de lugar na fila do Unjam. As já entregues ao player ficam na frente.
    pub fn mover(&self, n: u64, para: usize) {
        self.na_minha_fila(|q| {
            let s = &mut q.sozinho;
            let fixa = |m: &Minha| s.entregues.iter().any(|e| e.n == m.n);
            let fixas = s.minhas.iter().take_while(|m| fixa(m)).count();
            let Some(de) = s.minhas.iter().position(|m| m.n == n) else {
                return;
            };
            if de >= fixas {
                let minha = s.minhas.remove(de);
                s.minhas.insert(para.clamp(fixas, s.minhas.len()), minha);
            }
        });
    }

    /// Entrega a próxima da fila ao player. `false` se não há nenhuma esperando.
    async fn entregar(&self, s: &Soloist) -> Result<bool, Erro> {
        let (n, faixa) = {
            let q = &mut *self.quadro();
            let Some(m) = q.sozinho.a_entregar() else {
                return Ok(false);
            };
            let (n, faixa) = (m.n, m.faixa.clone());
            q.sozinho.entregues.push(Entregue {
                n,
                faixa: faixa.clone(),
                quando: Instant::now(),
                vista: false,
                cancelada: false,
                comecando: false,
            });
            (n, faixa)
        };
        let o_que = format!("entregar ao player {}", faixa.titulo());
        let entrega = s.mandar("add_to_queue", json!({ "uri": faixa.uri }));
        let resposta = self.comandar(&o_que, entrega).await;
        if resposta.is_err() {
            self.quadro().sozinho.entregues.retain(|e| e.n != n);
        }
        resposta.map(|()| true)
    }

    /// Se a música atual está acabando, entrega a próxima da fila.
    async fn entregar_na_hora(&self) -> Result<(), Erro> {
        let perdeu = |e: &Entregue| !e.vista && e.quando.elapsed() > PERDEU;
        if self.quadro().sozinho.entregues.iter().any(perdeu) {
            self.quadro().sozinho.entregues.retain(|e| !perdeu(e));
        }
        let hora = {
            let q = self.quadro();
            let acabando = q.tocando.as_ref().is_some_and(|t| {
                let falta = t.faixa.duracao_ms.saturating_sub(t.posicao_ms());
                t.tocando && t.faixa.duracao_ms > 0 && falta <= ENTREGA_ANTES
            });
            // Repetindo uma música só, a fila espera a pessoa pular.
            let anda = q.modos.repetir != Repetir::Uma;
            acabando && anda && q.etapa.is_none() && q.sozinho.entregues.is_empty()
        };
        let Some(s) = self.soloist_em_uso().filter(|_| hora) else {
            return Ok(());
        };
        // Se alguém está pulando de música, a entrega já está sendo feita.
        let Ok(_mao) = self.mao.try_lock() else {
            return Ok(());
        };
        self.entregar(s).await.map(drop)
    }

    pub(super) async fn pular_sozinho(&self, s: &Soloist) -> Result<(), Erro> {
        if self.quadro().tocando.is_none() {
            return self.comecar_pela_fila(s).await.map(drop);
        }
        let _mao = self.mao.lock().await;
        let entregue = |q: &Quadro| q.sozinho.entregues.iter().any(|e| !e.cancelada);
        if !entregue(&self.quadro()) && self.entregar(s).await? {
            let desde = Instant::now();
            let vista = |q: &Quadro| q.sozinho.entregues.iter().all(|e| e.vista);
            while !vista(&self.quadro()) && desde.elapsed() < LIMITE_APARECER {
                sleep(Duration::from_millis(20)).await;
            }
        }
        self.trocar("pular", s.mandar("skip_next", json!({})))
            .await?;
        self.quadro().sozinho.pulou();
        Ok(())
    }

    /// Sem nada tocando, começa pela primeira da fila. `false` se ela está vazia.
    async fn comecar_pela_fila(&self, s: &Soloist) -> Result<bool, Erro> {
        let primeira = {
            let q = self.quadro();
            let m = q.sozinho.a_entregar();
            m.map(|m| (m.n, m.faixa.clone()))
        };
        let Some((n, faixa)) = primeira else {
            return Ok(false);
        };
        let pedido = Pedido {
            nome: faixa.titulo(),
            faixas: vec![faixa.uri],
            ..Default::default()
        };
        self.tocar_sozinho(s, &pedido).await?;
        self.quadro().sozinho.minhas.retain(|m| m.n != n);
        Ok(true)
    }

    pub(super) async fn continuar_sozinho(&self, s: &Soloist) -> Result<(), Erro> {
        let (ha_musica, ativo) = {
            let q = self.quadro();
            (q.tocando.is_some(), q.sozinho.som.ativo)
        };
        if !ha_musica && self.comecar_pela_fila(s).await? {
            return Ok(());
        }
        if ha_musica && !ativo {
            // A música tinha ido para outro aparelho.
            s.mandar("activate", json!({})).await?;
        }
        s.mandar("play", json!({})).await
    }

    pub(super) async fn tocar_sozinho(&self, s: &Soloist, pedido: &Pedido) -> Result<(), Erro> {
        let o_que = format!("tocar agora {}", pedido.nome);
        let toca = async {
            // O player abre uma lista do começo; no meio dela, ou músicas soltas, só pela API.
            if let (Some(uri), None) = (&pedido.contexto, &pedido.comecar_em) {
                return s.mandar("play", json!({ "uri": uri })).await;
            }
            let mut aparelho = s.aparelho();
            for _ in 0..PROCURAS {
                if let Some(id) = &aparelho {
                    match self.spotify.tocar_agora(pedido, Some(id)).await {
                        Err(Erro::Api { status: 404, .. }) => {}
                        outra => return outra,
                    }
                }
                sleep(ENTRE_PROCURAS).await;
                aparelho = self.unjam_no_spotify().await?.or(aparelho);
            }
            let texto = "o Spotify ainda não enxerga o player do Unjam; tente de novo";
            Err(Erro::Programa(texto.into()))
        };
        self.trocar(&o_que, toca).await
    }

    /// Como a API do Spotify chama o player do Unjam agora.
    async fn unjam_no_spotify(&self) -> Result<Option<String>, Erro> {
        let aparelhos = self.spotify.aparelhos().await?;
        let ele = aparelhos.into_iter().find(|a| a.nome == NOME);
        Ok(ele.map(|a| a.id))
    }

    /// Traz para o Unjam a música que está em outro aparelho, e espera ela chegar.
    pub(super) async fn puxar_musica(&self, s: &Soloist) -> Result<(), Erro> {
        let puxa = async {
            let mut resposta = Ok(());
            for _ in 0..PUXADAS {
                resposta = self.pedir_de_volta(s).await;
                if self.musica_chegou().await {
                    return Ok(());
                }
            }
            resposta
        };
        self.comandar("trazer a música para o Unjam", puxa).await
    }

    /// Pela internet ou, se o Spotify falhar, com o próprio player assumindo a música.
    async fn pedir_de_volta(&self, s: &Soloist) -> Result<(), Erro> {
        let pela_internet = async {
            let id = self.unjam_no_spotify().await?.or_else(|| s.aparelho());
            let sumido = || Erro::Programa("o player do Unjam ainda não aparece".into());
            self.spotify.transferir(&id.ok_or_else(sumido)?).await
        };
        let Err(falha) = pela_internet.await else {
            return Ok(());
        };
        let junto = |e| Erro::Programa(format!("{e}. Pela internet: {falha}"));
        s.mandar("activate", json!({})).await.map_err(junto)
    }

    async fn musica_chegou(&self) -> bool {
        let desde = Instant::now();
        while !self.quadro().sozinho.som.ativo {
            if desde.elapsed() > LIMITE_PUXAR {
                return false;
            }
            sleep(ENTRE_OLHADAS).await;
        }
        true
    }

    pub(super) async fn repetir_sozinho(&self, s: &Soloist, r: Repetir) -> Result<(), Erro> {
        let (lista, uma) = (r == Repetir::Tudo, r == Repetir::Uma);
        let (lista, uma) = (json!({ "enabled": lista }), json!({ "enabled": uma }));
        s.mandar("set_repeat_context", lista).await?;
        s.mandar("set_repeat_track", uma).await
    }

    /// Pergunta ao Spotify os nomes e capas que o player não contou, sem insistir.
    async fn dar_nomes(&self) {
        let faltam = {
            let q = self.quadro();
            let sem_nome = q.fila.iter().take(20).any(|(f, _)| f.nome.is_empty());
            let ha_pouco = q.capas_lidas_em.is_some_and(|l| l.elapsed() < ENTRE_NOMES);
            sem_nome && !ha_pouco && q.fonte == Fonte::Sozinho
        };
        if !faltam {
            return;
        }
        self.quadro().capas_lidas_em = Some(Instant::now());
        let Ok(fila) = self.spotify.fila().await else {
            return;
        };
        self.lembrar(&fila);
        let q = &mut *self.quadro();
        if q.fonte == Fonte::Sozinho {
            self.mostrar_som(q, false);
        }
    }
}

/// Junta o que o player contou com o que a janela já sabia da música.
fn completar(faixa: Faixa, conhecidas: &HashMap<String, Faixa>) -> Faixa {
    match conhecidas.get(&faixa.uri) {
        Some(c) if faixa.nome.is_empty() || faixa.capa.is_none() || faixa.duracao_ms == 0 => {
            c.clone()
        }
        _ => faixa,
    }
}

/// Segue o que o player conta, do começo ao fim do app.
pub(super) async fn ouvir(app: Arc<Nucleo>, mut eventos: UnboundedReceiver<Evento>) {
    while let Some(evento) = eventos.recv().await {
        match evento {
            Evento::Preparo(preparo) => app.mudou_preparo(preparo).await,
            Evento::Som(som) => {
                let pular = app.receber(*som);
                // Fora daqui, porque pular espera novos eventos.
                let app = app.clone();
                tokio::spawn(async move {
                    if let Some(s) = app.soloist_em_uso().filter(|_| pular) {
                        let _ = app.pular_sozinho(s).await;
                    }
                    app.dar_nomes().await;
                });
            }
        }
    }
}

/// Fica de olho no fim de cada música.
pub(super) async fn cuidar_da_fila(app: Arc<Nucleo>) {
    loop {
        sleep(ENTRE_CONFERENCIAS).await;
        if app.entregar_na_hora().await.is_err() {
            sleep(APOS_ERRO).await;
        }
    }
}
