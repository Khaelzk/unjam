//! As capas: baixa, diminui e guarda só enquanto estão em uso.
use super::tema;
use crate::nucleo::Nucleo;
use eframe::egui::{
    Color32, ColorImage, Context, Mesh, Painter, Pos2, Rect, Shape, TextureFilter, TextureHandle,
    TextureOptions, Vec2,
    emath::TSTransform,
    epaint::{RectShape, Vertex},
    pos2,
};
use image::RgbaImage;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;

/// Lado em pixels: na lista, no cabeçalho e no painel da música.
const PEQUENA: u32 = 112;
const GRANDE: u32 = 360;
const INTEIRA: u32 = 640;
/// O começo do endereço das capas de disco com 300 pixels e o das mesmas com 640.
const DE_300: &str = "/ab67616d00001e02";
const DE_640: &str = "/ab67616d0000b273";
const DE_UMA_VEZ: usize = 8;
/// Quanto as imagens guardadas podem pesar juntas, em bytes. Acima disto, saem as que não aparecem
/// há mais tempo.
const PESO_MAXIMO: usize = 48 << 20;
/// Os painéis flutuantes só mostram a da música atual, e menor.
const DOS_PAINEIS: (u32, usize) = (180, 2 << 20);
/// Vista há menos segundos que isto, a capa ainda pode estar na tela.
const NA_TELA: f64 = 2.0;
/// Depois de quantos segundos pede de novo a que não veio.
const DE_NOVO: f64 = 20.0;

struct Pronta {
    textura: TextureHandle,
    cor: Color32,
    /// Só da grande: embaçada e muito embaçada.
    borroes: Option<[TextureHandle; 2]>,
    /// Em bytes, com as metades que a placa de vídeo guarda para diminuir sem serrilhar.
    peso: usize,
}

enum Situacao {
    Baixando,
    Pronta(Pronta),
    /// O download não deu certo; pode dar depois.
    NaoVeio,
    /// Veio, mas não abre: pedir de novo daria no mesmo.
    NaoAbre,
}

struct Capa {
    situacao: Situacao,
    chegou_em: Option<f64>,
    pedida_em: f64,
    usada_em: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Medida {
    Pequena,
    Grande,
    Inteira,
}

type Chave = (String, Medida);

impl Medida {
    fn para(lado: f32) -> Medida {
        match lado > 72.0 {
            true => Medida::Grande,
            false => Medida::Pequena,
        }
    }
}

pub struct Capas {
    mapa: Arc<Mutex<HashMap<Chave, Capa>>>,
    vez: Arc<Semaphore>,
    tarefas: Handle,
    ctx: Context,
    nucleo: Arc<Nucleo>,
    grande: u32,
    peso_maximo: usize,
}

impl Capas {
    pub fn nova(ctx: Context, tarefas: Handle, nucleo: Arc<Nucleo>) -> Capas {
        Capas {
            grande: GRANDE,
            peso_maximo: PESO_MAXIMO,
            mapa: Arc::default(),
            vez: Arc::new(Semaphore::new(DE_UMA_VEZ)),
            tarefas,
            ctx,
            nucleo,
        }
    }

    pub fn dos_paineis(ctx: Context, tarefas: Handle, nucleo: Arc<Nucleo>) -> Capas {
        let (grande, peso_maximo) = DOS_PAINEIS;
        Capas {
            grande,
            peso_maximo,
            ..Capas::nova(ctx, tarefas, nucleo)
        }
    }

    /// Desenha a capa, ou a primeira letra do nome enquanto ela não chega.
    pub fn desenhar(
        &self,
        p: &Painter,
        onde: Rect,
        raio: f32,
        url: Option<&str>,
        nome: &str,
        zoom: f32,
    ) {
        let metade = Vec2::splat(0.5 / zoom.max(1.0));
        let parte = Rect::from_center_size(pos2(0.5, 0.5), metade * 2.0);
        self.parte(p, onde, raio, url, nome, parte);
    }

    /// Num espaço que não é quadrado, a parte do meio dela.
    pub fn cortada(&self, p: &Painter, onde: Rect, raio: f32, url: Option<&str>, nome: &str) {
        let parte = onde.size() / onde.width().max(onde.height());
        let parte = Rect::from_center_size(pos2(0.5, 0.5), parte);
        self.parte(p, onde, raio, url, nome, parte);
    }

    /// Como `desenhar`, trocando pela imagem inteira assim que ela chega.
    pub fn nitida(&self, p: &Painter, onde: Rect, raio: f32, url: Option<&str>, nome: &str) {
        self.desenhar(p, onde, raio, url, nome, 1.0);
        let Some(url) = url.filter(|_| onde.width() * self.ctx.pixels_per_point() > 300.0) else {
            return;
        };
        let url = url.replace(DE_300, DE_640);
        if let (Some(textura), forca) = self.chegada(Some(&url), Medida::Inteira) {
            let tudo = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            let tinta = Color32::WHITE.gamma_multiply(forca);
            p.add(RectShape::filled(onde, raio, tinta).with_texture(textura.id(), tudo));
        }
    }

    fn parte(
        &self,
        p: &Painter,
        onde: Rect,
        raio: f32,
        url: Option<&str>,
        nome: &str,
        parte: Rect,
    ) {
        if !p.clip_rect().intersects(onde) {
            return;
        }
        let (textura, forca) = self.chegada(url, Medida::para(onde.width()));
        if forca < 1.0 {
            p.rect_filled(onde, raio, tema::cores().sem_capa);
            inicial(p, onde, nome);
        }
        if let Some(textura) = textura {
            let tinta = Color32::WHITE.gamma_multiply(forca);
            p.add(RectShape::filled(onde, raio, tinta).with_texture(textura.id(), parte));
        }
    }

    /// A imagem, se já veio, e quanto dela já apareceu.
    fn chegada(&self, url: Option<&str>, medida: Medida) -> (Option<TextureHandle>, f32) {
        let agora = self.ctx.input(|i| i.time);
        let Some((textura, chegou_em)) = url.and_then(|url| self.pegar(url, medida, agora)) else {
            return (None, 0.0);
        };
        let forca = ((agora - chegou_em) as f32 / 0.2).clamp(0.0, 1.0);
        if forca < 1.0 {
            self.ctx.request_repaint();
        }
        (Some(textura), forca)
    }

    /// A capa cortada em círculo e girada, para o meio de um disco.
    pub fn redonda(
        &self,
        p: &Painter,
        centro: Pos2,
        raio: f32,
        url: Option<&str>,
        nome: &str,
        angulo: f32,
    ) {
        const LADOS: u32 = 64;
        let (textura, forca) = self.chegada(url, Medida::para(raio * 2.0));
        if forca < 1.0 {
            let espaco = Rect::from_center_size(centro, Vec2::splat(raio * 2.0));
            self.desenhar(p, espaco, raio, None, nome, 1.0);
        }
        let Some(textura) = textura else { return };
        let tinta = Color32::WHITE.gamma_multiply(forca);
        let mut malha = Mesh::with_texture(textura.id());
        let mut ponto = |pos, uv| {
            malha.vertices.push(Vertex {
                pos,
                uv,
                color: tinta,
            })
        };
        ponto(centro, pos2(0.5, 0.5));
        for i in 0..LADOS {
            let volta = TAU * i as f32 / LADOS as f32;
            let na_capa = pos2(0.5, 0.5) + 0.5 * Vec2::angled(volta - angulo);
            ponto(centro + raio * Vec2::angled(volta), na_capa);
        }
        for i in 0..LADOS {
            malha.add_triangle(0, i + 1, (i + 1) % LADOS + 1);
        }
        p.add(Shape::mesh(malha));
    }

    /// A cor mais presente na capa grande, quando ela já chegou.
    pub fn cor(&self, url: &str) -> Option<Color32> {
        let mapa = self.mapa.lock().unwrap_or_else(|e| e.into_inner());
        match &mapa.get(&(url.to_owned(), Medida::Grande))?.situacao {
            Situacao::Pronta(p) => Some(p.cor),
            _ => None,
        }
    }

    /// A capa embaçada, e muito embaçada, para ficar atrás dos painéis.
    pub fn borroes(&self, url: &str) -> Option<[TextureHandle; 2]> {
        let _ = self.pegar(url, Medida::Grande, self.ctx.input(|i| i.time))?;
        let mapa = self.mapa.lock().unwrap_or_else(|e| e.into_inner());
        match &mapa.get(&(url.to_owned(), Medida::Grande))?.situacao {
            Situacao::Pronta(p) => p.borroes.clone(),
            _ => None,
        }
    }

    fn pegar(&self, url: &str, medida: Medida, agora: f64) -> Option<(TextureHandle, f64)> {
        let mut mapa = self.mapa.lock().unwrap_or_else(|e| e.into_inner());
        let chave = (url.to_owned(), medida);
        if let Some(capa) = mapa.get_mut(&chave) {
            capa.usada_em = agora;
            if matches!(capa.situacao, Situacao::NaoVeio) && agora - capa.pedida_em >= DE_NOVO {
                (capa.situacao, capa.pedida_em) = (Situacao::Baixando, agora);
                drop(mapa);
                self.baixar(chave);
                return None;
            }
            return match &capa.situacao {
                Situacao::Pronta(p) => {
                    Some((p.textura.clone(), *capa.chegou_em.get_or_insert(agora)))
                }
                _ => None,
            };
        }
        aliviar(&mut mapa, self.peso_maximo, agora);
        let nova = Capa {
            situacao: Situacao::Baixando,
            chegou_em: None,
            pedida_em: agora,
            usada_em: agora,
        };
        mapa.insert(chave.clone(), nova);
        drop(mapa);
        self.baixar(chave);
        None
    }

    fn baixar(&self, chave: Chave) {
        let nucleo = self.nucleo.clone();
        let (mapa, vez, ctx) = (self.mapa.clone(), self.vez.clone(), self.ctx.clone());
        let lado = match chave.1 {
            Medida::Pequena => PEQUENA,
            Medida::Grande => self.grande,
            Medida::Inteira => INTEIRA,
        };
        self.tarefas.spawn(async move {
            let _vez = vez.acquire().await;
            let situacao = match nucleo.spotify.baixar(&chave.0).await {
                Err(_) => Situacao::NaoVeio,
                Ok(bytes) => {
                    let abrir = move || abrir(&bytes, lado, chave.1 == Medida::Grande);
                    match tokio::task::spawn_blocking(abrir).await.ok().flatten() {
                        None => Situacao::NaoAbre,
                        Some((imagem, cor, borroes)) => Situacao::Pronta(Pronta {
                            peso: size_of_val(imagem.pixels()) * 4 / 3,
                            textura: ctx.load_texture("capa", imagem, NITIDA),
                            cor,
                            borroes: borroes.map(|b| {
                                b.map(|b| ctx.load_texture("borrão", b, TextureOptions::LINEAR))
                            }),
                        }),
                    }
                }
            };
            let mut mapa = mapa.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(capa) = mapa.get_mut(&chave) {
                capa.situacao = situacao;
            }
            drop(mapa);
            ctx.request_repaint();
        });
    }
}

/// Solta as capas que não aparecem há mais tempo, até as outras caberem no limite. As que não vieram
/// também saem, e são pedidas de novo quando aparecerem.
fn aliviar(mapa: &mut HashMap<Chave, Capa>, peso_maximo: usize, agora: f64) {
    let fora = |c: &Capa| agora - c.usada_em > NA_TELA;
    mapa.retain(|_, c| !(fora(c) && matches!(c.situacao, Situacao::NaoVeio)));
    let pesa = |c: &Capa| match &c.situacao {
        Situacao::Pronta(p) => p.peso,
        _ => 0,
    };
    let mut peso: usize = mapa.values().map(pesa).sum();
    if peso <= peso_maximo {
        return;
    }
    let mut velhas: Vec<(f64, Chave)> = mapa
        .iter()
        .filter(|(_, c)| fora(c) && pesa(c) > 0)
        .map(|(chave, c)| (c.usada_em, chave.clone()))
        .collect();
    velhas.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, chave) in velhas {
        if peso <= peso_maximo {
            break;
        }
        peso -= mapa.remove(&chave).as_ref().map_or(0, pesa);
    }
}

/// A primeira letra do nome, no lugar da capa. Cada tamanho de letra ocupa para sempre um lugar na
/// memória: numa capa que cresce, um por quadro encheria tudo. São só alguns, esticados até o certo.
fn inicial(p: &Painter, onde: Rect, nome: &str) {
    let letra = nome.trim().chars().next().unwrap_or('–').to_uppercase();
    let tamanho = (onde.height() * 0.36).max(1.0);
    let passo = if tamanho > 32.0 { 16.0 } else { 1.0 };
    let guardado = (tamanho / passo).ceil() * passo;
    let cor = tema::cores().texto.gamma_multiply(0.7);
    let bloco = p.layout_no_wrap(letra.to_string(), tema::forte(guardado), cor);
    let escala = tamanho / guardado;
    let canto = onde.center() - bloco.size() * escala / 2.0;
    let mut forma = Shape::galley(Pos2::ZERO, bloco, cor);
    forma.transform(TSTransform::new(canto.to_vec2(), escala));
    p.add(forma);
}

pub const NITIDA: TextureOptions = TextureOptions {
    mipmap_mode: Some(TextureFilter::Linear),
    ..TextureOptions::LINEAR
};

type Aberta = (ColorImage, Color32, Option<[ColorImage; 2]>);

fn abrir(bytes: &[u8], lado: u32, com_borroes: bool) -> Option<Aberta> {
    let imagem = image::load_from_memory(bytes).ok()?;
    let lado = lado.min(imagem.width().max(imagem.height()));
    let imagem = imagem.resize_to_fill(lado, lado, image::imageops::FilterType::Triangle);
    let imagem = imagem.to_rgba8();
    let amostra = image::imageops::thumbnail(&imagem, 16, 16);
    let cor = cor_dominante(amostra.pixels().map(|p| [p[0], p[1], p[2]]));
    let quadrada = |imagem: &RgbaImage| {
        ColorImage::from_rgba_unmultiplied([imagem.width() as usize; 2], imagem)
    };
    let borroes = com_borroes.then(|| {
        BORROES.map(|(lado, forca)| {
            let pequena = image::imageops::thumbnail(&imagem, lado, lado);
            quadrada(&image::imageops::blur(&pequena, forca))
        })
    });
    Some((quadrada(&imagem), escurecer(cor), borroes))
}

/// O lado e o quanto se embaça cada borrão. Pequenos assim, são esticados sem ninguém notar.
const BORROES: [(u32, f32); 2] = [(48, 2.2), (16, 3.4)];

/// A família de cor mais presente. A média de todas daria sempre um marrom.
fn cor_dominante(pixels: impl Iterator<Item = [u8; 3]>) -> [f32; 3] {
    #[derive(Clone, Copy, Default)]
    struct Familia {
        peso: f32,
        soma: [f32; 3],
    }
    let mut familias = [Familia::default(); 12];
    let mut cinza = Familia::default();
    for pixel in pixels {
        let cor = pixel.map(f32::from);
        let [r, g, b] = cor;
        let maior = r.max(g).max(b);
        let viveza = maior - r.min(g).min(b);
        let (destino, peso) = if viveza > 28.0 {
            let matiz = if maior == r {
                (g - b) / viveza + 6.0
            } else if maior == g {
                (b - r) / viveza + 2.0
            } else {
                (r - g) / viveza + 4.0
            };
            (&mut familias[(matiz * 2.0) as usize % 12], viveza)
        } else {
            (&mut cinza, 1.0)
        };
        destino.peso += peso;
        for (soma, canal) in destino.soma.iter_mut().zip(cor) {
            *soma += canal * peso;
        }
    }
    let viva = familias
        .into_iter()
        .max_by(|a, b| a.peso.total_cmp(&b.peso))
        .unwrap_or_default();
    // Capa em preto e branco com um detalhe colorido continua cinza.
    let escolhida = match viva.peso > cinza.peso * 4.0 {
        true => viva,
        false => cinza,
    };
    escolhida.soma.map(|s| s / escolhida.peso.max(1.0))
}

/// Escurece até o texto claro ficar legível em cima.
fn escurecer(mut cor: [f32; 3]) -> Color32 {
    let clara = tema::luz([245.0, 242.0, 236.0]);
    while (clara + 0.05) / (tema::luz(cor) + 0.05) < 4.6 {
        cor = cor.map(|c| c * 0.9);
    }
    let [r, g, b] = cor.map(|c| c as u8);
    Color32::from_rgb(r, g, b)
}
