//! Um texto comprido que anda para caber, sumindo nas pontas.
use eframe::egui::epaint::Vertex;
use eframe::egui::{Color32, FontId, Mesh, Painter, Rect, Shape, TextureId, pos2};
use std::time::Duration;

const DESBOTA: f32 = 12.0;
/// Quanto espera em cada ponta, em segundos.
const PAUSA: f32 = 2.0;
/// Quanto passa do fim, para a última letra sair do desbotado.
const SOBRA: f32 = 10.0;
/// O espaço entre uma volta e outra.
const ENTRE: f32 = 20.0;
const QUADRO: Duration = Duration::from_millis(33);

pub struct Andar {
    pub ritmo: f32,
    /// Dá a volta sem parar, em vez de ir e voltar.
    pub sem_fim: bool,
    /// Há quantos segundos este texto está à vista.
    pub passou: f32,
}

/// Devolve `false` se o texto cabe parado, e aí não desenha nada.
pub fn andar(
    p: &Painter,
    onde: Rect,
    texto: &str,
    fonte: FontId,
    cor: Color32,
    como: &Andar,
) -> bool {
    let linha = p.layout_no_wrap(texto.to_owned(), fonte, cor);
    let largura = linha.size().x;
    if largura <= onde.width() {
        return false;
    }
    let (anda, copias) = match como.sem_fim {
        true => {
            let volta = largura + ENTRE;
            let andou = (como.passou - PAUSA).max(0.0) * como.ritmo;
            (andou % volta, vec![0.0, volta])
        }
        false => {
            let longe = largura - onde.width() + SOBRA;
            let ida = longe / como.ritmo.max(1.0);
            let t = como.passou % (2.0 * (PAUSA + ida));
            let andou = match t {
                t if t < PAUSA => 0.0,
                t if t < PAUSA + ida => t - PAUSA,
                t if t < 2.0 * PAUSA + ida => ida,
                t => 2.0 * (PAUSA + ida) - t,
            };
            (andou / ida * longe, vec![0.0])
        }
    };
    p.ctx().request_repaint_after(QUADRO);
    let [l, a] = p.ctx().fonts(|f| f.font_image_resolution());
    let topo = onde.center().y - linha.size().y / 2.0;
    let mut malha = Mesh::with_texture(TextureId::default());
    for copia in copias {
        let canto = pos2(onde.left() + copia - anda, topo);
        for linha in &linha.rows {
            let desenho = &linha.row.visuals.mesh;
            let primeiro = malha.vertices.len() as u32;
            malha
                .indices
                .extend(desenho.indices.iter().map(|i| i + primeiro));
            malha.vertices.extend(desenho.vertices.iter().map(|v| {
                let pos = canto + linha.pos.to_vec2() + v.pos.to_vec2();
                // Só desbota do lado em que há mais texto.
                let da_esquerda = match anda > 0.0 {
                    true => (pos.x - onde.left()) / DESBOTA,
                    false => 1.0,
                };
                let forca = da_esquerda.min((onde.right() - pos.x) / DESBOTA);
                Vertex {
                    pos,
                    uv: pos2(v.uv.x / l as f32, v.uv.y / a as f32),
                    color: v.color.gamma_multiply(forca.clamp(0.0, 1.0)),
                }
            }));
        }
    }
    p.with_clip_rect(onde.expand2(eframe::egui::vec2(0.0, 4.0)))
        .add(Shape::mesh(malha));
    true
}
