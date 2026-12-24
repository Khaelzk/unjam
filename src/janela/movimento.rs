//! O movimento da janela: a capa que vai até a fila, as linhas que se ajeitam, o que entra e sai.
use eframe::egui::{Id, Pos2, Rect, Vec2, pos2};
use std::collections::HashMap;

/// Sai rápido e chega devagar.
pub fn suave(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Passa um pouco do ponto e volta.
pub fn mola(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.2 * t * t * t + 1.2 * t * t
}

/// Arranca firme e assenta sem passar do ponto.
pub fn assentar(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    (1.0 - (1.0 + 8.0 * t) * (-8.0 * t).exp()) / (1.0 - 9.0 * (-8.0f32).exp())
}

/// Como os painéis flutuantes entram e saem.
#[derive(Clone, Copy, PartialEq)]
pub enum Curva {
    Linear,
    Senoidal,
    Quadratica,
    Cubica,
}

impl Curva {
    pub const TODAS: [Curva; 4] = [
        Curva::Linear,
        Curva::Senoidal,
        Curva::Quadratica,
        Curva::Cubica,
    ];

    /// Sai rápido e chega devagar, de 0 a 1.
    pub fn chegando(self, t: f32) -> f32 {
        let falta = 1.0 - t.clamp(0.0, 1.0);
        1.0 - match self {
            Curva::Linear => falta,
            Curva::Senoidal => 1.0 - (falta * std::f32::consts::FRAC_PI_2).cos(),
            Curva::Quadratica => falta.powi(2),
            Curva::Cubica => falta.powi(3),
        }
    }
}

/// O tempo da janela e se há algo se mexendo, para ela saber quando se redesenhar.
#[derive(Default)]
pub struct Relogio {
    pub agora: f64,
    pub mexendo: bool,
    /// A pessoa desligou as animações do Windows.
    pub parado: bool,
}

impl Relogio {
    /// De 0 a 1 ao longo de `duracao`, começando em `inicio`.
    pub fn passo(&mut self, inicio: f64, duracao: f32) -> f32 {
        if self.parado {
            return 1.0;
        }
        let t = ((self.agora - inicio) as f32 / duracao).clamp(0.0, 1.0);
        self.mexendo |= t < 1.0;
        t
    }
}

struct Lugar {
    de: f32,
    para: f32,
    desde: f64,
    visto_em: f64,
    nasceu_em: f64,
}

/// Altura de cada linha de uma lista: quando o lugar dela muda, desliza até o novo.
#[derive(Default)]
pub struct Deslizes(HashMap<Id, Lugar>);

impl Deslizes {
    /// Onde a linha está agora.
    pub fn altura(&mut self, id: Id, para: f32, relogio: &mut Relogio) -> f32 {
        let agora = relogio.agora;
        let l = self.0.entry(id).or_insert(Lugar {
            de: para,
            para,
            desde: f64::MIN,
            visto_em: agora,
            nasceu_em: agora,
        });
        let andou = |l: &Lugar, relogio: &mut Relogio| {
            l.de + (l.para - l.de) * suave(relogio.passo(l.desde, 0.38))
        };
        if (l.para - para).abs() > 0.5 {
            l.de = andou(l, relogio);
            (l.para, l.desde) = (para, agora);
        }
        l.visto_em = agora;
        andou(l, relogio)
    }

    /// De 0 a 1 enquanto a linha acaba de chegar. `atraso` faz uma entrar depois da outra.
    pub fn entrada(&self, id: Id, atraso: f32, relogio: &mut Relogio) -> f32 {
        let nasceu = self.0.get(&id).map_or(f64::MIN, |l| l.nasceu_em);
        suave(relogio.passo(nasceu + f64::from(atraso), 0.32))
    }

    /// Esquece as linhas que saíram da tela.
    pub fn arrumar(&mut self, agora: f64) {
        self.0.retain(|_, l| agora - l.visto_em < 1.0);
    }
}

/// Aonde uma capa pode ir.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Destino {
    /// Uma linha da fila, pela chave dela.
    NaFila(Id),
    Tocando,
    Cabecalho,
}

impl Destino {
    pub fn na_fila(&self) -> bool {
        matches!(self, Destino::NaFila(_))
    }
}

/// Uma capa a caminho de outro lugar da janela.
pub struct Voo {
    pub capa: Option<String>,
    pub nome: String,
    pub de: Rect,
    pub para: Destino,
    pub inicio: f64,
    pub duracao: f32,
}

/// A partir daqui a capa já encosta no lugar dela, e o texto sai de trás.
pub const ENCOSTA: f32 = 0.64;

impl Voo {
    pub fn novo(capa: Option<String>, nome: String, de: Rect, para: Destino, agora: f64) -> Voo {
        Voo {
            capa,
            nome,
            de,
            para,
            inicio: agora,
            duracao: 0.52,
        }
    }

    /// Onde ela está. A altura se acerta antes do lado: entra deslizando, como numa gaveta.
    pub fn lugar(&self, t: f32, para: Rect) -> Rect {
        let lado = assentar(t);
        let altura = assentar(t / 0.78);
        let misturar = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let canto: Pos2 = pos2(
            misturar(self.de.left(), para.left(), lado),
            misturar(self.de.top(), para.top(), altura),
        );
        let tamanho = misturar(self.de.width(), para.width(), lado);
        Rect::from_min_size(canto, Vec2::splat(tamanho))
    }
}
