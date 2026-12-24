//! O aviso de Caps Lock, Num Lock, Scroll Lock e Insert. O Unjam só pergunta ao Windows se cada
//! trava está acesa: nunca vê o que é digitado.
use super::Meio;
use super::a_seguir::medir;
use super::flutuante::{Flutuante, MARGEM, NUNCA, encaixar};
use crate::janela::tema::{cores, escrever, painel_forte, painel_medio};
use crate::preferencias::paineis::{Lugar, Travas as Escolhas};
use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{
    Align2, Color32, Context, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CAPITAL, VK_INSERT, VK_NUMLOCK, VK_SCROLL,
};

const ALTURA: f32 = 50.0;
/// De quanto em quanto tempo pergunta pelas travas.
const RITMO: f64 = 0.12;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trava {
    Caps,
    Num,
    Scroll,
    Insert,
}

const TODAS: [(Trava, u16); 4] = [
    (Trava::Caps, VK_CAPITAL),
    (Trava::Num, VK_NUMLOCK),
    (Trava::Scroll, VK_SCROLL),
    (Trava::Insert, VK_INSERT),
];

impl Trava {
    fn vale(self, o: &Escolhas) -> bool {
        match self {
            Trava::Caps => o.caps,
            Trava::Num => o.num,
            Trava::Scroll => o.scroll,
            Trava::Insert => o.insert,
        }
    }

    fn texto(self, acesa: bool) -> &'static str {
        match (self, acesa) {
            (Trava::Caps, true) => "Caps Lock ativado",
            (Trava::Caps, false) => "Caps Lock desativado",
            (Trava::Num, true) => "Num Lock ativado",
            (Trava::Num, false) => "Num Lock desativado",
            (Trava::Scroll, true) => "Scroll Lock ativado",
            (Trava::Scroll, false) => "Scroll Lock desativado",
            // Cada programa entende o Insert do seu jeito: não dá para dizer se está ligado.
            (Trava::Insert, _) => "Tecla Insert pressionada",
        }
    }
}

/// A trava de número `vez`, passando por cada uma das escolhidas, ligada e desligada.
pub fn da_vez(o: &Escolhas, vez: usize) -> (Trava, bool) {
    let escolhidas: Vec<Trava> = TODAS
        .map(|(t, _)| t)
        .into_iter()
        .filter(|t| t.vale(o))
        .collect();
    let trava = escolhidas.get(vez / 2 % escolhidas.len().max(1));
    let trava = trava.copied().unwrap_or(Trava::Caps);
    (trava, vez.is_multiple_of(2) || trava == Trava::Insert)
}

fn acesas() -> [bool; 4] {
    // SAFETY: só lê o estado das teclas pedidas.
    TODAS.map(|(_, tecla)| unsafe { GetKeyState(i32::from(tecla)) } & 1 != 0)
}

/// Cabe o maior dos avisos, para a largura não mudar de uma trava para outra.
pub fn tamanho(ctx: &Context, o: &Escolhas) -> Vec2 {
    let fonte = || {
        if o.negrito {
            painel_forte(14.0)
        } else {
            painel_medio(14.0)
        }
    };
    let textos = TODAS.iter().filter(|(t, _)| t.vale(o));
    let larguras = textos.map(|(t, _)| medir(ctx, t.texto(false), fonte()));
    vec2((larguras.fold(104.0, f32::max) + 56.0).ceil(), ALTURA)
}

/// `movimento` é quanto dura a passagem de acesa para apagada.
pub fn desenhar(ui: &Ui, o: &Escolhas, trava: Trava, acesa: bool, cor: Color32, movimento: f32) {
    let (p, onde) = (ui.painter(), ui.max_rect());
    let movimento = if o.animado { movimento } else { 0.0 };
    let id = ui.scope_id().with("trava");
    let aberta = ui.ctx().animate_bool_with_time(id, !acesa, movimento);
    let texto = cores().texto;
    let traco = if o.negrito { 2.0 } else { 1.5 };
    // O cadeado quica um pouquinho quando muda.
    let quica = -(aberta * std::f32::consts::PI).sin();
    let canto = pos2(onde.left() + 16.0, onde.center().y - 12.5);
    cadeado(
        p,
        canto,
        22.0 / 24.0,
        aberta,
        quica,
        Stroke::new(traco, texto),
    );

    let fonte = if o.negrito {
        painel_forte(14.0)
    } else {
        painel_medio(14.0)
    };
    let meio = pos2(onde.center().x + 13.0, onde.center().y - 2.0);
    let largura = onde.width() - 46.0;
    let ancora = Align2::CENTER_CENTER;
    escrever(p, meio, ancora, trava.texto(acesa), fonte, texto, largura);

    let largura = 60.0 - 24.0 * aberta;
    let barra = Rect::from_center_size(
        pos2(onde.center().x, onde.bottom() - 8.5),
        vec2(largura, 3.0),
    );
    p.rect_filled(barra, 1.5, cor.gamma_multiply(1.0 - 0.8 * aberta));
}

/// Feito num quadrado de 24, com o arco girando em volta da perna direita.
fn cadeado(p: &Painter, canto: Pos2, escala: f32, aberta: f32, sobe: f32, traco: Stroke) {
    let ponto = |x: f32, y: f32| canto + vec2(x, y) * escala;
    let traco = Stroke::new(traco.width * escala, traco.color);
    let corpo = Rect::from_min_max(ponto(4.0, 7.0), ponto(20.0, 21.0));
    p.rect_stroke(corpo, 3.25 * escala, traco, StrokeKind::Inside);
    p.circle_filled(ponto(12.0, 14.0), 1.5 * escala, traco.color);
    let volta = eframe::egui::emath::Rot2::from_angle((25.0 * aberta).to_radians());
    let eixo = vec2(16.0, 7.0);
    let no_arco = |x: f32, y: f32| {
        let girado = eixo + volta * (vec2(x, y) - eixo);
        ponto(girado.x, girado.y + sobe * aberta)
    };
    let mut arco = vec![no_arco(8.75, 7.0)];
    for i in 0..=16 {
        let angulo = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
        arco.push(no_arco(
            12.0 + 3.25 * angulo.cos(),
            5.0 + 3.25 * angulo.sin(),
        ));
    }
    // Aberto, o arco solta do corpo do lado esquerdo.
    arco.push(no_arco(15.25, 7.0));
    p.add(Shape::Path(PathShape::line(
        arco,
        PathStroke::new(traco.width, traco.color),
    )));
}

pub struct Travas {
    janela: Flutuante,
    /// Como cada trava estava na última pergunta.
    antes: Option<[bool; 4]>,
    olhar_em: f64,
    qual: (Trava, bool),
}

impl Travas {
    pub fn novas() -> Travas {
        Travas {
            janela: Flutuante::novo("Unjam: travas do teclado"),
            antes: None,
            olhar_em: 0.0,
            qual: (Trava::Caps, true),
        }
    }

    pub fn janela(&mut self) -> &mut Flutuante {
        &mut self.janela
    }

    pub fn mostrar(&mut self, meio: &mut Meio, qual: (Trava, bool)) {
        self.qual = qual;
        let o = &meio.escolhas.travas;
        let (estilo, tela) = (meio.estilo(o.vidro), meio.tela());
        let embaixo = match o.lugar {
            Lugar::BaixoCentro => meio.acima_do_aviso_do_windows(),
            _ => MARGEM,
        };
        let alvo = encaixar(&tela, o.lugar, tamanho(&meio.ctx, o), embaixo);
        let dura = f64::from(o.duracao) / 1000.0;
        self.janela.mostrar(
            estilo,
            tela.escala,
            alvo,
            o.lugar.no_alto(),
            dura,
            meio.agora,
        );
    }

    /// Mostra de novo, com a trava que estiver acesa.
    pub fn exemplo(&mut self, meio: &mut Meio) {
        self.mostrar(meio, (Trava::Caps, acesas()[0]));
    }

    pub fn passo(&mut self, meio: &mut Meio) -> f64 {
        let mut volta = NUNCA;
        if meio.escolhas.travas.ligado {
            if meio.agora >= self.olhar_em {
                self.olhar_em = meio.agora + RITMO;
                let agora = acesas();
                let antes = self.antes.replace(agora).unwrap_or(agora);
                let mudou = (0..4).find(|&i| antes[i] != agora[i]);
                if let Some(i) = mudou
                    && TODAS[i].0.vale(&meio.escolhas.travas)
                    && !meio.jogando()
                {
                    self.mostrar(meio, (TODAS[i].0, agora[i]));
                }
            }
            volta = self.olhar_em;
        } else {
            self.antes = None;
        }
        let (trava, acesa) = self.qual;
        let movimento = meio.movimento() / 1.5;
        let p = meio.partes();
        let o = &p.escolhas.travas;
        let desenho = self.janela.passo(p.ctx, p.pincel, p.agora, |ui| {
            super::fundo(ui, !o.vidro);
            // O Insert não tem ligado nem desligado: o cadeado fica fechado.
            let acesa = acesa || trava == Trava::Insert;
            desenhar(ui, o, trava, acesa, p.cena.destaque, movimento);
        });
        volta.min(desenho)
    }
}
