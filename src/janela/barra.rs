//! A barra de baixo: o que está tocando e os controles.
use super::amigos::Lado;
use super::movimento::{Destino, ENCOSTA};
use super::tema::{self, BotaoIcone, Icone};
use super::{Tela, minutos};
use crate::nucleo::Fonte;
use crate::soloist::NOME;
use crate::spotify::Repetir;
use eframe::egui::{
    Align2, Color32, CursorIcon, Id, Key, Popup, Rect, RectAlign, Response, Role, Sense, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

/// Arrastando o volume, de quanto em quanto tempo mandar para o Spotify, em segundos.
const VOLUME_CADA: f64 = 0.3;
/// Depois de mandar o volume, quanto confiar no daqui antes de voltar a seguir o do Spotify.
const VOLUME_ASSENTA: f64 = 3.0;

/// O que a pessoa fez num trilho de arrastar.
enum Trilho {
    Nada,
    Arrastando(f32),
    Soltou(f32),
}

impl Tela {
    pub(super) fn barra(&mut self, ui: &mut Ui, onde: Rect, muito_estreita: bool) {
        let p = ui.painter();
        p.rect_filled(onde, tema::RAIO_PAINEL, tema::cores().vidro);
        let dentro = onde.shrink2(vec2(16.0, 0.0));
        let largura_meio = (dentro.width() * 0.42).min(620.0);
        let meio = Rect::from_center_size(dentro.center(), vec2(largura_meio, dentro.height()));
        self.tocando_agora(ui, dentro.with_max_x(meio.left() - 12.0));
        self.controles(ui, meio);
        let direita = dentro.with_min_x(meio.right() + 12.0);
        self.lado_direito(ui, direita, muito_estreita);
    }

    fn tocando_agora(&mut self, ui: &mut Ui, onde: Rect) {
        let p = ui.painter_at(onde);
        let vinil = self.preferencias.vinil;
        // Em janela estreita, o disco não toma o lugar do nome.
        let lado = if vinil && onde.width() > 220.0 {
            74.0
        } else {
            56.0
        };
        let centro = onde.left_center() + vec2(lado / 2.0, 0.0);
        let capa = Rect::from_center_size(centro, Vec2::splat(lado));
        let pouso = match vinil {
            true => Tela::selo_do_disco(capa),
            false => capa,
        };
        self.lugares.insert(Destino::Tocando, pouso);
        let Some(faixa) = self.visao.tocando.as_ref().map(|t| t.faixa.clone()) else {
            match vinil {
                true => self.disco(&p, capa, None),
                false => {
                    let raio = tema::raio_capa(lado);
                    self.capas.desenhar(&p, capa, raio, None, "–", 1.0);
                }
            }
            let texto = match (self.visao.leu, &self.visao.aviso) {
                (true, None) => "Nada tocando",
                (true, Some(_)) => "Sem resposta do Spotify",
                _ if self.visao.fonte == Fonte::Sozinho => "Ligando o player…",
                _ => "Consultando o Spotify…",
            };
            let ao_lado = capa.right_center() + vec2(12.0, 0.0);
            let (fonte, largura) = (tema::forte(14.0), onde.right() - ao_lado.x);
            let ancora = Align2::LEFT_CENTER;
            tema::escrever(
                &p,
                ao_lado,
                ancora,
                texto,
                fonte,
                tema::cores().secundario,
                largura,
            );
            return;
        };
        // A capa nova chega voando da fila; até encostar, fica o lugar vazio.
        let chegando = self.chegando(&Destino::Tocando);
        let espera = chegando.is_some_and(|t| t < 1.0);
        let (raio, url) = (tema::raio_capa(lado), faixa.capa.as_deref());
        if vinil {
            let com_capa = (!espera).then_some((url, faixa.nome.as_str()));
            self.disco(&p, capa, com_capa);
        } else if espera {
            p.rect_filled(capa, raio, tema::cores().realce);
        } else {
            self.capas.desenhar(&p, capa, raio, url, &faixa.nome, 1.0);
        }

        let coracao_largura = 36.0;
        let texto = capa.right_center() + vec2(12.0, 0.0);
        let largura = onde.right() - texto.x - coracao_largura;
        let surge = chegando.map_or(1.0, |t| ((t - ENCOSTA) / (1.0 - ENCOSTA)).clamp(0.0, 1.0));
        let mut p = p.clone();
        p.multiply_opacity(surge);
        let ancora = Align2::LEFT_CENTER;
        let em_cima = texto - vec2(0.0, 9.0);
        self.capa_que_abre(ui, capa);
        let nome = tema::escrever(
            &p,
            em_cima,
            ancora,
            &faixa.nome,
            tema::medio(14.0),
            tema::cores().texto,
            largura,
        );
        let embaixo = texto + vec2(0.0, 9.0);
        let fonte = tema::normal(12.0);
        let artistas = tema::escrever(
            &p,
            embaixo,
            ancora,
            &faixa.artistas,
            fonte,
            tema::cores().secundario,
            largura,
        );
        let (id, rotulo) = (Id::unique("ver-a-musica"), "Ver a música atual");
        if self.link(ui, nome, id, rotulo) {
            self.abrir_ou_fechar_musica();
        }
        let (id, rotulo) = (Id::unique("link-do-artista"), "Artista da música atual");
        if let Some(artista) = &faixa.artista
            && self.link(ui, artistas, id, rotulo)
        {
            self.abrir_artista(artista);
        }

        let salva = self.curtida.as_ref().and_then(|(_, salva)| *salva);
        if let Some(salva) = salva {
            let depois = nome.right().max(artistas.right()) + 22.0;
            let centro = pos2(depois.min(onde.right() - 16.0), onde.center().y);
            let espaco = Rect::from_center_size(centro, Vec2::splat(32.0));
            let mut botao = match salva {
                true => BotaoIcone::novo(Icone::Curtidas, "Tirar das curtidas"),
                false => BotaoIcone::novo(Icone::Coracao, "Curtir"),
            };
            botao.lado = 18.0;
            if salva {
                botao.cor = tema::cores().destaque;
            }
            if botao.mostrar(ui, espaco, Id::unique("curtir")).clicked() {
                self.curtir(faixa.uri.clone(), !salva);
            }
        }
    }

    /// Clicar na capa abre a música no painel da direita; de novo, fecha.
    fn capa_que_abre(&mut self, ui: &Ui, capa: Rect) {
        let id = Id::unique("capa-da-barra");
        let r = ui.interact(capa, id, Sense::click());
        let aberto = self.musica_a_vista();
        let (icone, rotulo) = match aberto {
            true => (Icone::Fechar, "Fechar a capa grande e a letra"),
            false => (Icone::Expandir, "Abrir a capa grande e a letra"),
        };
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, rotulo));
        let em_cima = r.hovered() || r.has_focus();
        let em_cima = (ui.ctx()).animate_bool_with_time(id.with("em cima"), em_cima, 0.14);
        if em_cima > 0.0 {
            let raio = match self.preferencias.vinil {
                true => capa.width() / 2.0,
                false => tema::raio_capa(capa.width()),
            };
            let sombra = Color32::from_black_alpha(150).gamma_multiply(em_cima);
            ui.painter().rect_filled(capa, raio, sombra);
            let desenho = Rect::from_center_size(capa.center(), Vec2::splat(22.0));
            let cor = Color32::WHITE.gamma_multiply(em_cima);
            tema::icone(ui.painter(), desenho, icone, cor);
        }
        tema::foco(ui.painter(), &r, tema::raio_capa(capa.width()));
        let r = r.on_hover_text(rotulo);
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.abrir_ou_fechar_musica();
        }
    }

    /// Sublinha o texto com o mouse em cima; `true` quando clicado.
    pub(super) fn link(&self, ui: &Ui, texto: Rect, id: Id, rotulo: &str) -> bool {
        let r = ui.interact(texto, id, Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Link, true, rotulo));
        if r.hovered() || r.has_focus() {
            let traco = (1.0, tema::cores().secundario);
            ui.painter()
                .hline(texto.x_range(), texto.bottom() - 1.0, traco);
        }
        r.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    fn controles(&mut self, ui: &mut Ui, onde: Rect) {
        let ha_musica = self.visao.tocando.is_some();
        let y = onde.top() + 34.0;
        let lugar = |x: f32, lado: f32| {
            Rect::from_center_size(pos2(onde.center().x + x, y), Vec2::splat(lado))
        };
        let modos = self.visao.modos;

        let rotulo = match modos.aleatorio {
            true => "Desligar o aleatório",
            false => "Ligar o aleatório",
        };
        let mut botao = BotaoIcone::novo(Icone::Aleatorio, rotulo);
        (botao.lado, botao.ligado) = (18.0, ha_musica);
        if modos.aleatorio {
            botao.cor = tema::cores().destaque;
        }
        if botao
            .mostrar(ui, lugar(-92.0, 32.0), Id::unique("aleatorio"))
            .clicked()
        {
            let ligar = !modos.aleatorio;
            self.comandar(|n| async move { n.mudar_aleatorio(ligar).await });
        }

        let mut botao = BotaoIcone::novo(Icone::Voltar, "Voltar");
        botao.ligado = ha_musica;
        if botao
            .mostrar(ui, lugar(-48.0, 32.0), Id::unique("voltar-faixa"))
            .clicked()
        {
            self.comandar(|n| async move { n.voltar().await });
        }

        let tocando = self.visao.tocando.as_ref().is_some_and(|t| t.tocando);
        let (icone, rotulo) = match tocando {
            true => (Icone::Pausar, "Pausar"),
            false => (Icone::Tocar, "Tocar"),
        };
        let mut botao = BotaoIcone::novo(icone, rotulo);
        (botao.fundo, botao.cor) = (Some(tema::cores().texto), tema::ESCURO);
        botao.ligado = self.visao.leu;
        if botao
            .mostrar(ui, lugar(0.0, 38.0), Id::unique("tocar"))
            .clicked()
        {
            self.tocar_ou_pausar();
        }

        let mut botao = BotaoIcone::novo(Icone::Pular, "Próxima música");
        botao.ligado = ha_musica;
        if botao
            .mostrar(ui, lugar(48.0, 32.0), Id::unique("pular"))
            .clicked()
        {
            self.comandar(|n| async move { n.pular().await });
        }

        let rotulo = match modos.repetir {
            Repetir::Nada => "Repetir a lista",
            Repetir::Tudo => "Repetir só esta música",
            Repetir::Uma => "Parar de repetir",
        };
        let mut botao = BotaoIcone::novo(Icone::Repetir, rotulo);
        (botao.lado, botao.ligado) = (18.0, ha_musica);
        if modos.repetir != Repetir::Nada {
            botao.cor = tema::cores().destaque;
        }
        let espaco = lugar(92.0, 32.0);
        if botao.mostrar(ui, espaco, Id::unique("repetir")).clicked() {
            let proximo = modos.repetir.proximo();
            self.comandar(|n| async move { n.mudar_repetir(proximo).await });
        }
        if modos.repetir == Repetir::Uma {
            let bolinha = espaco.center() + vec2(9.0, -8.0);
            ui.painter()
                .circle_filled(bolinha, 6.0, tema::cores().destaque);
            let meio = Align2::CENTER_CENTER;
            let fonte = tema::forte(9.0);
            tema::escrever(ui.painter(), bolinha, meio, "1", fonte, tema::ESCURO, 20.0);
        }

        let trilho = Rect::from_min_max(
            pos2(onde.left() + 44.0, onde.top() + 58.0),
            pos2(onde.right() - 44.0, onde.top() + 78.0),
        );
        self.posicao(ui, trilho);
    }

    fn posicao(&mut self, ui: &mut Ui, trilho: Rect) {
        let (posicao, duracao) = match &self.visao.tocando {
            Some(t) => (t.posicao_ms(), t.faixa.duracao_ms),
            None => (0, 0),
        };
        let ligado = duracao > 0;
        let atual = self
            .arrasto
            .unwrap_or(posicao as f32 / duracao.max(1) as f32);
        let ms = |parte: f32| (f64::from(parte) * duracao as f64) as u64;
        let id = Id::unique("posicao");
        let passo = 5000.0 / duracao.max(1) as f32;
        match arrastavel(ui, trilho, id, "Posição na música", atual, ligado, passo).1 {
            Trilho::Nada => self.arrasto = None,
            Trilho::Arrastando(parte) => self.arrasto = Some(parte),
            Trilho::Soltou(parte) => {
                self.arrasto = None;
                let ms = ms(parte);
                self.comandar(|n| async move { n.ir_para(ms).await });
            }
        }
        let (p, y) = (ui.painter(), trilho.center().y);
        let (fonte, cor) = (tema::normal(11.5), tema::cores().secundario);
        let agora = minutos(ms(atual));
        let antes = pos2(trilho.left() - 8.0, y);
        tema::escrever(
            p,
            antes,
            Align2::RIGHT_CENTER,
            &agora,
            fonte.clone(),
            cor,
            40.0,
        );
        let depois = pos2(trilho.right() + 8.0, y);
        let total = minutos(duracao);
        tema::escrever(p, depois, Align2::LEFT_CENTER, &total, fonte, cor, 40.0);
    }

    fn lado_direito(&mut self, ui: &mut Ui, onde: Rect, muito_estreita: bool) {
        let mut x = onde.right();
        let mut ocupar = |largura: f32| {
            x -= largura;
            Rect::from_center_size(
                pos2(x + largura / 2.0, onde.center().y),
                vec2(largura, 32.0),
            )
        };
        let trilho = ocupar(if muito_estreita { 60.0 } else { 100.0 }).shrink2(vec2(4.0, 6.0));
        let mudo = ocupar(34.0);
        self.controle_volume(ui, trilho, mudo);

        let espaco = ocupar(34.0);
        let nomes = ["Abrir fila", "Fechar fila"];
        if !self.botao_do_lado(ui, espaco, muito_estreita, Lado::Fila, Icone::Fila, nomes) {
            // Com a fila fechada, as capas que iriam para ela vão para o botão que a abre.
            let chegada = Rect::from_center_size(espaco.center(), Vec2::splat(20.0));
            for voo in self.voos.iter().filter(|v| v.para.na_fila()) {
                self.lugares.insert(voo.para.clone(), chegada);
            }
        }
        let espaco = ocupar(34.0);
        let nomes = ["Está ouvindo", "Fechar Está ouvindo"];
        self.botao_do_lado(
            ui,
            espaco,
            muito_estreita,
            Lado::Amigos,
            Icone::Amigos,
            nomes,
        );

        let _ = ocupar(4.0);
        let nome = self.visao.aparelho.clone();
        let nome = nome.unwrap_or_else(|| "Aparelhos".into());
        let sobra = x - onde.left() - 38.0;
        let largura = tema::medir(ui.painter(), &nome, tema::normal(12.0)).x;
        let com_nome = sobra > 40.0;
        let largura = if com_nome { largura.min(sobra) } else { 0.0 };
        let espaco = {
            let total = 32.0 + largura + if com_nome { 6.0 } else { 0.0 };
            Rect::from_center_size(pos2(x - total / 2.0, onde.center().y), vec2(total, 32.0))
        };
        self.escolher_aparelho(ui, espaco, &nome, largura);
    }

    /// Abre e fecha um dos painéis da direita. Devolve se ele estava aberto.
    fn botao_do_lado(
        &mut self,
        ui: &Ui,
        espaco: Rect,
        muito_estreita: bool,
        lado: Lado,
        icone: Icone,
        [abrir, fechar]: [&str; 2],
    ) -> bool {
        let algum = match muito_estreita {
            true => self.lado_aberto,
            false => !self.lado_escondido,
        };
        let aberto = algum && self.lado == lado;
        let mut botao = BotaoIcone::novo(icone, if aberto { fechar } else { abrir });
        if aberto {
            botao.cor = tema::cores().destaque;
        }
        let id = Id::unique(("abrir-lado", abrir));
        if botao.mostrar(ui, espaco, id).clicked() {
            (self.lado, self.lado_aberto, self.lado_escondido) = (lado, !aberto, aberto);
        }
        aberto
    }

    fn escolher_aparelho(&mut self, ui: &mut Ui, espaco: Rect, nome: &str, largura: f32) {
        let r = ui.interact(espaco, Id::unique("aparelhos"), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Onde tocar: {nome}")));
        // Tocando em outro lugar que não o próprio Unjam, chama a atenção.
        let fora = self.visao.fonte == Fonte::Spotify && self.visao.tocando.is_some();
        let cor = match (fora, r.hovered()) {
            (true, _) => tema::cores().destaque,
            (_, true) => tema::cores().texto,
            _ => tema::cores().secundario,
        };
        let icone =
            Rect::from_center_size(espaco.left_center() + vec2(15.0, 0.0), Vec2::splat(18.0));
        tema::icone(ui.painter(), icone, Icone::Aparelho, cor);
        if largura > 0.0 {
            let texto = icone.right_center() + vec2(6.0, 0.0);
            let (fonte, ancora) = (tema::normal(12.0), Align2::LEFT_CENTER);
            tema::escrever(ui.painter(), texto, ancora, nome, fonte, cor, largura + 1.0);
        }
        tema::foco(ui.painter(), &r, tema::RAIO_LINHA);
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        if r.clicked() {
            self.aparelhos = None;
            let nucleo = self.nucleo.clone();
            let ler = async move { nucleo.spotify.aparelhos().await };
            self.pedir(ler, |t, resposta| match resposta {
                Ok(lista) => t.aparelhos = Some(lista),
                Err(e) => {
                    t.aparelhos = Some(Vec::new());
                    t.reclamar(e.to_string());
                }
            });
        }
        let menu = Popup::menu(&r)
            .align(RectAlign::TOP_END)
            .gap(6.0)
            .width(230.0);
        menu.show(|ui| {
            tema::menu(ui, 230.0);
            let Some(aparelhos) = self.aparelhos.clone() else {
                ui.label("Procurando aparelhos…");
                return;
            };
            if aparelhos.is_empty() {
                ui.label("Nenhum aparelho com o Spotify aberto.");
            }
            for a in &aparelhos {
                let onde = if a.ativo { " · tocando aqui" } else { "" };
                let nome = match a.nome.as_str() {
                    NOME => "Unjam, neste PC",
                    nome => nome,
                };
                let botao = ui.selectable_label(a.ativo, format!("{nome}{onde}"));
                if botao.clicked() && !a.ativo {
                    let a = a.clone();
                    self.comandar(|n| async move { n.usar_aparelho(&a).await });
                }
            }
            if self.visao.fonte == Fonte::Spotify
                && !aparelhos.iter().any(|a| a.computador)
                && ui.button("Abrir o Spotify neste PC").clicked()
            {
                self.abrir_spotify();
            }
        });
    }

    pub(super) fn abrir_spotify(&mut self) {
        if open::that_detached("spotify:").is_err() {
            self.reclamar("não achei o Spotify instalado neste PC");
        }
    }

    fn controle_volume(&mut self, ui: &mut Ui, trilho: Rect, mudo: Rect) {
        let agora = self.relogio.agora;
        if (self.volume).is_some_and(|(_, em)| agora - em > VOLUME_ASSENTA) {
            self.volume = None;
        }
        let ligado = self.visao.volume.is_some();
        let volume = self.volume.map(|(v, _)| v).or(self.visao.volume);
        let volume = volume.unwrap_or(0);

        let (icone, rotulo) = match volume {
            0 => (Icone::Mudo, "Voltar o som"),
            1..50 => (Icone::VolumeBaixo, "Tirar o som"),
            _ => (Icone::VolumeAlto, "Tirar o som"),
        };
        let mut botao = BotaoIcone::novo(icone, rotulo);
        botao.ligado = ligado;
        if botao.mostrar(ui, mudo, Id::unique("mudo")).clicked() {
            let novo = if volume == 0 { self.volume_antes } else { 0 };
            if volume > 0 {
                self.volume_antes = volume;
            }
            self.mandar_volume(novo, true);
        }

        let parte = f32::from(volume) / 100.0;
        let cem = |parte: f32| (parte * 100.0).round() as u8;
        let (r, gesto) = arrastavel(
            ui,
            trilho,
            Id::unique("volume"),
            "Volume",
            parte,
            ligado,
            0.05,
        );
        match gesto {
            Trilho::Nada => {}
            Trilho::Arrastando(parte) => self.mandar_volume(cem(parte), false),
            Trilho::Soltou(parte) => self.mandar_volume(cem(parte), true),
        }
        // A rodinha do mouse em cima também muda.
        let em_cima = ligado && (r.contains_pointer() || ui.rect_contains_pointer(mudo));
        let rodou = ui.input(|i| i.smooth_scroll_delta().y);
        if em_cima && rodou != 0.0 {
            let novo = f32::from(volume) + (rodou / 8.0).clamp(-6.0, 6.0);
            let novo = if rodou > 0.0 {
                novo.ceil()
            } else {
                novo.floor()
            };
            self.mandar_volume(novo.clamp(0.0, 100.0) as u8, false);
        }
        // O último valor sempre chega, mesmo que tenha parado entre dois envios.
        if let (Some((v, em)), enviado) = (self.volume, self.volume_enviado)
            && enviado.is_none_or(|(e, _)| e != v)
        {
            if agora - em > VOLUME_CADA {
                self.mandar_volume(v, true);
            } else {
                self.relogio.mexendo = true;
            }
        }
    }

    /// Muda na tela já; para o Spotify vai de tempos em tempos, ou `ja`.
    fn mandar_volume(&mut self, volume: u8, ja: bool) {
        let agora = self.relogio.agora;
        self.volume = Some((volume, agora));
        let repetido = self
            .volume_enviado
            .is_some_and(|(v, em)| v == volume && agora - em < 1.0);
        let cedo = self
            .volume_enviado
            .is_some_and(|(_, em)| agora - em < VOLUME_CADA);
        if repetido || (cedo && !ja) {
            return;
        }
        self.volume_enviado = Some((volume, agora));
        self.comandar(|n| async move { n.mudar_volume(volume).await });
    }

    /// Descobre se a música que começou a tocar está curtida.
    pub(super) fn conferir_curtida(&mut self) {
        let uri = self.visao.tocando.as_ref().map(|t| t.faixa.uri.clone());
        if self.curtida.as_ref().map(|(u, _)| u) == uri.as_ref() {
            return;
        }
        self.curtida = uri.clone().map(|u| (u, None));
        let Some(uri) = uri else { return };
        let (nucleo, pergunta) = (self.nucleo.clone(), uri.clone());
        let ler = async move { nucleo.spotify.salvo(&pergunta).await };
        self.pedir(ler, move |t, resposta| {
            if let (Ok(salva), Some((atual, resposta))) = (resposta, &mut t.curtida)
                && *atual == uri
            {
                *resposta = Some(salva);
            }
        });
    }

    pub(super) fn curtir(&mut self, uri: String, curtir: bool) {
        let marcar = move |t: &mut Tela, uri: &str, valor: bool| {
            if let Some((atual, salva)) = &mut t.curtida
                && atual == uri
            {
                *salva = Some(valor);
            }
        };
        marcar(self, &uri, curtir);
        let (nucleo, pedido) = (self.nucleo.clone(), uri.clone());
        let salvar = async move { nucleo.spotify.salvar(&pedido, curtir).await };
        self.pedir(salvar, move |t, resposta| match resposta {
            Ok(()) => {
                t.curtida_mudou(&uri, curtir);
                t.avisar(match curtir {
                    true => "Adicionada às curtidas",
                    false => "Tirada das curtidas",
                });
            }
            Err(e) => {
                marcar(t, &uri, !curtir);
                t.reclamar(e.to_string());
            }
        });
    }
}

/// Um trilho com bolinha: clica, arrasta ou usa as setas do teclado.
fn arrastavel(
    ui: &Ui,
    onde: Rect,
    id: Id,
    rotulo: &str,
    valor: f32,
    ligado: bool,
    passo: f32,
) -> (Response, Trilho) {
    let sente = if ligado {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let r = ui.interact(onde.expand2(vec2(0.0, 2.0)), id, sente);
    r.widget_info(|| WidgetInfo::slider(ligado, f64::from(valor), rotulo));
    let valor = valor.clamp(0.0, 1.0);
    let ponteiro = r
        .interact_pointer_pos()
        .map(|p| ((p.x - onde.left()) / onde.width()).clamp(0.0, 1.0));
    let segurando = r.is_pointer_button_down_on();
    let mut gesto = match ponteiro {
        Some(parte) if r.drag_stopped() || r.clicked() => Trilho::Soltou(parte),
        Some(parte) if segurando => Trilho::Arrastando(parte),
        _ => Trilho::Nada,
    };
    if r.has_focus() {
        let (menos, mais) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
            )
        });
        if menos != mais {
            let novo = valor + if mais { passo } else { -passo };
            gesto = Trilho::Soltou(novo.clamp(0.0, 1.0));
        }
    }

    let em_uso = ligado && (r.hovered() || segurando || r.has_focus());
    let vivo = ui
        .ctx()
        .animate_bool_with_time(id.with("vivo"), em_uso, 0.15);
    let p = ui.painter();
    let linha = Rect::from_center_size(onde.center(), vec2(onde.width(), 5.0));
    let forca = if ligado { 1.0 } else { 0.5 };
    p.rect_filled(linha, 2.5, tema::cores().trilho.gamma_multiply(forca));
    let x = linha.left() + linha.width() * valor;
    let cor = tema::cores()
        .texto
        .lerp_to_gamma(tema::cores().destaque, vivo);
    if ligado && valor > 0.0 {
        p.rect_filled(linha.with_max_x(x), 2.5, cor);
    }
    if vivo > 0.0 {
        let raio = 6.0 * vivo * if segurando { 1.25 } else { 1.0 };
        p.circle_filled(pos2(x, onde.center().y), raio, tema::cores().texto);
    }
    let r = if ligado {
        r.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        r
    };
    (r, gesto)
}
