//! Cores, letras, ícones e os botões que se repetem pela janela.
use super::paletas::{self, PALETAS, Paleta};
use crate::preferencias::Preferencias;
use eframe::egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
use eframe::egui::epaint::RectShape;
use eframe::egui::epaint::text::{FontTweak, VariationCoords};
use eframe::egui::{
    Align2, Color32, ColorImage, Context, CornerRadius, CursorIcon, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Galley, Id, Margin, Mesh, Painter, Pos2, Rect, Response, RichText,
    Role, Sense, Shape, SizeHint, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
    WidgetInfo, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// O espaço entre um painel e outro, e entre eles e a borda da janela.
pub const VAO: f32 = 8.0;
pub const RAIO_PAINEL: f32 = 16.0;
/// Caixas de recado, atalhos grandes e cartões.
pub const RAIO_CAIXA: f32 = 14.0;
/// O realce de uma linha com o mouse em cima.
pub const RAIO_LINHA: f32 = 12.0;

/// Texto e ícones em cima da cor de destaque ou do branco.
pub const ESCURO: Color32 = Color32::from_rgb(0x0f, 0x11, 0x14);
pub const CERTO: Color32 = Color32::from_rgb(0x5f, 0xd6, 0xa0);
pub const SUMIU: Color32 = Color32::from_rgb(0xff, 0xb4, 0xa8);
/// Um defeito é vermelho em qualquer tema.
pub const ERRO: Color32 = Color32::from_rgb(0xff, 0x4d, 0x4f);

/// Quanto uma cor precisa se separar do fundo para dar para ler.
const CONTRASTE: f32 = 4.5;
/// Quanto o painel cobre do céu estrelado.
const VIDRO: f32 = 0.6;

/// As cores que mudam com o tema.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cores {
    /// O que aparece entre os painéis.
    pub janela: Color32,
    pub painel: Color32,
    /// O que preenche os painéis: com estrelas, deixa ver o céu.
    pub vidro: Color32,
    /// O alto e o pé do céu.
    pub ceu: [Color32; 2],
    pub realce: Color32,
    pub escolhido: Color32,
    pub campo: Color32,
    pub botao: Color32,
    pub botao_realce: Color32,
    pub sem_capa: Color32,
    pub traco: Color32,
    pub trilho: Color32,
    pub texto: Color32,
    pub secundario: Color32,
    pub destaque: Color32,
    pub destaque_realce: Color32,
}

impl Cores {
    /// `cor` é a de destaque que a pessoa escolheu no lugar da do tema.
    pub fn novas(paleta: &Paleta, cor: Option<[u8; 3]>, estrelas: bool) -> Cores {
        let escolhida = cor.map_or(paleta.destaque, |[r, g, b]| Color32::from_rgb(r, g, b));
        let painel = match paleta.tingida {
            true => {
                let (matiz, viveza, _) = para_hsv(escolhida);
                de_hsv((matiz, 0.44 * viveza, 0.13))
            }
            false => paleta.painel,
        };
        // Do painel para o texto, cada degrau um pouco mais claro.
        let degrau = |quanto| painel.lerp_to_gamma(paleta.texto, quanto);
        let campo = degrau(0.055);
        // Aparece no painel, e o que é escrito em cima dela também aparece.
        let mut destaque = legivel(legivel(escolhida, painel), ESCURO);
        let mut secundario = legivel(paleta.secundario, campo);
        let janela = painel.lerp_to_gamma(Color32::BLACK, 0.6);
        let mut vidro = painel;
        let ceu = [janela, painel.lerp_to_gamma(destaque, 0.24)];
        if estrelas {
            vidro = painel.gamma_multiply(VIDRO);
            // O pior lugar para ler é o pé da janela, onde o céu é mais claro.
            let atras = ceu[1].lerp_to_gamma(painel, VIDRO);
            destaque = legivel(destaque, atras);
            secundario = legivel(secundario, atras);
        }
        Cores {
            janela,
            painel,
            vidro,
            ceu,
            realce: degrau(0.05),
            escolhido: degrau(0.08),
            campo,
            botao: degrau(0.095),
            botao_realce: degrau(0.14),
            sem_capa: degrau(0.1),
            traco: degrau(0.1),
            trilho: degrau(0.19),
            texto: paleta.texto,
            secundario,
            destaque,
            destaque_realce: destaque.lerp_to_gamma(Color32::WHITE, 0.2),
        }
    }
}

/// Clareia a cor até ela aparecer bem em cima do fundo.
fn legivel(mut cor: Color32, fundo: Color32) -> Color32 {
    while contraste(cor, fundo) < CONTRASTE {
        cor = cor.lerp_to_gamma(Color32::WHITE, 0.06);
    }
    cor
}

/// Uma cor de destaque de fora do tema, clareada até aparecer no painel e no que vai em cima dela.
pub fn destacar(cor: Color32) -> Color32 {
    legivel(legivel(cor, cores().painel), ESCURO)
}

thread_local! {
    /// A janela e os painéis flutuantes desenham cada um na sua linha de execução.
    static CORES: Cell<Cores> = Cell::new(Cores::novas(&PALETAS[0], None, false));
}

/// As do tema de agora.
pub fn cores() -> Cores {
    CORES.get()
}

/// Matiz, viveza e brilho, de 0 a 1.
pub fn para_hsv(cor: Color32) -> (f32, f32, f32) {
    let [r, g, b, _] = cor.to_array();
    hsv_from_rgb([r, g, b].map(|c| f32::from(c) / 255.0))
}

pub fn de_hsv(hsv: (f32, f32, f32)) -> Color32 {
    let [r, g, b] = rgb_from_hsv(hsv).map(|c| (c * 255.0).round() as u8);
    Color32::from_rgb(r, g, b)
}

/// Quanta luz os olhos veem numa cor com canais de 0 a 255.
pub fn luz(cor: [f32; 3]) -> f32 {
    let [r, g, b] = cor.map(|c| match c / 255.0 {
        v if v <= 0.04045 => v / 12.92,
        v => ((v + 0.055) / 1.055).powf(2.4),
    });
    r * 0.2126 + g * 0.7152 + b * 0.0722
}

/// De 1, iguais, a 21, preto no branco.
fn contraste(a: Color32, b: Color32) -> f32 {
    let [a, b] = [a, b].map(|c| {
        let [r, g, b, _] = c.to_array();
        luz([r, g, b].map(f32::from)) + 0.05
    });
    a.max(b) / a.min(b)
}

/// O arredondado de uma capa acompanha o tamanho dela.
pub fn raio_capa(lado: f32) -> f32 {
    (lado * 0.22).min(16.0)
}

/// Arredonda um painel já desenhado, cobrindo os cantos com a cor que está atrás dele.
pub fn arredondar(p: &Painter, painel: Rect, atras: impl Fn(Pos2) -> Color32) {
    const PARTES: u32 = 14;
    let miolo = painel.shrink(RAIO_PAINEL);
    for (canto, centro, inicio) in [
        (painel.left_top(), miolo.left_top(), 0.5),
        (painel.right_top(), miolo.right_top(), 0.75),
        (painel.right_bottom(), miolo.right_bottom(), 0.0),
        (painel.left_bottom(), miolo.left_bottom(), 0.25),
    ] {
        let cor = atras(canto);
        let mut malha = Mesh::default();
        malha.colored_vertex(canto, cor);
        for i in 0..=PARTES {
            let volta = inicio + 0.25 * i as f32 / PARTES as f32;
            let raio = Vec2::angled(volta * std::f32::consts::TAU);
            // Um ponto de passagem entre o painel e o fundo, para a curva não ficar serrilhada.
            malha.colored_vertex(centro + (RAIO_PAINEL + 0.5) * raio, cor);
            malha.colored_vertex(centro + (RAIO_PAINEL - 0.5) * raio, Color32::TRANSPARENT);
            if i < PARTES {
                let a = 1 + 2 * i;
                malha.add_triangle(0, a, a + 2);
                malha.add_triangle(a, a + 1, a + 2);
                malha.add_triangle(a + 1, a + 2, a + 3);
            }
        }
        p.add(Shape::mesh(malha));
    }
}

/// Vai junto no app; é livre para distribuir (`ui/Inter-licenca.txt`).
const INTER: &[u8] = include_bytes!("../../ui/Inter.ttf");

pub fn normal(tamanho: f32) -> FontId {
    FontId::proportional(tamanho)
}

/// Nomes de músicas e playlists.
pub fn medio(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("medio".into()))
}

pub fn forte(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("forte".into()))
}

pub fn titulo(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("titulo".into()))
}

/// Os painéis flutuantes usam a letra do Windows, como os avisos dele.
pub fn painel(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("painel".into()))
}

pub fn painel_medio(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("painel-medio".into()))
}

pub fn painel_forte(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("painel-forte".into()))
}

/// Uma letra do Windows, lida uma vez só para a janela e os painéis.
fn do_windows(guardada: &'static OnceLock<Vec<u8>>, arquivo: &str) -> Option<&'static [u8]> {
    let ler = || {
        let pasta = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
        let arquivo = std::path::PathBuf::from(pasta).join("Fonts").join(arquivo);
        std::fs::read(arquivo).unwrap_or_default()
    };
    Some(guardada.get_or_init(ler).as_slice()).filter(|dados| !dados.is_empty())
}

/// A Inter em quatro pesos. O que ela não desenha fica com a letra do Windows.
fn letras() -> FontDefinitions {
    static SEGOE: OnceLock<Vec<u8>> = OnceLock::new();
    static VARIAVEL: OnceLock<Vec<u8>> = OnceLock::new();
    let mut letras = FontDefinitions::default();
    let mut reserva = letras.families[&FontFamily::Proportional].clone();
    if let Some(dados) = do_windows(&SEGOE, "segoeui.ttf") {
        let dados = Arc::new(FontData::from_static(dados));
        letras.font_data.insert("windows".into(), dados);
        reserva.insert(0, "windows".into());
    }
    // O Windows 10 não tem a variável: lá, os painéis ficam com a Segoe comum.
    let variavel = do_windows(&VARIAVEL, "SegUIVar.ttf");
    for (nome, peso) in [
        ("painel", 400.0),
        ("painel-medio", 500.0),
        ("painel-forte", 600.0),
    ] {
        let mut lista = reserva.clone();
        if let Some(dados) = variavel {
            let ajuste = FontTweak {
                coords: VariationCoords::new([(*b"wght", peso), (*b"opsz", 10.5)]),
                ..Default::default()
            };
            let dados = Arc::new(FontData::from_static(dados).tweak(ajuste));
            letras.font_data.insert(nome.into(), dados);
            lista.insert(0, nome.into());
        }
        letras.families.insert(FontFamily::Name(nome.into()), lista);
    }
    for (familia, nome, peso, desenho) in [
        (FontFamily::Proportional, "texto", 400.0, 14.0),
        (FontFamily::Name("medio".into()), "medio", 500.0, 14.0),
        (FontFamily::Name("forte".into()), "forte", 600.0, 14.0),
        (FontFamily::Name("titulo".into()), "titulo", 700.0, 32.0),
    ] {
        let ajuste = FontTweak {
            coords: VariationCoords::new([(*b"wght", peso), (*b"opsz", desenho)]),
            ..Default::default()
        };
        let dados = Arc::new(FontData::from_static(INTER).tweak(ajuste));
        letras.font_data.insert(nome.into(), dados);
        let mut lista = reserva.clone();
        lista.insert(0, nome.into());
        letras.families.insert(familia, lista);
    }
    letras
}

/// O fundo da capa das curtidas, em diagonal.
pub fn fundo_das_curtidas() -> ColorImage {
    const LADO: usize = 64;
    let [de, meio, ate] = [
        Color32::from_rgb(0x45, 0x0a, 0xf5),
        Color32::from_rgb(0x8e, 0x8e, 0xe5),
        Color32::from_rgb(0xc4, 0xef, 0xd9),
    ];
    let ponto = |i: usize| {
        let t = (i % LADO + i / LADO) as f32 / (2 * LADO - 2) as f32;
        match t < 0.6 {
            true => de.lerp_to_gamma(meio, t / 0.6),
            false => meio.lerp_to_gamma(ate, (t - 0.6) / 0.4),
        }
    };
    ColorImage::new([LADO, LADO], (0..LADO * LADO).map(ponto).collect())
}

pub fn vestir(ctx: &Context, preferencias: &Preferencias, sem_movimento: bool) {
    ctx.set_fonts(letras());
    ctx.set_theme(eframe::egui::Theme::Dark);
    ctx.all_styles_mut(|e| {
        e.spacing.button_padding = vec2(10.0, 7.0);
        e.spacing.menu_margin = Margin::same(7);
        e.spacing.item_spacing = vec2(0.0, 0.0);
        e.spacing.scroll.floating_width = 8.0;
        e.spacing.scroll.floating_allocated_width = 0.0;
        e.spacing.scroll.dormant_handle_opacity = 0.0;
        e.spacing.scroll.active_handle_opacity = 0.45;
        e.interaction.selectable_labels = false;
        e.interaction.tooltip_delay = 0.5;
        if sem_movimento {
            e.animation_time = 0.0;
        }
        for fonte in e.text_styles.values_mut() {
            if fonte.family == FontFamily::Proportional {
                fonte.size = 13.5;
            }
        }
    });
    pintar(ctx, preferencias);
}

/// Troca as cores de tudo, sem mexer no resto.
pub fn pintar(ctx: &Context, preferencias: &Preferencias) {
    let paleta = paletas::chamada(&preferencias.tema);
    CORES.set(Cores::novas(
        paleta,
        preferencias.cor,
        preferencias.estrelas,
    ));
    ctx.all_styles_mut(|e| {
        let v = &mut e.visuals;
        v.override_text_color = Some(cores().texto);
        v.panel_fill = cores().janela;
        v.window_fill = cores().campo;
        v.window_stroke = Stroke::new(1.0, cores().botao_realce);
        v.menu_corner_radius = CornerRadius::same(16);
        v.extreme_bg_color = cores().campo;
        v.selection.bg_fill = cores().destaque.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0, cores().texto);
        // Cada opção de um menu acompanha a curva dele.
        let opcao = CornerRadius::same(10);
        for w in [&mut v.widgets.inactive, &mut v.widgets.noninteractive] {
            w.corner_radius = opcao;
            (w.bg_fill, w.weak_bg_fill) = (cores().botao, Color32::TRANSPARENT);
            w.fg_stroke.color = cores().texto;
        }
        for w in [
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            (w.bg_fill, w.weak_bg_fill) = (cores().botao_realce, cores().botao_realce);
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke.color = cores().texto;
            w.corner_radius = opcao;
            w.expansion = 0.0;
        }
    });
}

/// Uma linha só, cortada com reticências se passar de `largura`. Devolve o espaço que ocupou.
pub fn escrever(
    p: &Painter,
    onde: Pos2,
    ancora: Align2,
    texto: &str,
    fonte: FontId,
    cor: Color32,
    largura: f32,
) -> Rect {
    let mut linha = LayoutJob::simple_singleline(texto.to_owned(), fonte, cor);
    linha.wrap = TextWrapping::truncate_at_width(largura.max(0.0));
    let desenho = p.layout_job(linha);
    let espaco = ancora.anchor_size(onde, desenho.size());
    p.galley(espaco.min, desenho, cor);
    espaco
}

/// Texto que pode quebrar em até `linhas`, ainda sem lugar.
pub fn bloco(
    p: &Painter,
    texto: &str,
    fonte: FontId,
    cor: Color32,
    largura: f32,
    linhas: usize,
) -> Arc<Galley> {
    let mut bloco = LayoutJob::simple(texto.to_owned(), fonte, cor, largura.max(1.0));
    bloco.wrap.max_rows = linhas;
    p.layout_job(bloco)
}

/// Texto que pode quebrar em até `linhas`. Devolve o espaço que ocupou.
pub fn paragrafo(
    p: &Painter,
    onde: Pos2,
    texto: &str,
    fonte: FontId,
    cor: Color32,
    largura: f32,
    linhas: usize,
) -> Rect {
    let desenho = bloco(p, texto, fonte, cor, largura, linhas);
    let espaco = Rect::from_min_size(onde, desenho.size());
    p.galley(onde, desenho, cor);
    espaco
}

/// Quanto o texto ocuparia numa linha só.
pub fn medir(p: &Painter, texto: &str, fonte: FontId) -> Vec2 {
    p.layout_no_wrap(texto.to_owned(), fonte, cores().texto)
        .size()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icone {
    Curtidas,
    Coracao,
    MaisOuvidas,
    Recentes,
    Discos,
    Busca,
    Mais,
    Certo,
    Fechar,
    Tocar,
    Pausar,
    Pular,
    Voltar,
    Aleatorio,
    Repetir,
    VolumeAlto,
    VolumeBaixo,
    Mudo,
    Aparelho,
    Fila,
    Amigos,
    Expulsar,
    Log,
    Seta,
    Adiante,
    Casa,
    CasaCheia,
    Biblioteca,
    Alfinete,
    Artistas,
    Musica,
    Pontos,
    Tema,
    ParaOTopo,
    Baixar,
    Paineis,
    Expandir,
}

impl Icone {
    fn desenho(self) -> &'static str {
        match self {
            Icone::Curtidas => {
                r##"<path d="M12 20.2 4.3 12.5a4.9 4.9 0 0 1 6.9-6.9l.8.8.8-.8a4.9 4.9 0 0 1 6.9 6.9z" fill="#fff" stroke="#fff" stroke-width="1.5" stroke-linejoin="round"/>"##
            }
            Icone::Coracao => {
                r##"<path d="M12 20.2 4.3 12.5a4.9 4.9 0 0 1 6.9-6.9l.8.8.8-.8a4.9 4.9 0 0 1 6.9 6.9z" fill="none" stroke="#fff" stroke-width="2" stroke-linejoin="round"/>"##
            }
            Icone::MaisOuvidas => {
                r##"<g fill="#fff"><rect x="3.5" y="12" width="4.6" height="9" rx="1.6"/><rect x="9.7" y="3" width="4.6" height="18" rx="1.6"/><rect x="15.9" y="8" width="4.6" height="13" rx="1.6"/></g>"##
            }
            Icone::Recentes => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.9"/><path d="M12 7.2V12l3.2 2.2"/></g>"##
            }
            Icone::Discos => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2"><circle cx="12" cy="12" r="8.9"/></g><circle cx="12" cy="12" r="2.9" fill="#fff"/>"##
            }
            Icone::Busca => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"><circle cx="10.8" cy="10.8" r="6.7"/><path d="m16 16 4.5 4.5"/></g>"##
            }
            Icone::Mais => {
                r##"<path d="M12 5v14M5 12h14" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/>"##
            }
            Icone::Certo => {
                r##"<path d="m5 12.8 4.6 4.6L19 7.6" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"##
            }
            Icone::Fechar => {
                r##"<path d="m6.5 6.5 11 11m0-11-11 11" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/>"##
            }
            Icone::Paineis => {
                r##"<rect x="3.1" y="4.6" width="17.8" height="14.8" rx="3" fill="none" stroke="#fff" stroke-width="2.2"/><rect x="7" y="12.2" width="10" height="3.8" rx="1.3" fill="#fff"/>"##
            }
            Icone::Tocar => {
                r##"<path d="M8.3 5.6v12.8L18.7 12z" fill="#fff" stroke="#fff" stroke-width="2.2" stroke-linejoin="round"/>"##
            }
            Icone::Pausar => {
                r##"<g fill="#fff"><rect x="6" y="4.5" width="4.4" height="15" rx="1.5"/><rect x="13.6" y="4.5" width="4.4" height="15" rx="1.5"/></g>"##
            }
            Icone::Pular => {
                r##"<path d="M6 6.2v11.6L15 12z" fill="#fff" stroke="#fff" stroke-width="2.2" stroke-linejoin="round"/><path d="M18.8 5.8v12.4" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>"##
            }
            Icone::Voltar => {
                r##"<path d="M18 6.2v11.6L9 12z" fill="#fff" stroke="#fff" stroke-width="2.2" stroke-linejoin="round"/><path d="M5.2 5.8v12.4" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>"##
            }
            Icone::Aleatorio => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 7h3.2c1.6 0 3 .8 3.9 2.1l2.8 4.2c.9 1.3 2.3 2.1 3.9 2.1h3M3.5 17h3.2c1.6 0 3-.8 3.9-2.1M13.4 9.1C14.3 7.8 15.7 7 17.3 7h3"/><path d="m17.8 4.2 2.8 2.8-2.8 2.800M17.8 12.600l2.8 2.8-2.8 2.8"/></g>"##
            }
            Icone::Repetir => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 11.500V10a3.5 3.5 0 0 1 3.5-3.500h11.500M19.5 12.500V14a3.5 3.5 0 0 1-3.5 3.500H4.5"/><path d="m16.7 3.7 2.8 2.8-2.8 2.800M7.3 14.700l-2.8 2.8 2.8 2.8"/></g>"##
            }
            Icone::VolumeAlto => {
                r##"<path d="M3.5 9.6v4.8h3.3l4.7 3.9V5.7L6.8 9.6z" fill="#fff" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/><path d="M15.3 9.1a4.1 4.1 0 0 1 0 5.8M18.1 6.3a8.1 8.1 0 0 1 0 11.4" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/>"##
            }
            Icone::VolumeBaixo => {
                r##"<path d="M3.5 9.6v4.8h3.3l4.7 3.9V5.7L6.8 9.6z" fill="#fff" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/><path d="M15.3 9.1a4.1 4.1 0 0 1 0 5.8" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/>"##
            }
            Icone::Mudo => {
                r##"<path d="M3.5 9.6v4.8h3.3l4.7 3.9V5.7L6.8 9.6z" fill="#fff" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/><path d="m16 9.7 4.6 4.6m0-4.6L16 14.3" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/>"##
            }
            Icone::Aparelho => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="4.5" width="17" height="11.5" rx="2.2"/><path d="M8.5 20h7"/></g>"##
            }
            Icone::Fila => {
                r##"<path d="M4 6h16M4 12h16M4 18h6" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/><path d="M15 16.3v4.4l3.7-2.2z" fill="#fff" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/>"##
            }
            Icone::Amigos => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="8" r="3.7"/><path d="M2.4 19.6a6.6 6.6 0 0 1 13.2 0M15.6 4.5a3.7 3.7 0 0 1 0 7M18.600 14.300a6.600 6.600 0 0 1 3 5.300"/></g>"##
            }
            Icone::Expulsar => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="10" cy="8" r="3.8"/><path d="M3.5 19.5a6.5 6.5 0 0 1 11.6-4M15.5 19.5H21"/></g>"##
            }
            Icone::Log => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="m5 7 5 5-5 5"/><path d="M13 17.5h6.5"/></g>"##
            }
            Icone::Seta => {
                r##"<path d="m14.5 5.5-6.5 6.5 6.5 6.5" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>"##
            }
            Icone::Adiante => {
                r##"<path d="m9.500 5.5 6.5 6.5-6.5 6.5" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>"##
            }
            Icone::Casa => {
                r##"<path d="M4 10.4 12 3.800l8 6.6V18.600a1.7 1.7 0 0 1-1.700 1.700H5.7A1.7 1.7 0 0 1 4 18.600zM9.500 20v-5.800h5V20" fill="none" stroke="#fff" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/>"##
            }
            Icone::CasaCheia => {
                r##"<path d="M12 2.500 2.900 10v8.600a2.800 2.800 0 0 0 2.800 2.800h3.900v-6.200h4.800v6.200h3.900a2.800 2.800 0 0 0 2.800-2.800V10z" fill="#fff"/>"##
            }
            Icone::Biblioteca => {
                r##"<path d="M4.500 4.500v15M9.700 4.500v15M14.600 5l4.900 14.300" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/>"##
            }
            Icone::Alfinete => {
                r##"<path d="M9 4h6l-.8 6 3 3.600H6.800l3-3.600zM12 13.600V20" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"##
            }
            Icone::Artistas => {
                r##"<g fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"><circle cx="12" cy="8" r="4"/><path d="M4.800 20a7.200 7.200 0 0 1 14.400 0"/></g>"##
            }
            Icone::Musica => {
                r##"<path d="M9.3 17.5V6.2l9.7-2v11.3" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/><g fill="#fff"><circle cx="6.7" cy="17.7" r="3.2"/><circle cx="16.4" cy="15.7" r="3.2"/></g>"##
            }
            Icone::Pontos => {
                r##"<g fill="#fff"><circle cx="5.5" cy="12" r="1.9"/><circle cx="12" cy="12" r="1.9"/><circle cx="18.5" cy="12" r="1.9"/></g>"##
            }
            Icone::Tema => {
                r##"<path d="M12 21a9 9 0 1 1 9-9c0 2.500-2 4.200-4.300 4.200h-1.900a1.700 1.700 0 0 0-1.300 2.800c.7.8.2 2-1.500 2z" fill="none" stroke="#fff" stroke-width="2.1" stroke-linejoin="round"/><g fill="#fff"><circle cx="7.800" cy="11.600" r="1.400"/><circle cx="11" cy="7.700" r="1.400"/><circle cx="15.700" cy="9.300" r="1.400"/></g>"##
            }
            Icone::Baixar => {
                r##"<path d="M12 4v10.500M7.200 10l4.800 4.800L16.800 10M5 19.500h14" fill="none" stroke="#fff" stroke-width="2.200" stroke-linecap="round" stroke-linejoin="round"/>"##
            }
            Icone::Expandir => {
                r##"<path d="M13.500 4.500h6v6M19 5l-5.800 5.800M10.500 19.500h-6v-6M5 19l5.800-5.800" fill="none" stroke="#fff" stroke-width="2.200" stroke-linecap="round" stroke-linejoin="round"/>"##
            }
            Icone::ParaOTopo => {
                r##"<path d="M5.500 4.500h13M12 20V9.500M7 14l5-5 5 5" fill="none" stroke="#fff" stroke-width="2.200" stroke-linecap="round" stroke-linejoin="round"/>"##
            }
        }
    }
}

/// Um ícone num quadrado de `lado` por `lado`, feito de traços brancos.
#[derive(Clone, Copy)]
pub struct Desenho {
    pub lado: u32,
    pub traco: &'static str,
}

/// Cada ícone é reconhecido pelo lugar dos traços na memória, que nunca muda.
type Desenhados = Arc<Mutex<HashMap<(usize, u32), TextureHandle>>>;

pub fn icone(p: &Painter, onde: Rect, qual: Icone, cor: Color32) {
    let traco = qual.desenho();
    desenhar(p, onde, Desenho { lado: 24, traco }, cor);
}

/// Desenhado no tamanho exato em que aparece, para ficar nítido.
pub fn desenhar(p: &Painter, onde: Rect, qual: Desenho, cor: Color32) {
    let ctx = p.ctx();
    let lado = (onde.width() * ctx.pixels_per_point()).round().max(1.0) as u32;
    let desenhados: Desenhados = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Desenhados>(Id::unique("icones"))
            .clone()
    });
    let mut desenhados = desenhados.lock().unwrap_or_else(|e| e.into_inner());
    let chave = (qual.traco.as_ptr() as usize, lado);
    let textura = desenhados.entry(chave).or_insert_with(|| {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {0} {0}">{1}</svg>"#,
            qual.lado, qual.traco
        );
        let tamanho = SizeHint::Size {
            width: lado,
            height: lado,
            maintain_aspect_ratio: true,
        };
        let imagem = egui_extras::image::load_svg_bytes_with_size(
            svg.as_bytes(),
            tamanho,
            &Default::default(),
        );
        let imagem = imagem.unwrap_or_else(|_| ColorImage::filled([1, 1], Color32::TRANSPARENT));
        ctx.load_texture("icone", imagem, TextureOptions::LINEAR)
    });
    let tudo = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    p.image(textura.id(), onde, tudo, cor);
}

/// Contorno de quem está navegando pelo teclado.
pub fn foco(p: &Painter, r: &Response, raio: f32) {
    if r.has_focus() {
        let contorno = Stroke::new(2.0, cores().texto);
        p.rect_stroke(r.rect.expand(2.0), raio + 2.0, contorno, StrokeKind::Inside);
    }
}

/// O "i" que avisa que há uma explicação.
pub fn sinal(p: &Painter, centro: Pos2, cor: Color32) {
    p.circle_stroke(centro, 6.5, Stroke::new(1.2, cor));
    p.circle_filled(centro - vec2(0.0, 3.0), 0.9, cor);
    let haste = Rect::from_center_size(centro + vec2(0.0, 1.4), vec2(1.4, 4.6));
    p.rect_filled(haste, 0.7, cor);
}

/// A explicação, com o mouse parado em cima.
pub fn balao(r: Response, texto: &str) {
    r.on_hover_ui(|ui| {
        ui.set_max_width(270.0);
        let texto = RichText::new(texto).font(normal(13.0));
        Frame::new()
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| ui.label(texto));
    });
}

/// Quanto o mouse em cima e o clique mexem no tamanho de algo.
fn escala(ui: &Ui, r: &Response, cresce: f32) -> f32 {
    let dentro = ui
        .ctx()
        .animate_bool_with_time(r.id.with("dentro"), r.hovered(), 0.14);
    let aperto = r.is_pointer_button_down_on();
    let aperto = ui
        .ctx()
        .animate_bool_with_time(r.id.with("aperto"), aperto, 0.08);
    1.0 + cresce * dentro - 0.12 * aperto
}

#[derive(Clone, Copy)]
pub struct BotaoIcone<'a> {
    pub icone: Icone,
    pub rotulo: &'a str,
    /// Lado do desenho; o espaço de clique é maior.
    pub lado: f32,
    pub cor: Color32,
    /// Cor do círculo atrás, se tiver.
    pub fundo: Option<Color32>,
    pub ligado: bool,
}

impl<'a> BotaoIcone<'a> {
    pub fn novo(icone: Icone, rotulo: &'a str) -> Self {
        BotaoIcone {
            icone,
            rotulo,
            lado: 20.0,
            cor: cores().secundario,
            fundo: None,
            ligado: true,
        }
    }

    pub fn mostrar(self, ui: &Ui, onde: Rect, id: Id) -> Response {
        let sente = if self.ligado {
            Sense::click()
        } else {
            Sense::hover()
        };
        let r = ui.interact(onde, id, sente);
        r.widget_info(|| WidgetInfo::labeled(Role::Button, self.ligado, self.rotulo));
        let e = escala(ui, &r, 0.08);
        let p = ui.painter();
        let forca = if self.ligado { 1.0 } else { 0.5 };
        let mut cor = self.cor;
        if let Some(fundo) = self.fundo {
            let raio = onde.width() / 2.0 * e;
            p.circle_filled(onde.center(), raio, fundo.gamma_multiply(forca));
        } else if r.hovered() && self.ligado && self.cor == cores().secundario {
            cor = cores().texto;
        }
        let desenho = Rect::from_center_size(onde.center(), Vec2::splat(self.lado * e));
        icone(p, desenho, self.icone, cor.gamma_multiply(forca));
        foco(p, &r, onde.width() / 2.0);
        let r = r.on_hover_text(self.rotulo);
        if self.ligado {
            r.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            r
        }
    }
}

/// Botão com texto, do tamanho do texto. `ancora` diz qual ponta fica em `onde`.
pub fn botao(ui: &Ui, onde: Pos2, ancora: Align2, id: Id, texto: &str, forte_: bool) -> Response {
    let (fundo, realce, cor) = match forte_ {
        true => (cores().destaque, cores().destaque_realce, ESCURO),
        false => (cores().botao, cores().botao_realce, cores().texto),
    };
    let largura = medir(ui.painter(), texto, forte(13.5)).x + 26.0;
    let espaco = ancora.anchor_size(onde, vec2(largura, 32.0));
    let r = ui.interact(espaco, id, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, texto));
    let desenho = Rect::from_center_size(espaco.center(), espaco.size() * escala(ui, &r, 0.02));
    let cor_fundo = if r.hovered() { realce } else { fundo };
    ui.painter().rect_filled(desenho, 16.0, cor_fundo);
    let meio = Align2::CENTER_CENTER;
    escrever(
        ui.painter(),
        desenho.center(),
        meio,
        texto,
        forte(13.5),
        cor,
        400.0,
    );
    foco(ui.painter(), &r, 16.0);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub const ALTURA_FICHA: f32 = 30.0;

pub fn largura_da_ficha(p: &Painter, nome: &str) -> f32 {
    medir(p, nome, medio(13.0)).x + 24.0
}

/// Botãozinho arredondado de escolher uma parte: clara quando escolhida.
pub fn ficha(ui: &Ui, canto: Pos2, id: Id, nome: &str, escolhida: bool) -> Response {
    let largura = largura_da_ficha(ui.painter(), nome);
    let espaco = Rect::from_min_size(canto, vec2(largura, ALTURA_FICHA));
    let r = ui.interact(espaco, id, Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Tab, true, escolhida, nome));
    let (fundo, cor) = match (escolhida, r.hovered()) {
        (true, _) => (cores().texto, ESCURO),
        (_, true) => (cores().botao_realce, cores().texto),
        _ => (cores().botao, cores().texto),
    };
    let p = ui.painter();
    p.rect_filled(espaco, ALTURA_FICHA / 2.0, fundo);
    let (meio, fonte) = (Align2::CENTER_CENTER, medio(13.0));
    escrever(p, espaco.center(), meio, nome, fonte, cor, largura);
    foco(p, &r, ALTURA_FICHA / 2.0);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Texto que age como botão ou link.
pub fn texto_botao(ui: &Ui, onde: Pos2, ancora: Align2, id: Id, texto: &str) -> Response {
    let espaco = ancora.anchor_size(onde, medir(ui.painter(), texto, forte(13.0)));
    let r = ui.interact(espaco.expand2(vec2(4.0, 6.0)), id, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, texto));
    let cor = if r.hovered() {
        cores().texto
    } else {
        cores().secundario
    };
    let meio = Align2::CENTER_CENTER;
    escrever(
        ui.painter(),
        espaco.center(),
        meio,
        texto,
        forte(13.0),
        cor,
        400.0,
    );
    foco(ui.painter(), &r, 4.0);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Do topo para baixo, de uma cor para a outra.
pub fn degrade(p: &Painter, onde: Rect, de: Color32, ate: Color32) {
    let mut malha = Mesh::default();
    malha.colored_vertex(onde.left_top(), de);
    malha.colored_vertex(onde.right_top(), de);
    malha.colored_vertex(onde.right_bottom(), ate);
    malha.colored_vertex(onde.left_bottom(), ate);
    malha.add_triangle(0, 1, 2);
    malha.add_triangle(0, 2, 3);
    p.add(Shape::mesh(malha));
}

/// Escurece de cima para baixo, acompanhando os cantos redondos. `forca` é o quanto, no pé.
pub fn sombrear(p: &Painter, onde: Rect, raio: impl Into<CornerRadius>, forca: f32) {
    const PASSOS: usize = 64;
    let (ctx, guardada) = (p.ctx(), Id::unique("sombra"));
    let textura = ctx.data(|d| d.get_temp::<TextureHandle>(guardada));
    let textura = textura.unwrap_or_else(|| {
        let passo = |i: usize| (i as f32 / (PASSOS - 1) as f32).powf(1.6);
        let sombra = (0..PASSOS).map(|i| Color32::from_black_alpha((passo(i) * 255.0) as u8));
        let sombra = ColorImage::new([1, PASSOS], sombra.collect());
        let textura = ctx.load_texture("sombra", sombra, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(guardada, textura.clone()));
        textura
    });
    let tudo = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    let tinta = Color32::WHITE.gamma_multiply(forca);
    p.add(RectShape::filled(onde, raio, tinta).with_texture(textura.id(), tudo));
}

/// Sempre a mesma para o mesmo nome. Os amarelos ficam de fora.
pub fn cor_do_nome(nome: &str) -> Color32 {
    let soma = nome.trim().bytes().fold(0x811c_9dc5_u32, |soma, letra| {
        (soma ^ u32::from(letra)).wrapping_mul(0x0100_0193)
    });
    let matiz = 0.24 + 0.84 * (soma >> 8) as f32 / 0x00ff_ffff as f32;
    de_hsv((matiz.fract(), 0.55, 0.58))
}

/// A capa de uma playlist que ainda não tem foto. A cor vem do nome dela.
pub fn capa_sem_foto(p: &Painter, onde: Rect, raio: f32, cor: Color32) {
    p.rect_filled(onde, raio, cor);
    sombrear(p, onde, raio, 0.45);
    let desenho = Rect::from_center_size(onde.center(), onde.size() * 0.42);
    icone(p, desenho, Icone::Musica, Color32::from_white_alpha(235));
}

/// Folga entre as opções de um menu; o padrão da biblioteca é apertado demais para o mouse.
pub fn menu(ui: &mut Ui, largura: f32) {
    let espaco = ui.spacing_mut();
    espaco.button_padding = vec2(10.0, 7.0);
    espaco.item_spacing.y = 1.0;
    ui.set_min_width(largura);
    let escolhido = &mut ui.visuals_mut().selection;
    (escolhido.bg_fill, escolhido.stroke.color) = (cores().escolhido, cores().destaque);
}
