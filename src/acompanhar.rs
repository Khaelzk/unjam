//! Confere se cada música mandada pelo app realmente está na fila do Spotify.
use crate::spotify::Faixa;
use serde::Serialize;
use std::time::{Duration, Instant};

/// A fila da Jam pisca: uma leitura sem a música ainda não quer dizer que ela sumiu.
const FALTAS_PARA_SUMIR: u8 = 2;
/// Depois de tanto tempo sem olhar (PC dormiu), o mais provável é que a música já tenha tocado.
const TEMPO_SEM_OLHAR: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Situacao {
    Enviada,
    NaFila,
    Tocando,
    Tocou,
    Sumiu,
}

impl Situacao {
    pub fn nome(self) -> &'static str {
        match self {
            Situacao::Enviada => "enviada",
            Situacao::NaFila => "na fila",
            Situacao::Tocando => "tocando",
            Situacao::Tocou => "tocou",
            Situacao::Sumiu => "SUMIU",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Enviada {
    pub n: u64,
    pub faixa: Faixa,
    pub situacao: Situacao,
    /// Leituras seguidas da fila em que ela não apareceu.
    #[serde(skip)]
    pub faltas: u8,
    #[serde(skip)]
    enviada_em: Instant,
    /// Foi mandada enquanto ela mesma tocava: só conta como tocando depois que a música trocar.
    #[serde(skip)]
    espera_trocar: bool,
}

#[derive(Default)]
pub struct Acompanhamento {
    itens: Vec<Enviada>,
    ultimo_n: u64,
    ultima_leitura: Option<Instant>,
    tocando: Option<Faixa>,
}

impl Acompanhamento {
    pub fn itens(&self) -> &[Enviada] {
        &self.itens
    }

    pub fn adicionar(&mut self, faixa: Faixa, agora: Instant) -> u64 {
        self.ultimo_n += 1;
        let espera_trocar = self.tocando.as_ref().is_some_and(|t| t.mesma_que(&faixa));
        self.itens.push(Enviada {
            n: self.ultimo_n,
            faixa,
            situacao: Situacao::Enviada,
            faltas: 0,
            enviada_em: agora,
            espera_trocar,
        });
        self.ultimo_n
    }

    /// Uma que devia ter ido para a fila e não foi: aparece entre as que sumiram.
    pub fn perdida(&mut self, faixa: Faixa, agora: Instant) {
        self.adicionar(faixa, agora);
        if let Some(e) = self.itens.last_mut() {
            e.situacao = Situacao::Sumiu;
        }
    }

    pub fn limpar(&mut self) {
        self.itens.clear();
    }

    pub fn faixa(&self, n: u64) -> Option<Faixa> {
        self.itens
            .iter()
            .find(|e| e.n == n)
            .map(|e| e.faixa.clone())
    }

    pub fn remover(&mut self, n: u64) {
        self.itens.retain(|e| e.n != n);
    }

    /// Ainda há música para tocar, então vale continuar olhando mesmo com a tela fechada.
    pub fn ha_pendentes(&self) -> bool {
        self.itens
            .iter()
            .any(|e| matches!(e.situacao, Situacao::Enviada | Situacao::NaFila))
    }

    /// Saiu da fila de propósito: não é para avisar que sumiu.
    pub fn tirar(&mut self, faixa: &Faixa) {
        let pendente = |e: &Enviada| !matches!(e.situacao, Situacao::Tocando | Situacao::Tocou);
        let achado = self
            .itens
            .iter()
            .position(|e| pendente(e) && e.faixa.mesma_que(faixa));
        if let Some(i) = achado {
            self.itens.remove(i);
        }
    }

    /// Alguma música não apareceu na última leitura: convém olhar de novo logo.
    pub fn ha_suspeita(&self) -> bool {
        self.itens
            .iter()
            .any(|e| e.faltas > 0 && matches!(e.situacao, Situacao::Enviada | Situacao::NaFila))
    }

    /// Para cada posição da fila, se ela veio daqui. Cada envio casa com uma posição só.
    pub fn minhas(&self, fila: &[Faixa]) -> Vec<bool> {
        let mut envios: Vec<&Enviada> = self
            .itens
            .iter()
            .filter(|e| e.situacao == Situacao::NaFila)
            .collect();
        fila.iter()
            .map(|f| {
                let achado = envios.iter().position(|e| e.faixa.mesma_que(f));
                achado.map(|i| envios.remove(i)).is_some()
            })
            .collect()
    }

    /// `lido_em` é quando a leitura começou: ela não sabe nada do que foi enviado depois.
    /// `comecou_em` é quando a música atual começou, se ela está tocando.
    pub fn atualizar(
        &mut self,
        tocando: &Faixa,
        comecou_em: Option<Instant>,
        fila: &[Faixa],
        lido_em: Instant,
    ) {
        let ficou_sem_olhar = self
            .ultima_leitura
            .is_some_and(|u| lido_em.saturating_duration_since(u) > TEMPO_SEM_OLHAR);
        self.ultima_leitura = Some(lido_em);
        self.tocando = Some(tocando.clone());

        let mut restantes: Vec<&Faixa> = fila.iter().collect();
        let mut atual_livre = !self
            .itens
            .iter()
            .any(|e| e.situacao == Situacao::Tocando && e.faixa.mesma_que(tocando));

        for e in &mut self.itens {
            if e.situacao == Situacao::Tocou || e.enviada_em > lido_em {
                continue;
            }
            let e_a_atual = e.faixa.mesma_que(tocando);
            if e.situacao == Situacao::Tocando {
                if !e_a_atual {
                    e.situacao = Situacao::Tocou;
                }
                continue;
            }
            e.espera_trocar &= e_a_atual && !comecou_em.is_some_and(|c| c > e.enviada_em);
            // Vem antes da fila porque a API às vezes repete a música atual no topo dela.
            if atual_livre && e_a_atual && !e.espera_trocar {
                atual_livre = false;
                (e.situacao, e.faltas) = (Situacao::Tocando, 0);
            } else if let Some(i) = restantes.iter().position(|f| f.mesma_que(&e.faixa)) {
                // A mesma música pode ter sido mandada duas vezes: cada envio casa com uma posição.
                restantes.remove(i);
                (e.situacao, e.faltas) = (Situacao::NaFila, 0);
            } else if ficou_sem_olhar && e.situacao == Situacao::NaFila {
                e.situacao = Situacao::Tocou;
            } else if e.situacao != Situacao::Sumiu {
                e.faltas += 1;
                if e.faltas >= FALTAS_PARA_SUMIR {
                    e.situacao = Situacao::Sumiu;
                }
            }
        }
    }
}
