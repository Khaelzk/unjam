//! A música de agora, no painel da direita: a capa grande, a letra que acompanha, quem canta e a
//! próxima.
use super::amigos::Lado;
use super::lateral::em_portugues;
use super::movimento::{mola, suave};
use super::tema::{self, BotaoIcone, Icone};
use super::{MUITO_ESTREITA, Tela};
use crate::letras::{Letra, Letras};
use crate::registro::Tipo;
use crate::spotify::{Cartao, Faixa};
use eframe::egui::{
    Align2, Color32, CursorIcon, Galley, Id, Mesh, Painter, Pos2, Rect, Role, ScrollArea, Sense,
    Shadow, Shape, TextureId, Ui, UiBuilder, Vec2, WidgetInfo, epaint::Vertex, pos2, vec2,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

const FOLGA: f32 = 16.0;
const CABECALHO: f32 = 54.0;
/// No lugar das músicas, em janela estreita, o painel é bem mais largo que isto.
const COLUNA_MAXIMA: f32 = 420.0;
const CARTAO_DA_LETRA: f32 = 236.0;
const FOTO_DO_ARTISTA: f32 = 170.0;
const PROXIMA: f32 = 54.0;
/// Entre um cartão e outro.
const VAO: f32 = 16.0;
/// Depois de rolar a letra, quanto ela espera antes de voltar a acompanhar a música, em segundos.
const VOLTA_A_SEGUIR: f64 = 4.0;
/// Quantas letras ficam guardadas.
const MUITAS: usize = 60;

enum Leitura {
    Lendo,
    Pronta(Option<Arc<Letra>>),
    /// Dá para tentar de novo a partir daqui.
    Falhou(f64),
}

pub struct Agora {
    letras: Arc<Letras>,
    lidas: HashMap<String, Leitura>,
    /// Quem canta, com a foto. `None` enquanto não vem, ou se não vier.
    artistas: HashMap<String, Option<Cartao>>,
    /// O que estava à direita antes: o painel, aberto na janela estreita e escondido na larga.
    antes: (Lado, bool, bool),
    letra_inteira: bool,
    /// Quanto a letra já correu. Vazio, ela vai direto para o lugar.
    rolagem: Option<f32>,
    solta_ate: f64,
    uri: String,
    capa: Option<String>,
    capa_de_antes: Option<String>,
    /// Quando a música entrou ou o painel abriu.
    desde: f64,
}

impl Default for Agora {
    fn default() -> Agora {
        Agora {
            letras: Arc::default(),
            lidas: HashMap::new(),
            artistas: HashMap::new(),
            antes: (Lado::default(), false, false),
            letra_inteira: false,
            rolagem: None,
            solta_ate: f64::MIN,
            uri: String::new(),
            capa: None,
            capa_de_antes: None,
            desde: f64::MIN,
        }
    }
}

impl Tela {
    pub(super) fn musica_a_vista(&self) -> bool {
        let aberto = match self.ctx.content_rect().width() < MUITO_ESTREITA {
            true => self.lado_aberto,
            false => !self.lado_escondido,
        };
        aberto && self.lado == Lado::Musica
    }

    /// Fechado, volta o que estava no lugar dele.
    pub(super) fn abrir_ou_fechar_musica(&mut self) {
        if self.musica_a_vista() {
            (self.lado, self.lado_aberto, self.lado_escondido) = self.agora.antes;
            return;
        }
        self.agora.antes = (self.lado, self.lado_aberto, self.lado_escondido);
        (self.lado, self.lado_aberto, self.lado_escondido) = (Lado::Musica, true, false);
        self.agora.desde = self.relogio.agora;
        (self.agora.letra_inteira, self.agora.rolagem) = (false, None);
    }

    pub(super) fn painel_da_musica(&mut self, ui: &mut Ui, painel: Rect) {
        let p = ui.painter_at(painel);
        p.rect_filled(painel, 0.0, tema::cores().vidro);
        let Some(faixa) = self.visao.tocando.as_ref().map(|t| t.faixa.clone()) else {
            self.topo_da_musica(ui, painel, "Tocando agora");
            let meio = painel.center_top() + vec2(0.0, 150.0);
            p.circle_filled(meio, 34.0, tema::cores().realce);
            let icone = Rect::from_center_size(meio, Vec2::splat(30.0));
            tema::icone(&p, icone, Icone::Musica, tema::cores().secundario);
            let (fonte, cor) = (tema::medio(14.0), tema::cores().secundario);
            let (onde, ancora) = (meio + vec2(0.0, 58.0), Align2::CENTER_CENTER);
            tema::escrever(&p, onde, ancora, "Nada tocando", fonte, cor, 260.0);
            return;
        };
        self.trocar_a_musica(&faixa);
        let letra = self.letra_de(&faixa);
        if let Some(letra) = letra.as_deref().filter(|_| self.agora.letra_inteira) {
            return self.letra_no_painel(ui, painel, &faixa, letra);
        }
        self.brilho_da_capa(&p, painel);
        let de_onde = self.visao.contexto.clone();
        let de_onde = de_onde.as_deref().map_or("Tocando agora", em_portugues);
        self.topo_da_musica(ui, painel, de_onde);

        let lista = painel.with_min_y(painel.top() + CABECALHO);
        let escopo = UiBuilder::new().max_rect(lista).id_salt("musica-de-agora");
        ui.scope_builder(escopo, |ui| {
            // O sumiço da biblioteca cobriria o brilho da capa.
            ui.spacing_mut().scroll.fade.strength = 0.0;
            let rolagem = ScrollArea::vertical().auto_shrink(false);
            rolagem.show_viewport(ui, |ui, _| {
                let tudo = ui.max_rect();
                let largura = (tudo.width() - 2.0 * FOLGA).min(COLUNA_MAXIMA);
                let canto = pos2(tudo.center().x - largura / 2.0, tudo.top());
                // Em janela baixa, a capa não empurra o nome para fora.
                let lado = largura.min((painel.height() * 0.52).max(150.0));
                let coluna = Rect::from_min_size(canto, vec2(largura, lado));
                let altura = self.conteudo_da_musica(ui, coluna, &faixa, letra.as_deref());
                ui.set_min_size(vec2(tudo.width(), altura));
            });
        });
    }

    fn topo_da_musica(&mut self, ui: &Ui, painel: Rect, de_onde: &str) {
        let titulo = painel.min + vec2(18.0, 28.0);
        let (fonte, ancora) = (tema::forte(14.5), Align2::LEFT_CENTER);
        let (cor, largura) = (tema::cores().texto, painel.width() - 72.0);
        tema::escrever(ui.painter(), titulo, ancora, de_onde, fonte, cor, largura);
        let centro = pos2(painel.right() - 28.0, titulo.y);
        let espaco = Rect::from_center_size(centro, Vec2::splat(32.0));
        let mut fechar = BotaoIcone::novo(Icone::Fechar, "Fechar a música atual");
        fechar.cor = tema::cores().texto;
        let id = Id::unique("fechar-a-musica");
        if fechar.mostrar(ui, espaco, id).clicked() {
            self.abrir_ou_fechar_musica();
        }
    }

    fn trocar_a_musica(&mut self, faixa: &Faixa) {
        if self.agora.uri == faixa.uri {
            // A capa às vezes chega depois do nome.
            self.agora.capa.clone_from(&faixa.capa);
            return;
        }
        self.agora.uri.clone_from(&faixa.uri);
        self.agora.capa_de_antes = std::mem::replace(&mut self.agora.capa, faixa.capa.clone());
        self.agora.desde = self.relogio.agora;
        (self.agora.rolagem, self.agora.solta_ate) = (None, f64::MIN);
    }

    /// A letra, se já veio. Só é pedida com o painel à vista.
    fn letra_de(&mut self, faixa: &Faixa) -> Option<Arc<Letra>> {
        let agora = self.relogio.agora;
        match self.agora.lidas.get(&faixa.uri) {
            Some(Leitura::Pronta(letra)) => return letra.clone(),
            Some(Leitura::Lendo) => return None,
            Some(Leitura::Falhou(de_novo)) if agora < *de_novo => return None,
            _ => {}
        }
        // Sem a duração não dá para saber qual gravação é.
        if faixa.duracao_ms == 0 || faixa.nome.is_empty() {
            return None;
        }
        if self.agora.lidas.len() >= MUITAS {
            self.agora.lidas.clear();
        }
        let (letras, uri, pedida) = (self.agora.letras.clone(), faixa.uri.clone(), faixa.clone());
        self.agora.lidas.insert(uri.clone(), Leitura::Lendo);
        self.pedir(
            async move { letras.buscar(&pedida).await },
            move |t, resposta| {
                let leitura = match resposta {
                    Ok(letra) => Leitura::Pronta(letra.map(Arc::new)),
                    Err(falha) => {
                        let texto = format!("a letra não veio: {}", falha.erro);
                        t.nucleo.registro.anotar(Tipo::Alerta, texto);
                        Leitura::Falhou(t.relogio.agora + falha.espera as f64)
                    }
                };
                t.agora.lidas.insert(uri, leitura);
            },
        );
        None
    }

    /// Quem canta, com a foto.
    fn artista_de(&mut self, faixa: &Faixa) -> Option<Cartao> {
        let id = &faixa.artista.as_ref()?.id;
        if let Some(artista) = self.agora.artistas.get(id) {
            return artista.clone();
        }
        self.agora.artistas.insert(id.clone(), None);
        let (nucleo, id) = (self.nucleo.clone(), id.clone());
        let ler = async move { nucleo.spotify.artista(&id).await };
        self.pedir(ler, |t, resposta| {
            if let Ok(artista) = resposta {
                t.agora.artistas.insert(artista.id.clone(), Some(artista));
            }
        });
        None
    }

    /// A capa embaçada no alto do painel, sumindo para baixo. Uma música dá lugar à outra.
    fn brilho_da_capa(&mut self, p: &Painter, painel: Rect) {
        let t = suave(self.relogio.passo(self.agora.desde, 0.7));
        let antes = self.agora.capa_de_antes.as_deref().filter(|_| t < 1.0);
        let altura = (painel.width() * 1.5).min(painel.height());
        let onde = painel.with_max_y(painel.top() + altura);
        for (url, forca) in [(antes, 1.0 - t), (self.agora.capa.as_deref(), t)] {
            if let Some([borrao, _]) = url.and_then(|url| self.capas.borroes(url)) {
                desbotar(p, onde, borrao.id(), forca);
            }
        }
    }

    /// Desenha tudo, um embaixo do outro, e devolve a altura. `coluna` tem a altura da capa.
    fn conteudo_da_musica(
        &mut self,
        ui: &mut Ui,
        coluna: Rect,
        faixa: &Faixa,
        letra: Option<&Letra>,
    ) -> f32 {
        let origem = coluna.min;
        let lado = coluna.height();
        let capa = Rect::from_center_size(coluna.center(), Vec2::splat(lado));
        self.capa_grande(ui, capa, faixa);
        let mut y = lado + 18.0;
        y += self.nome_e_curtir(ui, origem + vec2(0.0, y), coluna.width(), faixa) + 20.0;

        // Quando a letra chega, o que está embaixo desliza para abrir lugar.
        let cartao = |t: &mut Tela, nome: &str, y: f32, altura: f32| {
            let id = Id::unique(("cartao-da-musica", nome));
            let topo = t.deslizes.altura(id, y, &mut t.relogio);
            let surge = t.deslizes.entrada(id, 0.05, &mut t.relogio);
            let canto = origem + vec2(0.0, topo);
            (
                Rect::from_min_size(canto, vec2(coluna.width(), altura)),
                surge,
            )
        };
        // À parte, para o que há nele não contar na altura da página.
        let dentro = |ui: &mut Ui, onde: Rect, surge: f32| {
            let mut dentro = ui.new_child(UiBuilder::new().max_rect(onde));
            dentro.multiply_opacity(surge);
            dentro
        };
        if let Some(letra) = letra {
            let (onde, surge) = cartao(self, "letra", y, CARTAO_DA_LETRA);
            self.cartao_da_letra(&mut dentro(ui, onde, surge), onde, faixa, letra);
            y += CARTAO_DA_LETRA + VAO;
        }
        if let Some(artista) = self.artista_de(faixa).filter(|a| a.capa.is_some()) {
            let (onde, surge) = cartao(self, "artista", y, FOTO_DO_ARTISTA);
            self.cartao_do_artista(&dentro(ui, onde, surge), onde, &artista);
            y += FOTO_DO_ARTISTA + VAO;
        }
        if let Some(proxima) = self.visao.proximas.first().map(|p| p.faixa.clone()) {
            let altura = 38.0 + PROXIMA;
            let (onde, surge) = cartao(self, "proxima", y, altura);
            self.cartao_da_proxima(&dentro(ui, onde, surge), onde, &proxima);
            y += altura + VAO;
        }
        y
    }

    fn capa_grande(&mut self, ui: &Ui, onde: Rect, faixa: &Faixa) {
        let r = ui.interact(onde, Id::unique("capa-grande"), Sense::click());
        let rotulo = format!("Capa de {}", faixa.nome);
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &rotulo));
        let t = self.relogio.passo(self.agora.desde, 0.42);
        let mut p = ui.painter().clone();
        p.multiply_opacity(suave(t));
        let capa = Rect::from_center_size(onde.center(), onde.size() * (0.92 + 0.08 * mola(t)));
        let url = faixa.capa.as_deref();
        if self.preferencias.vinil {
            self.disco(&p, capa, Some((url, &faixa.nome)));
        } else {
            let raio = tema::raio_capa(capa.width());
            let sombra = Shadow {
                offset: [0, 8],
                blur: 30,
                spread: 0,
                color: Color32::from_black_alpha(130),
            };
            p.add(sombra.as_shape(capa, raio));
            self.capas.nitida(&p, capa, raio, url, &faixa.nome);
        }
        tema::foco(&p, &r, tema::raio_capa(onde.width()));
        if faixa.album_id.is_none() {
            return;
        }
        let r = r.on_hover_text(faixa.album.as_deref().unwrap_or("Abrir o álbum"));
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.abrir_album(faixa);
        }
    }

    /// Devolve a altura.
    fn nome_e_curtir(&mut self, ui: &Ui, canto: Pos2, largura: f32, faixa: &Faixa) -> f32 {
        let (p, cores) = (ui.painter(), tema::cores());
        let sobra = largura - 46.0;
        let nome = tema::bloco(p, &faixa.nome, tema::titulo(22.0), cores.texto, sobra, 2);
        let nome_em = Rect::from_min_size(canto, nome.size());
        p.galley(canto, nome, cores.texto);
        let abaixo = nome_em.left_bottom() + vec2(0.0, 4.0);
        let (fonte, ancora) = (tema::normal(14.5), Align2::LEFT_TOP);
        let cor = cores.texto.gamma_multiply(0.75);
        let artistas = tema::escrever(p, abaixo, ancora, &faixa.artistas, fonte, cor, sobra);
        let id = Id::unique("album-no-painel");
        if faixa.album_id.is_some() && self.link(ui, nome_em, id, "Álbum da música atual") {
            self.abrir_album(faixa);
        }
        let id = Id::unique("artista-no-painel");
        if let Some(artista) = &faixa.artista
            && self.link(ui, artistas, id, "Artista da música, no painel")
        {
            self.abrir_artista(artista);
        }

        let altura = artistas.bottom() - canto.y;
        let salva = self.curtida.as_ref().and_then(|(_, salva)| *salva);
        if let Some(salva) = salva {
            let centro = canto + vec2(largura - 17.0, altura / 2.0);
            let espaco = Rect::from_center_size(centro, Vec2::splat(38.0));
            let mut botao = match salva {
                true => BotaoIcone::novo(Icone::Curtidas, "Tirar esta das curtidas"),
                false => BotaoIcone::novo(Icone::Coracao, "Curtir esta"),
            };
            botao.lado = 25.0;
            botao.cor = match salva {
                true => cores.destaque,
                false => cores.texto,
            };
            let id = Id::unique("curtir-no-painel");
            if botao.mostrar(ui, espaco, id).clicked() {
                self.curtir(faixa.uri.clone(), !salva);
            }
        }
        altura
    }

    /// A cor atrás da letra: a da capa, escura o bastante para ler em cima.
    fn cor_da_letra(&self, faixa: &Faixa) -> Color32 {
        let da_capa = faixa.capa.as_deref().and_then(|url| self.capas.cor(url));
        da_capa.unwrap_or(tema::cores().botao)
    }

    fn cartao_da_letra(&mut self, ui: &mut Ui, onde: Rect, faixa: &Faixa, letra: &Letra) {
        let fundo = self.cor_da_letra(faixa);
        let p = ui.painter().clone();
        p.rect_filled(onde, tema::RAIO_PAINEL, fundo);
        let titulo = onde.min + vec2(FOLGA, 24.0);
        let (fonte, ancora) = (tema::forte(14.5), Align2::LEFT_CENTER);
        tema::escrever(&p, titulo, ancora, "Letra", fonte, Color32::WHITE, 200.0);
        let centro = pos2(onde.right() - 26.0, titulo.y);
        let espaco = Rect::from_center_size(centro, Vec2::splat(32.0));
        let mut abrir = BotaoIcone::novo(Icone::Expandir, "Ver a letra inteira");
        (abrir.lado, abrir.cor) = (17.0, Color32::WHITE);
        abrir.fundo = Some(Color32::from_black_alpha(60));
        let id = Id::unique("letra-inteira");
        if abrir.mostrar(ui, espaco, id).clicked() {
            (self.agora.letra_inteira, self.agora.rolagem) = (true, None);
        }
        let area = Rect::from_min_max(
            onde.min + vec2(FOLGA, 48.0),
            onde.max - vec2(FOLGA, tema::RAIO_CAIXA),
        );
        self.versos(ui, area, letra, 19.0, fundo, false);
    }

    /// A letra tomando o painel todo.
    fn letra_no_painel(&mut self, ui: &mut Ui, painel: Rect, faixa: &Faixa, letra: &Letra) {
        let fundo = self.cor_da_letra(faixa);
        let p = ui.painter_at(painel);
        p.rect_filled(painel, 0.0, fundo);
        let centro = painel.min + vec2(28.0, 32.0);
        let espaco = Rect::from_center_size(centro, Vec2::splat(34.0));
        let mut voltar = BotaoIcone::novo(Icone::Seta, "Fechar a letra inteira");
        voltar.cor = Color32::WHITE;
        let id = Id::unique("fechar-letra");
        if voltar.mostrar(ui, espaco, id).clicked() {
            (self.agora.letra_inteira, self.agora.rolagem) = (false, None);
        }
        let (texto, ancora) = (centro + vec2(26.0, 0.0), Align2::LEFT_CENTER);
        let largura = painel.right() - texto.x - 18.0;
        let (nome, embaixo) = (texto - vec2(0.0, 9.0), texto + vec2(0.0, 9.0));
        let fonte = tema::forte(14.5);
        tema::escrever(
            &p,
            nome,
            ancora,
            &faixa.nome,
            fonte,
            Color32::WHITE,
            largura,
        );
        let (fonte, cor) = (tema::normal(12.5), Color32::from_white_alpha(190));
        tema::escrever(&p, embaixo, ancora, &faixa.artistas, fonte, cor, largura);
        let area = Rect::from_min_max(painel.min + vec2(20.0, 64.0), painel.max - vec2(20.0, 0.0));
        self.versos(ui, area, letra, 24.0, fundo, true);
    }

    /// As linhas numa janelinha só delas: a que está sendo cantada fica acesa e o resto corre
    /// junto. Clicar numa linha leva a música até ela.
    fn versos(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        letra: &Letra,
        tamanho: f32,
        fundo: Color32,
        inteira: bool,
    ) {
        let Some(tocando) = &self.visao.tocando else {
            return;
        };
        let (posicao, andando) = (tocando.posicao_ms(), tocando.tocando);
        let acompanha = !letra.tempos.is_empty();
        let atual = letra.atual(posicao);
        let vao = tamanho * 0.62;
        let mut fim = 0.0;
        let linhas: Vec<(f32, Arc<Galley>)> = letra
            .linhas
            .iter()
            .map(|linha| {
                let (fonte, largura) = (tema::titulo(tamanho), area.width());
                let bloco = tema::bloco(ui.painter(), linha, fonte, Color32::WHITE, largura, 8);
                let topo = fim;
                fim += bloco.size().y + vao;
                (topo, bloco)
            })
            .collect();

        let agora = self.relogio.agora;
        let limite = (fim - area.height() * if inteira { 0.6 } else { 0.8 }).max(0.0);
        // Na letra inteira a linha de agora fica no meio; no cartão, embaixo só da anterior.
        let acima = match inteira {
            true => area.height() * 0.34,
            false => tamanho * 1.9,
        };
        let alvo = atual.map_or(0.0, |i| (linhas[i].0 - acima).clamp(0.0, limite));
        let mut rolagem = self.agora.rolagem.unwrap_or(alvo);
        let rodou = ui.input(|i| i.smooth_scroll_delta().y);
        if inteira && rodou != 0.0 && ui.rect_contains_pointer(area) {
            rolagem = (rolagem - rodou).clamp(0.0, limite);
            self.agora.solta_ate = agora + VOLTA_A_SEGUIR;
        } else if acompanha && agora >= self.agora.solta_ate {
            let falta = alvo - rolagem;
            if self.relogio.parado || falta.abs() < 0.5 {
                rolagem = alvo;
            } else {
                let passou = ui.input(|i| i.stable_dt).min(0.05);
                rolagem += falta * (1.0 - (-9.0 * passou).exp());
                self.relogio.mexendo = true;
            }
        }
        self.agora.rolagem = Some(rolagem);
        if andando && let Some(falta) = letra.falta_ms(posicao) {
            self.ctx
                .request_repaint_after(Duration::from_millis(falta + 5));
        }

        // Sem ninguém vendo, a luz passa de uma linha para a outra de uma vez.
        let troca = if self.coberta.sim { 0.0 } else { 0.25 };
        let mut ir_para = None;
        let escopo = UiBuilder::new().max_rect(area).id_salt("versos");
        ui.scope_builder(escopo, |ui| {
            ui.shrink_clip_rect(area.expand2(vec2(6.0, 0.0)));
            for (i, (topo, bloco)) in linhas.into_iter().enumerate() {
                let canto = area.min + vec2(0.0, topo - rolagem);
                let onde = Rect::from_min_size(canto, vec2(area.width(), bloco.size().y));
                if !onde.expand(vao).intersects(area) {
                    continue;
                }
                let mut forca = 0.92;
                if acompanha {
                    let id = Id::unique(("verso", inteira, i));
                    let r = ui.interact(onde.expand2(vec2(4.0, vao / 2.0)), id, Sense::click());
                    let cantando = atual == Some(i);
                    r.widget_info(|| {
                        let rotulo = format!("Ir para: {}", letra.linhas[i]);
                        WidgetInfo::selected(Role::Button, true, cantando, rotulo)
                    });
                    let alvo = match (cantando, r.hovered() || r.has_focus()) {
                        (true, _) => 1.0,
                        (_, true) => 0.7,
                        _ => 0.48,
                    };
                    forca = ui
                        .ctx()
                        .animate_value_with_time(id.with("luz"), alvo, troca);
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        ir_para = Some(letra.tempos[i]);
                    }
                }
                let cor = Color32::WHITE.gamma_multiply(forca);
                if acompanha && letra.linhas[i].is_empty() {
                    // Uma pausa no meio da música.
                    let nota = Rect::from_min_size(canto, Vec2::splat(bloco.size().y));
                    tema::icone(ui.painter(), nota.shrink(2.0), Icone::Musica, cor);
                    continue;
                }
                ui.painter()
                    .galley_with_override_text_color(canto, bloco, cor);
            }
            // As linhas somem nas beiradas, em vez de aparecerem cortadas.
            let p = ui.painter();
            let largo = area.expand2(vec2(6.0, 0.0));
            if rolagem > 0.5 {
                let alto = largo.with_max_y(largo.top() + tamanho * 1.1);
                tema::degrade(p, alto, fundo, Color32::TRANSPARENT);
            }
            if fim - vao - rolagem > area.height() {
                let pe = largo.with_min_y(largo.bottom() - tamanho * 2.6);
                tema::degrade(p, pe, Color32::TRANSPARENT, fundo);
            }
        });
        if let Some(ms) = ir_para {
            self.agora.solta_ate = f64::MIN;
            self.comandar(|n| async move { n.ir_para(ms).await });
        }
    }

    fn cartao_do_artista(&mut self, ui: &Ui, onde: Rect, artista: &Cartao) {
        let id = Id::unique("artista-de-agora");
        let r = ui.interact(onde, id, Sense::click());
        let rotulo = format!("Abrir o artista {}", artista.nome);
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &rotulo));
        let em_cima = r.hovered() || r.has_focus();
        let em_cima = (ui.ctx()).animate_bool_with_time(id.with("em cima"), em_cima, 0.16);
        let (p, raio) = (ui.painter(), tema::RAIO_PAINEL);
        let url = artista.capa.as_deref();
        self.capas.cortada(p, onde, raio, url, &artista.nome);
        tema::sombrear(p, onde, raio, 0.88 - 0.16 * em_cima);
        let (texto, ancora) = (onde.left_bottom() + vec2(FOLGA, 0.0), Align2::LEFT_CENTER);
        let largura = onde.width() - 2.0 * FOLGA;
        let (fonte, cor) = (tema::medio(12.5), Color32::from_white_alpha(200));
        let em = texto - vec2(0.0, 45.0);
        tema::escrever(p, em, ancora, "Sobre o artista", fonte, cor, largura);
        let (fonte, em) = (tema::titulo(19.0), texto - vec2(0.0, 24.0));
        tema::escrever(p, em, ancora, &artista.nome, fonte, Color32::WHITE, largura);
        tema::foco(p, &r, raio);
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.abrir_cartao(artista);
        }
    }

    /// A que toca depois desta. Um clique pula para ela.
    fn cartao_da_proxima(&mut self, ui: &Ui, onde: Rect, faixa: &Faixa) {
        let titulo = onde.min + vec2(2.0, 14.0);
        let (fonte, ancora) = (tema::forte(14.5), Align2::LEFT_CENTER);
        let (cor, p) = (tema::cores().texto, ui.painter());
        tema::escrever(p, titulo, ancora, "Próxima", fonte, cor, 160.0);
        let (direita, ancora) = (pos2(onde.right() - 2.0, titulo.y), Align2::RIGHT_CENTER);
        let id = Id::unique("fila-no-painel");
        if tema::texto_botao(ui, direita, ancora, id, "Ver a fila").clicked() {
            self.lado = Lado::Fila;
        }

        let linha = onde.with_min_y(onde.bottom() - PROXIMA);
        let id = Id::unique("proxima-de-agora");
        let r = ui.interact(linha, id, Sense::click());
        let rotulo = format!("Pular para: {} · {}", faixa.nome, faixa.artistas);
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &rotulo));
        let em_cima = r.hovered() || r.has_focus();
        let em_cima = (ui.ctx()).animate_bool_with_time(id.with("em cima"), em_cima, 0.14);
        let fundo = tema::cores()
            .realce
            .lerp_to_gamma(tema::cores().botao_realce, em_cima);
        p.rect_filled(linha, tema::RAIO_CAIXA, fundo);
        let dentro = linha.min + vec2(4.0, 0.0);
        self.capa_e_textos(p, dentro, linha.width() - 8.0, faixa);
        if em_cima > 0.0 {
            let capa = Rect::from_min_size(dentro + vec2(2.0, 5.0), Vec2::splat(44.0));
            let sombra = Color32::from_black_alpha(140).gamma_multiply(em_cima);
            p.rect_filled(capa, tema::raio_capa(44.0), sombra);
            let desenho = Rect::from_center_size(capa.center(), Vec2::splat(20.0));
            let cor = Color32::WHITE.gamma_multiply(em_cima);
            tema::icone(p, desenho, Icone::Tocar, cor);
        }
        tema::foco(p, &r, tema::RAIO_CAIXA);
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.comandar(|n| async move { n.pular().await });
        }
    }
}

/// A imagem forte no alto e sumindo até o pé, escurecida para dar para ler em cima.
fn desbotar(p: &Painter, onde: Rect, imagem: TextureId, forca: f32) {
    const PASSOS: u32 = 16;
    const LUZ: u8 = 150;
    // Mostra a parte do meio, sem esticar.
    let metade = 0.5 * (onde.width() / onde.height()).min(1.0);
    let mut malha = Mesh::with_texture(imagem);
    for i in 0..=PASSOS {
        let t = i as f32 / PASSOS as f32;
        let resta = 1.0 - t * t * (3.0 - 2.0 * t);
        let color = Color32::from_gray(LUZ).gamma_multiply(resta * forca);
        let y = onde.top() + onde.height() * t;
        for (x, u) in [(onde.left(), 0.5 - metade), (onde.right(), 0.5 + metade)] {
            malha.vertices.push(Vertex {
                pos: pos2(x, y),
                uv: pos2(u, t),
                color,
            });
        }
        if i < PASSOS {
            let a = 2 * i;
            malha.add_triangle(a, a + 1, a + 2);
            malha.add_triangle(a + 1, a + 2, a + 3);
        }
    }
    p.add(Shape::mesh(malha));
}
