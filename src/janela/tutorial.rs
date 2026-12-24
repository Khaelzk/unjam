//! O passo a passo de quem abre o Unjam pela primeira vez: criar as chaves e entrar na conta.
use super::figuras::{self, Figura};
use super::tema::{self, Icone};
use crate::auth::REDIRECT_URI;
use crate::programa;
use crate::soloist::{PAGINA_DA_CHAVE, parece_chave};
use eframe::egui::{
    Align2, Color32, CursorIcon, Frame, Id, Key, OpenUrl, Pos2, Rect, Role, ScrollArea, Sense,
    TextEdit, Ui, UiBuilder, Vec2, ViewportCommand, WidgetInfo, pos2, vec2,
};
use std::time::Duration;

const CRIAR_APP: &str = "https://developer.spotify.com/dashboard/create";
const MEUS_APPS: &str = "https://developer.spotify.com/dashboard";
const BAIXAR_SPOTIFY: &str = "https://www.spotify.com/download/windows/";

const LARGURA: f32 = 1000.0;
const ALTURA: f32 = 690.0;
const FOLGA: f32 = 28.0;
const TOPO: f32 = 74.0;
const PE: f32 = 68.0;
/// Abaixo desta largura, a figura vai para baixo do texto.
const LADO_A_LADO: f32 = 800.0;
/// Segundos que o "Copiado" fica no lugar do "Copiar".
const COPIADO: f64 = 2.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Passo {
    Comeco,
    CriarApp,
    ClientId,
    Player,
    Entrar,
}

const PASSOS: [Passo; 5] = [
    Passo::Comeco,
    Passo::CriarApp,
    Passo::ClientId,
    Passo::Player,
    Passo::Entrar,
];

/// O que a pessoa pediu no passo a passo.
pub enum Pedido {
    Entrar(String),
    Desistir,
}

pub struct Tutorial {
    passo: Passo,
    client_id: String,
    /// A chave do player, que é opcional.
    pub chave: String,
    /// A pessoa tentou seguir com algo errado no campo.
    reclamar: bool,
    copiado: Option<(&'static str, f64)>,
    tem_spotify: bool,
}

impl Default for Tutorial {
    fn default() -> Self {
        Tutorial {
            passo: Passo::Comeco,
            client_id: String::new(),
            chave: String::new(),
            reclamar: false,
            copiado: None,
            tem_spotify: programa::spotify_instalado(),
        }
    }
}

/// Escreve de cima para baixo numa coluna.
struct Coluna<'a> {
    ui: &'a mut Ui,
    x: f32,
    y: f32,
    largura: f32,
}

impl Coluna<'_> {
    fn canto(&self) -> Pos2 {
        pos2(self.x, self.y)
    }

    fn titulo(&mut self, texto: &str) {
        let (fonte, cor) = (tema::titulo(25.0), tema::cores().texto);
        let p = self.ui.painter();
        self.y = tema::paragrafo(p, self.canto(), texto, fonte, cor, self.largura, 3).bottom();
        self.y += 12.0;
    }

    fn dizer(&mut self, texto: &str) {
        self.escrever(texto, 14.5, tema::cores().texto);
    }

    fn dica(&mut self, texto: &str) {
        self.escrever(texto, 13.0, tema::cores().secundario);
    }

    fn escrever(&mut self, texto: &str, tamanho: f32, cor: Color32) {
        let p = self.ui.painter();
        let fonte = tema::normal(tamanho);
        self.y = tema::paragrafo(p, self.canto(), texto, fonte, cor, self.largura, 12).bottom();
        self.y += 14.0;
    }

    fn botao(&mut self, texto: &str, forte: bool) -> bool {
        let id = Id::unique(("tutorial", texto));
        let r = tema::botao(self.ui, self.canto(), Align2::LEFT_TOP, id, texto, forte);
        self.y = r.rect.bottom() + 16.0;
        r.clicked()
    }

    fn link(&mut self, texto: &str, endereco: &str, forte: bool) {
        if self.botao(texto, forte) {
            self.ui.ctx().open_url(OpenUrl::new_tab(endereco));
        }
    }

    /// Uma instrução com o mesmo número que aparece na figura.
    fn instrucao(&mut self, numero: usize, texto: &str) {
        let p = self.ui.painter();
        figuras::numero(p, self.canto() + vec2(11.0, 11.0), 11.0, numero);
        let (fonte, cor) = (tema::normal(14.0), tema::cores().texto);
        let onde = self.canto() + vec2(32.0, 2.0);
        let escrito = tema::paragrafo(p, onde, texto, fonte, cor, self.largura - 32.0, 6);
        self.y = escrito.bottom().max(self.y + 22.0) + 10.0;
    }

    /// Um texto pronto para a pessoa copiar com um clique. Devolve se ela copiou.
    fn copiar(&mut self, numero: Option<usize>, nome: &str, valor: &str, copiado: bool) -> bool {
        let caixa = Rect::from_min_size(self.canto(), vec2(self.largura, 48.0));
        let id = Id::unique(("copiar", nome));
        let r = self.ui.interact(caixa, id, Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Copiar {nome}")));
        let (p, cores) = (self.ui.painter(), tema::cores());
        let fundo = if r.hovered() {
            cores.botao_realce
        } else {
            cores.botao
        };
        p.rect_filled(caixa, tema::RAIO_LINHA, fundo);
        let mut texto = caixa.left() + 16.0;
        if let Some(numero) = numero {
            figuras::numero(p, caixa.left_center() + vec2(22.0, 0.0), 11.0, numero);
            texto += 28.0;
        }
        let esquerda = Align2::LEFT_CENTER;
        let largura = caixa.right() - 84.0 - texto;
        let (alto, baixo) = (caixa.center().y - 9.0, caixa.center().y + 9.0);
        let fonte = tema::normal(11.5);
        let cor = cores.secundario;
        tema::escrever(p, pos2(texto, alto), esquerda, nome, fonte, cor, largura);
        let fonte = tema::medio(13.5);
        let cor = cores.texto;
        tema::escrever(p, pos2(texto, baixo), esquerda, valor, fonte, cor, largura);
        let (acao, cor) = match copiado {
            true => ("Copiado!", tema::CERTO),
            false => ("Copiar", cores.destaque),
        };
        let onde = caixa.right_center() - vec2(16.0, 0.0);
        let (direita, fonte) = (Align2::RIGHT_CENTER, tema::forte(13.0));
        tema::escrever(p, onde, direita, acao, fonte, cor, 80.0);
        tema::foco(p, &r, tema::RAIO_LINHA);
        self.y = caixa.bottom() + 8.0;
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        if r.clicked() {
            self.ui.ctx().copy_text(valor.into());
        }
        r.clicked()
    }

    /// Um campo para colar, com o botão que cola. Devolve se a pessoa apertou Enter nele.
    fn campo(&mut self, id: &str, dica: &str, valor: &mut String, secreto: bool) -> bool {
        const BOTAO: f32 = 78.0;
        let campo = Rect::from_min_size(self.canto(), vec2(self.largura - BOTAO, 40.0));
        let p = self.ui.painter();
        p.rect_filled(campo, 20.0, tema::cores().campo);
        let dentro = campo.shrink2(vec2(18.0, 10.0));
        let id = Id::unique(("tutorial-campo", id));
        let mut enter = false;
        self.ui
            .scope_builder(UiBuilder::new().max_rect(dentro), |ui| {
                let campo = TextEdit::singleline(valor)
                    .id(id)
                    .hint_text(dica)
                    .password(secreto)
                    .frame(Frame::NONE)
                    .desired_width(dentro.width())
                    .show(ui);
                enter = campo.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            });
        let (onde, ancora) = (campo.right_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER);
        let colar = Id::unique(("colar", id));
        if tema::botao(self.ui, onde, ancora, colar, "Colar", valor.is_empty()).clicked() {
            // Quem escreve no campo é ele mesmo, quando o que foi copiado chega.
            valor.clear();
            self.ui.memory_mut(|m| m.request_focus(id));
            self.ui
                .ctx()
                .send_viewport_cmd(ViewportCommand::RequestPaste);
        }
        self.y = campo.bottom() + 10.0;
        enter
    }

    /// Um item da lista. O sinal só aparece no que dá para conferir daqui.
    fn requisito(&mut self, certo: Option<bool>, texto: &str) {
        let p = self.ui.painter();
        let desenho = Rect::from_min_size(self.canto(), Vec2::splat(20.0));
        match certo {
            Some(true) => tema::icone(p, desenho, Icone::Certo, tema::CERTO),
            Some(false) => tema::icone(p, desenho, Icone::Fechar, tema::SUMIU),
            None => {
                p.circle_filled(desenho.center(), 3.5, tema::cores().secundario);
            }
        }
        let (fonte, cor) = (tema::normal(14.5), tema::cores().texto);
        let onde = self.canto() + vec2(30.0, 0.0);
        let escrito = tema::paragrafo(p, onde, texto, fonte, cor, self.largura - 30.0, 4);
        self.y = escrito.bottom().max(self.y + 20.0) + 12.0;
    }
}

impl Tutorial {
    /// `esperando` é enquanto a pessoa autoriza no navegador.
    pub fn mostrar(&mut self, ui: &mut Ui, esperando: bool, erro: Option<&str>) -> Option<Pedido> {
        let janela = ui.max_rect();
        let tamanho = vec2(LARGURA, ALTURA).min(janela.size() - Vec2::splat(2.0 * tema::VAO));
        let cartao = Rect::from_center_size(janela.center(), tamanho);
        ui.painter()
            .rect_filled(cartao, tema::RAIO_PAINEL, tema::cores().painel);
        let dentro = cartao.shrink2(vec2(FOLGA, 0.0));
        self.topo(ui, dentro.with_max_y(cartao.top() + TOPO));

        let meio = Rect::from_min_max(
            dentro.left_top() + vec2(0.0, TOPO),
            dentro.right_bottom() - vec2(0.0, PE),
        );
        let passo = self.passo;
        let mut enter = false;
        ui.scope_builder(UiBuilder::new().max_rect(meio), |ui| {
            // Cada passo começa do alto.
            ScrollArea::vertical()
                .id_salt(("tutorial", passo as usize))
                .auto_shrink(false)
                .show(ui, |ui| enter = self.meio(ui, esperando, erro));
        });
        let pe = dentro.with_min_y(cartao.bottom() - PE);
        self.pe(ui, pe, esperando, enter)
    }

    fn topo(&self, ui: &Ui, onde: Rect) {
        let foto = Rect::from_center_size(onde.left_center() + vec2(20.0, 0.0), Vec2::splat(40.0));
        super::entrada::foto(ui, foto, 11.0);
        let (p, cores) = (ui.painter(), tema::cores());
        let (nome, fonte) = (foto.right_center() + vec2(12.0, 0.0), tema::titulo(20.0));
        let ancora = Align2::LEFT_CENTER;
        tema::escrever(p, nome, ancora, "Unjam", fonte, cores.texto, 120.0);
        // Uma barrinha para cada passo, cheia até onde a pessoa está.
        let atual = self.passo as usize;
        let (largura, vao) = (34.0, 6.0);
        let inicio = onde.right() - PASSOS.len() as f32 * (largura + vao) + vao;
        for i in 0..PASSOS.len() {
            let canto = pos2(inicio + i as f32 * (largura + vao), onde.center().y - 2.5);
            let barra = Rect::from_min_size(canto, vec2(largura, 5.0));
            let cor = if i <= atual {
                cores.destaque
            } else {
                cores.trilho
            };
            p.rect_filled(barra, 2.5, cor);
        }
        let texto = format!("Passo {} de {}", atual + 1, PASSOS.len());
        let (onde, ancora) = (pos2(inicio - 14.0, onde.center().y), Align2::RIGHT_CENTER);
        let (fonte, cor) = (tema::normal(13.0), cores.secundario);
        tema::escrever(p, onde, ancora, &texto, fonte, cor, 120.0);
    }

    /// O texto do passo e a figura. Devolve se a pessoa apertou Enter num campo.
    fn meio(&mut self, ui: &mut Ui, esperando: bool, erro: Option<&str>) -> bool {
        // A barra de rolagem fica à direita, fora do conteúdo.
        let tudo = ui.max_rect();
        let largura = tudo.width() - 12.0;
        let lado_a_lado = tudo.width() >= LADO_A_LADO;
        let figura = match self.passo {
            Passo::Comeco => Figura::Caminho,
            Passo::CriarApp => Figura::CriarApp,
            Passo::ClientId => Figura::ClientId,
            Passo::Player => Figura::Chave,
            Passo::Entrar => Figura::Autorizar,
        };
        let tamanho = figura.tamanho();
        let da_figura = match lado_a_lado {
            true => largura * 0.48,
            false => largura.min(tamanho.x),
        };
        let do_texto = if lado_a_lado {
            largura - da_figura - FOLGA
        } else {
            largura
        };
        let origem = ui.cursor().min;
        let mut coluna = Coluna {
            ui,
            x: origem.x,
            y: origem.y + 4.0,
            largura: do_texto,
        };
        if let Some(erro) = erro {
            coluna.escrever(erro, 14.0, tema::SUMIU);
        }
        let enter = self.passo_atual(&mut coluna, esperando);
        let fim = coluna.y;

        let canto = match lado_a_lado {
            true => pos2(origem.x + do_texto + FOLGA, origem.y),
            false => pos2(origem.x, fim + 6.0),
        };
        let espaco = Rect::from_min_size(canto, tamanho * (da_figura / tamanho.x));
        figuras::desenhar(ui, espaco, figura);
        let tudo = espaco.with_min_x(origem.x);
        let tudo = tudo.with_min_y(origem.y);
        ui.advance_cursor_after_rect(tudo.with_max_y(espaco.bottom().max(fim) + 4.0));
        enter
    }

    fn passo_atual(&mut self, c: &mut Coluna, esperando: bool) -> bool {
        match self.passo {
            Passo::Comeco => self.comeco(c),
            Passo::CriarApp => self.criar_app(c),
            Passo::ClientId => return self.colar_client_id(c),
            Passo::Player => return self.colar_chave(c),
            Passo::Entrar => self.entrar(c, esperando),
        }
        false
    }

    fn comeco(&mut self, c: &mut Coluna) {
        c.titulo("Vamos preparar o Unjam");
        c.dizer(
            "O Spotify pede que cada pessoa crie as próprias chaves. É de graça, você faz uma vez \
             só, e aqui tem o link e a imagem de cada passo.",
        );
        c.y += 4.0;
        c.dizer("O que você precisa ter:");
        c.requisito(None, "Uma conta Spotify Premium.");
        if self.tem_spotify {
            c.requisito(Some(true), "O Spotify instalado neste PC. Já está aqui!");
        } else {
            c.requisito(
                Some(false),
                "O Spotify instalado neste PC. Não achei ele aqui.",
            );
            c.link("Baixar o Spotify", BAIXAR_SPOTIFY, false);
        }
    }

    fn criar_app(&mut self, c: &mut Coluna) {
        c.titulo("Crie o seu app no Spotify");
        c.dizer("Abra a página, entre na sua conta e preencha igual à imagem.");
        c.link("Abrir a página do Spotify", CRIAR_APP, true);
        for (i, (nome, valor)) in [
            ("App name", figuras::NOME),
            ("App description", figuras::DESCRICAO),
            ("Redirect URI", REDIRECT_URI),
        ]
        .into_iter()
        .enumerate()
        {
            self.copiar(c, Some(i + 1), nome, valor);
        }
        c.y += 4.0;
        c.instrucao(4, "Clique em “Add”, ao lado do endereço.");
        c.instrucao(5, "Marque a caixa dos termos.");
        c.instrucao(6, "Clique em “Save”.");
        c.dica(
            "“Website” pode ficar vazio. Abriu uma lista de apps? Clique em “Create app”. Se \
             aparecer “Web API”, marque também.",
        );
    }

    fn copiar(&mut self, c: &mut Coluna, numero: Option<usize>, nome: &'static str, valor: &str) {
        let agora = c.ui.input(|i| i.time);
        let falta = match self.copiado {
            Some((qual, em)) if qual == nome => COPIADO - (agora - em),
            _ => 0.0,
        };
        if falta > 0.0 {
            let espera = Duration::from_secs_f64(falta);
            c.ui.ctx().request_repaint_after(espera);
        }
        if c.copiar(numero, nome, valor, falta > 0.0) {
            self.copiado = Some((nome, agora));
        }
    }

    fn colar_client_id(&mut self, c: &mut Coluna) -> bool {
        c.titulo("Copie o Client ID");
        c.dizer("Ele fica na página do app que você acabou de criar.");
        c.instrucao(
            1,
            "Clique no quadradinho ao lado do “Client ID” para copiar.",
        );
        c.instrucao(2, "Volte aqui e clique em “Colar”.");
        c.y += 4.0;
        let enter = c.campo("client-id", "Client ID", &mut self.client_id, false);
        let certo = e_client_id(&self.client_id);
        if certo {
            c.requisito(Some(true), "Certo!");
        } else if self.reclamar || self.client_id.trim().len() >= 32 {
            let texto = "Isso não é um Client ID: ele tem 32 letras e números. Copie de novo.";
            c.escrever(texto, 13.5, tema::SUMIU);
        }
        c.dica("O “Client secret” não é preciso. Não mande ele para ninguém.");
        c.link("Fechei a página, abrir de novo", MEUS_APPS, false);
        enter
    }

    fn colar_chave(&mut self, c: &mut Coluna) -> bool {
        c.titulo("Crie a chave do player");
        c.dizer(
            "Com ela, o Unjam toca com o Spotify fechado. Dá para pular agora e fazer depois, pelo \
             painel da fila.",
        );
        c.link("Abrir a página da chave", PAGINA_DA_CHAVE, true);
        c.instrucao(1, "Se ele pedir, aceite os termos. Depois, gere a chave.");
        c.instrucao(2, "Copie a chave que aparecer.");
        c.instrucao(3, "Volte aqui e clique em “Colar”.");
        c.y += 4.0;
        let enter = c.campo("chave", "Chave do player", &mut self.chave, true);
        if parece_chave(&self.chave) {
            c.requisito(Some(true), "Chave recebida!");
        } else if self.reclamar || !self.chave.trim().is_empty() {
            let texto = "Isso não parece uma chave. Copie de novo da página do Spotify.";
            c.escrever(texto, 13.5, tema::SUMIU);
        }
        c.dica("Ela é como uma senha: fica só neste PC. Não mande para ninguém.");
        enter
    }

    fn entrar(&mut self, c: &mut Coluna, esperando: bool) {
        if !esperando {
            c.titulo("Agora é só entrar");
            c.dizer("O Spotify vai abrir no navegador e perguntar se você deixa o Unjam entrar.");
            c.instrucao(
                1,
                "Clique no botão de aceitar. Depois, pode voltar para cá.",
            );
            if !self.chave.trim().is_empty() {
                c.dica(
                    "Em seguida, o Unjam baixa o player e abre o Spotify uma vez, para ligar o \
                     player à sua conta.",
                );
            }
            return;
        }
        c.titulo("Esperando você aceitar…");
        c.dizer("A página do Spotify abriu no navegador. Aceite por lá, e o Unjam entra sozinho.");
        c.y += 4.0;
        c.dizer("Deu erro no navegador?");
        c.dica(
            "“Invalid redirect URI”: o endereço do passo 2 ficou diferente. Na página do seu app, \
             clique em “Edit”, cole de novo, clique em “Add” e salve.",
        );
        self.copiar(c, None, "Redirect URI", REDIRECT_URI);
        c.y += 6.0;
        c.link("Abrir os meus apps", MEUS_APPS, false);
        c.dica("“Invalid client”: o Client ID está errado. Clique em “Voltar” e copie de novo.");
    }

    fn pe(&mut self, ui: &Ui, onde: Rect, esperando: bool, enter: bool) -> Option<Pedido> {
        let atual = self.passo as usize;
        let voltar = atual > 0 && {
            let (id, ancora) = (Id::unique("tutorial-voltar"), Align2::LEFT_CENTER);
            tema::botao(ui, onde.left_center(), ancora, id, "Voltar", false).clicked()
        };
        if voltar {
            self.reclamar = false;
            if esperando {
                return Some(Pedido::Desistir);
            }
            self.passo = PASSOS[atual - 1];
            return None;
        }
        if esperando {
            return None;
        }
        let pular = self.passo == Passo::Player && self.chave.trim().is_empty();
        let texto = match self.passo {
            Passo::Comeco => "Começar",
            Passo::CriarApp => "Já criei o app",
            Passo::Player if pular => "Pular por enquanto",
            Passo::ClientId | Passo::Player => "Continuar",
            Passo::Entrar => "Entrar com o Spotify",
        };
        let (id, ancora) = (Id::unique("tutorial-seguir"), Align2::RIGHT_CENTER);
        let seguir = tema::botao(ui, onde.right_center(), ancora, id, texto, !pular).clicked();
        if !seguir && !(enter && !pular) {
            return None;
        }
        let certo = match self.passo {
            Passo::ClientId => e_client_id(&self.client_id),
            Passo::Player => pular || parece_chave(&self.chave),
            _ => true,
        };
        self.reclamar = !certo;
        if !certo {
            return None;
        }
        if self.passo == Passo::Entrar {
            return Some(Pedido::Entrar(self.client_id.trim().to_string()));
        }
        self.passo = PASSOS[atual + 1];
        ui.ctx().request_repaint();
        None
    }
}

fn e_client_id(texto: &str) -> bool {
    let id = texto.trim();
    id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())
}
