//! O log ao vivo, para caçar os defeitos do Spotify.
use super::Tela;
use super::tema::{self, BotaoIcone, Icone};
use crate::registro::Tipo;
use eframe::egui::{Align2, FontId, Id, Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2, vec2};

const LINHA: f32 = 19.0;

impl Tela {
    pub(super) fn diario(&mut self, ui: &mut Ui, painel: Rect) {
        let p = ui.painter_at(painel);
        p.rect_filled(painel, 0.0, tema::cores().vidro);
        let titulo = painel.min + vec2(18.0, 26.0);
        let ancora = Align2::LEFT_CENTER;
        let fonte = tema::titulo(15.5);
        tema::escrever(
            &p,
            titulo,
            ancora,
            "Log ao vivo",
            fonte,
            tema::cores().texto,
            200.0,
        );
        let fechar =
            Rect::from_center_size(painel.right_top() + vec2(-26.0, 26.0), Vec2::splat(32.0));
        let botao = BotaoIcone::novo(Icone::Fechar, "Fechar log");
        if botao
            .mostrar(ui, fechar, Id::unique("fechar-log"))
            .clicked()
        {
            self.diario_aberto = false;
        }
        let linhas = self.nucleo.registro.depois_de(0);
        let ancora = Align2::RIGHT_CENTER;
        let onde = fechar.left_center() - vec2(8.0, 0.0);
        let copiar = tema::botao(ui, onde, ancora, Id::unique("copiar-log"), "Copiar", false);
        if copiar.clicked() {
            let texto: Vec<String> = linhas
                .iter()
                .map(|l| format!("{} {:?} {}", l.hora, l.tipo, l.texto))
                .collect();
            ui.ctx().copy_text(texto.join("\n"));
            self.avisar("Log copiado");
        }
        let onde = copiar.rect.left_center() - vec2(8.0, 0.0);
        let bug = Id::unique("marcar-bug");
        if tema::botao(ui, onde, ancora, bug, "Marcar bug", true).clicked() {
            self.nucleo.marcar_bug();
        }

        let lista = Rect::from_min_max(
            pos2(painel.left() + 18.0, painel.top() + 50.0),
            painel.max - vec2(14.0, 10.0),
        );
        let escopo = UiBuilder::new().max_rect(lista).id_salt("log");
        ui.scope_builder(escopo, |ui| {
            let rolagem = ScrollArea::vertical()
                .auto_shrink(false)
                .stick_to_bottom(true);
            rolagem.show_rows(ui, LINHA, linhas.len(), |ui, visiveis| {
                for l in &linhas[visiveis] {
                    let (_, linha) = ui.allocate_space(vec2(ui.available_width(), LINHA));
                    let cor = match l.tipo {
                        Tipo::Comando | Tipo::Musica => tema::cores().texto,
                        Tipo::Fila | Tipo::Pedido => tema::cores().secundario,
                        Tipo::Alerta => tema::SUMIU,
                        Tipo::Erro => tema::ERRO,
                        Tipo::Bug => tema::ESCURO,
                    };
                    if l.tipo == Tipo::Bug {
                        ui.painter().rect_filled(linha, 6.0, tema::ERRO);
                    }
                    let p = ui.painter();
                    let fonte = FontId::monospace(12.0);
                    let ancora = Align2::LEFT_CENTER;
                    let hora = linha.left_center();
                    tema::escrever(p, hora, ancora, &l.hora, fonte.clone(), cor, 92.0);
                    let texto = hora + vec2(102.0, 0.0);
                    let largura = linha.right() - texto.x;
                    tema::escrever(p, texto, ancora, &l.texto, fonte, cor, largura);
                }
            });
        });
    }
}
