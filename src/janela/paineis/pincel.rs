//! Pinta no processador o que o egui montou. Os painéis são pequenos e ficam parados quase o tempo
//! todo: assim eles não ocupam a placa de vídeo.
use eframe::egui::epaint::{ClippedPrimitive, ImageData, ImageDelta, Primitive, Vertex};
use eframe::egui::{Color32, Rect, TextureId, TexturesDelta};
use std::collections::HashMap;

/// Partes em que cada pixel é dividido, para as bordas caírem no lugar certo.
const PARTES: f32 = 256.0;

struct Nivel {
    lados: [usize; 2],
    pontos: Vec<Color32>,
}

/// Uma imagem e as metades dela, para diminuir sem serrilhar.
struct Imagem(Vec<Nivel>);

/// Cada pixel é azul, verde, vermelho e opacidade, com a cor já multiplicada por ela.
pub struct Folha<'a> {
    pub pontos: &'a mut [u32],
    pub lados: [usize; 2],
    /// Pixels em cada ponto do desenho.
    pub escala: f32,
}

#[derive(Default)]
pub struct Pincel(HashMap<TextureId, Imagem>);

impl Pincel {
    pub fn receber(&mut self, novas: &mut TexturesDelta) {
        for (id, partes) in std::mem::take(&mut novas.set) {
            partes.iter().for_each(|parte| self.guardar(id, parte));
        }
    }

    pub fn largar(&mut self, velhas: &mut TexturesDelta) {
        for id in std::mem::take(&mut velhas.free) {
            self.0.remove(&id);
        }
    }

    fn guardar(&mut self, id: TextureId, parte: &ImageDelta) {
        let ImageData::Color(imagem) = &parte.image;
        let ([largura, altura], pontos) = (imagem.resolution(), imagem.pixels());
        if let Some([x, y]) = parte.pos {
            let Some(Imagem(niveis)) = self.0.get_mut(&id) else {
                return;
            };
            let inteira = &mut niveis[0];
            for linha in 0..altura {
                let em = (y + linha) * inteira.lados[0] + x;
                let nova = &pontos[linha * largura..(linha + 1) * largura];
                inteira.pontos[em..em + largura].copy_from_slice(nova);
            }
            return;
        }
        let mut niveis = vec![Nivel {
            lados: imagem.resolution(),
            pontos: pontos.to_vec(),
        }];
        while parte.options.mipmap_mode.is_some() && niveis.last().is_some_and(|n| n.divide()) {
            niveis.extend(niveis.last().map(Nivel::metade));
        }
        self.0.insert(id, Imagem(niveis));
    }

    pub fn pintar(&self, folha: &mut Folha, pecas: &[ClippedPrimitive]) {
        for peca in pecas {
            let corte = folha.pixels(peca.clip_rect);
            match &peca.primitive {
                Primitive::Mesh(malha) => {
                    let imagem = self.0.get(&malha.texture_id);
                    for tres in malha.indices.chunks_exact(3) {
                        let tres = [tres[0], tres[1], tres[2]].map(|i| malha.vertices[i as usize]);
                        folha.triangulo(tres, corte, imagem);
                    }
                }
                Primitive::Clear(onde) => {
                    let [x0, y0, x1, y1] = folha.pixels(onde.intersect(peca.clip_rect));
                    for y in y0..y1 {
                        let linha = y as usize * folha.lados[0];
                        folha.pontos[linha + x0 as usize..linha + x1 as usize].fill(0);
                    }
                }
                Primitive::Callback(_) => {}
            }
        }
    }
}

impl Nivel {
    fn divide(&self) -> bool {
        self.lados[0] >= 32 && self.lados[1] >= 32
    }

    fn metade(&self) -> Nivel {
        let lados = self.lados.map(|l| l / 2);
        let ponto = |i: usize| {
            let (x, y) = (i % lados[0] * 2, i / lados[0] * 2);
            let quatro = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .map(|(a, b)| self.pontos[(y + b) * self.lados[0] + x + a].to_array());
            let media = |c: usize| {
                let soma: u16 = quatro.iter().map(|q| u16::from(q[c])).sum();
                ((soma + 2) / 4) as u8
            };
            Color32::from_rgba_premultiplied(media(0), media(1), media(2), media(3))
        };
        Nivel {
            lados,
            pontos: (0..lados[0] * lados[1]).map(ponto).collect(),
        }
    }

    /// A cor num lugar de 0 a 1 em cada lado, misturada com as vizinhas.
    fn cor(&self, u: f32, v: f32) -> [f32; 4] {
        let [l, a] = self.lados;
        let x = (u * l as f32 - 0.5).clamp(0.0, (l - 1) as f32);
        let y = (v * a as f32 - 0.5).clamp(0.0, (a - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(l - 1), (y0 + 1).min(a - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let ponto = |x: usize, y: usize| self.pontos[y * l + x].to_array().map(f32::from);
        let (p, q) = (ponto(x0, y0), ponto(x1, y0));
        let (r, s) = (ponto(x0, y1), ponto(x1, y1));
        std::array::from_fn(|c| {
            let alto = p[c] + (q[c] - p[c]) * fx;
            let baixo = r[c] + (s[c] - r[c]) * fx;
            (alto + (baixo - alto) * fy) / 255.0
        })
    }
}

impl Folha<'_> {
    /// Os pixels que um retângulo toca, sem sair da folha.
    fn pixels(&self, onde: Rect) -> [i64; 4] {
        let [l, a] = self.lados.map(|l| l as f32);
        let x = |v: f32| (v * self.escala).round().clamp(0.0, l) as i64;
        let y = |v: f32| (v * self.escala).round().clamp(0.0, a) as i64;
        let (x0, y0) = (x(onde.left()), y(onde.top()));
        [x0, y0, x(onde.right()).max(x0), y(onde.bottom()).max(y0)]
    }

    fn triangulo(&mut self, mut v: [Vertex; 3], corte: [i64; 4], imagem: Option<&Imagem>) {
        let fixo = |v: &Vertex| {
            let em = |c: f32| (c * self.escala * PARTES).round() as i64;
            (em(v.pos.x), em(v.pos.y))
        };
        let area = |a: (i64, i64), b: (i64, i64), c: (i64, i64)| {
            (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
        };
        if area(fixo(&v[0]), fixo(&v[1]), fixo(&v[2])) < 0 {
            v.swap(1, 2);
        }
        let p = [fixo(&v[0]), fixo(&v[1]), fixo(&v[2])];
        let inteira = area(p[0], p[1], p[2]);
        if inteira == 0 {
            return;
        }
        let um = PARTES as i64;
        let (menor, maior) = (
            |f: fn(&(i64, i64)) -> i64| p.iter().map(f).min().unwrap_or(0).div_euclid(um),
            |f: fn(&(i64, i64)) -> i64| p.iter().map(f).max().unwrap_or(0).div_euclid(um) + 1,
        );
        let (x0, x1) = (menor(|p| p.0).max(corte[0]), maior(|p| p.0).min(corte[2]));
        let (y0, y1) = (menor(|p| p.1).max(corte[1]), maior(|p| p.1).min(corte[3]));

        let lisa = v[0].uv == v[1].uv && v[1].uv == v[2].uv;
        let imagem = imagem.filter(|_| !lisa);
        let nivel = imagem.map(|i| i.para(&v, inteira.unsigned_abs() as f32 / (PARTES * PARTES)));
        let igual = v[0].color == v[1].color && v[1].color == v[2].color;
        // Cada valor anda reto pelo triângulo: basta saber onde começa e quanto muda por pixel.
        let de = |f: &dyn Fn(&Vertex) -> f32| {
            let [a, b, c] = [f(&v[0]), f(&v[1]), f(&v[2])];
            let [(xa, ya), (xb, yb), (xc, yc)] = p.map(|(x, y)| (x as f32, y as f32));
            let (area, um) = (inteira as f32, PARTES);
            let dx = ((b - a) * (yc - ya) - (c - a) * (yb - ya)) / area * um;
            let dy = ((c - a) * (xb - xa) - (b - a) * (xc - xa)) / area * um;
            (a - dx * (xa / um - 0.5) - dy * (ya / um - 0.5), dx, dy)
        };
        let cores: [_; 4] = std::array::from_fn(|c| de(&|v| f32::from(v.color.to_array()[c])));
        let (u, w) = (de(&|v| v.uv.x), de(&|v| v.uv.y));

        for y in y0..y1 {
            let (mut de_x, mut ate_x) = (x0, x1);
            for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                // Um pixel bem na divisa é de um triângulo só: o de cima ou o da esquerda.
                let dono = dy < 0 || (dy == 0 && dx > 0);
                let cy = y * um + um / 2;
                let no_zero = dx * (cy - a.1) - dy * (um / 2 - a.0) - i64::from(!dono);
                let passo = -dy * um;
                match passo {
                    0 if no_zero < 0 => ate_x = de_x,
                    0 => {}
                    1.. => {
                        de_x = de_x.max(
                            (-no_zero).div_euclid(passo)
                                + i64::from((-no_zero).rem_euclid(passo) != 0),
                        )
                    }
                    _ => ate_x = ate_x.min(no_zero.div_euclid(-passo) + 1),
                }
            }
            if de_x >= ate_x {
                continue;
            }
            let linha = y as usize * self.lados[0];
            let faixa = &mut self.pontos[linha + de_x as usize..linha + ate_x as usize];
            if nivel.is_none() && igual {
                let cor = v[0].color.to_array().map(f32::from);
                if cor[3] == 255.0 {
                    faixa.fill(juntar(cor));
                } else {
                    faixa.iter_mut().for_each(|p| *p = cobrir(*p, cor));
                }
                continue;
            }
            for (i, pixel) in faixa.iter_mut().enumerate() {
                let (fx, fy) = ((de_x + i as i64) as f32, y as f32);
                let em = |(zero, dx, dy): (f32, f32, f32)| zero + dx * fx + dy * fy;
                let mut cor = cores.map(|c| em(c).clamp(0.0, 255.0));
                if let Some(nivel) = nivel {
                    let da_imagem = nivel.cor(em(u), em(w));
                    if da_imagem[3] == 0.0 {
                        continue;
                    }
                    cor = std::array::from_fn(|c| cor[c] * da_imagem[c]);
                }
                *pixel = cobrir(*pixel, cor);
            }
        }
    }
}

impl Imagem {
    /// O nível em que cada ponto da imagem fica perto do tamanho de um pixel.
    fn para(&self, v: &[Vertex; 3], area: f32) -> &Nivel {
        let [l, a] = self.0[0].lados.map(|l| l as f32);
        let (b, c) = (v[1].uv - v[0].uv, v[2].uv - v[0].uv);
        let na_imagem = (b.x * c.y - b.y * c.x).abs() * l * a;
        let vezes = (na_imagem / area.max(0.001)).sqrt().max(1.0);
        let qual = (vezes.log2() + 0.2) as usize;
        &self.0[qual.min(self.0.len() - 1)]
    }
}

fn juntar(cor: [f32; 4]) -> u32 {
    let [r, g, b, a] = cor.map(|c| (c + 0.5) as u32);
    a << 24 | r << 16 | g << 8 | b
}

/// Põe a cor por cima do que já estava no pixel.
fn cobrir(antes: u32, [r, g, b, a]: [f32; 4]) -> u32 {
    let resta = 1.0 - a / 255.0;
    let canal = |deslocado: u32| (antes >> deslocado & 255) as f32 * resta;
    juntar([
        (r + canal(16)).min(255.0),
        (g + canal(8)).min(255.0),
        (b + canal(0)).min(255.0),
        a + canal(24),
    ])
}
