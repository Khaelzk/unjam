//! As barrinhas que dançam com o som do computador. Só escuta o que já sai na caixa de som, e só
//! enquanto elas estão à vista.
use super::{Avisar, Aviso};
use crate::preferencias::paineis::Ondas as Escolhas;
use eframe::egui::{Color32, CornerRadius, Painter, Rect, Vec2, pos2, vec2};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX,
    eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::core::Result;

/// Quanto som entra em cada conta.
const JANELA: usize = 2048;
/// A primeira e a última frequência, contadas no dobro como no FluentFlyout.
const GRAVE: f32 = 40.0;
const AGUDO: f32 = 8000.0;
const OLHA: Duration = Duration::from_millis(15);
const DESCANSA: Duration = Duration::from_millis(120);
/// Sem som por tanto tempo, as barras baixam.
const SILENCIO: Duration = Duration::from_millis(500);
/// Pode ter trocado a caixa de som: abre de novo.
const RECOMECA: Duration = Duration::from_secs(2);

/// O espaço delas na barra de tarefas, e o desenho dentro dele.
pub const ESPACO: Vec2 = vec2(84.0, 40.0);
const DESENHO: Vec2 = vec2(76.0, 32.0);
const VAO: f32 = 2.0;

pub struct Ondas {
    parar: Arc<AtomicBool>,
    barras: Arc<Mutex<Vec<f32>>>,
    linha: Option<JoinHandle<()>>,
}

impl Ondas {
    pub fn ouvir(escolhas: &Escolhas, avisar: Avisar) -> Ondas {
        let parar = Arc::new(AtomicBool::new(false));
        let barras = Arc::new(Mutex::new(vec![
            0.0;
            escolhas.quantas.clamp(1, 20) as usize
        ]));
        let ouvido = Ouvido {
            parar: parar.clone(),
            barras: barras.clone(),
            escolhas: escolhas.clone(),
            avisar,
        };
        let linha = std::thread::Builder::new()
            .name("ondas".into())
            .spawn(move || ouvido.viver());
        Ondas {
            parar,
            barras,
            linha: linha.ok(),
        }
    }

    /// A altura de cada barra, de 0 a 1.
    pub fn barras(&self) -> Vec<f32> {
        self.barras
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Drop for Ondas {
    fn drop(&mut self) {
        // Ela para sozinha em instantes: ninguém precisa esperar.
        self.parar.store(true, Ordering::Release);
        drop(self.linha.take());
    }
}

struct Ouvido {
    parar: Arc<AtomicBool>,
    barras: Arc<Mutex<Vec<f32>>>,
    escolhas: Escolhas,
    avisar: Avisar,
}

impl Ouvido {
    fn viver(self) {
        // SAFETY: a linha é nova, e fica ligada ao COM até acabar.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        while !self.parou() {
            // A caixa de som pode sumir no meio: baixa as barras e tenta de novo daqui a pouco.
            if self.escutar().is_err() {
                self.baixar();
                std::thread::sleep(RECOMECA / 2);
            }
        }
    }

    fn parou(&self) -> bool {
        self.parar.load(Ordering::Acquire)
    }

    fn mostrar(&self, novas: &[f32]) {
        let mudou = {
            let mut barras = self.barras.lock().unwrap_or_else(|e| e.into_inner());
            let mut mudou = false;
            for (barra, &nova) in barras.iter_mut().zip(novas) {
                // Sobe na hora e desce aos poucos.
                let vale = if nova > *barra {
                    nova
                } else {
                    *barra * 0.8 + nova * 0.2
                };
                let vale = if vale < 0.005 { 0.0 } else { vale };
                mudou |= vale != *barra;
                *barra = vale;
            }
            mudou
        };
        if mudou && !self.parou() {
            (self.avisar)(Aviso::Ondas);
        }
    }

    fn baixar(&self) {
        self.barras
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .fill(0.0);
        (self.avisar)(Aviso::Ondas);
    }

    /// Ouve a caixa de som em uso até mandarem parar ou ela ficar muda por um tempo.
    fn escutar(&self) -> Result<()> {
        let mut conta = Conta::nova();
        // SAFETY: o formato é devolvido ao Windows depois do último uso, e cada pedaço de som é
        // lido inteiro antes de ser liberado.
        unsafe {
            let aparelhos: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let caixa = aparelhos.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let cliente: IAudioClient = caixa.Activate(CLSCTX_ALL, None)?;
            let formato = cliente.GetMixFormat()?;
            let WAVEFORMATEX {
                nChannels: canais,
                nSamplesPerSec: taxa,
                wBitsPerSample: bits,
                ..
            } = *formato;
            // Em centenas de nanossegundos: 200 ms.
            let folga = 2_000_000;
            let modo = AUDCLNT_SHAREMODE_SHARED;
            let eco = AUDCLNT_STREAMFLAGS_LOOPBACK;
            let ligou = cliente.Initialize(modo, eco, folga, 0, formato, None);
            CoTaskMemFree(Some(formato.cast()));
            ligou?;
            let captura: IAudioCaptureClient = cliente.GetService()?;
            cliente.Start()?;
            let canais = usize::from(canais.max(1));
            let mut ouviu_em = Instant::now();
            let mut baixou = false;
            while !self.parou() {
                let mut chegou = false;
                while captura.GetNextPacketSize()? > 0 {
                    let (mut dados, mut quantos, mut sinais) = (std::ptr::null_mut(), 0, 0);
                    captura.GetBuffer(&mut dados, &mut quantos, &mut sinais, None, None)?;
                    let total = quantos as usize * canais;
                    let mudo = sinais & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let mut juntar = |som: &mut dyn Iterator<Item = f32>| {
                        for _ in 0..quantos {
                            let soma: f32 = som.take(canais).sum();
                            conta.receber(soma / canais as f32);
                        }
                    };
                    match bits {
                        _ if mudo => juntar(&mut std::iter::repeat(0.0)),
                        32 => {
                            let som = std::slice::from_raw_parts(dados.cast::<f32>(), total);
                            juntar(&mut som.iter().copied());
                        }
                        16 => {
                            let som = std::slice::from_raw_parts(dados.cast::<i16>(), total);
                            juntar(&mut som.iter().map(|&s| f32::from(s) / 32768.0));
                        }
                        _ => {}
                    }
                    captura.ReleaseBuffer(quantos)?;
                    chegou = true;
                }
                if let Some(espectro) = conta.pronta() {
                    let quantas = self.escolhas.quantas.clamp(1, 20) as usize;
                    self.mostrar(&bandas(&espectro, taxa as f32, quantas, &self.escolhas));
                }
                if chegou {
                    (ouviu_em, baixou) = (Instant::now(), false);
                } else if ouviu_em.elapsed() > RECOMECA {
                    return Ok(());
                } else if !baixou && ouviu_em.elapsed() > SILENCIO {
                    baixou = true;
                    self.baixar();
                }
                std::thread::sleep(if baixou { DESCANSA } else { OLHA });
            }
        }
        Ok(())
    }
}

/// Junta o som até ter o bastante e descobre quanto há de cada frequência.
struct Conta {
    som: Vec<f32>,
    espectro: Option<Vec<f32>>,
}

impl Conta {
    fn nova() -> Conta {
        Conta {
            som: Vec::with_capacity(JANELA),
            espectro: None,
        }
    }

    fn receber(&mut self, som: f32) {
        self.som.push(som);
        if self.som.len() == JANELA {
            // Se chegou muito de uma vez, só o mais novo interessa.
            self.espectro = Some(espectro(&self.som));
            self.som.clear();
        }
    }

    fn pronta(&mut self) -> Option<Vec<f32>> {
        self.espectro.take()
    }
}

/// A transformada rápida de Fourier, com a janela de Hamming.
fn espectro(som: &[f32]) -> Vec<f32> {
    let n = som.len();
    let mut re = vec![0.0f32; n];
    let mut im = vec![0.0f32; n];
    let bits = n.trailing_zeros();
    for (i, &s) in som.iter().enumerate() {
        let hamming = 0.54 - 0.46 * (2.0 * PI * i as f32 / (n - 1) as f32).cos();
        re[i.reverse_bits() >> (usize::BITS - bits)] = s * hamming / n as f32;
    }
    let mut metade = 1;
    while metade < n {
        for k in 0..metade {
            let (sen, cos) = (-PI * k as f32 / metade as f32).sin_cos();
            for a in (k..n).step_by(2 * metade) {
                let b = a + metade;
                let (r, i) = (re[b] * cos - im[b] * sen, re[b] * sen + im[b] * cos);
                (re[b], im[b]) = (re[a] - r, im[a] - i);
                (re[a], im[a]) = (re[a] + r, im[a] + i);
            }
        }
        metade *= 2;
    }
    (0..n / 2).map(|i| re[i].hypot(im[i])).collect()
}

/// A altura de cada barra: cada uma cuida de uma faixa, das graves às agudas.
fn bandas(espectro: &[f32], taxa: f32, quantas: usize, o: &Escolhas) -> Vec<f32> {
    let por_degrau = taxa / (2 * JANELA) as f32;
    let minimo = -10.0 * o.sensibilidade as f32 - 30.0;
    let maximo = 10.0 * o.pico as f32 - 30.0;
    let onde = |i: usize| {
        let frequencia = GRAVE * (AGUDO / GRAVE).powf(i as f32 / quantas as f32);
        (frequencia / por_degrau) as usize
    };
    let uma = |i: usize| {
        let de = onde(i).min(espectro.len() - 1);
        let ate = onde(i + 1).clamp(de + 1, espectro.len());
        let maior = espectro[de..ate].iter().copied().fold(0.0, f32::max);
        // Os agudos têm menos força: sem ajuda, nunca apareceriam.
        let maior = maior * (1.0 + 75.0 * i as f32 / quantas as f32);
        let db = 20.0 * maior.max(0.001).log10();
        ((db - minimo) / (maximo - minimo).max(1.0)).clamp(0.0, 1.0)
    };
    (0..quantas).map(uma).collect()
}

/// De que lado as barras nascem.
#[derive(Clone, Copy, PartialEq)]
pub enum Base {
    Embaixo,
    /// Numa barra de tarefas em pé, nascem da beira da tela.
    Esquerda,
    Direita,
}

/// `true` se há alguma barra à vista.
pub fn a_vista(o: &Escolhas, barras: &[f32]) -> bool {
    let algum = barras.iter().any(|&b| b > 0.01);
    algum || (o.linha_de_base && !o.esconder_linha)
}

pub fn desenhar(p: &Painter, onde: Rect, o: &Escolhas, barras: &[f32], cor: Color32, base: Base) {
    let deitada = base != Base::Embaixo;
    let tamanho = if deitada { DESENHO.yx() } else { DESENHO };
    let dentro = Rect::from_center_size(onde.center(), tamanho);
    let n = barras.len() as f32;
    let largura = (DESENHO.x - VAO * (n - 1.0)) / n;
    let menor = if o.linha_de_base { 2.0 } else { 0.0 };
    for (i, &barra) in barras.iter().enumerate() {
        let altura = (barra.clamp(0.0, 1.0) * DESENHO.y).max(menor);
        if altura <= 0.0 {
            continue;
        }
        let de = i as f32 * (largura + VAO);
        let (de, ate) = (de, de + largura);
        let (baixo, alto) = match o.centralizadas {
            true => ((DESENHO.y - altura) / 2.0, (DESENHO.y + altura) / 2.0),
            false => (0.0, altura),
        };
        let uma = match base {
            Base::Embaixo => Rect::from_min_max(
                pos2(dentro.left() + de, dentro.bottom() - alto),
                pos2(dentro.left() + ate, dentro.bottom() - baixo),
            ),
            Base::Esquerda => Rect::from_min_max(
                pos2(dentro.left() + baixo, dentro.top() + de),
                pos2(dentro.left() + alto, dentro.top() + ate),
            ),
            Base::Direita => Rect::from_min_max(
                pos2(dentro.right() - alto, dentro.top() + de),
                pos2(dentro.right() - baixo, dentro.top() + ate),
            ),
        };
        let raio = (2.0 / (n / 10.0).max(1.0))
            .min(largura / 2.0)
            .min(altura / 2.0);
        let (raio, reto) = (raio.round() as u8, 0);
        let cantos = match (o.centralizadas, base) {
            (true, _) => CornerRadius::same(raio),
            (_, Base::Embaixo) => CornerRadius {
                nw: raio,
                ne: raio,
                sw: reto,
                se: reto,
            },
            (_, Base::Esquerda) => CornerRadius {
                nw: reto,
                ne: raio,
                sw: reto,
                se: raio,
            },
            (_, Base::Direita) => CornerRadius {
                nw: raio,
                ne: reto,
                sw: raio,
                se: reto,
            },
        };
        p.rect_filled(uma, cantos, cor);
    }
}
