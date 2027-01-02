//! Ligar e desligar a Jam. Só ela precisa do Spotify aberto: a música vai para ele no começo e
//! volta para o Unjam no fim.
use super::{Fonte, Nucleo};
use crate::bastidores;
use crate::erro::Erro;
use crate::programa::{Item, Jam};
use crate::registro::Tipo;
use crate::soloist::{Entrada, NOME, Preparo};
use crate::spotify::Faixa;
use std::time::{Duration, Instant};
use tokio::time::{sleep, timeout};

const LIMITE_CONTA: Duration = Duration::from_secs(12);
const LIMITE_CHEGAR: Duration = Duration::from_secs(8);
const ENTRE_OLHADAS: Duration = Duration::from_millis(100);

/// Uma mudança em andamento, com o que contar na tela. Só uma por vez.
struct Etapa<'a>(&'a Nucleo);

impl Etapa<'_> {
    fn mudar(&self, texto: &str) {
        self.0.quadro().etapa = Some(texto.into());
    }
}

impl Drop for Etapa<'_> {
    fn drop(&mut self) {
        self.0.quadro().etapa = None;
        self.0.olhar_ja.notify_one();
    }
}

impl Nucleo {
    fn ocupar(&self, texto: &str) -> Result<Etapa<'_>, Erro> {
        let mut q = self.quadro();
        if q.etapa.is_some() {
            return Err(Erro::Entrada("espere terminar o que já começou".into()));
        }
        q.etapa = Some(texto.into());
        drop(q);
        Ok(Etapa(self))
    }

    async fn abrir_spotify(&self) -> Result<(), Erro> {
        let abriu = self
            .comandar("abrir o Spotify", self.programa.abrir())
            .await?;
        self.quadro().abriu_spotify |= abriu;
        Ok(())
    }

    /// Fecha o Spotify, se foi o Unjam que o abriu.
    async fn fechar_spotify(&self) {
        if std::mem::take(&mut self.quadro().abriu_spotify) {
            self.programa.fechar().await;
            self.registro.anotar(Tipo::Comando, "fechar o Spotify");
        }
    }

    /// Liga o player do Unjam à conta da pessoa, usando o Spotify deste PC. É só uma vez.
    pub async fn conectar_conta(&self) -> Result<(), Erro> {
        if self.quadro().jam.is_some() {
            let texto = "encerre a Jam antes de ligar o Unjam à sua conta";
            return Err(Erro::Entrada(texto.into()));
        }
        let etapa = self.ocupar("Abrindo o Spotify…")?;
        self.abrir_spotify().await?;
        etapa.mudar("Ligando o Unjam à sua conta…");
        if let Some(s) = &self.soloist {
            s.nova_entrada();
        }
        let ligou = async {
            while self.quadro().preparo != Some(Preparo::Pronto) {
                sleep(ENTRE_OLHADAS).await;
            }
        };
        tokio::pin!(ligou);
        let certo = tokio::select! {
            () = &mut ligou => true,
            // O que vale é o player dizer que entrou; o Spotify só faz a entrega.
            r = self.programa.entregar_a(NOME) => {
                if let Err(e) = r {
                    let texto = format!("ligar o Unjam à conta: {e}");
                    self.registro.anotar(Tipo::Erro, texto);
                }
                timeout(LIMITE_CONTA, ligou).await.is_ok()
            }
        };
        if !certo {
            // O Spotify fica aberto e à vista: a pessoa precisa dele para fazer à mão.
            bastidores::mostrar();
            self.quadro().abriu_spotify = false;
            let entrada = self.soloist.as_ref().map(|s| s.entrada());
            return Err(self.contar_por_que_nao_ligou(entrada.unwrap_or_default()));
        }
        self.mudar_fonte(&mut self.quadro(), Fonte::Sozinho);
        self.fechar_spotify().await;
        Ok(())
    }

    /// O Spotify do PC diz que entregou a conta mesmo quando o player não entra nela. O do celular
    /// entrega por outro caminho, que costuma funcionar.
    fn contar_por_que_nao_ligou(&self, entrada: Entrada) -> Erro {
        let (nota, texto) = match entrada {
            Entrada::NaoChegou => (
                "a conta não chegou ao player",
                "o Spotify deste PC não conseguiu ligar o Unjam. Faça pelo Spotify do celular, na \
                 mesma rede: toque no ícone de aparelhos e escolha “Unjam”",
            ),
            Entrada::Calou => (
                "a conta chegou ao player, mas ele não entrou nela",
                "o player recebeu a sua conta, mas não entrou. Faça pelo Spotify do celular, na \
                 mesma rede: toque no ícone de aparelhos e escolha “Unjam”",
            ),
            Entrada::Recusada => (
                "o Spotify recusou a entrada do player",
                "o Spotify não deixou o Unjam entrar. Veja se a chave do player foi criada nesta \
                 mesma conta",
            ),
        };
        let nota = format!("ligar o Unjam à conta: {nota}");
        self.registro.anotar(Tipo::Erro, nota);
        Erro::Programa(texto.into())
    }

    /// Abre o Spotify por trás, passa a música e a fila para ele e cria a Jam.
    pub async fn comecar_jam(&self) -> Result<(), Erro> {
        let etapa = self.ocupar("Abrindo o Spotify…")?;
        let montagem = async {
            self.abrir_spotify().await?;
            self.montar_jam(&etapa).await
        };
        let resposta = montagem.await;
        if resposta.is_err() && self.quadro().jam.is_none() {
            // Volta tudo a como estava: a música continua no Unjam.
            if let Some(s) = self.soloist_em_uso()
                && self.quadro().tocando.is_some()
                && !self.quadro().sozinho.som.ativo
            {
                etapa.mudar("Voltando ao que era…");
                let _ = self.puxar_musica(s).await;
            }
            self.fechar_spotify().await;
        }
        resposta
    }

    async fn montar_jam(&self, etapa: &Etapa<'_>) -> Result<(), Erro> {
        let sozinho = self.soloist_em_uso();
        let jam = match self.programa.jam().await? {
            Some(jam) => {
                // Já estava numa Jam: a música dela é que vale.
                if let Some(s) = sozinho {
                    let _ = s.mandar("pause", Default::default()).await;
                }
                jam
            }
            None => {
                if sozinho.is_some() && self.quadro().tocando.is_some() {
                    etapa.mudar("Passando a música para o Spotify…");
                    let passa = self.programa.assumir(&self.spotify);
                    self.comandar("passar a música para o Spotify", passa)
                        .await?;
                }
                etapa.mudar("Criando a Jam…");
                self.comandar("criar a Jam", self.programa.criar_jam())
                    .await?
            }
        };
        let (herdadas, faltam) = self.seguir_spotify(Some(jam));
        etapa.mudar("Levando a fila…");
        self.levar_fila(herdadas, faltam).await;
        Ok(())
    }

    /// Passa a seguir o Spotify e devolve a fila que era daqui: as que ele já recebeu e as outras.
    pub(super) fn seguir_spotify(&self, jam: Option<Jam>) -> (Vec<Faixa>, Vec<Faixa>) {
        let q = &mut *self.quadro();
        let fila = q.sozinho.levar();
        self.mudar_fonte(q, Fonte::Spotify);
        if jam.is_some() {
            (q.jam, q.jam_lida_em) = (jam, Some(Instant::now()));
        }
        fila
    }

    /// Manda a fila do Unjam para a do Spotify, na mesma ordem.
    pub(super) async fn levar_fila(&self, herdadas: Vec<Faixa>, faltam: Vec<Faixa>) {
        for faixa in herdadas {
            self.quadro().enviadas.adicionar(faixa, Instant::now());
        }
        for faixa in faltam {
            let o_que = format!("levar para a fila {}", faixa.titulo());
            let foi = self.comandar(&o_que, self.spotify.enfileirar(&faixa)).await;
            let mut q = self.quadro();
            q.conhecidas.insert(faixa.uri.clone(), faixa.clone());
            match foi {
                Ok(()) => drop(q.enviadas.adicionar(faixa, Instant::now())),
                // Fica entre as que sumiram, com o botão de mandar de novo.
                Err(_) => q.enviadas.perdida(faixa, Instant::now()),
            }
        }
    }

    /// Encerra a Jam, ou sai dela se for de outra pessoa, e volta a tocar no Unjam.
    pub async fn encerrar_jam(&self) -> Result<(), Erro> {
        let dono = self.quadro().jam.as_ref().map(|j| j.is_session_owner);
        let dono = dono.ok_or_else(|| Erro::Entrada("não há Jam aberta".into()))?;
        let etapa = self.ocupar("Encerrando a Jam…")?;
        // A fila da Jam de outra pessoa não é nossa para trazer.
        let volta = self.soloist_pronto();
        let fila = match volta.filter(|_| dono) {
            Some(_) => {
                etapa.mudar("Guardando a fila…");
                self.recolher_fila().await
            }
            None => Vec::new(),
        };
        etapa.mudar("Encerrando a Jam…");
        let o_que = if dono {
            "encerrar a Jam"
        } else {
            "sair da Jam"
        };
        if let Err(e) = self.comandar(o_que, self.programa.deixar_jam(dono)).await {
            self.levar_fila(Vec::new(), fila).await;
            return Err(e);
        }
        {
            let mut q = self.quadro();
            (q.jam, q.jam_lida_em) = (None, Some(Instant::now()));
        }
        let Some(s) = volta else {
            return Ok(());
        };
        etapa.mudar("Trazendo a música para o Unjam…");
        let puxou = match dono && self.quadro().tocando.is_some() {
            true => self.puxar_musica(s).await,
            false => Ok(()),
        };
        self.voltar_ao_unjam(fila, puxou.is_ok()).await;
        puxou
    }

    /// Sem Jam, traz para o Unjam a música que está no Spotify.
    pub async fn trazer_para_o_unjam(&self) -> Result<(), Erro> {
        let texto = "o player do Unjam ainda não está pronto";
        let s = self.soloist_pronto();
        let s = s.ok_or_else(|| Erro::Programa(texto.into()))?;
        let _etapa = self.ocupar("Trazendo a música para o Unjam…")?;
        let ha_musica = self.quadro().tocando.is_some();
        if ha_musica {
            self.puxar_musica(s).await?;
        }
        self.voltar_ao_unjam(Vec::new(), ha_musica).await;
        Ok(())
    }

    async fn voltar_ao_unjam(&self, fila: Vec<Faixa>, vem_musica: bool) {
        let desde = Instant::now();
        // Só solta o Spotify depois que a música chegou aqui.
        while vem_musica && !self.quadro().sozinho.som.ativo && desde.elapsed() < LIMITE_CHEGAR {
            sleep(ENTRE_OLHADAS).await;
        }
        {
            let q = &mut *self.quadro();
            q.sozinho.devolver(fila);
            self.mudar_fonte(q, Fonte::Sozinho);
        }
        self.fechar_spotify().await;
    }

    /// Tira da fila do Spotify tudo o que foi pedido, para continuar na do Unjam.
    async fn recolher_fila(&self) -> Vec<Faixa> {
        self.quadro().enviadas.limpar();
        let mut fila: Vec<(usize, Faixa)> = Vec::new();
        let saiu = |ordem: usize, item: &Item, _| {
            let conhecida = self.quadro().conhecidas.get(&item.uri).cloned();
            fila.push((ordem, conhecida.unwrap_or_else(|| item.faixa())));
        };
        let recolhe = self.programa.limpar_fila(&self.registro, saiu);
        // O que não saiu vai junto com a música, na fila do próprio player.
        let _ = self.comandar("guardar a fila da Jam", recolhe).await;
        fila.sort_by_key(|(ordem, _)| *ordem);
        fila.into_iter().map(|(_, faixa)| faixa).collect()
    }
}
