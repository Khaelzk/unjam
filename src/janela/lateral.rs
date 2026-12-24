//! A lateral: início, busca e a biblioteca da pessoa.
use super::tema::{self, BotaoIcone, Icone};
use super::{Tela, acervo, quantidade, simples};
use crate::erro::Erro;
use crate::spotify::{Cartao, Playlist, Spotify, Tipo};
use eframe::egui::{
    Align2, Button, Color32, CursorIcon, Frame, Id, Key, LayerId, Order, Painter, PointerButton,
    Rect, Role, ScrollArea, Sense, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, epaint::RectShape,
    pos2, style::ScrollAnimation, vec2,
};

const LINHA: f32 = 60.0;
const FOLGA: f32 = 12.0;
/// Quantos álbuns ou artistas a biblioteca mostra, no máximo.
const MAX_GUARDADOS: usize = 300;
/// Arrastando uma playlist a esta distância da ponta da lista, ela rola sozinha.
const BEIRA: f32 = 56.0;
/// Pontos por segundo, com o mouse bem na ponta.
const ROLAGEM: f32 = 900.0;
pub const CURTIDAS: &str = "Músicas curtidas";

/// Qual parte da biblioteca está à vista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Estante {
    #[default]
    Playlists,
    Albuns,
    Artistas,
}

impl Estante {
    const TODAS: [(Estante, &'static str); 3] = [
        (Estante::Playlists, "Playlists"),
        (Estante::Albuns, "Álbuns"),
        (Estante::Artistas, "Artistas"),
    ];

    async fn ler(self, sp: &Spotify) -> Result<Vec<Cartao>, Erro> {
        let mut todos = Vec::new();
        let mut inicio = Some(0);
        while let Some(desde) = inicio.filter(|_| todos.len() < MAX_GUARDADOS) {
            let pagina = match self {
                Estante::Artistas => sp.artistas_mais_ouvidos(desde).await?,
                _ => sp.albuns(desde).await?,
            };
            todos.extend(pagina.itens);
            inicio = pagina.proximo.filter(|p| *p > desde);
        }
        Ok(todos)
    }
}

/// Os álbuns ou os artistas da biblioteca, lidos na primeira vez que aparecem.
#[derive(Default)]
pub struct Guardados {
    itens: Vec<Cartao>,
    carregando: bool,
    leu: bool,
    erro: Option<String>,
}

/// Uma linha da biblioteca.
#[derive(Clone)]
enum Item {
    Curtidas,
    Playlist(Playlist),
    Cartao(Cartao),
}

impl Item {
    fn nome(&self) -> &str {
        match self {
            Item::Curtidas => CURTIDAS,
            Item::Playlist(p) => &p.nome,
            Item::Cartao(c) => &c.nome,
        }
    }

    fn detalhe(&self) -> String {
        let (tipo, resto) = match self {
            Item::Curtidas => ("Playlist", ""),
            Item::Playlist(p) => ("Playlist", p.dono.as_str()),
            Item::Cartao(c) => (c.tipo.nome(), c.detalhe.as_str()),
        };
        match resto.is_empty() {
            true => tipo.into(),
            false => format!("{tipo} • {resto}"),
        }
    }

    fn rotulo(&self) -> String {
        match self {
            Item::Curtidas => CURTIDAS.into(),
            Item::Playlist(p) => format!("{} · {} · {}", p.nome, quantidade(p.total), p.dono),
            Item::Cartao(_) => format!("{} · {}", self.nome(), self.detalhe()),
        }
    }

    fn chave(&self) -> Id {
        match self {
            Item::Curtidas => Id::unique("linha-curtidas"),
            Item::Playlist(p) => Id::unique(("playlist", &p.id)),
            Item::Cartao(c) => Id::unique(("guardado", c.tipo, &c.id)),
        }
    }
}

impl Tela {
    pub(super) fn lateral(&mut self, ui: &mut Ui, painel: Rect, estreita: bool) {
        let p = ui.painter_at(painel);
        p.rect_filled(painel, 0.0, tema::cores().vidro);
        let dentro = painel.shrink2(vec2(FOLGA, 14.0));

        let mut foto = Rect::from_min_size(dentro.min + vec2(10.0, 0.0), Vec2::splat(30.0));
        if estreita {
            foto = Rect::from_center_size(pos2(painel.center().x, foto.center().y), foto.size());
        }
        let tudo = Rect::from_min_max(Default::default(), pos2(1.0, 1.0));
        p.add(RectShape::filled(foto, 10.0, Color32::WHITE).with_texture(self.foto.id(), tudo));
        if !estreita {
            let nome = foto.right_center() + vec2(12.0, 0.0);
            let (fonte, ancora) = (tema::titulo(18.0), Align2::LEFT_CENTER);
            tema::escrever(&p, nome, ancora, "Unjam", fonte, tema::cores().texto, 160.0);
        }

        let mut y = foto.bottom() + 12.0;
        let no_inicio = self.vista().e_atalho(Icone::Casa);
        let buscando = self.vista().e_busca();
        let casa = match no_inicio {
            true => Icone::CasaCheia,
            false => Icone::Casa,
        };
        for (icone, nome, escolhida) in [
            (casa, "Início", no_inicio),
            (Icone::Busca, "Buscar", buscando),
        ] {
            let linha = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), 42.0));
            y += 42.0;
            if self.atalho(ui, linha, icone, nome, escolhida, estreita) {
                match icone {
                    Icone::Busca => {
                        self.lado_aberto = false;
                        ui.memory_mut(|m| m.request_focus(acervo::campo_busca()));
                    }
                    _ => self.abrir_atalho(Icone::Casa),
                }
            }
        }

        y += 8.0;
        let traco = (1.0, tema::cores().traco);
        p.hline(dentro.x_range(), y, traco);
        y += 8.0;
        if !estreita {
            let cabecalho = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), 36.0));
            y = self.cabecalho_biblioteca(ui, cabecalho) + 8.0;
            y = self.estantes(ui, pos2(dentro.left(), y)) + 10.0;
        }
        let lista = Rect::from_min_max(
            pos2(painel.left() + FOLGA / 2.0, y),
            painel.max - vec2(FOLGA / 2.0, 0.0),
        );
        self.biblioteca(ui, lista, estreita);
    }

    /// Uma das opções do alto. `true` quando clicada.
    fn atalho(
        &self,
        ui: &Ui,
        linha: Rect,
        icone: Icone,
        nome: &str,
        escolhida: bool,
        estreita: bool,
    ) -> bool {
        let r = ui.interact(linha, Id::unique(("atalho", nome)), Sense::click());
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, escolhida, nome));
        let em_cima = ui
            .ctx()
            .animate_bool_with_time(r.id.with("em cima"), r.hovered(), 0.14);
        let forca = if escolhida { 1.0 } else { em_cima };
        let cor = tema::cores()
            .secundario
            .lerp_to_gamma(tema::cores().texto, forca);
        let centro = match estreita {
            true => linha.center(),
            false => linha.left_center() + vec2(24.0, 0.0),
        };
        let p = ui.painter();
        let cores = tema::cores();
        let fundo = match escolhida {
            true => cores.escolhido,
            false => cores.realce.gamma_multiply(em_cima),
        };
        p.rect_filled(linha.shrink2(vec2(0.0, 1.0)), tema::RAIO_CAIXA, fundo);
        let desenho = Rect::from_center_size(centro, Vec2::splat(24.0));
        tema::icone(p, desenho, icone, cor);
        if !estreita {
            let onde = linha.left_center() + vec2(50.0, 0.0);
            let (fonte, ancora) = (tema::forte(14.5), Align2::LEFT_CENTER);
            tema::escrever(p, onde, ancora, nome, fonte, cor, 150.0);
        }
        tema::foco(p, &r, tema::RAIO_CAIXA);
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        let r = if estreita { r.on_hover_text(nome) } else { r };
        r.clicked()
    }

    /// Título, botões de criar e filtrar e o campo que um deles abriu. Devolve onde termina.
    fn cabecalho_biblioteca(&mut self, ui: &mut Ui, onde: Rect) -> f32 {
        let p = ui.painter().clone();
        let icone = onde.left_center() + vec2(24.0, 0.0);
        let icone = Rect::from_center_size(icone, Vec2::splat(24.0));
        tema::icone(&p, icone, Icone::Biblioteca, tema::cores().secundario);
        let titulo = onde.left_center() + vec2(50.0, 0.0);
        let (fonte, ancora) = (tema::forte(14.5), Align2::LEFT_CENTER);
        tema::escrever(
            &p,
            titulo,
            ancora,
            "Biblioteca",
            fonte,
            tema::cores().texto,
            100.0,
        );
        let botao = |n: f32| {
            let centro = onde.right_center() - vec2(14.0 + 32.0 * n, 0.0);
            Rect::from_center_size(centro, Vec2::splat(30.0))
        };
        let mut criar = BotaoIcone::novo(Icone::Mais, "Criar playlist");
        criar.lado = 19.0;
        if criar.mostrar(ui, botao(0.0), Id::unique("criar")).clicked() {
            self.filtro = None;
            self.estante = Estante::Playlists;
            self.playlist_nova = match self.playlist_nova {
                Some(_) => None,
                None => Some(String::new()),
            };
            self.focar_lateral = true;
        }
        let mut filtrar = BotaoIcone::novo(Icone::Busca, "Filtrar a biblioteca");
        filtrar.lado = 17.0;
        if filtrar
            .mostrar(ui, botao(1.0), Id::unique("filtrar"))
            .clicked()
        {
            self.playlist_nova = None;
            self.filtro = match self.filtro {
                Some(_) => None,
                None => Some(String::new()),
            };
            self.focar_lateral = true;
        }

        let criando = self.playlist_nova.is_some();
        let (texto, dica) = match (&mut self.playlist_nova, &mut self.filtro) {
            (Some(nome), _) => (nome, "Nome da playlist nova"),
            (_, Some(filtro)) => (filtro, "Filtrar a biblioteca"),
            _ => return onde.bottom(),
        };
        let campo = Rect::from_min_size(
            onde.left_bottom() + vec2(0.0, 4.0),
            vec2(onde.width(), 34.0),
        );
        ui.painter().rect_filled(campo, 17.0, tema::cores().botao);
        let dentro = campo.shrink2(vec2(14.0, 8.0));
        let r = ui
            .scope_builder(UiBuilder::new().max_rect(dentro), |ui| {
                TextEdit::singleline(texto)
                    .id(Id::unique("campo-lateral"))
                    .hint_text(dica)
                    .frame(Frame::NONE)
                    .desired_width(dentro.width())
                    .show(ui)
                    .response
            })
            .inner;
        // Depois de desenhar: o clique no botão tira o foco de tudo que vem depois dele.
        if std::mem::take(&mut self.focar_lateral) {
            r.request_focus();
        }
        let (enter, esc) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if r.lost_focus() && esc {
            (self.playlist_nova, self.filtro) = (None, None);
        } else if r.lost_focus() && enter && criando {
            self.criar_playlist();
        }
        campo.bottom()
    }

    /// Os botões que trocam a parte da biblioteca. Devolve onde terminam.
    fn estantes(&mut self, ui: &Ui, canto: eframe::egui::Pos2) -> f32 {
        let mut x = canto.x;
        for (estante, nome) in Estante::TODAS {
            let id = Id::unique(("estante", nome));
            let r = tema::ficha(ui, pos2(x, canto.y), id, nome, self.estante == estante);
            x = r.rect.right() + 6.0;
            if r.clicked() {
                self.estante = estante;
                self.playlist_nova = None;
                self.carregar_guardados();
            }
        }
        canto.y + tema::ALTURA_FICHA
    }

    fn criar_playlist(&mut self) {
        let nome = self.playlist_nova.take().unwrap_or_default();
        let nome = nome.trim().to_string();
        if nome.is_empty() {
            return;
        }
        let nucleo = self.nucleo.clone();
        let criar = async move { nucleo.spotify.criar_playlist(&nome).await };
        self.pedir(criar, |t, resposta| match resposta {
            Ok(nova) => {
                t.avisar(format!("Playlist “{}” criada", nova.nome));
                t.playlists.insert(0, nova.clone());
                t.abrir_playlist(&nova, None);
            }
            Err(e) => t.reclamar(e.to_string()),
        });
    }

    pub(super) fn carregar_playlists(&mut self) {
        if self.playlists_carregando {
            return;
        }
        (self.playlists_carregando, self.playlists_erro) = (true, None);
        let nucleo = self.nucleo.clone();
        let ler = async move { nucleo.spotify.playlists().await };
        self.pedir(ler, |t, resposta| {
            t.playlists_carregando = false;
            match resposta {
                Ok(lidas) => t.playlists = t.preferencias.ordenar(lidas, |p| &p.id),
                Err(e) => t.playlists_erro = Some(e.to_string()),
            }
        });
    }

    fn guardados(&mut self, estante: Estante) -> Option<&mut Guardados> {
        match estante {
            Estante::Playlists => None,
            Estante::Albuns => Some(&mut self.albuns),
            Estante::Artistas => Some(&mut self.artistas),
        }
    }

    fn carregar_guardados(&mut self) {
        let estante = self.estante;
        let Some(guardados) = self.guardados(estante) else {
            return;
        };
        if guardados.carregando || guardados.leu {
            return;
        }
        (guardados.carregando, guardados.erro) = (true, None);
        let nucleo = self.nucleo.clone();
        let ler = async move { estante.ler(&nucleo.spotify).await };
        self.pedir(ler, move |t, resposta| {
            let Some(guardados) = t.guardados(estante) else {
                return;
            };
            guardados.carregando = false;
            match resposta {
                Ok(itens) => (guardados.itens, guardados.leu) = (itens, true),
                Err(e) => guardados.erro = Some(e.to_string()),
            }
        });
    }

    fn itens_da_estante(&mut self) -> (Vec<Item>, bool, Option<String>) {
        let filtro = self.filtro.as_deref().map(|f| simples(f.trim()));
        let passa = |i: &Item| {
            let texto = || simples(&format!("{} {}", i.nome(), i.detalhe()));
            filtro.as_ref().is_none_or(|f| texto().contains(f))
        };
        match self.guardados(self.estante) {
            Some(g) => (
                g.itens
                    .iter()
                    .cloned()
                    .map(Item::Cartao)
                    .filter(passa)
                    .collect(),
                g.carregando,
                g.erro.clone(),
            ),
            None => {
                let playlists = self.playlists.iter().cloned().map(Item::Playlist);
                (
                    std::iter::once(Item::Curtidas)
                        .chain(playlists)
                        .filter(passa)
                        .collect(),
                    self.playlists_carregando,
                    self.playlists_erro.clone(),
                )
            }
        }
    }

    fn biblioteca(&mut self, ui: &mut Ui, onde: Rect, estreita: bool) {
        let (lista, carregando, erro) = self.itens_da_estante();
        let escopo = UiBuilder::new().max_rect(onde).id_salt("biblioteca");
        ui.scope_builder(escopo, |ui| {
            let rolagem = ScrollArea::vertical().auto_shrink(false);
            rolagem.show_viewport(ui, |ui, vista| {
                let origem = ui.max_rect().min;
                let largura = ui.max_rect().width();
                let fim = lista.len() as f32 * LINHA;
                ui.set_min_size(vec2(largura, fim + 12.0));
                let primeira = (vista.top() / LINHA).max(0.0) as usize;
                let ultima = (vista.bottom() / LINHA).ceil() as usize;
                for (i, item) in lista.iter().enumerate().take(ultima).skip(primeira) {
                    let y = i as f32 * LINHA;
                    let y = self.deslizes.altura(item.chave(), y, &mut self.relogio);
                    let linha = Rect::from_min_size(origem + vec2(0.0, y), vec2(largura, LINHA));
                    self.linha_biblioteca(ui, linha, item, estreita, onde);
                }
                self.soltar_ou_mover_playlist(ui, origem.y + LINHA, onde);
                let recado = match (&erro, carregando) {
                    (Some(erro), _) => erro.as_str(),
                    (_, true) => "Carregando…",
                    _ if lista.is_empty() => "Nada por aqui.",
                    _ => return,
                };
                if estreita {
                    return;
                }
                let canto = origem + vec2(14.0, fim + 8.0);
                let (fonte, cor) = (tema::normal(12.5), tema::cores().secundario);
                let sobra = largura - 28.0;
                let texto = tema::paragrafo(ui.painter(), canto, recado, fonte, cor, sobra, 5);
                if erro.is_some() {
                    let abaixo = texto.left_bottom() + vec2(0.0, 8.0);
                    let id = Id::unique("repetir-biblioteca");
                    let topo = Align2::LEFT_TOP;
                    if tema::botao(ui, abaixo, topo, id, "Tentar de novo", false).clicked() {
                        match self.estante {
                            Estante::Playlists => self.carregar_playlists(),
                            _ => self.carregar_guardados(),
                        }
                    }
                }
            });
        });
    }

    fn linha_biblioteca(&mut self, ui: &Ui, linha: Rect, item: &Item, estreita: bool, tela: Rect) {
        let escolhida = match item {
            Item::Curtidas => self.vista().e_atalho(Icone::Curtidas),
            Item::Playlist(p) => self.vista().e_playlist(&p.id),
            Item::Cartao(c) => self.vista().e_contexto(&c.uri()),
        };
        let playlist = match item {
            Item::Playlist(p) => Some(p),
            _ => None,
        };
        // Com a lista filtrada não dá para saber entre quais ela cairia.
        let arrasta = playlist.filter(|_| self.filtro.as_deref().is_none_or(str::is_empty));
        let sentido = match arrasta {
            Some(_) => Sense::click_and_drag(),
            None => Sense::click(),
        };
        let r = ui.interact(linha, item.chave(), sentido);
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, escolhida, item.rotulo()));
        if let Some(playlist) = arrasta {
            // Só depois de mexer de verdade, para um clique não levantar a linha.
            let origem = ui.input(|i| {
                let origem = i.pointer.press_origin();
                origem.filter(|_| i.pointer.is_decidedly_dragging())
            });
            if r.dragged_by(PointerButton::Primary)
                && self.levando_playlist.is_none()
                && let Some(onde) = origem
            {
                self.levando_playlist = Some((playlist.id.clone(), onde.y - linha.top()));
            }
            if let Some((levada, segurada)) = &self.levando_playlist
                && *levada == playlist.id
            {
                return self.playlist_levada(ui, linha, item, estreita, tela, *segurada);
            }
        }
        // O botão de subir fica em cima da linha, e o mouse nele ainda está nela.
        let com_mouse = self.levando_playlist.is_none() && (r.contains_pointer() || r.has_focus());
        let em_cima = ui
            .ctx()
            .animate_bool_with_time(r.id.with("em cima"), com_mouse, 0.14);
        let (p, cores) = (ui.painter(), tema::cores());
        if escolhida {
            p.rect_filled(linha, tema::RAIO_CAIXA, cores.escolhido);
        } else if em_cima > 0.0 {
            let fundo = cores.realce.gamma_multiply(em_cima);
            p.rect_filled(linha, tema::RAIO_CAIXA, fundo);
        }
        let toca_daqui = self.toca_de(item.nome());
        let sobe = playlist.filter(|x| {
            let primeira = self.playlists.first().is_some_and(|p| p.id == x.id);
            com_mouse && !estreita && !primeira
        });
        let marca = match item {
            _ if sobe.is_some() => 30.0,
            _ if toca_daqui => 26.0,
            Item::Curtidas => 26.0,
            _ => 0.0,
        };
        let zoom = 1.0 + 0.09 * em_cima;
        let capa = self.conteudo_biblioteca(p, linha, item, estreita, zoom, marca);
        let direita = linha.right_center() - vec2(18.0, 0.0);
        let icone = Rect::from_center_size(direita, Vec2::splat(17.0));
        tema::foco(p, &r, tema::RAIO_CAIXA);
        if let Some(playlist) = sobe {
            let rotulo = format!("Subir para o topo: {}", playlist.nome);
            let mut botao = BotaoIcone::novo(Icone::ParaOTopo, &rotulo);
            (botao.lado, botao.fundo) = (16.0, Some(cores.botao_realce));
            botao.cor = cores.texto;
            let espaco = Rect::from_center_size(direita - vec2(2.0, 0.0), Vec2::splat(30.0));
            if botao.mostrar(ui, espaco, r.id.with("subir")).clicked() {
                self.levar_playlist(&playlist.id, 0);
            }
        } else if toca_daqui && !estreita {
            tema::icone(p, icone, Icone::VolumeAlto, cores.destaque);
        } else if matches!(item, Item::Curtidas) && !estreita {
            tema::icone(p, icone, Icone::Alfinete, cores.secundario);
        }
        if let Some(playlist) = playlist {
            r.context_menu(|ui| self.menu_da_ordem(ui, &playlist.id));
        }
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        let r = match estreita {
            true => r.on_hover_text(item.rotulo()),
            false => r,
        };
        if r.clicked() {
            match item {
                Item::Curtidas => self.abrir_atalho(Icone::Curtidas),
                Item::Playlist(x) => self.abrir_playlist(x, Some(capa)),
                Item::Cartao(c) => self.abrir_cartao_de(c, Some(capa)),
            }
        }
    }

    /// A capa e os textos de uma linha. `marca` é o espaço guardado à direita.
    fn conteudo_biblioteca(
        &self,
        p: &Painter,
        linha: Rect,
        item: &Item,
        estreita: bool,
        zoom: f32,
        marca: f32,
    ) -> Rect {
        let centro = match estreita {
            true => linha.center(),
            false => linha.left_center() + vec2(32.0, 0.0),
        };
        let capa = Rect::from_center_size(centro, Vec2::splat(44.0));
        let raio = tema::raio_capa(44.0);
        match item {
            Item::Curtidas => self.capa_curtidas(p, capa, raio),
            Item::Playlist(x) if x.capa.is_none() => {
                tema::capa_sem_foto(p, capa, raio, tema::cor_do_nome(&x.nome));
            }
            Item::Playlist(x) => {
                self.capas
                    .desenhar(p, capa, raio, x.capa.as_deref(), &x.nome, zoom);
            }
            Item::Cartao(c) => {
                let raio = if c.tipo == Tipo::Artista { 22.0 } else { raio };
                self.capas
                    .desenhar(p, capa, raio, c.capa.as_deref(), &c.nome, zoom);
            }
        }
        if estreita {
            return capa;
        }
        let cores = tema::cores();
        let texto = capa.right_center() + vec2(12.0, 0.0);
        let largura = linha.right() - texto.x - 10.0 - marca;
        let cor = match self.toca_de(item.nome()) {
            true => cores.destaque,
            false => cores.texto,
        };
        let (nome, embaixo) = (texto - vec2(0.0, 9.0), texto + vec2(0.0, 10.0));
        let ancora = Align2::LEFT_CENTER;
        let fonte = tema::medio(14.0);
        tema::escrever(p, nome, ancora, item.nome(), fonte, cor, largura);
        let (fonte, cor) = (tema::normal(12.5), cores.secundario);
        tema::escrever(p, embaixo, ancora, &item.detalhe(), fonte, cor, largura);
        capa
    }

    /// A playlist que a pessoa está segurando acompanha o mouse, por cima das outras.
    fn playlist_levada(
        &self,
        ui: &Ui,
        linha: Rect,
        item: &Item,
        estreita: bool,
        tela: Rect,
        segurada: f32,
    ) {
        let Some(mouse) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        let ate = (tela.bottom() - LINHA).max(tela.top());
        let topo = (mouse.y - segurada).clamp(tela.top(), ate);
        let onde = Rect::from_min_size(pos2(linha.left(), topo), linha.size());
        let camada = LayerId::new(Order::Foreground, Id::unique("playlist-levada"));
        let p = ui.ctx().layer_painter(camada);
        p.rect_filled(onde, tema::RAIO_CAIXA, tema::cores().botao_realce);
        self.conteudo_biblioteca(&p, onde, item, estreita, 1.0, 0.0);
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }

    /// Enquanto uma playlist é arrastada, as outras abrem lugar. `topo` é onde a primeira fica.
    fn soltar_ou_mover_playlist(&mut self, ui: &Ui, topo: f32, tela: Rect) {
        let Some((id, _)) = self.levando_playlist.clone() else {
            return;
        };
        let mouse = ui.input(|i| {
            let mouse = i.pointer.interact_pos();
            mouse.filter(|_| i.pointer.primary_down())
        });
        let de = self.playlists.iter().position(|p| p.id == id);
        let (Some(mouse), Some(de)) = (mouse, de) else {
            self.levando_playlist = None;
            return self.guardar_ordem();
        };
        let para = ((mouse.y - topo) / LINHA).floor().max(0.0) as usize;
        self.mover_playlist(de, para);
        // Perto da ponta, a lista anda para mostrar o resto.
        let acima = (tela.top() + BEIRA - mouse.y).clamp(0.0, BEIRA);
        let abaixo = (mouse.y - tela.bottom() + BEIRA).clamp(0.0, BEIRA);
        let anda = (acima - abaixo) / BEIRA * ROLAGEM * ui.input(|i| i.stable_dt).min(0.05);
        if anda != 0.0 {
            ui.scroll_with_delta_animation(vec2(0.0, anda), ScrollAnimation::none());
        }
        self.relogio.mexendo = true;
    }

    fn mover_playlist(&mut self, de: usize, para: usize) {
        let para = para.min(self.playlists.len() - 1);
        if para != de {
            let levada = self.playlists.remove(de);
            self.playlists.insert(para, levada);
        }
    }

    /// Tira de onde está, põe no lugar `para` e guarda.
    fn levar_playlist(&mut self, id: &str, para: usize) {
        let Some(de) = self.playlists.iter().position(|p| p.id == id) else {
            return;
        };
        self.mover_playlist(de, para);
        self.guardar_ordem();
        if para == 0 {
            // Ela pode ter ido parar fora da vista.
            let nome = self.playlists[0].nome.clone();
            self.avisar(format!("“{nome}” agora é a primeira"));
        }
    }

    fn guardar_ordem(&mut self) {
        let ordem: Vec<String> = self.playlists.iter().map(|p| p.id.clone()).collect();
        if self.preferencias.ordem != ordem {
            self.preferencias.ordem = ordem;
            self.guardar_preferencias();
        }
    }

    fn menu_da_ordem(&mut self, ui: &mut Ui, id: &str) {
        tema::menu(ui, 200.0);
        let Some(lugar) = self.playlists.iter().position(|p| p.id == id) else {
            return;
        };
        let ultima = self.playlists.len() - 1;
        for (texto, para, serve) in [
            ("Subir para o topo", 0, lugar > 0),
            ("Subir uma", lugar.saturating_sub(1), lugar > 0),
            ("Descer uma", lugar + 1, lugar < ultima),
            ("Mandar para o fim", ultima, lugar < ultima),
        ] {
            if ui.add_enabled(serve, Button::new(texto)).clicked() {
                self.levar_playlist(id, para);
            }
        }
        if !self.preferencias.ordem.is_empty() && ui.button("Voltar à ordem do Spotify").clicked()
        {
            self.preferencias.ordem.clear();
            self.guardar_preferencias();
            self.carregar_playlists();
        }
    }

    /// Se a música atual vem da lista com este nome.
    pub(super) fn toca_de(&self, nome: &str) -> bool {
        let contexto = self.visao.contexto.as_deref();
        self.visao.tocando.is_some() && contexto.is_some_and(|c| em_portugues(c) == nome)
    }

    /// O coração no fundo colorido, como no Spotify.
    pub(super) fn capa_curtidas(&self, p: &Painter, onde: Rect, raio: f32) {
        let tudo = Rect::from_min_max(Default::default(), pos2(1.0, 1.0));
        let fundo = RectShape::filled(onde, raio, Color32::WHITE);
        p.add(fundo.with_texture(self.fundo_curtidas.id(), tudo));
        let desenho = Rect::from_center_size(onde.center(), onde.size() * 0.46);
        tema::icone(p, desenho, Icone::Curtidas, Color32::WHITE);
    }
}

/// O Spotify conta o nome das curtidas em inglês.
pub fn em_portugues(contexto: &str) -> &str {
    match contexto {
        "Liked Songs" | "Músicas Curtidas" => CURTIDAS,
        outro => outro,
    }
}
