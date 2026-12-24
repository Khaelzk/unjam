//! A página inicial: a saudação, os atalhos grandes e as prateleiras.
use super::Tela;
use super::acervo::{Fonte, Gesto, Itens};
use super::lateral::CURTIDAS;
use super::movimento::suave;
use super::tema::{self, BotaoIcone, Icone};
use crate::spotify::{Cartao, Faixa, Playlist};
use chrono::Timelike;
use eframe::egui::{
    Align2, CursorIcon, Id, Pos2, Rect, Role, Sense, Ui, Vec2, WidgetInfo, pos2, vec2,
};

pub const MARGEM: f32 = 24.0;
const ATALHO: f32 = 60.0;
/// A folga em volta da capa de um atalho.
const FOLGA_ATALHO: f32 = 7.0;
const VAO: f32 = 8.0;
/// Largura a partir da qual cabe mais um cartão na prateleira.
const CARTAO: f32 = 145.0;

/// O que uma prateleira mostra num cartão.
enum Peca {
    Faixa(Faixa),
    Cartao(Cartao),
}

impl Tela {
    /// Desenha a página inteira e devolve onde ela termina.
    pub(super) fn mural(
        &mut self,
        ui: &mut Ui,
        origem: Pos2,
        largura: f32,
    ) -> (f32, Option<Gesto>) {
        let dentro = Rect::from_min_size(
            origem + vec2(MARGEM, 0.0),
            vec2(largura - 2.0 * MARGEM, 0.0),
        );
        let hora = chrono::Local::now().hour();
        let onde = dentro.min + vec2(0.0, 30.0);
        let (fonte, ancora) = (tema::titulo(30.0), Align2::LEFT_CENTER);
        let p = ui.painter();
        tema::escrever(
            p,
            onde,
            ancora,
            saudacao(hora),
            fonte,
            tema::cores().texto,
            400.0,
        );
        let mut y = self.atalhos_grandes(ui, dentro.translate(vec2(0.0, 64.0)));

        let mut gesto = None;
        for qual in 0..self.vista().abas.len() {
            let onde = pos2(dentro.left(), y + 34.0);
            let (fim, novo) = self.prateleira(ui, onde, dentro.width(), qual);
            y = fim.unwrap_or(y);
            gesto = novo.or(gesto);
        }
        let falhas = self.vista().abas.iter().filter_map(|a| a.erro.clone());
        let falhas: Vec<String> = falhas.collect();
        // Uma prateleira a menos não atrapalha; todas, é porque algo deu errado.
        if falhas.len() == self.vista().abas.len() {
            let onde = pos2(dentro.left(), y + 30.0);
            let (fonte, cor) = (tema::normal(13.0), tema::SUMIU);
            let largura = dentro.width();
            let texto = tema::paragrafo(ui.painter(), onde, &falhas[0], fonte, cor, largura, 3);
            let abaixo = texto.left_bottom() + vec2(0.0, 10.0);
            let id = Id::unique("repetir-inicio");
            let r = tema::botao(ui, abaixo, Align2::LEFT_TOP, id, "Tentar de novo", false);
            if r.clicked() {
                self.carregar();
            }
            y = r.rect.bottom();
        }
        (y + 32.0, gesto)
    }

    /// Curtidas e as primeiras playlists, para abrir ou tocar com um clique.
    fn atalhos_grandes(&mut self, ui: &mut Ui, onde: Rect) -> f32 {
        let colunas = if onde.width() >= 800.0 { 3 } else { 2 };
        let quantas = if colunas == 3 { 8 } else { 7 };
        let largura = (onde.width() - VAO * (colunas - 1) as f32) / colunas as f32;
        let minhas: Vec<Playlist> = self.playlists.iter().take(quantas).cloned().collect();
        let todas = std::iter::once(None).chain(minhas.into_iter().map(Some));
        let mut fim = onde.top();
        for (i, playlist) in todas.enumerate() {
            let canto = onde.min
                + vec2(
                    (i % colunas) as f32 * (largura + VAO),
                    (i / colunas) as f32 * (ATALHO + VAO),
                );
            let espaco = Rect::from_min_size(canto, vec2(largura, ATALHO));
            fim = espaco.bottom();
            if ui.is_rect_visible(espaco) {
                self.atalho_grande(ui, espaco, playlist.as_ref());
            }
        }
        fim
    }

    /// `playlist` vazia é o atalho das curtidas.
    fn atalho_grande(&mut self, ui: &Ui, espaco: Rect, playlist: Option<&Playlist>) {
        let nome = playlist.map_or(CURTIDAS, |p| p.nome.as_str());
        let id = Id::unique(("atalho-grande", playlist.map(|p| &p.id)));
        let r = ui.interact(espaco, id, Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Abrir {nome}")));
        let em_cima = r.contains_pointer() || r.has_focus();
        let realce = ui
            .ctx()
            .animate_bool_with_time(id.with("em cima"), em_cima, 0.16);
        let p = ui.painter();
        let fundo = tema::cores()
            .campo
            .lerp_to_gamma(tema::cores().botao_realce, realce);
        p.rect_filled(espaco, tema::RAIO_CAIXA, fundo);
        let lado = ATALHO - 2.0 * FOLGA_ATALHO;
        let capa = Rect::from_min_size(espaco.min + Vec2::splat(FOLGA_ATALHO), Vec2::splat(lado));
        let raio = tema::raio_capa(lado);
        match playlist {
            Some(x) if x.capa.is_none() => {
                tema::capa_sem_foto(p, capa, raio, tema::cor_do_nome(&x.nome));
            }
            Some(x) => {
                let zoom = 1.0 + 0.06 * realce;
                self.capas
                    .desenhar(p, capa, raio, x.capa.as_deref(), &x.nome, zoom);
            }
            None => self.capa_curtidas(p, capa, raio),
        }
        let direita = pos2(espaco.right() - 28.0, espaco.center().y);
        let toca_daqui = self.toca_de(nome);
        let tocando = self.visao.tocando.as_ref().is_some_and(|t| t.tocando);
        let marca = if em_cima || toca_daqui { 54.0 } else { 12.0 };
        let texto = capa.right_center() + vec2(12.0, 0.0);
        let sobra = espaco.right() - texto.x - marca;
        let cor = match toca_daqui {
            true => tema::cores().destaque,
            false => tema::cores().texto,
        };
        let (fonte, ancora) = (tema::forte(14.0), Align2::LEFT_CENTER);
        tema::escrever(p, texto, ancora, nome, fonte, cor, sobra);
        if em_cima {
            let botao = Rect::from_center_size(direita, Vec2::splat(38.0));
            let (icone, rotulo) = match (toca_daqui && tocando, toca_daqui) {
                (true, _) => (Icone::Pausar, "Pausar a lista"),
                (_, true) => (Icone::Tocar, "Continuar a lista"),
                _ => (Icone::Tocar, "Tocar agora"),
            };
            let mut tocar = BotaoIcone::novo(icone, rotulo);
            (tocar.fundo, tocar.cor) = (Some(tema::cores().destaque), tema::ESCURO);
            if tocar.mostrar(ui, botao, id.with("tocar")).clicked() {
                match playlist {
                    _ if toca_daqui => self.tocar_ou_pausar(),
                    Some(x) => {
                        let uri = format!("spotify:playlist:{}", x.id);
                        self.tocar_contexto(x.nome.clone(), uri);
                    }
                    None => self.tocar_curtidas(),
                }
            }
        } else if toca_daqui {
            self.barrinhas(p, direita, tocando);
        }
        tema::foco(p, &r, tema::RAIO_CAIXA);
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            match playlist {
                Some(x) => self.abrir_playlist(x, Some(capa)),
                None => self.abrir_atalho(Icone::Curtidas),
            }
        }
    }

    /// Uma fileira de cartões. Sem nada para mostrar, não ocupa lugar.
    fn prateleira(
        &mut self,
        ui: &mut Ui,
        onde: Pos2,
        largura: f32,
        qual: usize,
    ) -> (Option<f32>, Option<Gesto>) {
        // Os cartões têm folga em volta da capa; assim ela alinha com o título.
        const FOLGA: f32 = 10.0;
        let aba = &self.vista().abas[qual];
        let quantos = aba.itens.as_ref().map(Itens::quantos);
        if aba.erro.is_some() || quantos == Some(0) {
            return (None, None);
        }
        let largura_toda = largura + 2.0 * FOLGA;
        let cabem = ((largura_toda + VAO) / (CARTAO + VAO)).floor().max(2.0) as usize;
        let lado = (largura_toda - VAO * (cabem - 1) as f32) / cabem as f32;
        let altura = lado + 46.0;
        let topo = onde.y + 34.0;
        let fim = topo + altura;
        let tudo = Rect::from_min_max(onde, pos2(onde.x + largura, fim));
        if !ui.is_rect_visible(tudo) {
            return (Some(fim), None);
        }

        let (nome, entrou) = (aba.nome, aba.chegou_em.max(self.vista().abriu_em));
        let atalho = match aba.fonte {
            Fonte::Recentes => Icone::Recentes,
            Fonte::MaisOuvidas => Icone::MaisOuvidas,
            Fonte::Artistas => Icone::Artistas,
            _ => Icone::Discos,
        };
        let pecas: Vec<Peca> = match &aba.itens {
            Some(Itens::Faixas(f)) => f.iter().take(cabem).cloned().map(Peca::Faixa).collect(),
            Some(Itens::Cartoes(c)) => c.iter().take(cabem).cloned().map(Peca::Cartao).collect(),
            None => Vec::new(),
        };
        let meio = onde + vec2(0.0, 12.0);
        let (fonte, ancora) = (tema::titulo(19.0), Align2::LEFT_CENTER);
        let sobra = largura - 120.0;
        tema::escrever(
            ui.painter(),
            meio,
            ancora,
            nome,
            fonte,
            tema::cores().texto,
            sobra,
        );
        if quantos.is_some_and(|q| q > cabem) {
            let direita = pos2(onde.x + largura, meio.y);
            let id = Id::unique(("mostrar-tudo", nome));
            let ancora = Align2::RIGHT_CENTER;
            let r = tema::texto_botao(ui, direita, ancora, id, "Mostrar tudo");
            if r.clicked() {
                self.abrir_atalho(atalho);
            }
        }

        let espaco = |i: usize| {
            let x = onde.x - FOLGA + i as f32 * (lado + VAO);
            Rect::from_min_size(pos2(x, topo), vec2(lado, altura))
        };
        if quantos.is_none() {
            // Enquanto não chega, o lugar das capas.
            for i in 0..cabem {
                let capa = espaco(i).shrink(FOLGA).with_max_y(topo + lado - FOLGA);
                ui.painter()
                    .rect_filled(capa, tema::RAIO_CAIXA, tema::cores().campo);
            }
        }
        let mut gesto = None;
        for (i, peca) in pecas.iter().enumerate() {
            let surge = suave(self.relogio.passo(entrou + i as f64 * 0.03, 0.32));
            match peca {
                Peca::Cartao(c) => self.cartao(ui, espaco(i), c, surge),
                Peca::Faixa(f) => {
                    let novo = self.cartao_faixa(ui, espaco(i), qual, i, f, surge);
                    gesto = novo.or(gesto);
                }
            }
        }
        (Some(fim), gesto)
    }
}

fn saudacao(hora: u32) -> &'static str {
    match hora {
        5..12 => "Bom dia",
        12..18 => "Boa tarde",
        _ => "Boa noite",
    }
}
