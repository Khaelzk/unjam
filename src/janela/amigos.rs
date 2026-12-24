//! "Está ouvindo": o que as pessoas que você segue ouvem, no lugar da fila.
use super::Tela;
use super::tema::{self, BotaoIcone, Icone};
use crate::erro::Erro;
use crate::nucleo::Pedido;
use crate::ouvindo::{Amigo, Ouvindo};
use crate::spotify::Tipo;
use chrono::{DateTime, TimeDelta, Utc};
use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Id, Popup, Pos2, Rect, Role, ScrollArea, Sense, Ui,
    UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::task::AbortHandle;

/// De quantos em quantos segundos a lista é lida, com o painel à vista.
const LER_CADA: f64 = 15.0;
/// Depois de tantos segundos sem ninguém olhar, a conexão fecha.
const DESCANSA_APOS: f64 = 60.0;
/// Se a leitura falhar, até quando a lista de antes ainda vale.
const VALE_POR: f64 = 60.0;
const LINHA: f32 = 74.0;
const FOTO: f32 = 40.0;
/// O de quem está ouvindo agora, como no Spotify.
const AZUL: Color32 = Color32::from_rgb(0x4c, 0x8d, 0xf6);
const EXPLICA: &str = "O Spotify não libera essa lista para outros apps. O Unjam entra na sua \
    conta do mesmo jeito que o Spotify do computador. Isso pode ir contra as regras do Spotify e \
    parar de funcionar um dia. Dá para desligar quando quiser.";
const SO_QUEM_DEIXA: &str = "Só aparece quem você segue e deixou a atividade visível no Spotify.";

/// O que ocupa o painel da direita.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Lado {
    #[default]
    Fila,
    Amigos,
    /// A música que está tocando, com a capa grande e a letra.
    Musica,
}

pub struct Amigos {
    ouvindo: Arc<Ouvindo>,
    ligado: bool,
    /// Esperando a pessoa autorizar no navegador.
    ligando: Option<AbortHandle>,
    lista: Option<Arc<[Amigo]>>,
    /// Quando a lista chegou, e quando foi pedida pela última vez.
    lida_em: f64,
    pedida_em: f64,
    lendo: bool,
    erro: Option<Erro>,
    vista_em: Option<f64>,
}

impl Amigos {
    pub fn em(arquivo: Option<PathBuf>) -> Amigos {
        let ouvindo = Arc::new(Ouvindo::em(arquivo));
        Amigos {
            ligado: ouvindo.ligado(),
            ouvindo,
            ligando: None,
            lista: None,
            lida_em: f64::MIN,
            pedida_em: f64::MIN,
            lendo: false,
            erro: None,
            vista_em: None,
        }
    }
}

impl Tela {
    pub(super) fn painel_amigos(&mut self, ui: &mut Ui, painel: Rect) {
        let p = ui.painter_at(painel);
        p.rect_filled(painel, 0.0, tema::cores().vidro);
        let titulo = painel.min + vec2(18.0, 31.0);
        let (fonte, ancora) = (tema::titulo(19.0), Align2::LEFT_CENTER);
        let cor = tema::cores().texto;
        tema::escrever(&p, titulo, ancora, "Está ouvindo", fonte, cor, 200.0);

        if self.amigos.ligando.is_some() {
            return self.esperar_autorizacao(ui, painel);
        }
        if !self.amigos.ligado {
            return self.convite_dos_amigos(ui, painel);
        }
        self.opcoes_dos_amigos(ui, pos2(painel.right() - 30.0, titulo.y));
        self.ler_amigos(ui);
        let velha = self.relogio.agora - self.amigos.lida_em > VALE_POR;
        let lista = self.amigos.lista.clone();
        match &self.amigos.erro {
            Some(Erro::Login(texto)) => {
                if recado(ui, painel, texto, "Ligar de novo") {
                    self.ligar_amigos();
                }
                return;
            }
            Some(e) if lista.is_none() || velha => {
                if recado(ui, painel, &e.to_string(), "Tentar de novo") {
                    self.amigos.pedida_em = f64::MIN;
                }
                return;
            }
            _ => {}
        }
        match lista {
            None => self.rodinha(ui, painel.center_top() + vec2(0.0, 120.0)),
            Some(lista) if lista.is_empty() => {
                let texto = "Ninguém por aqui ainda";
                let onde = figura(ui, painel);
                explicado(ui, onde, texto, tema::medio(14.0), SO_QUEM_DEIXA);
            }
            Some(lista) => self.lista_de_amigos(ui, painel, &lista),
        }
    }

    /// Fecha a conexão quando ninguém olha o painel há um tempo.
    pub(super) fn descansar_amigos(&mut self) {
        let agora = self.relogio.agora;
        if (self.amigos.vista_em).is_some_and(|vista| agora - vista > DESCANSA_APOS) {
            self.amigos.vista_em = None;
            let ouvindo = self.amigos.ouvindo.clone();
            self.pedir(async move { ouvindo.descansar().await }, |_, ()| {});
        }
    }

    fn ler_amigos(&mut self, ui: &Ui) {
        if ui.input(|i| i.viewport().minimized) == Some(true) {
            return;
        }
        let agora = self.relogio.agora;
        self.amigos.vista_em = Some(agora);
        // Uma autorização recusada continua recusada até a pessoa ligar de novo.
        let recusado = matches!(self.amigos.erro, Some(Erro::Login(_)));
        if self.amigos.lendo || recusado || agora - self.amigos.pedida_em < LER_CADA {
            return;
        }
        (self.amigos.lendo, self.amigos.pedida_em) = (true, agora);
        let ouvindo = self.amigos.ouvindo.clone();
        self.pedir(async move { ouvindo.amigos().await }, |t, resposta| {
            t.amigos.lendo = false;
            match resposta {
                _ if !t.amigos.ligado => {}
                Ok(lista) => {
                    t.amigos.lista = Some(lista.into());
                    t.amigos.lida_em = t.relogio.agora;
                    t.amigos.erro = None;
                }
                Err(e) => t.amigos.erro = Some(e),
            }
        });
    }

    fn ligar_amigos(&mut self) {
        let (ouvindo, nucleo) = (self.amigos.ouvindo.clone(), self.nucleo.clone());
        let ligar = async move { ouvindo.ligar(&nucleo.eu().await?.id).await };
        self.amigos.ligando = Some(self.pedir(ligar, |t, resposta| {
            t.amigos.ligando = None;
            match resposta {
                Ok(()) => {
                    t.amigos.ligado = true;
                    t.amigos.erro = None;
                    t.amigos.pedida_em = f64::MIN;
                }
                Err(e) => t.reclamar(e.to_string()),
            }
        }));
    }

    fn desligar_amigos(&mut self) {
        self.amigos.ligado = false;
        self.amigos.lista = None;
        self.amigos.erro = None;
        self.amigos.vista_em = None;
        let ouvindo = self.amigos.ouvindo.clone();
        self.comandar(|_| async move { ouvindo.desligar().await });
    }

    fn opcoes_dos_amigos(&mut self, ui: &mut Ui, centro: Pos2) {
        let espaco = Rect::from_center_size(centro, Vec2::splat(32.0));
        let pontos = BotaoIcone::novo(Icone::Pontos, "Opções do Está ouvindo");
        let botao = pontos.mostrar(ui, espaco, Id::unique("opcoes-dos-amigos"));
        Popup::menu(&botao).show(|ui| {
            tema::menu(ui, 150.0);
            if ui.button("Desligar").clicked() {
                self.desligar_amigos();
            }
        });
    }

    /// Desligado: o que é, o porém e o botão.
    fn convite_dos_amigos(&mut self, ui: &Ui, painel: Rect) {
        let topo = figura(ui, painel);
        let (meio, fonte) = (Align2::CENTER_CENTER, tema::forte(15.0));
        let (cor, largura) = (tema::cores().texto, painel.width() - 32.0);
        let texto = "Veja o que seus amigos ouvem";
        tema::escrever(ui.painter(), topo, meio, texto, fonte, cor, largura);
        let porem = "Usa um acesso não oficial do Spotify";
        let onde = topo + vec2(0.0, 25.0);
        explicado(ui, onde, porem, tema::normal(12.5), EXPLICA);
        let onde = topo + vec2(0.0, 64.0);
        let id = Id::unique("ligar-amigos");
        if tema::botao(ui, onde, meio, id, "Ligar", true).clicked() {
            self.ligar_amigos();
        }
    }

    fn esperar_autorizacao(&mut self, ui: &Ui, painel: Rect) {
        let topo = painel.center_top() + vec2(0.0, 120.0);
        self.rodinha(ui, topo);
        let p = ui.painter_at(painel);
        let meio = Align2::CENTER_CENTER;
        let (onde, fonte) = (topo + vec2(0.0, 36.0), tema::medio(14.0));
        let (cor, largura) = (tema::cores().texto, painel.width() - 32.0);
        let texto = "Autorize na página que abriu";
        tema::escrever(&p, onde, meio, texto, fonte, cor, largura);
        let onde = topo + vec2(0.0, 74.0);
        let id = Id::unique("cancelar-amigos");
        if tema::botao(ui, onde, meio, id, "Cancelar", false).clicked()
            && let Some(ligando) = self.amigos.ligando.take()
        {
            ligando.abort();
        }
    }

    fn lista_de_amigos(&mut self, ui: &mut Ui, painel: Rect, lista: &[Amigo]) {
        let tela = Rect::from_min_max(
            pos2(painel.left() + 10.0, painel.top() + 58.0),
            painel.max - vec2(2.0, 0.0),
        );
        let agora = Utc::now();
        let escopo = UiBuilder::new().max_rect(tela).id_salt("amigos");
        ui.scope_builder(escopo, |ui| {
            let rolagem = ScrollArea::vertical().auto_shrink(false);
            rolagem.show_viewport(ui, |ui, _| {
                let origem = ui.max_rect().min;
                let largura = ui.max_rect().width() - 12.0;
                for (i, amigo) in lista.iter().enumerate() {
                    let id = Id::unique(("amigo", &amigo.id));
                    let topo = self
                        .deslizes
                        .altura(id, i as f32 * LINHA, &mut self.relogio);
                    let canto = origem + vec2(0.0, topo);
                    let linha = Rect::from_min_size(canto, vec2(largura, LINHA));
                    let atraso = i.min(12) as f32 * 0.028;
                    let surge = self.deslizes.entrada(id, atraso, &mut self.relogio);
                    if linha.intersects(tela) {
                        self.linha_amigo(ui, linha, id, amigo, surge, agora);
                    }
                }
                let altura = lista.len() as f32 * LINHA + 12.0;
                ui.set_min_size(vec2(largura, altura));
            });
        });
    }

    fn linha_amigo(
        &mut self,
        ui: &mut Ui,
        linha: Rect,
        id: Id,
        amigo: &Amigo,
        surge: f32,
        agora: DateTime<Utc>,
    ) {
        let cores = tema::cores();
        let faixa = &amigo.faixa;
        let r = ui.interact(linha, id, Sense::click());
        r.widget_info(|| {
            let quando = match amigo.agora {
                true => "ouvindo agora".into(),
                false => format!("há {}", ha_quanto(amigo.quando, agora)),
            };
            let rotulo = format!(
                "Mandar para a fila: {} · {}, de {}, {quando}",
                faixa.nome, faixa.artistas, amigo.nome
            );
            WidgetInfo::labeled(Role::Button, true, rotulo)
        });
        let em_cima = r.contains_pointer() || r.has_focus();
        let realce = (ui.ctx()).animate_bool_with_time(id.with("em cima"), em_cima, 0.12);
        let mut p = ui.painter().clone();
        p.multiply_opacity(surge);
        if realce > 0.0 {
            let cor = cores.realce.gamma_multiply(realce);
            p.rect_filled(linha, tema::RAIO_LINHA, cor);
        }

        let centro = pos2(
            linha.left() + 8.0 + FOTO / 2.0,
            linha.top() + 11.0 + FOTO / 2.0,
        );
        let foto = Rect::from_center_size(centro, Vec2::splat(FOTO));
        let url = amigo.foto.as_deref();
        self.capas
            .desenhar(&p, foto, FOTO / 2.0, url, &amigo.nome, 1.0);
        let mut tocar = false;
        if em_cima {
            p.circle_filled(centro, FOTO / 2.0, Color32::from_black_alpha(150));
            let mut botao = BotaoIcone::novo(Icone::Tocar, "Tocar agora");
            botao.cor = Color32::WHITE;
            tocar = botao.mostrar(ui, foto, id.with("tocar")).clicked();
        } else if amigo.agora {
            let ponto = centro + vec2(14.0, -14.0);
            p.circle_filled(ponto, 7.5, cores.painel);
            p.circle_filled(ponto, 5.5, AZUL);
        }

        // À direita, as barrinhas de quem ouve agora ou há quanto tempo foi.
        let texto = foto.right() + 12.0;
        let direita = linha.right() - 8.0;
        let (nome, musica, origem) = (linha.top() + 18.0, linha.top() + 37.0, linha.top() + 55.0);
        let ancora = Align2::LEFT_CENTER;
        let fim = if amigo.agora {
            self.barrinhas(&p, pos2(direita - 8.0, nome), true);
            direita - 24.0
        } else {
            let (onde, quanto) = (pos2(direita, nome), ha_quanto(amigo.quando, agora));
            let (fonte, cor) = (tema::normal(12.0), cores.secundario);
            let escrito = tema::escrever(&p, onde, Align2::RIGHT_CENTER, &quanto, fonte, cor, 60.0);
            escrito.left() - 8.0
        };
        let (onde, fonte) = (pos2(texto, nome), tema::medio(14.0));
        tema::escrever(
            &p,
            onde,
            ancora,
            &amigo.nome,
            fonte,
            cores.texto,
            fim - texto,
        );

        let na_fila = self.na_fila.contains(&faixa.uri);
        let sobra = if na_fila { 22.0 } else { 0.0 };
        if na_fila {
            let onde = pos2(direita - 8.0, musica);
            let certo = Rect::from_center_size(onde, Vec2::splat(15.0));
            tema::icone(&p, certo, Icone::Certo, tema::CERTO);
        }
        let titulo = format!("{} • {}", faixa.nome, faixa.artistas);
        let cor = match em_cima {
            true => cores.texto,
            false => cores.secundario,
        };
        let (onde, fonte) = (pos2(texto, musica), tema::normal(12.5));
        let largura = direita - texto - sobra;
        tema::escrever(&p, onde, ancora, &titulo, fonte, cor, largura);

        if let Some(cartao) = &amigo.origem {
            let icone = Rect::from_center_size(pos2(texto + 6.0, origem), Vec2::splat(12.0));
            let desenho = match cartao.tipo {
                Tipo::Album => Icone::Discos,
                Tipo::Artista => Icone::Artistas,
                Tipo::Playlist => Icone::Musica,
            };
            tema::icone(&p, icone, desenho, cores.secundario);
            let (onde, fonte) = (pos2(texto + 18.0, origem), tema::normal(12.0));
            let largura = direita - onde.x;
            let cor = cores.secundario;
            let escrito = tema::escrever(&p, onde, ancora, &cartao.nome, fonte, cor, largura);
            let rotulo = format!("Abrir {}, de {}", cartao.nome, amigo.nome);
            if self.link(ui, escrito, id.with("origem"), &rotulo) {
                self.abrir_cartao(cartao);
            }
        }
        tema::foco(&p, &r, tema::RAIO_LINHA);
        if tocar {
            let pedido = Pedido {
                nome: faixa.titulo(),
                faixas: vec![faixa.uri.clone()],
                ..Default::default()
            };
            self.comandar(|n| async move { n.tocar(pedido).await });
        } else if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.mandar(faixa.clone(), foto);
        }
    }
}

/// O que deu errado e o botão para resolver. Devolve se a pessoa clicou.
fn recado(ui: &Ui, painel: Rect, texto: &str, botao: &str) -> bool {
    let mut letras = texto.chars();
    let primeira = letras.next().into_iter().flat_map(char::to_uppercase);
    let texto: String = primeira.chain(letras).collect();
    let (onde, largura) = (painel.min + vec2(18.0, 64.0), painel.width() - 36.0);
    let (fonte, cor) = (tema::normal(12.5), tema::SUMIU);
    let escrito = tema::paragrafo(ui.painter(), onde, &texto, fonte, cor, largura, 5);
    let onde = escrito.left_bottom() + vec2(0.0, 12.0);
    let id = Id::unique("resolver-amigos");
    tema::botao(ui, onde, Align2::LEFT_TOP, id, botao, false).clicked()
}

/// O desenho dos recados do meio do painel. Devolve onde vai a primeira linha de texto.
fn figura(ui: &Ui, painel: Rect) -> Pos2 {
    let centro = painel.center_top() + vec2(0.0, 130.0);
    let p = ui.painter();
    p.circle_filled(centro, 34.0, tema::cores().realce);
    let icone = Rect::from_center_size(centro, Vec2::splat(30.0));
    tema::icone(p, icone, Icone::Amigos, tema::cores().secundario);
    centro + vec2(0.0, 62.0)
}

/// Uma linha com um "i" do lado: parado em cima, vem a explicação.
fn explicado(ui: &Ui, centro: Pos2, texto: &str, fonte: FontId, explica: &str) {
    const SINAL: f32 = 22.0;
    let largura = tema::medir(ui.painter(), texto, fonte.clone()).x + SINAL;
    let zona = Rect::from_center_size(centro, vec2(largura, 22.0));
    let r = ui.interact(zona, Id::unique(("explicado", texto)), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, texto));
    let cor = match r.hovered() {
        true => tema::cores().texto,
        false => tema::cores().secundario,
    };
    let (onde, ancora) = (zona.left_center(), Align2::LEFT_CENTER);
    tema::escrever(ui.painter(), onde, ancora, texto, fonte, cor, largura);
    tema::sinal(ui.painter(), zona.right_center() - vec2(7.0, 0.0), cor);
    tema::balao(r, explica);
}

/// Minutos, horas ou dias, do jeito curto.
fn ha_quanto(quando: DateTime<Utc>, agora: DateTime<Utc>) -> String {
    let passou = (agora - quando).max(TimeDelta::minutes(1));
    match (passou.num_days(), passou.num_hours()) {
        (0, 0) => format!("{} min", passou.num_minutes()),
        (0, horas) => format!("{horas} h"),
        (dias, _) => format!("{dias} d"),
    }
}
