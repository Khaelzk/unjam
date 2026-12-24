//! As figuras do passo a passo: as páginas do Spotify desenhadas, com números onde a pessoa mexe.
//! As cores são as do site, e não as do tema, para a pessoa reconhecer a página.
use super::tema::{self, Icone};
use crate::auth::REDIRECT_URI;
use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind,
    Ui, Vec2, WidgetInfo, vec2,
};

/// O tamanho em que as figuras são pensadas; na janela elas crescem ou encolhem por igual.
pub const TAMANHO: Vec2 = vec2(460.0, 476.0);
/// O que a pessoa põe no formulário.
pub const NOME: &str = "Unjam";
pub const DESCRICAO: &str = "Meu player de música";

const PAGINA: Color32 = Color32::WHITE;
const CAIXA: Color32 = Color32::from_rgb(0xf5, 0xf5, 0xf5);
const LETRA: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
const CLARA: Color32 = Color32::from_rgb(0x6a, 0x6a, 0x6a);
const LINHA: Color32 = Color32::from_rgb(0x7c, 0x7c, 0x7c);
const ROXO: Color32 = Color32::from_rgb(0x3a, 0x0c, 0xf2);
const LILAS: Color32 = Color32::from_rgb(0xe5, 0xdc, 0xfd);
const VERDE: Color32 = Color32::from_rgb(0x1e, 0xd7, 0x60);
const NOITE: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);

#[derive(Clone, Copy)]
pub enum Figura {
    Caminho,
    CriarApp,
    ClientId,
    Chave,
    Autorizar,
}

/// Uma bolinha com número, igual no texto e na figura.
pub fn numero(p: &Painter, centro: Pos2, raio: f32, numero: usize) {
    p.circle_filled(centro, raio, tema::ERRO);
    let (meio, fonte) = (Align2::CENTER_CENTER, tema::forte(raio * 1.15));
    let texto = numero.to_string();
    tema::escrever(p, centro, meio, &texto, fonte, Color32::WHITE, 40.0);
}

pub fn desenhar(ui: &Ui, onde: Rect, figura: Figura) {
    let nome = match figura {
        Figura::Caminho => "Figura: os três passos",
        Figura::CriarApp => "Figura: a página Create app preenchida",
        Figura::ClientId => "Figura: onde fica o Client ID",
        Figura::Chave => "Figura: a página da chave do player",
        Figura::Autorizar => "Figura: a página de aceitar",
    };
    let r = ui.interact(onde, eframe::egui::Id::unique(nome), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Image, true, nome));
    let f = Folha {
        p: ui.painter().clone(),
        canto: onde.min,
        escala: onde.width() / TAMANHO.x,
    };
    match figura {
        Figura::Caminho => f.caminho(),
        Figura::CriarApp => f.criar_app(),
        Figura::ClientId => f.client_id(),
        Figura::Chave => f.chave(),
        Figura::Autorizar => f.autorizar(),
    }
}

/// Desenha com as medidas de `TAMANHO`.
struct Folha {
    p: Painter,
    canto: Pos2,
    escala: f32,
}

impl Folha {
    fn em(&self, x: f32, y: f32) -> Pos2 {
        self.canto + vec2(x, y) * self.escala
    }

    fn espaco(&self, x: f32, y: f32, largura: f32, altura: f32) -> Rect {
        Rect::from_min_size(self.em(x, y), vec2(largura, altura) * self.escala)
    }

    fn cheia(&self, onde: Rect, raio: f32, cor: Color32) {
        self.p.rect_filled(onde, raio * self.escala, cor);
    }

    fn contorno(&self, onde: Rect, raio: f32, cor: Color32) {
        let traco = Stroke::new(self.escala.max(1.0), cor);
        let dentro = StrokeKind::Inside;
        self.p.rect_stroke(onde, raio * self.escala, traco, dentro);
    }

    fn texto(&self, onde: Pos2, ancora: Align2, texto: &str, fonte: FontId, cor: Color32) {
        let fonte = FontId::new(fonte.size * self.escala, fonte.family);
        tema::escrever(&self.p, onde, ancora, texto, fonte, cor, 1000.0);
    }

    fn a_esquerda(&self, x: f32, y: f32, texto: &str, fonte: FontId, cor: Color32) {
        self.texto(self.em(x, y), Align2::LEFT_CENTER, texto, fonte, cor);
    }

    /// Chama a atenção para um pedaço da página.
    fn marca(&self, onde: Rect, raio: f32, qual: usize) {
        let onde = onde.expand(3.0 * self.escala);
        let traco = Stroke::new(2.4 * self.escala, tema::ERRO);
        let raio = (raio + 3.0) * self.escala;
        self.p.rect_stroke(onde, raio, traco, StrokeKind::Outside);
        // Ao lado do que é pequeno, no canto do que é grande: sem tapar o que está escrito.
        let centro = match onde.width() < 24.0 * self.escala {
            true => onde.left_center() - vec2(9.0, 0.0) * self.escala,
            false => onde.right_top(),
        };
        numero(&self.p, centro, 10.0 * self.escala, qual);
    }

    /// A janela do navegador, com o endereço no alto.
    fn navegador(&self, endereco: &str, pagina: Color32) {
        let tudo = self.espaco(0.0, 0.0, TAMANHO.x, TAMANHO.y);
        self.cheia(tudo, 14.0, pagina);
        let alto = self.espaco(0.0, 0.0, TAMANHO.x, 32.0);
        let canto = (14.0 * self.escala) as u8;
        let cantos = CornerRadius {
            nw: canto,
            ne: canto,
            sw: 0,
            se: 0,
        };
        let cinza = Color32::from_rgb(0xdd, 0xde, 0xe2);
        self.p.rect_filled(alto, cantos, cinza);
        for i in 0..3 {
            let bolinha = self.em(18.0 + 14.0 * i as f32, 16.0);
            let cor = Color32::from_rgb(0xb4, 0xb6, 0xbd);
            self.p.circle_filled(bolinha, 4.0 * self.escala, cor);
        }
        self.cheia(self.espaco(66.0, 6.0, 376.0, 20.0), 10.0, Color32::WHITE);
        self.a_esquerda(78.0, 16.0, endereco, tema::normal(11.0), CLARA);
    }

    fn marcado(&self, x: f32, y: f32, texto: &str, sim: bool) -> Rect {
        let quadrado = self.espaco(x, y - 6.0, 12.0, 12.0);
        if sim {
            self.cheia(quadrado, 2.5, ROXO);
            tema::icone(&self.p, quadrado, Icone::Certo, Color32::WHITE);
        } else {
            self.contorno(quadrado, 2.5, LINHA);
        }
        self.a_esquerda(x + 19.0, y, texto, tema::normal(10.5), LETRA);
        quadrado
    }

    fn botao(&self, onde: Rect, texto: &str, fundo: Color32, cor: Color32) {
        self.cheia(onde, 100.0, fundo);
        let meio = Align2::CENTER_CENTER;
        self.texto(onde.center(), meio, texto, tema::forte(11.5), cor);
    }

    fn criar_app(&self) {
        self.navegador("developer.spotify.com/dashboard/create", PAGINA);
        self.a_esquerda(22.0, 55.0, "Create app", tema::titulo(20.0), LETRA);
        let mut y = 76.0;
        for (nome, valor, qual) in [
            ("App name *", NOME, 1),
            ("App description *", DESCRICAO, 2),
            ("Website", "", 0),
            ("Redirect URI *", REDIRECT_URI, 3),
        ] {
            self.cheia(self.espaco(20.0, y, 420.0, 54.0), 4.0, CAIXA);
            self.a_esquerda(30.0, y + 9.5, nome, tema::forte(10.0), LETRA);
            let campo = self.espaco(30.0, y + 23.0, 400.0, 24.0);
            self.cheia(campo, 3.0, Color32::WHITE);
            self.contorno(campo, 3.0, LINHA);
            self.a_esquerda(40.0, y + 34.5, valor, tema::normal(11.5), LETRA);
            if qual > 0 {
                self.marca(campo, 3.0, qual);
            } else {
                let vazio = "(deixe vazio)";
                self.a_esquerda(40.0, y + 34.5, vazio, tema::normal(11.0), CLARA);
            }
            y += 60.0;
        }
        self.cheia(self.espaco(20.0, y, 420.0, 70.0), 4.0, CAIXA);
        let pergunta = "Which API/SDKs are you planning to use?";
        self.a_esquerda(30.0, y + 12.0, pergunta, tema::forte(10.0), LETRA);
        let web = self.marcado(34.0, y + 32.0, "Web API", true);
        self.marcado(34.0, y + 53.0, "Web Playback SDK", false);
        self.marcado(240.0, y + 32.0, "Ads API", false);
        self.marcado(240.0, y + 53.0, "iOS", false);
        self.marca(web, 2.5, 4);
        y += 76.0;
        self.cheia(self.espaco(20.0, y, 420.0, 30.0), 4.0, CAIXA);
        let termos = "I understand and agree with Spotify's Developer Terms…";
        let termos = self.marcado(34.0, y + 15.0, termos, true);
        self.marca(termos, 2.5, 4);
        y += 39.0;
        let salvar = self.espaco(22.0, y, 66.0, 28.0);
        self.botao(salvar, "Save", ROXO, Color32::WHITE);
        self.a_esquerda(112.0, y + 14.0, "Cancel", tema::medio(11.5), CLARA);
        self.marca(salvar, 14.0, 5);
    }

    fn client_id(&self) {
        self.navegador("developer.spotify.com/dashboard", PAGINA);
        // Em cima, a página do app; embaixo, a que abre no "Settings".
        let foto = self.espaco(22.0, 52.0, 26.0, 26.0);
        self.cheia(foto, 6.0, ROXO);
        let (meio, branco) = (Align2::CENTER_CENTER, Color32::WHITE);
        self.texto(foto.center(), meio, "U", tema::forte(14.0), branco);
        self.a_esquerda(58.0, 65.0, "Home", tema::titulo(19.0), LETRA);
        let ajustes = self.espaco(352.0, 50.0, 84.0, 30.0);
        self.contorno(ajustes, 15.0, ROXO);
        self.texto(ajustes.center(), meio, "Settings", tema::forte(11.5), ROXO);
        self.marca(ajustes, 15.0, 1);
        let vazio = self.espaco(22.0, 94.0, 416.0, 56.0);
        self.cheia(vazio, 6.0, CAIXA);
        self.texto(vazio.center(), meio, "No data", tema::forte(12.0), LETRA);

        let risco = self.espaco(0.0, 166.0, TAMANHO.x, 1.0);
        self.cheia(risco, 0.0, Color32::from_gray(0xdd));
        self.a_esquerda(22.0, 192.0, "Settings", tema::titulo(19.0), LETRA);
        let abas = [("Basic Information", 22.0), ("User Management", 140.0)];
        for (i, (aba, x)) in abas.into_iter().enumerate() {
            let cor = if i == 0 { LETRA } else { CLARA };
            self.a_esquerda(x, 220.0, aba, tema::forte(10.5), cor);
        }
        self.cheia(self.espaco(22.0, 230.0, 92.0, 2.0), 1.0, LETRA);

        self.contorno(self.espaco(22.0, 246.0, 416.0, 118.0), 6.0, ROXO);
        self.a_esquerda(34.0, 263.0, "Client ID", tema::medio(11.0), LETRA);
        self.cheia(self.espaco(34.0, 275.0, 392.0, 32.0), 3.0, LILAS);
        let exemplo = "0a1b2c3d4e5f60718293a4b5c6d7e8f9";
        self.a_esquerda(44.0, 291.0, exemplo, tema::forte(12.0), LETRA);
        let copiar = self.espaco(282.0, 279.0, 24.0, 24.0);
        for (x, y) in [(291.0, 283.0), (286.0, 288.0)] {
            let folha = self.espaco(x, y, 11.0, 11.0);
            self.cheia(folha, 1.5, LILAS);
            self.contorno(folha, 1.5, ROXO);
        }
        self.marca(copiar, 4.0, 2);
        self.a_esquerda(34.0, 324.0, "App Status", tema::medio(11.0), LETRA);
        self.a_esquerda(34.0, 346.0, "View client secret", tema::normal(11.0), ROXO);
        let aviso = "não precisa deste";
        self.a_esquerda(140.0, 346.0, aviso, tema::normal(10.5), CLARA);

        self.contorno(self.espaco(22.0, 376.0, 416.0, 82.0), 6.0, ROXO);
        for (i, (nome, valor)) in [("App name", NOME), ("Redirect URIs", REDIRECT_URI)]
            .into_iter()
            .enumerate()
        {
            let y = 396.0 + 32.0 * i as f32;
            self.a_esquerda(34.0, y + 2.0, nome, tema::medio(11.0), LETRA);
            self.cheia(self.espaco(130.0, y - 10.0, 296.0, 24.0), 3.0, LILAS);
            self.a_esquerda(140.0, y + 2.0, valor, tema::forte(11.0), LETRA);
        }
    }

    fn chave(&self) {
        self.navegador("developer.spotify.com/dashboard/soloist", PAGINA);
        let titulo = "Spotify Soloist API Key";
        self.a_esquerda(22.0, 66.0, titulo, tema::titulo(20.0), LETRA);
        self.cheia(self.espaco(22.0, 92.0, 416.0, 150.0), 6.0, CAIXA);
        // Só a ideia do texto da página.
        for (y, largura) in [(116.0, 360.0), (132.0, 330.0), (148.0, 210.0)] {
            let cinza = Color32::from_gray(0xd8);
            self.cheia(self.espaco(40.0, y, largura, 7.0), 3.5, cinza);
        }
        let gerar = self.espaco(40.0, 184.0, 150.0, 34.0);
        self.botao(gerar, "Generate API key", ROXO, Color32::WHITE);
        self.marca(gerar, 17.0, 1);

        self.contorno(self.espaco(22.0, 268.0, 416.0, 100.0), 6.0, ROXO);
        self.a_esquerda(40.0, 290.0, "API key", tema::medio(11.5), LETRA);
        let campo = self.espaco(40.0, 306.0, 380.0, 38.0);
        self.cheia(campo, 3.0, LILAS);
        for i in 0..22 {
            let ponto = self.em(56.0 + 12.0 * i as f32, 325.0);
            self.p.circle_filled(ponto, 3.0 * self.escala, LETRA);
        }
        for (x, y) in [(396.0, 315.0), (390.0, 321.0)] {
            let folha = self.espaco(x, y, 13.0, 13.0);
            self.cheia(folha, 1.5, LILAS);
            self.contorno(folha, 1.5, ROXO);
        }
        self.marca(self.espaco(386.0, 312.0, 27.0, 26.0), 4.0, 2);
        let aviso = "A página pode ser um pouco diferente deste desenho.";
        self.a_esquerda(22.0, 400.0, aviso, tema::normal(11.0), CLARA);
    }

    fn autorizar(&self) {
        self.navegador("accounts.spotify.com/authorize", NOITE);
        let meio = Align2::CENTER_CENTER;
        let no_meio = |y: f32, texto: &str, fonte: FontId, cor: Color32| {
            self.texto(self.em(TAMANHO.x / 2.0, y), meio, texto, fonte, cor);
        };
        let claro = Color32::from_gray(0xb3);
        no_meio(92.0, NOME, tema::titulo(24.0), Color32::WHITE);
        no_meio(122.0, "quer entrar na sua conta", tema::normal(12.5), claro);
        self.cheia(
            self.espaco(70.0, 150.0, 320.0, 150.0),
            10.0,
            Color32::from_gray(0x22),
        );
        for (i, texto) in [
            "Ver o que está tocando",
            "Tocar, pausar e pular",
            "Ver as suas músicas e playlists",
            "Curtir músicas e criar playlists",
        ]
        .into_iter()
        .enumerate()
        {
            let y = 174.0 + 34.0 * i as f32;
            let certo = self.espaco(88.0, y - 8.0, 16.0, 16.0);
            tema::icone(&self.p, certo, Icone::Certo, VERDE);
            self.a_esquerda(114.0, y, texto, tema::normal(12.5), Color32::WHITE);
        }
        let aceitar = self.espaco(130.0, 326.0, 200.0, 42.0);
        self.botao(aceitar, "Agree", VERDE, NOITE);
        self.marca(aceitar, 21.0, 1);
        no_meio(396.0, "Cancel", tema::forte(12.0), Color32::WHITE);
        let aviso = "Pode aparecer em português, como “Aceito” ou “Concordo”.";
        no_meio(440.0, aviso, tema::normal(11.0), claro);
    }

    /// O resumo do começo, este sim nas cores do tema.
    fn caminho(&self) {
        let cores = tema::cores();
        let passos = [
            (
                Icone::Mais,
                "Criar o seu app",
                "É o que deixa o Unjam ver as suas músicas.",
            ),
            (
                Icone::Tocar,
                "Criar a chave do player",
                "É o que toca com o Spotify fechado.",
            ),
            (
                Icone::Certo,
                "Entrar na sua conta",
                "Um clique, e está pronto.",
            ),
        ];
        for (i, (icone, titulo, texto)) in passos.into_iter().enumerate() {
            let y = 12.0 + 128.0 * i as f32;
            let caixa = self.espaco(0.0, y, TAMANHO.x, 112.0);
            self.cheia(caixa, tema::RAIO_CAIXA, cores.realce);
            let centro = self.em(58.0, y + 56.0);
            self.p
                .circle_filled(centro, 30.0 * self.escala, cores.destaque);
            let desenho = Rect::from_center_size(centro, Vec2::splat(28.0 * self.escala));
            tema::icone(&self.p, desenho, icone, tema::ESCURO);
            self.a_esquerda(110.0, y + 44.0, titulo, tema::forte(17.0), cores.texto);
            self.a_esquerda(110.0, y + 70.0, texto, tema::normal(13.0), cores.secundario);
        }
    }
}
