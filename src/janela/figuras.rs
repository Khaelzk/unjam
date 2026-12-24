//! As figuras do passo a passo: as páginas do Spotify, com números onde a pessoa mexe. Duas são
//! fotos do site, já preenchidas com o exemplo; as outras são desenhadas, nas cores do site.
use super::capas::NITIDA;
use super::tema::{self, Icone};
use eframe::egui::{
    Align2, Color32, ColorImage, CornerRadius, FontId, Id, Painter, Pos2, Rect, Role, Sense,
    Stroke, StrokeKind, TextureHandle, Ui, Vec2, WidgetInfo, epaint::RectShape, pos2, vec2,
};

/// As fotos das páginas. O que está escrito nelas tem que ser o mesmo que o app manda copiar.
const FOTO_CRIAR_APP: &[u8] = include_bytes!("../../ui/criar-app.png");
const FOTO_CLIENT_ID: &[u8] = include_bytes!("../../ui/client-id.png");

/// O tamanho em que as figuras são pensadas; na janela elas crescem ou encolhem por igual.
const TAMANHO: Vec2 = vec2(460.0, 476.0);
/// A altura da barra do navegador, no alto da figura.
const BARRA: f32 = 32.0;
/// O que a pessoa põe no formulário.
pub const NOME: &str = "Unjam";
pub const DESCRICAO: &str = "Meu player de música";

const PAGINA: Color32 = Color32::WHITE;
const CAIXA: Color32 = Color32::from_rgb(0xf5, 0xf5, 0xf5);
const LETRA: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
const CLARA: Color32 = Color32::from_rgb(0x6a, 0x6a, 0x6a);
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

impl Figura {
    pub fn tamanho(self) -> Vec2 {
        // As medidas das fotos, em pontos da imagem.
        let foto = match self {
            Figura::CriarApp => vec2(678.0, 754.0),
            Figura::ClientId => vec2(717.0, 622.0),
            _ => return TAMANHO,
        };
        vec2(TAMANHO.x, BARRA + foto.y * TAMANHO.x / foto.x)
    }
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
    let r = ui.interact(onde, Id::unique(nome), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Image, true, nome));
    let f = Folha {
        p: ui.painter().clone(),
        canto: onde.min,
        tamanho: figura.tamanho(),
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

/// Desenha com as medidas de `Figura::tamanho`.
struct Folha {
    p: Painter,
    canto: Pos2,
    tamanho: Vec2,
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
        let tudo = self.espaco(0.0, 0.0, self.tamanho.x, self.tamanho.y);
        self.cheia(tudo, 14.0, pagina);
        let alto = self.espaco(0.0, 0.0, TAMANHO.x, BARRA);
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

    /// Põe a foto de uma página embaixo da barra do navegador. Devolve quanto vale, na figura, um
    /// ponto da foto.
    fn foto(&self, nome: &'static str, bytes: &[u8]) -> f32 {
        let (ctx, id) = (self.p.ctx(), Id::unique(nome));
        let guardada = ctx.data(|d| d.get_temp::<TextureHandle>(id));
        let foto = guardada.unwrap_or_else(|| {
            let imagem = image::load_from_memory(bytes).expect("a foto vem junto com o app");
            let imagem = imagem.to_rgba8();
            let lados = [imagem.width() as usize, imagem.height() as usize];
            let imagem = ColorImage::from_rgba_unmultiplied(lados, &imagem);
            let foto = ctx.load_texture(nome, imagem, NITIDA);
            ctx.data_mut(|d| d.insert_temp(id, foto.clone()));
            foto
        });
        let onde = self.espaco(0.0, BARRA, TAMANHO.x, self.tamanho.y - BARRA);
        let canto = (14.0 * self.escala) as u8;
        let cantos = CornerRadius {
            nw: 0,
            ne: 0,
            sw: canto,
            se: canto,
        };
        let tudo = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        let foto_inteira = RectShape::filled(onde, cantos, Color32::WHITE);
        self.p.add(foto_inteira.with_texture(foto.id(), tudo));
        TAMANHO.x / foto.resolution_vec2().x
    }

    fn botao(&self, onde: Rect, texto: &str, fundo: Color32, cor: Color32) {
        self.cheia(onde, 100.0, fundo);
        let meio = Align2::CENTER_CENTER;
        self.texto(onde.center(), meio, texto, tema::forte(11.5), cor);
    }

    fn criar_app(&self) {
        self.navegador("developer.spotify.com/dashboard/create", PAGINA);
        let ponto = self.foto("foto-criar-app", FOTO_CRIAR_APP);
        // Onde está cada coisa na foto: esquerda, alto, largura, altura e o arredondado.
        for (qual, [x, y, largura, altura, raio]) in [
            (1, [44.0, 212.0, 590.0, 38.0, 3.0]),
            (2, [44.0, 285.0, 590.0, 53.0, 3.0]),
            (4, [570.0, 556.0, 63.0, 38.0, 19.0]),
            (3, [44.0, 556.0, 517.0, 38.0, 3.0]),
            (5, [43.0, 651.0, 13.0, 13.0, 3.0]),
            (6, [24.0, 704.0, 80.0, 38.0, 19.0]),
        ] {
            let [x, y, largura, altura] = [x, y, largura, altura].map(|v| v * ponto);
            let onde = self.espaco(x, BARRA + y, largura, altura);
            self.marca(onde, raio * ponto, qual);
        }
    }

    fn client_id(&self) {
        self.navegador("developer.spotify.com/dashboard", PAGINA);
        let ponto = self.foto("foto-client-id", FOTO_CLIENT_ID);
        let [x, y, lado] = [660.0, 417.0, 32.0].map(|v| v * ponto);
        let copiar = self.espaco(x, BARRA + y, lado, lado);
        self.marca(copiar, 4.0, 1);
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
