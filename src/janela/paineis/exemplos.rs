//! Os painéis desenhados dentro da janela do app, para a pessoa ver o que está escolhendo. É o
//! mesmo desenho dos de verdade.
use super::Cena as Mesma;
use super::som::{Programa, Retrato};
use super::widget::{EXEMPLO, Momento};
use super::{
    a_seguir, miniatura as da_miniatura, musica as da_musica, ondas as das_ondas,
    travas as das_travas,
};
use super::{volume as do_volume, widget as do_widget};
use crate::janela::capas::Capas;
use crate::janela::tema::cores;
use crate::nucleo::{Tocando, Visao};
use crate::preferencias::paineis::{Musica, Ondas, Paineis, Travas, Volume};
use eframe::egui::{Color32, Context, Rect, Stroke, StrokeKind, TextureHandle, Ui, Vec2, vec2};
use std::time::Duration;

pub const ALTURA_DA_BARRA: f32 = 48.0;
pub const TAMANHO_DAS_ONDAS: Vec2 = das_ondas::ESPACO;
pub const TAMANHO_DA_MINIATURA: Vec2 = da_miniatura::COM_BOTOES;
/// O mesmo canto arredondado que o Windows dá aos de verdade.
const RAIO: f32 = 8.0;

/// A música de agora ou, sem nada tocando, uma inventada.
pub struct Cena {
    visao: Visao,
    cor_da_capa: bool,
}

impl Cena {
    pub fn nova(visao: &Visao, cor_da_capa: bool) -> Cena {
        let mut visao = visao.clone();
        visao
            .tocando
            .get_or_insert_with(|| Tocando::de_exemplo("Nome da música", "Artista"));
        Cena { visao, cor_da_capa }
    }

    fn mesma<'a>(&'a self, capas: &'a Capas, foto: &'a TextureHandle) -> Mesma<'a> {
        Mesma::nova(capas, foto, &self.visao, self.cor_da_capa)
    }
}

/// A cor dos cartões onde os exemplos aparecem.
pub fn chao() -> Color32 {
    cores().painel.lerp_to_gamma(cores().campo, 0.7)
}

/// O fundo e a borda que, nos de verdade, são do Windows.
fn moldura(ui: &Ui, desenhar: impl FnOnce()) {
    let (p, onde) = (ui.painter(), ui.max_rect());
    p.rect_filled(onde, RAIO, cores().painel);
    desenhar();
    // O que passou dos cantos redondos some debaixo da cor do cartão.
    p.rect_stroke(
        onde,
        RAIO,
        Stroke::new(RAIO * 0.45, chao()),
        StrokeKind::Outside,
    );
    let borda = Stroke::new(1.0, cores().botao_realce);
    p.rect_stroke(onde, RAIO, borda, StrokeKind::Outside);
}

pub fn tamanho_da_musica(o: &Musica) -> Vec2 {
    da_musica::tamanho(o)
}

pub fn musica(ui: &Ui, capas: &Capas, foto: &TextureHandle, cena: &Cena, o: &Musica) {
    moldura(ui, || {
        da_musica::desenhar(ui, o, &cena.mesma(capas, foto), &mut None);
    });
}

pub fn tamanho_do_a_seguir(
    ctx: &Context,
    capas: &Capas,
    foto: &TextureHandle,
    cena: &Cena,
) -> Vec2 {
    a_seguir::tamanho(ctx, &cena.mesma(capas, foto))
}

pub fn a_seguir(ui: &Ui, capas: &Capas, foto: &TextureHandle, cena: &Cena) {
    moldura(ui, || a_seguir::desenhar(ui, &cena.mesma(capas, foto)));
}

pub fn tamanho_das_travas(ctx: &Context, o: &Travas) -> Vec2 {
    das_travas::tamanho(ctx, o)
}

pub fn travas(ui: &Ui, capas: &Capas, foto: &TextureHandle, cena: &Cena, o: &Travas) {
    // Uma volta por todas as travas, ligando e desligando cada uma.
    let vez = (ui.input(|i| i.time) / 2.0) as usize;
    ui.ctx().request_repaint_after(Duration::from_millis(250));
    let (trava, acesa) = das_travas::da_vez(o, vez);
    let cor = cena.mesma(capas, foto).destaque;
    moldura(ui, || das_travas::desenhar(ui, o, trava, acesa, cor, 0.2));
}

fn programas(foto: &TextureHandle) -> Vec<Programa> {
    let um = |nome: &str, icone, volume, tocando| Programa {
        id: format!("exemplo {nome}"),
        nome: nome.into(),
        icone,
        volume,
        mudo: false,
        tocando,
    };
    vec![
        um("Unjam", Some(foto.clone()), 0.8, true),
        um("Navegador", None, 0.45, false),
    ]
}

const QUANTOS: usize = 2;

pub fn tamanho_do_volume(o: &Volume) -> Vec2 {
    let aberto = do_volume::tamanho(QUANTOS);
    if o.mixer {
        aberto
    } else {
        vec2(aberto.x, do_volume::FECHADO)
    }
}

pub fn volume(ui: &mut Ui, capas: &Capas, foto: &TextureHandle, cena: &Cena, o: &Volume) {
    let retrato = Retrato {
        volume: Some((0.62, false)),
        fone: false,
        programas: programas(foto),
    };
    let cena = do_volume::Cena {
        retrato: &retrato,
        destaque: cena.mesma(capas, foto).destaque,
        aberto: f32::from(u8::from(o.mixer)),
    };
    moldura(ui, || {});
    do_volume::desenhar(ui, o, &cena);
}

/// Alturas inventadas, que se mexem enquanto a música toca.
fn alturas(ui: &Ui, cena: &Cena, o: &Ondas) -> Vec<f32> {
    let toca = cena.visao.tocando.as_ref().is_some_and(|t| t.tocando);
    let t = if toca {
        ui.input(|i| i.time) as f32
    } else {
        0.0
    };
    if toca {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
    let uma = |i: u32| {
        let i = i as f32;
        let onda = (t * 5.1 + i * 1.3).sin() * (t * 3.7 + i * 0.7).cos();
        (0.5 + 0.45 * onda - 0.012 * i).clamp(0.05, 1.0)
    };
    (0..o.quantas.clamp(1, 20)).map(uma).collect()
}

/// Um pedaço de barra de tarefas com o widget na ponta escolhida.
pub fn widget(ui: &mut Ui, capas: &Capas, foto: &TextureHandle, cena: &Cena, o: &Paineis) {
    use crate::preferencias::paineis::Ponta;
    let mesma = cena.mesma(capas, foto);
    let onde = ui.max_rect();
    ui.painter()
        .rect_filled(onde, 0.0, Color32::from_rgb(0x1c, 0x1c, 0x1e));
    let tamanho = do_widget::tamanho(ui.ctx(), &o.barra, EXEMPLO, &mesma);
    let tamanho = do_widget::com_as_ondas(tamanho, o.ondas.ligado, EXEMPLO);
    let sobra = onde.width() - tamanho.x;
    let x = match o.barra.ponta {
        Ponta::Comeco => 20.0,
        Ponta::Meio => sobra / 2.0,
        Ponta::Fim => sobra - 20.0,
    };
    let folga = (onde.height() - tamanho.y) / 2.0;
    let dentro = Rect::from_min_size(onde.min + vec2(x.max(0.0), folga), tamanho);
    let escopo = eframe::egui::UiBuilder::new().max_rect(dentro);
    let ui = ui.new_child(escopo);
    let momento = Momento {
        entrou: 1.0,
        passou: ui.input(|i| i.time) as f32,
    };
    let barras = Some(alturas(&ui, cena, &o.ondas));
    do_widget::widget_e_ondas(&ui, o, EXEMPLO, &mesma, momento, &barras);
}

pub fn ondas(ui: &Ui, capas: &Capas, foto: &TextureHandle, cena: &Cena, o: &Ondas) {
    let cor = cena.mesma(capas, foto).destaque;
    let barras = alturas(ui, cena, o);
    let base = das_ondas::Base::Embaixo;
    das_ondas::desenhar(ui.painter(), ui.max_rect(), o, &barras, cor, base);
}

pub fn miniatura(ui: &mut Ui, capas: &Capas, foto: &TextureHandle, cena: &Cena) {
    let mesma = cena.mesma(capas, foto);
    moldura(ui, || {});
    da_miniatura::com_botoes(ui, &mesma);
}
