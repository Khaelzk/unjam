//! O aviso da música que acabou de entrar.
use super::flutuante::{Flutuante, MARGEM, encaixar};
use super::musica::capa_ou_nota;
use super::pecas::{APAGADO, quadrado};
use super::{Cena, Meio, icones};
use crate::janela::tema::{self, cores, escrever, painel_medio};
use crate::preferencias::paineis::Lugar;
use eframe::egui::{Align2, Context, Rect, Ui, Vec2, pos2, vec2};

const ALTURA: f32 = 50.0;
const LADO: f32 = 38.0;
const BORDA: f32 = 12.0;
const MAIOR: f32 = 400.0;
const A_SEGUIR: &str = "A seguir:";

/// Quanto o texto ocupa, fora de um desenho.
pub fn medir(ctx: &Context, texto: &str, fonte: eframe::egui::FontId) -> f32 {
    let cor = cores().texto;
    ctx.fonts_mut(|f| f.layout_no_wrap(texto.to_owned(), fonte, cor))
        .size()
        .x
}

pub fn tamanho(ctx: &Context, cena: &Cena) -> Vec2 {
    let textos = cena.faixa().map_or(["", ""], |f| [&f.nome, &f.artistas]);
    let fonte = || painel_medio(14.0);
    let texto = textos.map(|t| medir(ctx, t, fonte()));
    let aviso = medir(ctx, A_SEGUIR, painel_medio(12.0));
    let em_volta = 2.0 * BORDA + 16.0 + aviso + 12.0 + LADO + 6.0;
    let largura = texto[0].max(texto[1]) + em_volta + 8.0;
    vec2(largura.min(MAIOR).ceil(), ALTURA)
}

pub fn desenhar(ui: &Ui, cena: &Cena) {
    let (p, onde) = (ui.painter(), ui.max_rect());
    let (y, cor) = (onde.center().y, cores().texto);
    let nota = quadrado(pos2(onde.left() + BORDA + 7.0, y), 14.0);
    tema::desenhar(p, nota, icones::NOTA_SO, cor);
    let ancora = Align2::LEFT_CENTER;
    let aviso = pos2(nota.right() + 2.0, y);
    let aviso = escrever(p, aviso, ancora, A_SEGUIR, painel_medio(12.0), cor, 100.0);
    let capa = pos2(aviso.right() + 12.0 + LADO / 2.0, y);
    let capa = quadrado(capa, LADO);
    capa_ou_nota(p, cena, capa, 6.0, 30.0);
    let Some(faixa) = cena.faixa() else { return };
    let texto = Rect::from_min_max(
        pos2(capa.right() + 6.0, y - 19.0),
        pos2(onde.right() - BORDA, y + 19.0),
    );
    let apagado = cor.gamma_multiply(APAGADO);
    for (nome, cor, desce) in [(&faixa.nome, cor, 9.5), (&faixa.artistas, apagado, 28.5)] {
        let onde = pos2(texto.left(), texto.top() + desce);
        let fonte = painel_medio(14.0);
        escrever(p, onde, ancora, nome, fonte, cor, texto.width());
    }
}

pub struct ASeguir(Flutuante);

impl ASeguir {
    pub fn novo() -> ASeguir {
        ASeguir(Flutuante::novo("Unjam: a seguir"))
    }

    pub fn janela(&mut self) -> &mut Flutuante {
        &mut self.0
    }

    pub fn mostrar(&mut self, meio: &mut Meio) {
        let o = &meio.escolhas;
        let (estilo, tela, dura) = (meio.estilo(o.seguir.vidro), meio.tela(), o.seguir.duracao);
        // Embaixo de quem está no alto e em cima de quem está embaixo, como o painel da música.
        let lugar = o.musica.lugar;
        let tamanho = tamanho(&meio.ctx, &meio.cena());
        let embaixo = match lugar {
            Lugar::BaixoCentro => meio.acima_do_aviso_do_windows(),
            _ => MARGEM,
        };
        let alvo = encaixar(&tela, lugar, tamanho, embaixo);
        let dura = f64::from(dura) / 1000.0;
        self.0
            .mostrar(estilo, tela.escala, alvo, lugar.no_alto(), dura, meio.agora);
    }

    pub fn passo(&mut self, meio: &mut Meio) -> f64 {
        let solido = !meio.escolhas.seguir.vidro;
        let p = meio.partes();
        self.0.passo(p.ctx, p.pincel, p.agora, |ui| {
            super::fundo(ui, solido);
            desenhar(ui, &p.cena);
        })
    }
}
