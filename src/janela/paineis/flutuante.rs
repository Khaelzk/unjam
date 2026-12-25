//! O que os painéis soltos na tela têm em comum: entram andando um pouquinho, esperam e somem.
use super::pincel::Pincel;
use super::vidro::{Area, Recado, Tela, Vidro, pixels};
use crate::janela::movimento::Curva;
use crate::preferencias::paineis::{Lugar, PARA_BAIXO, Saida};
use eframe::egui::{Color32, Context, Ui, Vec2};

/// Quanto o painel anda ao entrar e ao sair.
const ANDA: f32 = 20.0;
/// Distância até a borda da tela.
pub const MARGEM: f32 = 16.0;
/// Com o mouse em cima, de quanto em quanto tempo vê se ele já saiu.
const OLHA: f64 = 0.1;

pub const NUNCA: f64 = f64::INFINITY;

/// Como os painéis se vestem e se mexem agora.
#[derive(Clone, Copy, PartialEq)]
pub struct Estilo {
    /// A cor do vidro e quanto ela o cobre; sem ela, é o desenho que cobre o fundo.
    pub vidro: Option<(Color32, u8)>,
    pub borda: Color32,
    /// Em segundos.
    pub movimento: f32,
    pub curva: Curva,
}

pub struct Flutuante {
    nome: &'static str,
    vidro: Option<Vidro>,
    vestido: Option<Estilo>,
    movimento: f32,
    curva: Curva,
    abrindo: bool,
    /// De 0, escondido, a 1, no lugar.
    quanto: f32,
    andou_em: f64,
    /// Onde fica depois de entrar, e para que lado sai.
    alvo: Area,
    saida: Saida,
    dura: f64,
    ate: f64,
    quadro_em: f64,
}

/// Onde um painel desse tamanho fica nessa ponta da tela. `embaixo` é a folga até a borda.
pub fn encaixar(tela: &Tela, lugar: Lugar, tamanho: Vec2, embaixo: f32) -> Area {
    let (l, a) = pixels(tamanho, tela.escala);
    let folga = |v: f32| (v * tela.escala).round() as i32;
    let [x0, y0, x1, y1] = tela.area;
    let x = match lugar {
        Lugar::BaixoEsquerda | Lugar::AltoEsquerda | Lugar::LateralEsquerda => x0 + folga(MARGEM),
        Lugar::BaixoCentro | Lugar::AltoCentro => (x0 + x1 - l) / 2,
        Lugar::BaixoDireita | Lugar::AltoDireita | Lugar::LateralDireita => x1 - l - folga(MARGEM),
    };
    let y = match lugar {
        Lugar::LateralEsquerda | Lugar::LateralDireita => (y0 + y1 - a) / 2,
        _ if lugar.no_alto() => y0 + folga(MARGEM),
        _ => y1 - a - folga(embaixo),
    };
    [x, y, x + l, y + a]
}

impl Flutuante {
    pub fn novo(nome: &'static str) -> Flutuante {
        Flutuante {
            nome,
            vidro: None,
            vestido: None,
            movimento: 0.0,
            curva: Curva::Linear,
            abrindo: false,
            quanto: 0.0,
            andou_em: 0.0,
            alvo: [0; 4],
            saida: PARA_BAIXO,
            dura: 0.0,
            ate: 0.0,
            quadro_em: NUNCA,
        }
    }

    /// À vista ou a caminho de ficar; o que está saindo não conta.
    pub fn aberto(&self) -> bool {
        self.abrindo
    }

    pub fn a_vista(&self) -> bool {
        self.abrindo || self.quanto > 0.0
    }

    pub fn alvo(&self) -> Area {
        self.alvo
    }

    pub fn dono_de(&self, janela: isize) -> bool {
        let minha = self.vidro.as_ref().map(|v| v.janela as isize);
        self.a_vista() && minha == Some(janela)
    }

    pub fn com_mouse(&self) -> bool {
        self.a_vista() && self.vidro.as_ref().is_some_and(Vidro::com_mouse)
    }

    /// Aparece nesse lugar, ou fica mais um pouco se já estava à vista. `dura` infinito não some.
    pub fn mostrar(
        &mut self,
        estilo: Estilo,
        escala: f32,
        alvo: Area,
        saida: Saida,
        dura: f64,
        agora: f64,
    ) {
        if self.vidro.is_none() {
            self.vidro = Vidro::novo(self.nome, None);
        }
        let Some(vidro) = &mut self.vidro else {
            return;
        };
        vidro.mudar_escala(escala);
        if self.vestido != Some(estilo) {
            vidro.embacar(estilo.vidro, estilo.borda);
            self.vestido = Some(estilo);
        }
        (self.movimento, self.curva) = (estilo.movimento, estilo.curva);
        if !self.abrindo {
            self.andou_em = agora;
        }
        (self.abrindo, self.saida) = (true, saida);
        (self.dura, self.ate) = (dura, agora + dura);
        self.mudar_alvo(alvo);
        self.refazer();
    }

    /// Muda de lugar ou de tamanho sem sair de cena.
    pub fn mudar_alvo(&mut self, alvo: Area) {
        if self.alvo != alvo {
            self.alvo = alvo;
            self.refazer();
        }
    }

    pub fn fechar(&mut self, agora: f64) {
        if self.abrindo {
            (self.abrindo, self.andou_em) = (false, agora);
        }
    }

    /// O desenho mudou.
    pub fn refazer(&mut self) {
        self.quadro_em = 0.0;
    }

    /// Continua à vista por mais um tempo inteiro.
    pub fn segurar(&mut self, agora: f64) {
        self.ate = self.ate.max(agora + self.dura);
    }

    pub fn receber(&mut self, recado: Recado, agora: f64) {
        match recado {
            Recado::Repor => {
                if let Some(v) = &self.vidro {
                    v.repor();
                }
            }
            recado => {
                if matches!(recado, Recado::Saiu) {
                    self.segurar(agora);
                }
                if let Some(v) = &mut self.vidro {
                    v.receber(recado);
                }
            }
        }
    }

    /// Anda e desenha o que for preciso. Devolve quando quer ser chamado de novo.
    pub fn passo(
        &mut self,
        ctx: &Context,
        pincel: &mut Pincel,
        agora: f64,
        mut desenhar: impl FnMut(&mut Ui),
    ) -> f64 {
        if !self.a_vista() {
            return NUNCA;
        }
        let Some(vidro) = &mut self.vidro else {
            return NUNCA;
        };
        if self.abrindo && agora >= self.ate {
            match vidro.com_mouse() {
                true => self.ate = agora + OLHA,
                false => (self.abrindo, self.andou_em) = (false, agora),
            }
        }
        // Um quadro que demorou não faz o movimento pular.
        let passou = (agora - self.andou_em).clamp(0.0, 0.05) as f32;
        self.andou_em = agora;
        let anda = match self.movimento {
            m if m > 0.0 => passou / m,
            _ => 1.0,
        };
        self.quanto = match self.abrindo {
            true => (self.quanto + anda).min(1.0),
            false => (self.quanto - anda).max(0.0),
        };
        if !self.abrindo && self.quanto == 0.0 {
            vidro.opacidade(0.0);
            vidro.esconder();
            self.quadro_em = NUNCA;
            return NUNCA;
        }
        let entrou = self.curva.chegando(self.quanto);
        let falta = (ANDA * vidro.escala() * (1.0 - entrou)).round() as i32;
        let (dx, dy) = (self.saida.0 * falta, self.saida.1 * falta);
        let [x0, y0, x1, y1] = self.alvo;
        vidro.por([x0 + dx, y0 + dy, x1 + dx, y1 + dy]);
        if agora >= self.quadro_em || vidro.tem_eventos() {
            let espera = vidro.quadro(ctx, pincel, agora, &mut desenhar);
            self.quadro_em = agora + espera.as_secs_f64();
        }
        // Só aparece já desenhado.
        vidro.opacidade(entrou);
        match self.abrindo && self.quanto == 1.0 {
            true => self.quadro_em.min(self.ate),
            false => agora,
        }
    }
}
