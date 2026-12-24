//! O botão de tema: os temas prontos, os efeitos e a cor de destaque, pronta ou escolhida no
//! quadro.
use super::Tela;
use super::paletas::{self, DESTAQUES, PALETAS, Paleta};
use super::tema::{self, BotaoIcone, Cores, Icone};
use eframe::egui::{
    Align2, Color32, CursorIcon, Id, Mesh, Painter, Popup, PopupCloseBehavior, Pos2, Rect,
    RectAlign, Role, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, lerp,
    pos2, vec2,
};

const LARGURA: f32 = 288.0;
const FOLGA: f32 = 8.0;
const COLUNAS: usize = 3;
const TEMA: f32 = 46.0;
const VAO: f32 = 7.0;
const TITULO: f32 = 32.0;
const BOLINHA: f32 = 26.0;
const QUADRO: f32 = 116.0;
const FAIXA: f32 = 16.0;

impl Tela {
    pub(super) fn botao_tema(&mut self, ui: &Ui, onde: Rect) {
        let menu = Id::unique("menu-do-tema");
        let mut botao = BotaoIcone::novo(Icone::Tema, "Tema e cores");
        if Popup::is_id_open(ui.ctx(), menu) {
            botao.cor = tema::cores().destaque;
        }
        let r = botao.mostrar(ui, onde, Id::unique("abrir-tema"));
        Popup::menu(&r)
            .id(menu)
            .align(RectAlign::BOTTOM_END)
            .gap(8.0)
            .width(LARGURA)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                // Em janela baixa, o que não couber rola.
                let cabe = ui.ctx().content_rect().height() - 100.0;
                ScrollArea::vertical()
                    .max_height(cabe)
                    .min_scrolled_height(cabe)
                    .show(ui, |ui| self.escolher_tema(ui));
            });
    }

    fn escolher_tema(&mut self, ui: &mut Ui) {
        let fileiras = PALETAS.len().div_ceil(COLUNAS) as f32;
        let efeitos = TITULO + tema::ALTURA_FICHA + 4.0;
        let cores = TITULO + BOLINHA + 14.0 + QUADRO + 12.0;
        let altura = TITULO + fileiras * (TEMA + VAO) + efeitos + cores;
        let (_, tudo) = ui.allocate_space(vec2(LARGURA, altura + FAIXA + FOLGA));
        let dentro = tudo.shrink2(vec2(FOLGA, 0.0));

        let mut y = self.titulo_do_tema(ui, dentro, dentro.top(), "Tema");
        let largura = (dentro.width() - VAO * (COLUNAS - 1) as f32) / COLUNAS as f32;
        for (i, paleta) in PALETAS.iter().enumerate() {
            let canto = vec2(
                (i % COLUNAS) as f32 * (largura + VAO),
                (i / COLUNAS) as f32 * (TEMA + VAO),
            );
            let espaco = Rect::from_min_size(pos2(dentro.left(), y) + canto, vec2(largura, TEMA));
            self.amostra(ui, espaco, paleta);
        }
        y += fileiras * (TEMA + VAO);

        y = self.titulo_do_tema(ui, dentro, y, "Efeitos");
        let id = |nome| Id::unique(("efeito", nome));
        let (estrelas, vinil) = (self.preferencias.estrelas, self.preferencias.vinil);
        let canto = pos2(dentro.left(), y);
        let ceu = tema::ficha(ui, canto, id("estrelas"), "Céu estrelado", estrelas);
        let canto = ceu.rect.right_top() + vec2(6.0, 0.0);
        let disco = tema::ficha(ui, canto, id("vinil"), "Disco de vinil", vinil);
        if ceu.clicked() || disco.clicked() {
            self.preferencias.estrelas ^= ceu.clicked();
            self.preferencias.vinil ^= disco.clicked();
            self.mudou_o_tema();
            self.guardar_preferencias();
        }
        y += tema::ALTURA_FICHA + 4.0;

        y = self.titulo_do_tema(ui, dentro, y, "Cor de destaque");
        let passo = (dentro.width() - BOLINHA) / (DESTAQUES.len() - 1) as f32;
        for (i, (nome, cor)) in DESTAQUES.into_iter().enumerate() {
            let centro = pos2(
                dentro.left() + BOLINHA / 2.0 + i as f32 * passo,
                y + BOLINHA / 2.0,
            );
            self.bolinha(ui, centro, nome, cor);
        }
        y += BOLINHA + 14.0;

        let quadro = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), QUADRO));
        let faixa = Rect::from_min_size(
            quadro.left_bottom() + vec2(0.0, 12.0),
            vec2(dentro.width(), FAIXA),
        );
        self.escolher_cor(ui, quadro, faixa);
    }

    fn titulo_do_tema(&self, ui: &Ui, dentro: Rect, y: f32, texto: &str) -> f32 {
        let onde = pos2(dentro.left(), y + TITULO / 2.0);
        let (fonte, cor) = (tema::forte(13.5), tema::cores().texto);
        let ancora = Align2::LEFT_CENTER;
        tema::escrever(
            ui.painter(),
            onde,
            ancora,
            texto,
            fonte,
            cor,
            dentro.width(),
        );
        y + TITULO
    }

    /// Um tema pronto, pintado com as cores dele.
    fn amostra(&mut self, ui: &Ui, espaco: Rect, paleta: &'static Paleta) {
        let escolhido = paletas::chamada(&self.preferencias.tema).nome == paleta.nome;
        let id = Id::unique(("tema", paleta.nome));
        let r = ui.interact(espaco, id, Sense::click());
        r.widget_info(|| {
            let rotulo = format!("Tema {}", paleta.nome);
            WidgetInfo::selected(Role::Button, true, escolhido, rotulo)
        });
        // O que segue a cor da pessoa mostra a dela.
        let cor = self.preferencias.cor.filter(|_| paleta.tingida);
        let cores = Cores::novas(paleta, cor, false);
        let p = ui.painter();
        p.rect_filled(espaco, tema::RAIO_LINHA, cores.painel);
        let borda = match (escolhido, r.hovered()) {
            (true, _) => Stroke::new(2.0, tema::cores().destaque),
            (_, true) => Stroke::new(1.5, tema::cores().secundario),
            _ => Stroke::new(1.0, cores.botao_realce),
        };
        p.rect_stroke(espaco, tema::RAIO_LINHA, borda, StrokeKind::Inside);
        let canto = espaco.min + vec2(10.0, 13.0);
        p.circle_filled(canto + vec2(4.0, 0.0), 4.5, cores.destaque);
        let traco = Rect::from_min_size(canto + vec2(13.0, -2.0), vec2(26.0, 4.0));
        p.rect_filled(traco, 2.0, cores.trilho);
        let nome = espaco.left_bottom() + vec2(10.0, -14.0);
        let (fonte, ancora) = (tema::medio(12.0), Align2::LEFT_CENTER);
        let largura = espaco.width() - 16.0;
        tema::escrever(p, nome, ancora, paleta.nome, fonte, cores.texto, largura);
        tema::foco(p, &r, tema::RAIO_LINHA);
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.preferencias.tema = paleta.nome.into();
            // Cada tema traz o destaque dele; o que é da cor da pessoa fica com o que ela tinha.
            if !paleta.tingida {
                self.preferencias.cor = None;
            }
            self.mudou_o_tema();
            self.guardar_preferencias();
        }
    }

    /// A cor escolhida, antes de clarear para dar para ler.
    fn cor_escolhida(&self) -> Color32 {
        match self.preferencias.cor {
            Some([r, g, b]) => Color32::from_rgb(r, g, b),
            None => paletas::chamada(&self.preferencias.tema).destaque,
        }
    }

    fn mudar_cor(&mut self, cor: Color32) {
        self.preferencias.cor = Some([cor.r(), cor.g(), cor.b()]);
        self.mudou_o_tema();
    }

    fn mudou_o_tema(&mut self) {
        tema::pintar(&self.ctx, &self.preferencias);
        self.paineis.escolher(&self.preferencias);
        self.ctx.request_repaint();
    }

    fn bolinha(&mut self, ui: &Ui, centro: Pos2, nome: &str, cor: Color32) {
        let escolhida = self.cor_escolhida() == cor;
        let espaco = Rect::from_center_size(centro, Vec2::splat(BOLINHA));
        let r = ui.interact(espaco, Id::unique(("destaque", nome)), Sense::click());
        r.widget_info(|| {
            let rotulo = format!("Cor {}", nome.to_lowercase());
            WidgetInfo::selected(Role::Button, true, escolhida, rotulo)
        });
        let em_cima = ui
            .ctx()
            .animate_bool_with_time(r.id.with("em cima"), r.hovered(), 0.12);
        let p = ui.painter();
        p.circle_filled(centro, BOLINHA / 2.0 - 1.5 + 1.5 * em_cima, cor);
        if escolhida {
            let certo = Rect::from_center_size(centro, Vec2::splat(16.0));
            tema::icone(p, certo, Icone::Certo, tema::ESCURO);
        }
        tema::foco(p, &r, BOLINHA / 2.0);
        let r = r.on_hover_text(nome);
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.mudar_cor(cor);
            self.guardar_preferencias();
        }
    }

    /// O quadro, da cor viva ao cinza e do claro ao preto, e a faixa com todas as cores.
    fn escolher_cor(&mut self, ui: &Ui, quadro: Rect, faixa: Rect) {
        let atual = self.cor_escolhida();
        // Perto do preto e do cinza a cor não diz mais qual era o matiz: vale o que foi arrastado.
        if tema::de_hsv(self.matiz) != atual {
            self.matiz = tema::para_hsv(atual);
        }
        let (mut matiz, mut viveza, mut brilho) = self.matiz;

        let no_quadro = ui.interact(quadro, Id::unique("quadro-de-cor"), Sense::click_and_drag());
        no_quadro
            .widget_info(|| WidgetInfo::slider(true, f64::from(viveza), "Tom da cor de destaque"));
        let na_faixa = ui.interact(
            faixa.expand2(vec2(0.0, 4.0)),
            Id::unique("faixa-de-cor"),
            Sense::click_and_drag(),
        );
        na_faixa.widget_info(|| WidgetInfo::slider(true, f64::from(matiz), "Cor de destaque"));
        let parte = |v: f32, de: f32, tamanho: f32| ((v - de) / tamanho).clamp(0.0, 1.0);
        if let Some(mouse) = no_quadro.interact_pointer_pos() {
            viveza = parte(mouse.x, quadro.left(), quadro.width());
            brilho = 1.0 - parte(mouse.y, quadro.top(), quadro.height());
        }
        if let Some(mouse) = na_faixa.interact_pointer_pos() {
            matiz = parte(mouse.x, faixa.left(), faixa.width());
            // Partindo de um cinza ou do preto, mexer só na faixa não mudaria nada.
            if viveza < 0.05 || brilho < 0.05 {
                (viveza, brilho) = (0.7, 1.0);
            }
        }
        if self.matiz != (matiz, viveza, brilho) {
            self.matiz = (matiz, viveza, brilho);
            self.mudar_cor(tema::de_hsv(self.matiz));
        }
        let soltou = |r: &eframe::egui::Response| r.clicked() || r.drag_stopped();
        if soltou(&no_quadro) || soltou(&na_faixa) {
            self.guardar_preferencias();
        }

        let p = ui.painter();
        colorir(p, quadro, 12, 8, |x, y| tema::de_hsv((matiz, x, 1.0 - y)));
        colorir(p, faixa, 36, 1, |x, _| tema::de_hsv((x, 1.0, 1.0)));
        // O fundo do menu cobre as pontas, que ficam redondas.
        let fundo = ui.visuals().window_fill;
        for (onde, raio) in [(quadro, tema::RAIO_LINHA), (faixa, FAIXA / 2.0)] {
            let borda = Stroke::new(raio * 0.45, fundo);
            p.rect_stroke(onde, raio, borda, StrokeKind::Outside);
        }
        let pino = |centro: Pos2, raio: f32, cor: Color32| {
            p.circle_filled(centro, raio + 1.0, Color32::from_black_alpha(90));
            p.circle(centro, raio - 1.0, cor, Stroke::new(2.0, Color32::WHITE));
        };
        // Encolhido, para o pino não sair pelos cantos.
        let cabe = quadro.shrink(8.0);
        let no_quadro = pos2(
            lerp(quadro.x_range(), viveza).clamp(cabe.left(), cabe.right()),
            lerp(quadro.y_range(), 1.0 - brilho).clamp(cabe.top(), cabe.bottom()),
        );
        pino(no_quadro, 8.0, tema::de_hsv(self.matiz));
        let cabe = faixa.shrink(FAIXA / 2.0);
        let na_faixa = lerp(faixa.x_range(), matiz).clamp(cabe.left(), cabe.right());
        let cor = tema::de_hsv((matiz, 1.0, 1.0));
        pino(pos2(na_faixa, faixa.center().y), FAIXA / 2.0 + 1.0, cor);
    }
}

/// Preenche com uma cor que depende do lugar, de 0 a 1 em cada lado.
fn colorir(p: &Painter, onde: Rect, colunas: u32, linhas: u32, cor: impl Fn(f32, f32) -> Color32) {
    let mut malha = Mesh::default();
    for j in 0..=linhas {
        for i in 0..=colunas {
            let (x, y) = (i as f32 / colunas as f32, j as f32 / linhas as f32);
            let ponto = pos2(lerp(onde.x_range(), x), lerp(onde.y_range(), y));
            malha.colored_vertex(ponto, cor(x, y));
            if i < colunas && j < linhas {
                let a = j * (colunas + 1) + i;
                let abaixo = a + colunas + 1;
                malha.add_triangle(a, a + 1, abaixo);
                malha.add_triangle(a + 1, abaixo, abaixo + 1);
            }
        }
    }
    p.add(Shape::mesh(malha));
}
