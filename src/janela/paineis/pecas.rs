//! Os botões e trilhos que se repetem nos painéis.
use crate::janela::tema::{self, Desenho, cores};
use eframe::egui::{
    Color32, CursorIcon, Id, Pos2, Rect, Response, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2,
    vec2,
};

/// O texto menos importante e o que está desligado.
pub const APAGADO: f32 = 0.5;
const DESLIGADO: f32 = 0.35;
const RAIO: f32 = 4.0;

pub fn quadrado(centro: Pos2, lado: f32) -> Rect {
    Rect::from_center_size(centro, Vec2::splat(lado))
}

pub struct Botao<'a> {
    pub icone: Desenho,
    pub rotulo: &'a str,
    /// Lado do desenho.
    pub lado: f32,
    pub cor: Color32,
    pub ligado: bool,
}

impl<'a> Botao<'a> {
    pub fn novo(icone: Desenho, rotulo: &'a str) -> Botao<'a> {
        Botao {
            icone,
            rotulo,
            lado: 14.0,
            cor: cores().texto,
            ligado: true,
        }
    }

    /// Sem fundo, que só aparece com o mouse em cima.
    pub fn mostrar(self, ui: &Ui, onde: Rect) -> Response {
        let r = tocavel(ui, onde, self.rotulo, self.ligado);
        let forca = match (r.is_pointer_button_down_on(), r.hovered()) {
            _ if !self.ligado => 0.0,
            (true, _) => 0.05,
            (_, true) => 0.09,
            _ => 0.0,
        };
        let p = ui.painter();
        p.rect_filled(onde, RAIO, cores().texto.gamma_multiply(forca));
        let forca = if self.ligado { 1.0 } else { DESLIGADO };
        let desenho = quadrado(onde.center(), self.lado);
        tema::desenhar(p, desenho, self.icone, self.cor.gamma_multiply(forca));
        r
    }

    /// Cheio da cor de destaque, como o de tocar.
    pub fn cheio(self, ui: &Ui, onde: Rect, destaque: Color32) -> Response {
        let r = tocavel(ui, onde, self.rotulo, self.ligado);
        let forca = match (r.is_pointer_button_down_on(), r.hovered()) {
            _ if !self.ligado => DESLIGADO,
            (true, _) => 0.8,
            (_, true) => 0.9,
            _ => 1.0,
        };
        let p = ui.painter();
        p.rect_filled(onde, RAIO, destaque.gamma_multiply(forca));
        let desenho = quadrado(onde.center(), self.lado);
        tema::desenhar(p, desenho, self.icone, tema::ESCURO);
        r
    }
}

pub fn tocavel(ui: &Ui, onde: Rect, rotulo: &str, ligado: bool) -> Response {
    let sente = if ligado {
        Sense::click()
    } else {
        Sense::hover()
    };
    let r = ui.interact(onde, ui.scope_id().with(rotulo), sente);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ligado, rotulo));
    match ligado {
        true => r.on_hover_cursor(CursorIcon::PointingHand),
        false => r,
    }
}

/// O que a pessoa fez com um trilho, de 0 a 1.
#[derive(Clone, Copy, PartialEq)]
pub enum Trilho {
    Quieto,
    Arrastando(f32),
    Soltou(f32),
}

/// Um trilho com a bolinha do Windows 11: um aro com um miolo que cresce com o mouse em cima.
pub fn trilho(ui: &Ui, onde: Rect, id: Id, rotulo: &str, valor: f32, cor: Color32) -> Trilho {
    const ARO: f32 = 9.0;
    let valor = valor.clamp(0.0, 1.0);
    let r = ui.interact(onde, id, Sense::click_and_drag());
    r.widget_info(|| WidgetInfo::slider(true, f64::from(valor), rotulo));
    let pega = |x: f32| ((x - onde.left() - ARO) / (onde.width() - 2.0 * ARO)).clamp(0.0, 1.0);
    let segura = r.is_pointer_button_down_on();
    let mouse = r.interact_pointer_pos().map(|m| pega(m.x));
    let fez = match mouse {
        Some(parte) if r.clicked() || r.drag_stopped() => Trilho::Soltou(parte),
        Some(parte) if segura => Trilho::Arrastando(parte),
        _ => Trilho::Quieto,
    };
    let valor = match fez {
        Trilho::Quieto => valor,
        Trilho::Arrastando(parte) | Trilho::Soltou(parte) => parte,
    };
    let p = ui.painter();
    let linha = Rect::from_center_size(onde.center(), vec2(onde.width(), 4.0));
    p.rect_filled(linha, 2.0, cores().texto.gamma_multiply(0.42));
    let x = onde.left() + ARO + valor * (onde.width() - 2.0 * ARO);
    p.rect_filled(linha.with_max_x(x), 2.0, cor);
    let centro = pos2(x, onde.center().y);
    let aro = cores().painel.lerp_to_gamma(cores().texto, 0.17);
    let borda = Stroke::new(1.0, cores().painel.gamma_multiply(0.5));
    p.circle(centro, ARO, aro, borda);
    let cheio = match (segura, r.hovered()) {
        (true, _) => 5.0,
        (_, true) => 7.0,
        _ => 6.0,
    };
    let cheio = ui
        .ctx()
        .animate_value_with_time(id.with("miolo"), cheio, 0.12);
    p.circle_filled(centro, cheio, cor);
    fez
}
