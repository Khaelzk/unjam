//! Log ao vivo: o que o app mandou e o que viu no Spotify. Sai no terminal, na tela e em arquivo.
use crate::spotify::{Estado, Faixa};
use chrono::Local;
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const NA_TELA: usize = 500;
/// Diferença aceitável entre onde a música deveria estar e onde está.
const FOLGA: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tipo {
    Comando,
    Musica,
    Fila,
    Pedido,
    Alerta,
    Erro,
    Bug,
}

#[derive(Clone, Serialize)]
pub struct Linha {
    pub n: u64,
    pub hora: String,
    pub tipo: Tipo,
    pub texto: String,
}

/// Sem arquivo (`default`), guarda só para a tela.
#[derive(Default)]
pub struct Registro {
    linhas: Mutex<(u64, VecDeque<Linha>)>,
    arquivo: Option<(PathBuf, File)>,
}

impl Registro {
    /// Começa um arquivo novo e guarda o da vez passada como `registro-anterior.log`.
    pub fn em_arquivo(caminho: &Path) -> std::io::Result<Registro> {
        if caminho.exists() {
            std::fs::rename(caminho, caminho.with_file_name("registro-anterior.log"))?;
        }
        let arquivo = File::create(caminho)?;
        Ok(Registro {
            linhas: Mutex::default(),
            arquivo: Some((caminho.to_path_buf(), arquivo)),
        })
    }

    pub fn anotar(&self, tipo: Tipo, texto: impl Into<String>) {
        let mut linhas = self.linhas.lock().unwrap_or_else(|e| e.into_inner());
        linhas.0 += 1;
        let linha = Linha {
            n: linhas.0,
            hora: Local::now().format("%H:%M:%S%.3f").to_string(),
            tipo,
            texto: texto.into(),
        };
        if let Some((_, mut arquivo)) = self.arquivo.as_ref().map(|(c, a)| (c, a)) {
            // Um log que não grava não pode derrubar o app.
            let marca = format!("{tipo:?}").to_uppercase();
            let texto = format!("{} {marca:<8} {}\n", linha.hora, linha.texto);
            let _ = arquivo.write_all(texto.as_bytes());
            let _ = std::io::stdout().write_all(texto.as_bytes());
        }
        if linhas.1.len() == NA_TELA {
            linhas.1.pop_front();
        }
        linhas.1.push_back(linha);
    }

    pub fn depois_de(&self, n: u64) -> Vec<Linha> {
        let linhas = self.linhas.lock().unwrap_or_else(|e| e.into_inner());
        linhas.1.iter().filter(|l| l.n > n).cloned().collect()
    }
}

struct Foto {
    faixa: Option<Faixa>,
    tocando: bool,
    progresso: Duration,
    quando: Instant,
    aparelho: String,
    contexto: Option<String>,
}

/// Compara cada leitura com a anterior e conta o que mudou, apontando o que parece errado.
#[derive(Default)]
pub struct Observador {
    antes: Option<Foto>,
    /// A que tocava antes da atual, para notar quando o Spotify volta para ela.
    anterior: Option<Faixa>,
    fila: String,
    pulo: Option<(Instant, &'static str)>,
}

impl Observador {
    pub fn vai_pular(&mut self, quem: &'static str, agora: Instant) {
        self.pulo = Some((agora, quem));
    }

    /// O app mudou a posição da música; se o Spotify não obedecer, a próxima leitura acusa.
    pub fn mudou_posicao(&mut self, progresso: Duration, agora: Instant) {
        if let Some(antes) = &mut self.antes {
            (antes.progresso, antes.quando) = (progresso, agora);
        }
    }

    pub fn nao_pulou(&mut self) {
        self.pulo = None;
    }

    pub fn sem_aparelho(&mut self) -> Option<(Tipo, String)> {
        self.antes.take()?;
        Some((Tipo::Alerta, "o Spotify não tem mais aparelho ativo".into()))
    }

    pub fn olhar(&mut self, estado: &Estado, lido_em: Instant) -> Vec<(Tipo, String)> {
        let agora = Foto {
            faixa: estado.faixa.clone(),
            tocando: estado.tocando,
            progresso: Duration::from_millis(estado.progresso_ms),
            quando: lido_em,
            aparelho: estado.aparelho.clone(),
            contexto: estado.contexto.clone(),
        };
        let mut notas = Vec::new();
        let titulo = |f: &Option<Faixa>| {
            f.as_ref()
                .map_or("algo que não é música".into(), Faixa::titulo)
        };
        let onde = tempo(agora.progresso);
        let Some(antes) = &self.antes else {
            let texto = format!(
                "tocando {} em {onde}, no {}",
                titulo(&agora.faixa),
                agora.aparelho
            );
            self.antes = Some(agora);
            return vec![(Tipo::Musica, texto)];
        };
        let passou = match antes.tocando {
            true => lido_em.saturating_duration_since(antes.quando),
            false => Duration::ZERO,
        };
        let esperado = antes.progresso + passou;
        let duracao =
            |f: &Option<Faixa>| Duration::from_millis(f.as_ref().map_or(0, |f| f.duracao_ms));
        let mesma = match (&antes.faixa, &agora.faixa) {
            (Some(a), Some(b)) => a.mesma_que(b),
            (None, None) => true,
            _ => false,
        };
        let acabou = esperado + FOLGA >= duracao(&antes.faixa);
        if mesma {
            let nome = titulo(&agora.faixa);
            if agora.progresso + FOLGA < antes.progresso {
                let de = tempo(antes.progresso);
                notas.push(match acabou {
                    true => (Tipo::Musica, format!("{nome} acabou e começou de novo")),
                    false => (Tipo::Alerta, format!("{nome} VOLTOU de {de} para {onde}")),
                });
            } else if agora.progresso > esperado + FOLGA {
                let de = tempo(esperado);
                notas.push((Tipo::Alerta, format!("{nome} avançou de {de} para {onde}")));
            }
        } else {
            let voltou = match (&self.anterior, &agora.faixa) {
                (Some(a), Some(b)) => a.mesma_que(b),
                _ => false,
            };
            let verbo = if voltou { "VOLTOU para" } else { "agora toca" };
            let entrada = format!("{verbo} {} em {onde}", titulo(&agora.faixa));
            let saida = titulo(&antes.faixa);
            let quem = self
                .pulo
                .take()
                .filter(|(p, _)| *p >= antes.quando)
                .map(|(_, q)| q);
            notas.push(match quem {
                Some(quem) => (
                    Tipo::Musica,
                    format!("{entrada} | {saida} foi pulada: {quem}"),
                ),
                None if acabou => (Tipo::Musica, format!("{entrada} | {saida} acabou")),
                None => {
                    let ate = tempo(esperado);
                    let total = tempo(duracao(&antes.faixa));
                    let texto = format!(
                        "{entrada} | {saida} foi CORTADA até {ate} de {total}, e não foi o app"
                    );
                    (Tipo::Alerta, texto)
                }
            });
            self.anterior = antes.faixa.clone();
        }
        if antes.tocando != agora.tocando {
            let texto = if agora.tocando {
                "voltou a tocar"
            } else {
                "pausou"
            };
            notas.push((Tipo::Musica, format!("{texto} em {onde}")));
        }
        if antes.aparelho != agora.aparelho {
            let texto = format!("mudou de aparelho: {} → {}", antes.aparelho, agora.aparelho);
            notas.push((Tipo::Alerta, texto));
        }
        if antes.contexto != agora.contexto {
            let nome = |c: &Option<String>| c.clone().unwrap_or("não informada".into());
            let texto = format!(
                "origem mudou: {} → {}",
                nome(&antes.contexto),
                nome(&agora.contexto)
            );
            notas.push((Tipo::Musica, texto));
        }
        self.antes = Some(agora);
        notas
    }

    /// A fila com a marca de cada uma, só quando muda.
    pub fn olhar_fila(&mut self, fila: &[(&Faixa, &str)]) -> Option<(Tipo, String)> {
        const MOSTRAR: usize = 10;
        let nomes: Vec<String> = fila
            .iter()
            .take(MOSTRAR)
            .map(|(f, marca)| match *marca {
                "" => f.nome.clone(),
                marca => format!("{} [{marca}]", f.nome),
            })
            .collect();
        let mut texto = if nomes.is_empty() {
            "vazia".into()
        } else {
            nomes.join(" · ")
        };
        if fila.len() > MOSTRAR {
            texto += " · …";
        }
        if texto == self.fila {
            return None;
        }
        self.fila.clone_from(&texto);
        Some((Tipo::Fila, texto))
    }
}

pub fn tempo(d: Duration) -> String {
    format!("{}:{:02}", d.as_secs() / 60, d.as_secs() % 60)
}
