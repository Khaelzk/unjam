//! O menu do botão direito no widget.
use super::flutuante::Flutuante;
use super::pecas::{quadrado, tocavel};
use super::vidro::{mouse, pixels};
use super::{Acao, Meio, icones};
use crate::janela::tema::{self, cores, escrever, painel};
use crate::preferencias::paineis::{PARA_BAIXO, PARA_CIMA};
use eframe::egui::{Align2, Rect, Ui, pos2, vec2};

const LARGURA: f32 = 196.0;
const LINHA: f32 = 34.0;
const FOLGA: f32 = 4.0;
const RISCO: f32 = 7.0;
/// Quanto fica depois que o mouse sai.
const DURA: f64 = 1.5;

fn desenhar(ui: &Ui) -> Option<Acao> {
    let dentro = ui.max_rect().shrink(FOLGA);
    let mut y = dentro.top();
    let mut pediu = None;
    for (i, (icone, texto, acao)) in [
        (icones::ABRIR, "Abrir o Unjam", Acao::AbrirOUnjam),
        (icones::AJUSTES, "Personalizar", Acao::Personalizar),
        (icones::ESCONDER, "Esconder da barra", Acao::EsconderWidget),
    ]
    .into_iter()
    .enumerate()
    {
        let p = ui.painter();
        if i == 1 {
            let cor = cores().texto.gamma_multiply(0.09);
            p.hline(ui.max_rect().x_range(), y + RISCO / 2.0, (1.0, cor));
            y += RISCO;
        }
        let onde = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), LINHA));
        y += LINHA;
        let r = tocavel(ui, onde, texto, true);
        if r.hovered() {
            p.rect_filled(onde, 4.0, cores().texto.gamma_multiply(0.08));
        }
        let lugar = quadrado(onde.left_center() + vec2(20.0, 0.0), 16.0);
        tema::desenhar(p, lugar, icone, cores().texto);
        let (canto, ancora) = (onde.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER);
        escrever(p, canto, ancora, texto, painel(14.0), cores().texto, 150.0);
        if r.clicked() {
            pediu = Some(acao);
        }
    }
    pediu
}

pub struct Menu(Flutuante);

impl Menu {
    pub fn novo() -> Menu {
        Menu(Flutuante::novo("Unjam: menu"))
    }

    pub fn janela(&mut self) -> &mut Flutuante {
        &mut self.0
    }

    /// Abre ao lado do mouse, sem sair da tela.
    pub fn mostrar(&mut self, meio: &mut Meio) {
        let (estilo, tela) = (meio.estilo(true), meio.tela());
        let altura = 3.0 * LINHA + RISCO + 2.0 * FOLGA;
        let (l, a) = pixels(vec2(LARGURA, altura), tela.escala);
        let (x, y) = mouse();
        let [x0, y0, x1, y1] = tela.area;
        let folga = (8.0 * tela.escala) as i32;
        let x = x.clamp(x0 + folga, (x1 - l - folga).max(x0 + folga));
        let do_alto = y < (y0 + y1) / 2;
        let (y, saida) = match do_alto {
            true => (y, PARA_CIMA),
            false => (y - a, PARA_BAIXO),
        };
        let y = y.clamp(y0 + folga, (y1 - a - folga).max(y0 + folga));
        let alvo = [x, y, x + l, y + a];
        self.0
            .mostrar(estilo, tela.escala, alvo, saida, DURA, meio.agora);
    }

    pub fn passo(&mut self, meio: &mut Meio) -> f64 {
        let mut pediu = None;
        let p = meio.partes();
        let volta = self.0.passo(p.ctx, p.pincel, p.agora, |ui| {
            pediu = desenhar(ui).or(pediu.take());
        });
        meio.acoes.extend(pediu);
        volta
    }
}
