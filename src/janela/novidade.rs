//! O botão que procura uma versão nova do Unjam, baixa e reabre o app já trocado.
use super::Tela;
use super::tema::{self, BotaoIcone, Icone};
use crate::atualizar::{self, Nova, PAGINA, VERSAO};
use eframe::egui::{
    Align2, Color32, Id, OpenUrl, Popup, PopupCloseBehavior, Rect, RectAlign, Ui, ViewportCommand,
    pos2, vec2,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

const LARGURA: f32 = 280.0;
const FOLGA: f32 = 10.0;
const LINHAS_DAS_NOTAS: usize = 8;

#[derive(Default)]
pub enum Atualizacao {
    #[default]
    Nada,
    Procurando,
    EmDia,
    Tem(Nova),
    /// Quanto já foi baixado, de 0 a 100.
    Baixando(Arc<AtomicU8>),
    /// A nova já está no lugar: falta reabrir.
    Pronta,
    Falhou(String),
}

impl Tela {
    pub(super) fn botao_atualizar(&mut self, ui: &Ui, onde: Rect) {
        let menu = Id::unique("menu-da-atualizacao");
        let tem = matches!(
            self.atualizacao,
            Atualizacao::Tem(_) | Atualizacao::Baixando(_) | Atualizacao::Pronta
        );
        let nome = match tem {
            true => "Tem versão nova",
            false => "Procurar atualização",
        };
        let mut botao = BotaoIcone::novo(Icone::Baixar, nome);
        if tem || Popup::is_id_open(ui.ctx(), menu) {
            botao.cor = tema::cores().destaque;
        }
        let r = botao.mostrar(ui, onde, Id::unique("abrir-atualizacao"));
        if tem {
            let ponto = onde.center() + vec2(9.0, -9.0);
            ui.painter()
                .circle_filled(ponto, 4.0, tema::cores().destaque);
        }
        let parado = matches!(
            self.atualizacao,
            Atualizacao::Nada | Atualizacao::EmDia | Atualizacao::Falhou(_)
        );
        if r.clicked() && parado {
            self.procurar_atualizacao(true);
        }
        Popup::menu(&r)
            .id(menu)
            .align(RectAlign::BOTTOM_END)
            .gap(8.0)
            .width(LARGURA)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.mostrar_atualizacao(ui));
    }

    /// `pediram` é quando a pessoa clicou; ao abrir o app, só conta se houver novidade.
    pub(super) fn procurar_atualizacao(&mut self, pediram: bool) {
        if pediram {
            self.atualizacao = Atualizacao::Procurando;
        }
        self.pedir(atualizar::procurar(), move |t, achou| match achou {
            Ok(Some(nova)) => {
                if !pediram {
                    t.avisar(format!(
                        "tem uma versão nova do Unjam ({}): clique na seta, lá em cima",
                        nova.versao
                    ));
                }
                t.atualizacao = Atualizacao::Tem(nova);
            }
            Ok(None) if pediram => t.atualizacao = Atualizacao::EmDia,
            Err(e) if pediram => t.atualizacao = Atualizacao::Falhou(e.to_string()),
            _ => {}
        });
    }

    fn baixar_atualizacao(&mut self, nova: Nova) {
        let parte = Arc::new(AtomicU8::new(0));
        self.atualizacao = Atualizacao::Baixando(parte.clone());
        let trabalho = async move {
            let andou = |p| parte.store(p, Ordering::Relaxed);
            atualizar::instalar(&nova, andou).await
        };
        self.pedir(trabalho, |t, resposta| {
            t.atualizacao = match resposta {
                Ok(()) => Atualizacao::Pronta,
                Err(e) => Atualizacao::Falhou(e.to_string()),
            };
        });
    }

    fn mostrar_atualizacao(&mut self, ui: &mut Ui) {
        let dentro = Rect::from_min_size(
            ui.cursor().min + vec2(FOLGA, FOLGA),
            vec2(LARGURA - 2.0 * FOLGA, 0.0),
        );
        let cores = tema::cores();
        let mut y = dentro.top();
        let mut dizer = |ui: &Ui, texto: &str, titulo: bool, cor: Color32| {
            let fonte = match titulo {
                true => tema::forte(15.0),
                false => tema::normal(13.0),
            };
            let onde = pos2(dentro.left(), y);
            let largura = dentro.width();
            let linhas = LINHAS_DAS_NOTAS;
            y = tema::paragrafo(ui.painter(), onde, texto, fonte, cor, largura, linhas).bottom();
            y += 8.0;
            y
        };
        let mut baixar = None;
        let fim = match &self.atualizacao {
            Atualizacao::Nada | Atualizacao::Procurando => {
                dizer(ui, "Procurando…", true, cores.texto)
            }
            Atualizacao::EmDia => {
                dizer(ui, "Você já tem a versão mais nova", true, cores.texto);
                dizer(ui, &format!("Unjam {VERSAO}"), false, cores.secundario)
            }
            Atualizacao::Tem(nova) => {
                let titulo = format!("Saiu o Unjam {}", nova.versao);
                dizer(ui, &titulo, true, cores.texto);
                if !nova.notas.is_empty() {
                    dizer(ui, &nova.notas, false, cores.texto);
                }
                let atual = format!("A sua é a {VERSAO}.");
                let y = dizer(ui, &atual, false, cores.secundario) + 4.0;
                let (onde, topo) = (pos2(dentro.left(), y), Align2::LEFT_TOP);
                let id = Id::unique("atualizar-agora");
                let r = tema::botao(ui, onde, topo, id, "Atualizar agora", true);
                if r.clicked() {
                    baixar = Some(nova.clone());
                }
                r.rect.bottom()
            }
            Atualizacao::Baixando(parte) => {
                let parte = parte.load(Ordering::Relaxed);
                let y = dizer(ui, &format!("Baixando… {parte}%"), true, cores.texto) + 2.0;
                let trilho = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), 4.0));
                ui.painter().rect_filled(trilho, 2.0, cores.trilho);
                let cheio = trilho.width() * f32::from(parte) / 100.0;
                let cheio = trilho.with_max_x(trilho.left() + cheio);
                ui.painter().rect_filled(cheio, 2.0, cores.destaque);
                ui.ctx().request_repaint_after(Duration::from_millis(100));
                trilho.bottom()
            }
            Atualizacao::Pronta => {
                dizer(ui, "Versão nova pronta", true, cores.texto);
                let texto = "O Unjam fecha e abre de novo, já atualizado.";
                let y = dizer(ui, texto, false, cores.secundario) + 4.0;
                let (onde, topo) = (pos2(dentro.left(), y), Align2::LEFT_TOP);
                let id = Id::unique("reabrir");
                let r = tema::botao(ui, onde, topo, id, "Reabrir agora", true);
                if r.clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
                r.rect.bottom()
            }
            Atualizacao::Falhou(motivo) => {
                dizer(ui, "Não deu para atualizar", true, cores.texto);
                let y = dizer(ui, motivo, false, tema::SUMIU) + 4.0;
                let (onde, topo) = (pos2(dentro.left(), y), Align2::LEFT_TOP);
                let id = Id::unique("pagina-das-versoes");
                let r = tema::botao(ui, onde, topo, id, "Baixar pelo site", false);
                if r.clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(PAGINA));
                }
                r.rect.bottom()
            }
        };
        if let Some(nova) = baixar {
            self.baixar_atualizacao(nova);
        }
        let tudo = vec2(LARGURA, fim + FOLGA - ui.cursor().top());
        ui.allocate_space(tudo);
    }
}
