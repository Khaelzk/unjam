//! Criar uma playlist: a janelinha por cima de tudo, com a capa, o nome e a descrição.
use super::lateral::Estante;
use super::movimento::suave;
use super::tema::{self, BotaoIcone, Icone};
use super::{CorTopo, Tela};
use eframe::egui::{
    Align2, Color32, Context, CornerRadius, Frame, Id, Key, Modal, Rect, Response, ScrollArea,
    Sense, Shadow, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, pos2, vec2,
};

const LARGURA: f32 = 520.0;
const FOLGA: f32 = 24.0;
const TITULO: f32 = 46.0;
const CAPA: f32 = 176.0;
/// Entre a capa e os campos, e entre eles e o botão.
const VAO: f32 = 16.0;
const CAMPO_DO_NOME: f32 = 60.0;
const PE: f32 = 32.0;
const RAIO: u8 = 20;
/// Quantas letras o Spotify aceita no nome e na descrição.
const MAX_NOME: usize = 100;
const MAX_DESCRICAO: usize = 300;
/// A capa só muda de cor quando a pessoa para de escrever, em segundos.
const PAUSA: f64 = 0.25;

pub struct NovaPlaylist {
    nome: String,
    descricao: String,
    /// O nome, se a pessoa não escrever nenhum.
    sugestao: String,
    cor: CorTopo,
    abriu_em: f64,
    escreveu_em: f64,
    /// O nome deve receber o que a pessoa digitar.
    focar: bool,
    criando: bool,
    erro: Option<String>,
}

impl NovaPlaylist {
    fn nome(&self) -> &str {
        match self.nome.trim() {
            "" => &self.sugestao,
            nome => nome,
        }
    }
}

impl Tela {
    pub(super) fn abrir_nova_playlist(&mut self) {
        let sugestao = format!("Minha playlist nº {}", self.minhas_playlists().count() + 1);
        let (agora, cor) = (self.relogio.agora, tema::cor_do_nome(&sugestao));
        self.nova_playlist = Some(NovaPlaylist {
            nome: String::new(),
            descricao: String::new(),
            sugestao,
            cor: CorTopo {
                de: cor,
                para: cor,
                desde: agora,
            },
            abriu_em: agora,
            escreveu_em: agora,
            focar: true,
            criando: false,
            erro: None,
        });
    }

    pub(super) fn janela_da_playlist(&mut self, ctx: &Context) {
        let Some(mut nova) = self.nova_playlist.take() else {
            return;
        };
        let surge = suave(self.relogio.passo(nova.abriu_em, 0.24));
        let id = Id::unique("nova-playlist");
        let area = Modal::default_area(id)
            .fade_in(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 18.0 * (1.0 - surge)));
        let sombra = Shadow {
            offset: [0, 12],
            blur: 48,
            spread: 0,
            color: Color32::from_black_alpha(150).gamma_multiply(surge),
        };
        let cores = tema::cores();
        let caixa = Frame::NONE
            .fill(cores.campo.gamma_multiply(surge))
            .stroke(Stroke::new(1.0, cores.botao_realce.gamma_multiply(surge)))
            .corner_radius(CornerRadius::same(RAIO))
            .shadow(sombra);
        let modal = Modal::new(id)
            .area(area)
            .backdrop_color(Color32::from_black_alpha(165).gamma_multiply(surge))
            .frame(caixa)
            .show(ctx, |ui| {
                ui.multiply_opacity(surge);
                self.dentro_da_janela(ui, &mut nova)
            });
        let (fechar, criar) = modal.inner;
        if criar && !nova.criando {
            self.criar_playlist(&mut nova);
        }
        if !(fechar || modal.should_close()) {
            self.nova_playlist = Some(nova);
        }
    }

    /// Devolve se a pessoa pediu para fechar e para criar.
    fn dentro_da_janela(&mut self, ui: &mut Ui, nova: &mut NovaPlaylist) -> (bool, bool) {
        let altura = FOLGA + TITULO + CAPA + VAO + PE + FOLGA - 4.0;
        let (_, tudo) = ui.allocate_space(vec2(LARGURA, altura));
        let dentro = tudo.shrink(FOLGA);
        let cores = tema::cores();
        let p = ui.painter().clone();

        let titulo = dentro.min + vec2(0.0, 12.0);
        let (fonte, ancora) = (tema::titulo(21.0), Align2::LEFT_CENTER);
        tema::escrever(
            &p,
            titulo,
            ancora,
            "Criar playlist",
            fonte,
            cores.texto,
            300.0,
        );
        let canto =
            Rect::from_center_size(pos2(dentro.right() - 10.0, titulo.y), Vec2::splat(34.0));
        let fechar = BotaoIcone::novo(Icone::Fechar, "Fechar");
        let fechar = fechar.mostrar(ui, canto, Id::unique("fechar-nova-playlist"));

        let capa = Rect::from_min_size(dentro.min + vec2(0.0, TITULO), Vec2::splat(CAPA));
        self.capa_da_nova(ui, capa, nova);

        let campos = Rect::from_min_max(
            pos2(capa.right() + VAO, capa.top()),
            pos2(dentro.right(), capa.bottom()),
        );
        let nome = Campo {
            id: Id::unique("nome-da-playlist"),
            rotulo: "Nome",
            dica: &nova.sugestao,
            limite: MAX_NOME,
            ligado: !nova.criando,
        };
        let onde = campos.with_max_y(campos.top() + CAMPO_DO_NOME);
        let nome = nome.mostrar(ui, onde, &mut nova.nome, false);
        let descricao = Campo {
            id: Id::unique("descricao-da-playlist"),
            rotulo: "Descrição",
            dica: "Opcional",
            limite: MAX_DESCRICAO,
            ligado: !nova.criando,
        };
        let onde = campos.with_min_y(onde.bottom() + 10.0);
        let descricao = descricao.mostrar(ui, onde, &mut nova.descricao, true);
        if nome.changed() {
            nova.escreveu_em = self.relogio.agora;
        }
        // Depois de desenhar: o clique no botão tira o foco de tudo que vem depois dele.
        if std::mem::take(&mut nova.focar) {
            nome.request_focus();
        }

        let pe = Rect::from_min_max(pos2(dentro.left(), dentro.bottom() - PE), dentro.max);
        let mut criar = false;
        let mut sobra = pe.width();
        if nova.criando {
            let (direita, ancora) = (pe.right_center(), Align2::RIGHT_CENTER);
            let (fonte, cor) = (tema::medio(13.5), cores.secundario);
            let texto = tema::escrever(&p, direita, ancora, "Criando…", fonte, cor, 200.0);
            self.rodinha(ui, texto.left_center() - vec2(18.0, 0.0));
        } else {
            let id = Id::unique("criar-a-playlist");
            let (direita, ancora) = (pe.right_center(), Align2::RIGHT_CENTER);
            let botao = tema::botao(ui, direita, ancora, id, "Criar", true);
            sobra = botao.rect.left() - pe.left() - 16.0;
            let nos_campos = [&nome, &descricao]
                .into_iter()
                .any(|r| r.has_focus() || r.lost_focus());
            let enter = nos_campos && ui.input(|i| i.key_pressed(Key::Enter));
            criar = botao.clicked() || enter;
        }
        if let Some(erro) = &nova.erro {
            let texto = tema::bloco(&p, erro, tema::normal(12.5), tema::SUMIU, sobra, 2);
            let onde = pos2(pe.left(), pe.center().y - texto.size().y / 2.0);
            p.galley(onde, texto, tema::SUMIU);
        }
        (fechar.clicked(), criar)
    }

    /// Como ela vai aparecer na página, na cor que o nome der.
    fn capa_da_nova(&mut self, ui: &Ui, onde: Rect, nova: &mut NovaPlaylist) {
        let agora = self.relogio.agora;
        let t = suave(self.relogio.passo(nova.cor.desde, 0.4));
        let cor = nova.cor.de.lerp_to_gamma(nova.cor.para, t);
        let alvo = tema::cor_do_nome(nova.nome());
        if alvo != nova.cor.para {
            if agora - nova.escreveu_em >= PAUSA {
                nova.cor = CorTopo {
                    de: cor,
                    para: alvo,
                    desde: agora,
                };
            }
            self.relogio.mexendo = true;
        }
        let raio = tema::raio_capa(onde.width());
        let sombra = Shadow {
            offset: [0, 6],
            blur: 22,
            spread: 0,
            color: Color32::from_black_alpha(110),
        };
        ui.painter().add(sombra.as_shape(onde, raio));
        tema::capa_sem_foto(ui.painter(), onde, raio, cor);
    }

    fn criar_playlist(&mut self, nova: &mut NovaPlaylist) {
        (nova.criando, nova.erro) = (true, None);
        let nome = nova.nome().to_string();
        // O Spotify não aceita mais de uma linha.
        let descricao: Vec<&str> = nova.descricao.split_whitespace().collect();
        let descricao = descricao.join(" ");
        let nucleo = self.nucleo.clone();
        let criar = async move { nucleo.spotify.criar_playlist(&nome, &descricao).await };
        self.pedir(criar, |t, resposta| {
            // Se a pessoa fechou a janela, a playlist é criada do mesmo jeito.
            let aberta = t.nova_playlist.take_if(|n| n.criando);
            match (resposta, aberta) {
                (Ok(nova), _) => {
                    t.avisar(format!("Playlist “{}” criada", nova.nome));
                    (t.filtro, t.estante) = (None, Estante::Playlists);
                    t.playlists.insert(0, nova.clone());
                    t.abrir_playlist(&nova, None);
                }
                (Err(e), Some(aberta)) => {
                    let mut texto = e.to_string();
                    if let Some(primeira) = texto.get_mut(..1) {
                        primeira.make_ascii_uppercase();
                    }
                    t.nova_playlist = Some(NovaPlaylist {
                        criando: false,
                        focar: true,
                        erro: Some(texto),
                        ..aberta
                    });
                }
                (Err(e), None) => t.reclamar(e.to_string()),
            }
        });
    }
}

/// Uma caixa de escrever, com o nome dela dentro, em cima do texto.
struct Campo<'a> {
    id: Id,
    rotulo: &'a str,
    dica: &'a str,
    limite: usize,
    ligado: bool,
}

impl Campo<'_> {
    fn mostrar(self, ui: &mut Ui, onde: Rect, texto: &mut String, varias_linhas: bool) -> Response {
        let cores = tema::cores();
        // Só o mouse para aqui: o Tab vai direto de um texto para o outro.
        let em_volta = ui.interact(onde, self.id.with("em volta"), Sense::CLICK);
        let com_foco = ui.memory(|m| m.has_focus(self.id));
        let vivo = (ui.ctx()).animate_bool_with_time(self.id.with("foco"), com_foco, 0.12);
        let p = ui.painter();
        let raio = tema::RAIO_LINHA;
        let fundo = cores.botao.lerp_to_gamma(cores.botao_realce, 0.6 * vivo);
        p.rect_filled(onde, raio, fundo);
        if vivo > 0.0 {
            let borda = Stroke::new(1.5, cores.destaque.gamma_multiply(vivo));
            p.rect_stroke(onde, raio, borda, StrokeKind::Inside);
        }
        let (fonte, cor) = (tema::medio(11.5), cores.secundario);
        let canto = onde.min + vec2(14.0, 10.0);
        tema::escrever(p, canto, Align2::LEFT_TOP, self.rotulo, fonte, cor, 200.0);

        let dentro = Rect::from_min_max(onde.min + vec2(14.0, 29.0), onde.max - vec2(12.0, 8.0));
        let escrever = |ui: &mut Ui| {
            let campo = match varias_linhas {
                // Enter cria a playlist: na descrição cabe uma linha só, que quebra sozinha.
                true => TextEdit::multiline(texto).return_key(None).desired_rows(1),
                false => TextEdit::singleline(texto),
            };
            campo
                .id(self.id)
                .hint_text(self.dica)
                .char_limit(self.limite)
                .interactive(self.ligado)
                .font(tema::medio(14.5))
                .frame(Frame::NONE)
                .desired_width(dentro.width())
                .show(ui)
                .response
                .response
        };
        let escopo = UiBuilder::new().max_rect(dentro).id_salt(self.id);
        let r = ui
            .scope_builder(escopo, |ui| {
                // O sumiço da biblioteca seria na cor da janela, e não na da caixa.
                ui.spacing_mut().scroll.fade.strength = 0.0;
                let rolagem = ScrollArea::vertical().max_height(dentro.height());
                rolagem.show(ui, escrever).inner
            })
            .inner;
        // Clicar em qualquer lugar da caixa já deixa escrever.
        if em_volta.clicked() && self.ligado {
            r.request_focus();
        }
        r
    }
}
