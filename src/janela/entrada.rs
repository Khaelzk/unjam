//! Entrar na conta: usa o login salvo ou conduz o primeiro acesso.
use super::tema;
use super::tutorial::{Pedido, Tutorial};
use crate::auth::PERMISSOES;
use crate::config;
use crate::erro::Erro;
use crate::nucleo::Nucleo;
use crate::programa::Programa;
use crate::registro::Registro;
use crate::soloist::Soloist;
use crate::spotify::Spotify;
use eframe::egui::{
    Align2, Color32, ColorImage, Context, Id, Rect, TextureHandle, Ui, Vec2, epaint::RectShape,
    pos2, vec2,
};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use tokio::runtime::Handle;
use tokio::task::AbortHandle;

pub enum Resposta {
    Entrou(Arc<Nucleo>),
    Falta(Falta),
    Falhou(String),
}

/// O que falta para entrar.
#[derive(Clone, PartialEq)]
pub enum Falta {
    PrimeiroAcesso,
    /// Já tem o app no Spotify, mas ele precisa ser autorizado de novo.
    Autorizar(String),
}

enum Etapa {
    Abrindo,
    Falta(Falta),
    NoNavegador(Falta),
}

pub struct Entrada {
    ctx: Context,
    tarefas: Handle,
    etapa: Etapa,
    resposta: Option<Receiver<Resposta>>,
    trabalho: Option<AbortHandle>,
    tutorial: Tutorial,
    erro: Option<String>,
}

impl Entrada {
    pub fn nova(ctx: Context, tarefas: Handle) -> Entrada {
        let mut entrada = Entrada {
            ctx,
            tarefas,
            etapa: Etapa::Abrindo,
            resposta: None,
            trabalho: None,
            tutorial: Tutorial::default(),
            erro: None,
        };
        entrada.esperar(login_salvo());
        entrada
    }

    fn esperar(&mut self, trabalho: impl Future<Output = Result<Resposta, Erro>> + Send + 'static) {
        let (contar, resposta) = channel();
        let ctx = self.ctx.clone();
        self.desistir();
        let trabalho = self.tarefas.spawn(async move {
            let r = trabalho.await;
            let _ = contar.send(r.unwrap_or_else(|e| Resposta::Falhou(e.to_string())));
            ctx.request_repaint();
        });
        self.trabalho = Some(trabalho.abort_handle());
        self.resposta = Some(resposta);
        self.erro = None;
    }

    /// Para a tentativa anterior, que ainda segura o endereço para onde o navegador volta.
    fn desistir(&mut self) {
        self.resposta = None;
        if let Some(trabalho) = self.trabalho.take() {
            trabalho.abort();
        }
    }

    fn autorizar(&mut self, client_id: String, falta: Falta) {
        self.etapa = Etapa::NoNavegador(falta);
        self.esperar(async move {
            let arquivo = config::caminho_padrao()?;
            abrir_nucleo(Spotify::novo_login(&client_id, arquivo).await?)
        });
    }

    /// A chave do player que a pessoa colou no passo a passo, se colou.
    pub fn chave_do_player(&self) -> Option<&str> {
        Some(self.tutorial.chave.trim()).filter(|c| !c.is_empty())
    }

    pub fn mostrar(&mut self, ui: &mut Ui) -> Option<Resposta> {
        match self.resposta.as_ref().and_then(|r| r.try_recv().ok()) {
            Some(entrou @ Resposta::Entrou(_)) => return Some(entrou),
            Some(Resposta::Falta(falta)) => self.etapa = Etapa::Falta(falta),
            Some(Resposta::Falhou(erro)) => {
                self.erro = Some(erro);
                if let Etapa::NoNavegador(falta) = &self.etapa {
                    self.etapa = Etapa::Falta(falta.clone());
                }
            }
            None => {}
        }

        let esperando = matches!(self.etapa, Etapa::NoNavegador(Falta::PrimeiroAcesso));
        if esperando || matches!(self.etapa, Etapa::Falta(Falta::PrimeiroAcesso)) {
            match self.tutorial.mostrar(ui, esperando, self.erro.as_deref()) {
                Some(Pedido::Entrar(id)) => self.autorizar(id, Falta::PrimeiroAcesso),
                Some(Pedido::Desistir) => {
                    self.etapa = Etapa::Falta(Falta::PrimeiroAcesso);
                    self.desistir();
                }
                None => {}
            }
            return None;
        }

        let caixa = Rect::from_center_size(ui.max_rect().center(), vec2(460.0, 420.0));
        let p = ui.painter().clone();
        let foto = Rect::from_min_size(caixa.min, Vec2::splat(64.0));
        self::foto(ui, foto, 18.0);
        let topo = Align2::LEFT_CENTER;
        let nome = foto.right_center() + vec2(16.0, 0.0);
        tema::escrever(
            &p,
            nome,
            topo,
            "Unjam",
            tema::titulo(34.0),
            tema::cores().texto,
            300.0,
        );

        let mut y = foto.bottom() + 28.0;
        let mut dizer = |texto: &str, cor| {
            let onde = pos2(caixa.left(), y);
            let fonte = tema::normal(14.5);
            y = tema::paragrafo(&p, onde, texto, fonte, cor, caixa.width(), 12).bottom() + 14.0;
            y
        };
        if let Some(erro) = &self.erro {
            dizer(erro, tema::SUMIU);
        }
        match &self.etapa {
            Etapa::Abrindo if self.erro.is_none() => {
                dizer("Entrando no Spotify…", tema::cores().secundario);
            }
            Etapa::Abrindo => {
                let y = dizer("Não deu para entrar no Spotify.", tema::cores().secundario);
                let onde = pos2(caixa.left(), y);
                let id = Id::unique("tentar-entrar");
                if tema::botao(ui, onde, Align2::LEFT_TOP, id, "Tentar de novo", true).clicked() {
                    self.esperar(login_salvo());
                }
            }
            Etapa::NoNavegador(falta) => {
                dizer(
                    "Autorize o Unjam na página do Spotify que abriu no navegador. \
                     Depois, pode voltar para cá.",
                    tema::cores().texto,
                );
                let y = dizer("Esperando a sua autorização…", tema::cores().secundario);
                let onde = pos2(caixa.left(), y);
                let falta = falta.clone();
                let id = Id::unique("desistir");
                if tema::botao(ui, onde, Align2::LEFT_TOP, id, "Voltar", false).clicked() {
                    self.etapa = Etapa::Falta(falta);
                    self.desistir();
                }
            }
            Etapa::Falta(falta @ Falta::Autorizar(id)) => {
                let y = dizer(
                    "O Unjam agora também curte músicas e cria playlists. Para isso, o Spotify \
                     precisa que você autorize o app de novo. É só desta vez.",
                    tema::cores().texto,
                );
                let onde = pos2(caixa.left(), y);
                let (falta, id) = (falta.clone(), id.clone());
                let botao = Id::unique("autorizar");
                if tema::botao(
                    ui,
                    onde,
                    Align2::LEFT_TOP,
                    botao,
                    "Entrar com o Spotify",
                    true,
                )
                .clicked()
                {
                    self.autorizar(id, falta);
                }
            }
            // O passo a passo já cuidou destes, lá em cima.
            Etapa::Falta(Falta::PrimeiroAcesso) => {}
        }
        None
    }
}

/// A foto do app, com os cantos redondos.
pub fn foto(ui: &Ui, onde: Rect, raio: f32) {
    let id = Id::unique("foto-entrada");
    let guardada = ui.data(|d| d.get_temp::<TextureHandle>(id));
    let foto = guardada.unwrap_or_else(|| {
        let imagem = image::load_from_memory(super::FOTO).expect("a foto vem junto com o app");
        let imagem = imagem.thumbnail(128, 128).to_rgba8();
        let lados = [imagem.width() as usize, imagem.height() as usize];
        let imagem = ColorImage::from_rgba_unmultiplied(lados, &imagem);
        let foto = ui.ctx().load_texture("foto", imagem, Default::default());
        ui.data_mut(|d| d.insert_temp(id, foto.clone()));
        foto
    });
    let tudo = Rect::from_min_max(Default::default(), pos2(1.0, 1.0));
    let branco = Color32::WHITE;
    ui.painter()
        .add(RectShape::filled(onde, raio, branco).with_texture(foto.id(), tudo));
}

async fn login_salvo() -> Result<Resposta, Erro> {
    let arquivo = config::caminho_padrao()?;
    let Some(salvo) = config::carregar(&arquivo) else {
        return Ok(Resposta::Falta(Falta::PrimeiroAcesso));
    };
    if salvo.permissoes == PERMISSOES
        && let Some(spotify) = Spotify::do_login_salvo(arquivo).await?
    {
        return abrir_nucleo(spotify);
    }
    Ok(Resposta::Falta(Falta::Autorizar(salvo.client_id)))
}

fn abrir_nucleo(spotify: Spotify) -> Result<Resposta, Erro> {
    let caminho = config::caminho_padrao()?.with_file_name("registro.log");
    let registro = Registro::em_arquivo(&caminho).unwrap_or_default();
    let soloist = Soloist::pasta_padrao().map(Soloist::instalado);
    let nucleo = Nucleo::iniciar(spotify, Programa::instalado(), soloist, registro);
    Ok(Resposta::Entrou(nucleo))
}
