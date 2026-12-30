//! A música dentro da barra de tarefas do Windows, com as ondas ao lado.
use super::a_seguir::medir;
use super::flutuante::NUNCA;
use super::letreiro::{self, Andar};
use super::musica::{capa_ou_nota, redondo};
use super::ondas::{self, Base, Ondas};
use super::pecas::{self, APAGADO, quadrado};
use super::vidro::{Area, Recado, Tela, VAZIO, Vidro, em_letras, escala_de, lados, pixels};
use super::{Acao, Aviso, Cena, Meio, icones};
use crate::janela::tema::{self, escrever, painel};
use crate::preferencias::paineis::{Andamento, Barra as Escolhas, Paineis, Ponta, Rodinha};
use eframe::egui::epaint::RectShape;
use eframe::egui::{
    Align2, Color32, FontId, Painter, PointerButton, Pos2, Rect, Response, Role, Sense, Stroke, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_AutomationIdPropertyId,
};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    MONITOR_DEFAULTTONEAREST, MonitorFromWindow, ScreenToClient,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowRect, IsWindow};

/// Tudo dentro do widget é um pouco menor que na regra do desenho.
const E: f32 = 0.9;
/// Abaixo disto a barra é das finas.
const FINA: f32 = 40.0;
/// Até onde o widget cresce, como o de widgets do Windows.
const MAIOR: f32 = 216.0;
/// De quanto em quanto tempo confere se a barra de tarefas mudou.
const CONFERE: f64 = 1.5;
/// A cada quantas conferências pergunta de novo pelos botões do Windows.
const PERGUNTA: u32 = 4;
/// Quanto espera para sumir depois de uma pausa.
const SOME: f64 = 0.75;
const ENTRA: f32 = 0.3;
const RAIO: f32 = 6.0;

/// O jeito da barra de tarefas, que muda o do widget.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Jeito {
    pub fina: bool,
    pub em_pe: bool,
    /// Em pé e encostada na direita da tela.
    pub na_direita: bool,
    /// Textos escuros, no tema claro do Windows.
    pub clara: bool,
}

impl Jeito {
    pub fn tinta(self) -> Color32 {
        match self.clara {
            true => Color32::from_rgba_unmultiplied(0x1c, 0x1c, 0x1c, 0xe4),
            false => Color32::WHITE,
        }
    }

    fn altura(self) -> f32 {
        if self.fina { 28.0 } else { 40.0 }
    }

    fn capa(self) -> f32 {
        E * if self.fina { 24.0 } else { 36.0 }
    }

    fn botao(self) -> f32 {
        E * if self.fina { 24.0 } else { 32.0 }
    }

    /// Da ponta do widget até o texto.
    fn ate_o_texto(self) -> f32 {
        E * if self.fina { 36.0 } else { 48.0 }
    }

    fn base(self) -> Base {
        match (self.em_pe, self.na_direita) {
            (false, _) => Base::Embaixo,
            (_, false) => Base::Esquerda,
            (_, true) => Base::Direita,
        }
    }
}

fn letra() -> FontId {
    painel(14.0 * E)
}

/// O tamanho do widget sozinho, sem as ondas.
pub fn tamanho(ctx: &eframe::egui::Context, o: &Escolhas, jeito: Jeito, cena: &Cena) -> Vec2 {
    let ha_musica = cena.tocando.is_some();
    let botoes = match o.controles && ha_musica {
        true => 3.0 * jeito.botao() + if jeito.em_pe { 4.0 } else { 7.0 },
        false => 0.0,
    };
    if jeito.em_pe || !ha_musica {
        // Só a capa, com a mesma folga dos dois lados.
        let comprimento = jeito.altura() + botoes;
        return match jeito.em_pe {
            true => vec2(jeito.altura(), comprimento),
            false => vec2(comprimento, jeito.altura()),
        };
    }
    let largura = match o.largura_fixa {
        true => MAIOR,
        false => {
            let textos = cena.faixa().map_or(["", ""], |f| [&f.nome, &f.artistas]);
            let nome = medir(ctx, textos[0], letra());
            let maior = match jeito.fina {
                true => nome,
                false => nome.max(medir(ctx, textos[1], letra())),
            };
            (maior + jeito.ate_o_texto() + 12.0).min(MAIOR)
        }
    };
    vec2((largura + botoes).ceil(), jeito.altura())
}

/// `entrou` vai de 0 a 1 quando a música troca, e `passou` são os segundos desde a troca.
#[derive(Clone, Copy)]
pub struct Momento {
    pub entrou: f32,
    pub passou: f32,
}

pub fn desenhar(
    ui: &Ui,
    onde: Rect,
    o: &Escolhas,
    jeito: Jeito,
    cena: &Cena,
    momento: Momento,
) -> Vec<Acao> {
    let mut pediu = Vec::new();
    let r = ui.interact(onde, ui.scope_id().with("widget"), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Mostrar o painel da música"));
    let p = ui.painter();
    if o.desfoque
        && let Some(borroes) = cena
            .faixa()
            .and_then(|f| f.capa.as_deref())
            .and_then(|url| cena.capas.borroes(url))
    {
        // A parte do meio da capa que tem a forma do widget.
        let parte = onde.size() / onde.width().max(onde.height());
        let parte = Rect::from_center_size(pos2(0.5, 0.5), parte);
        let tinta = Color32::WHITE.gamma_multiply(0.4);
        let forma = RectShape::filled(onde.shrink(1.0), RAIO, tinta);
        p.add(forma.with_texture(borroes[0].id(), parte));
    }
    realcar(ui, onde, jeito, &r);

    let tinta = jeito.tinta();
    let lado = jeito.capa();
    let folga = (jeito.altura() - lado) / 2.0;
    let controles = o.controles && cena.tocando.is_some();
    let dos_botoes = 3.0 * jeito.botao();
    let antes = if controles && o.controles_antes {
        dos_botoes
    } else {
        0.0
    };
    let na_linha = jeito.em_pe || cena.tocando.is_none();
    // O que vem antes da capa, no sentido da barra.
    let canto = onde.min
        + match jeito.em_pe {
            true => vec2(folga, folga + antes),
            false => vec2((if na_linha { folga } else { 4.0 * E }) + antes, folga),
        };
    let capa = Rect::from_min_size(canto, Vec2::splat(lado));
    a_capa(ui, o, jeito, cena, capa);

    if let (false, Some(faixa)) = (na_linha, cena.faixa()) {
        let x = onde.left() + antes + jeito.ate_o_texto();
        let depois = if controles && antes == 0.0 {
            dos_botoes + 4.0
        } else {
            4.0
        };
        let mut p = p.clone();
        p.multiply_opacity(momento.entrou);
        let x_agora = x - 10.0 * (1.0 - momento.entrou);
        let largura = onde.right() - depois - x;
        let apagado = tinta.gamma_multiply(APAGADO);
        let y = onde.center().y;
        let linhas = match jeito.fina {
            true => vec![(faixa.nome.as_str(), tinta, y)],
            false => vec![
                (faixa.nome.as_str(), tinta, y - 8.0),
                (faixa.artistas.as_str(), apagado, y + 8.0),
            ],
        };
        for (texto, cor, y) in linhas {
            let andar = Andar {
                ritmo: o.ritmo as f32,
                sem_fim: o.sem_fim,
                passou: momento.passou,
            };
            let espaco =
                Rect::from_center_size(pos2(x_agora + largura / 2.0, y), vec2(largura, 17.0));
            if !o.letreiro || !letreiro::andar(&p, espaco, texto, letra(), cor, &andar) {
                let ancora = Align2::LEFT_CENTER;
                escrever(
                    &p,
                    espaco.left_center(),
                    ancora,
                    texto,
                    letra(),
                    cor,
                    largura,
                );
            }
        }
    }
    if controles {
        let inicio = match (jeito.em_pe, o.controles_antes) {
            (true, true) => onde.top() + 2.0,
            (true, false) => onde.bottom() - dos_botoes - 2.0,
            (false, true) => onde.left() + 2.0,
            (false, false) => onde.right() - dos_botoes - 2.0,
        };
        pediu.extend(botoes(ui, onde, jeito, cena, inicio));
    }
    if o.andamento == Andamento::Linha
        && !jeito.em_pe
        && let Some(parte) = cena.andamento()
    {
        let linha = onde.with_min_y(onde.bottom() - 2.0);
        p.rect_filled(linha, 1.0, tinta.gamma_multiply(0.19));
        let andado = linha.with_max_x(linha.left() + linha.width() * parte);
        p.rect_filled(andado, 1.0, cena.destaque);
    }
    if o.andamento != Andamento::Nenhum && cena.toca() {
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }
    if r.clicked_by(PointerButton::Primary) {
        pediu.push(Acao::AlternarMusica);
    } else if r.clicked_by(PointerButton::Secondary) {
        pediu.push(Acao::Menu);
    }
    let rodou = if r.contains_pointer() {
        ui.input(|i| i.raw.events.iter().map(rodada).sum::<f32>())
    } else {
        0.0
    };
    if rodou != 0.0 && o.rodinha != Rodinha::Nada {
        pediu.push(match o.rodinha {
            Rodinha::DoUnjam => Acao::RodarVolumeDoUnjam(rodou),
            _ => Acao::RodarVolumeDoPc(rodou),
        });
    }
    pediu
}

fn rodada(evento: &eframe::egui::Event) -> f32 {
    match evento {
        eframe::egui::Event::MouseWheel { delta, .. } => delta.y,
        _ => 0.0,
    }
}

/// O fundo claro que surge com o mouse em cima, com a beirada de cima mais viva.
fn realcar(ui: &Ui, onde: Rect, jeito: Jeito, r: &Response) {
    let quanto = ui
        .ctx()
        .animate_bool_with_time(r.id.with("realce"), r.contains_pointer(), 0.2);
    let p = ui.painter();
    // Quase invisível, mas é o que faz o clique ser do widget e não da barra atrás dele.
    p.rect_filled(onde, RAIO, Color32::from_black_alpha(1));
    if quanto == 0.0 {
        return;
    }
    let forca = if jeito.clara { 0.46 } else { 0.058 };
    p.rect_filled(onde, RAIO, Color32::WHITE.gamma_multiply(forca * quanto));
    let beirada = Rect::from_min_max(
        onde.min + vec2(RAIO * 0.6, 0.0),
        pos2(onde.right() - RAIO * 0.6, onde.top() + 1.0),
    );
    let forca = if jeito.clara { 0.8 } else { 0.07 };
    p.rect_filled(beirada, 0.5, Color32::WHITE.gamma_multiply(forca * quanto));
}

fn a_capa(ui: &Ui, o: &Escolhas, jeito: Jeito, cena: &Cena, onde: Rect) {
    let p = ui.painter();
    let raio = 5.0 * E;
    let pausada = cena.tocando.is_some() && !cena.toca() && o.aviso_de_pausa;
    let mut da_capa = p.clone();
    da_capa.multiply_opacity(if pausada { 0.4 } else { 1.0 });
    capa_ou_nota(
        &da_capa,
        cena,
        onde,
        raio,
        24.0 * E * onde.width() / (36.0 * E),
    );
    if cena.tocando.is_none() {
        return;
    }
    if pausada {
        let pausa = quadrado(onde.center(), 0.5 * onde.width());
        tema::desenhar(p, pausa, icones::PAUSADA, cena.destaque);
    }
    if o.andamento == Andamento::NaCapa
        && let Some(parte) = cena.andamento()
    {
        anel(p, onde, raio, parte, cena.destaque);
    }
    if o.gato {
        // Um furo na capa em volta do gato, para ele não se misturar com ela.
        let lado = if jeito.fina { 10.0 } else { 12.0 };
        let centro = onde.max + Vec2::splat(2.0 - lado / 2.0);
        furar(p, centro, lado / 2.0 + 1.5);
        redondo(p, quadrado(centro, lado), cena.foto.id());
    }
}

/// Tira o que já foi desenhado num círculo, deixando ver a barra atrás.
fn furar(p: &Painter, centro: Pos2, raio: f32) {
    let vezes = p.pixels_per_point();
    let linhas = (2.0 * raio * vezes).ceil() as i32;
    for i in 0..linhas {
        let y = centro.y - raio + (i as f32 + 0.5) / vezes;
        let meia = (raio * raio - (y - centro.y).powi(2)).max(0.0).sqrt();
        let linha = Rect::from_center_size(pos2(centro.x, y), vec2(2.0 * meia, 1.0 / vezes));
        p.add(eframe::egui::Shape::Clear(linha));
    }
}

/// O andamento em volta da capa, a partir do canto de cima.
fn anel(p: &Painter, onde: Rect, raio: f32, parte: f32, cor: Color32) {
    const TRACO: f32 = 2.0;
    let r = onde.shrink(TRACO / 2.0);
    let raio = raio - TRACO / 2.0;
    let mut volta = Vec::new();
    for (centro, inicio) in [
        (pos2(r.right() - raio, r.top() + raio), 0.75),
        (pos2(r.right() - raio, r.bottom() - raio), 0.0),
        (pos2(r.left() + raio, r.bottom() - raio), 0.25),
        (pos2(r.left() + raio, r.top() + raio), 0.5),
    ] {
        if volta.is_empty() {
            volta.push(pos2(r.left() + raio, r.top()));
        }
        volta.extend((0..=6).map(|i| {
            let angulo = (inicio + 0.25 * i as f32 / 6.0) * std::f32::consts::TAU;
            centro + raio * Vec2::angled(angulo)
        }));
    }
    let comprimento: f32 = volta.windows(2).map(|p| p[0].distance(p[1])).sum();
    let mut falta = comprimento * parte;
    let mut andado = vec![volta[0]];
    for par in volta.windows(2) {
        let pedaco = par[0].distance(par[1]);
        if pedaco >= falta {
            andado.push(par[0].lerp(par[1], falta / pedaco.max(0.001)));
            break;
        }
        falta -= pedaco;
        andado.push(par[1]);
    }
    p.line(andado, Stroke::new(TRACO, cor));
}

fn botoes(ui: &Ui, onde: Rect, jeito: Jeito, cena: &Cena, inicio: f32) -> Option<Acao> {
    let toca = cena.toca();
    let mut pediu = None;
    let tocar = match toca {
        true => (icones::PAUSAR, "Pausar"),
        false => (icones::TOCAR, "Tocar"),
    };
    for (i, ((icone, rotulo), acao)) in [
        ((icones::VOLTAR, "Voltar"), Acao::Voltar),
        (tocar, Acao::Tocar(!toca)),
        ((icones::PULAR, "Próxima música"), Acao::Pular),
    ]
    .into_iter()
    .enumerate()
    {
        let ao_longo = inicio + (i as f32 + 0.5) * jeito.botao();
        let centro = match jeito.em_pe {
            true => pos2(onde.center().x, ao_longo),
            false => pos2(ao_longo, onde.center().y),
        };
        let espaco = quadrado(centro, jeito.botao());
        let r = pecas::tocavel(ui, espaco, rotulo, true);
        let p = ui.painter();
        if r.hovered() {
            p.rect_filled(espaco, 4.0, jeito.tinta().gamma_multiply(0.09));
        }
        tema::desenhar(p, quadrado(centro, 14.0 * E), icone, jeito.tinta());
        if r.clicked() {
            pediu = Some(acao);
        }
    }
    pediu
}

/// Onde ficam as partes da barra de tarefas, na tela, quando o Windows conta.
#[derive(Clone, Copy, Default, PartialEq)]
struct Partes {
    /// A barra sem as margens invisíveis.
    moldura: Option<Area>,
    /// O botão do tempo e das notícias.
    widgets: Option<Area>,
    bandeja: Option<Area>,
}

pub struct Widget {
    vidro: Option<Vidro>,
    barra: isize,
    /// Onde a barra está, o jeito dela e quantos pixels há em cada ponto.
    vista: Option<(Area, Jeito, f32)>,
    conferir_em: f64,
    vezes: u32,
    partes: Arc<Mutex<Partes>>,
    perguntando: Arc<AtomicBool>,
    ondas: Option<Ondas>,
    escolhas_das_ondas: Option<crate::preferencias::paineis::Ondas>,
    musica: String,
    trocou_em: f64,
    parou_em: Option<f64>,
    quadro_em: f64,
}

impl Widget {
    pub fn novo() -> Widget {
        Widget {
            vidro: None,
            barra: 0,
            vista: None,
            conferir_em: 0.0,
            vezes: 0,
            partes: Arc::default(),
            perguntando: Arc::default(),
            ondas: None,
            escolhas_das_ondas: None,
            musica: String::new(),
            trocou_em: f64::MIN,
            parou_em: None,
            quadro_em: 0.0,
        }
    }

    pub fn dono_de(&self, janela: isize) -> bool {
        self.vidro
            .as_ref()
            .is_some_and(|v| v.janela as isize == janela)
    }

    pub fn receber(&mut self, recado: Recado) {
        if let Some(v) = &mut self.vidro {
            match recado {
                Recado::Repor => v.repor(),
                recado => v.receber(recado),
            }
        }
    }

    /// O desenho mudou.
    pub fn refazer(&mut self) {
        self.quadro_em = 0.0;
    }

    /// A barra de tarefas pode ter mudado de lugar.
    pub fn conferir(&mut self) {
        self.conferir_em = 0.0;
    }

    fn largar(&mut self) {
        (self.vidro, self.ondas, self.escolhas_das_ondas) = (None, None, None);
        (self.barra, self.vista) = (0, None);
    }

    fn deve_aparecer(&mut self, meio: &Meio) -> (bool, f64) {
        let o = &meio.escolhas.barra;
        let cena = meio.cena();
        if !o.ligado || (cena.tocando.is_none() && o.some_sem_musica) {
            return (false, NUNCA);
        }
        if !o.some_na_pausa || cena.toca() {
            self.parou_em = None;
            return (true, NUNCA);
        }
        let ate = *self.parou_em.get_or_insert(meio.agora) + SOME;
        (meio.agora < ate, ate)
    }

    pub fn passo(&mut self, meio: &mut Meio) -> f64 {
        let (aparece, ate) = self.deve_aparecer(meio);
        if !aparece {
            self.largar();
            self.conferir_em = 0.0;
            return NUNCA;
        }
        if self.vidro.as_ref().is_some_and(|v| !v.existe()) {
            // O Explorer reiniciou e levou a janelinha junto.
            self.largar();
        }
        if meio.agora >= self.conferir_em {
            self.conferir_em = meio.agora + CONFERE;
            self.olhar_a_barra(meio);
        }
        let Some((_, jeito, escala)) = self.vista else {
            return self.conferir_em.min(ate);
        };

        let musica = meio.cena().faixa().map_or(String::new(), |f| f.uri.clone());
        if self.musica != musica {
            self.trocou_em = match self.musica.is_empty() {
                true => f64::MIN,
                false => meio.agora,
            };
            self.musica = musica;
            self.refazer();
        }
        self.cuidar_das_ondas(meio);
        self.encaixar(meio, jeito, escala);

        let agora = meio.agora;
        let Some(vidro) = &mut self.vidro else {
            return self.conferir_em.min(ate);
        };
        if agora >= self.quadro_em || vidro.tem_eventos() {
            let passou = (agora - self.trocou_em).clamp(0.0, 1e6) as f32;
            let anima = meio.escolhas.barra.animado && !meio.parado;
            let entrou = if anima {
                (passou / ENTRA).min(1.0)
            } else {
                1.0
            };
            let momento = Momento {
                entrou: 1.0 - (1.0 - entrou).powi(2),
                passou,
            };
            let barras = self.ondas.as_ref().map(Ondas::barras);
            let mut pediu = Vec::new();
            let p = meio.partes();
            let espera = vidro.quadro(p.ctx, p.pincel, agora, |ui| {
                let feito = widget_e_ondas(ui, p.escolhas, jeito, &p.cena, momento, &barras);
                pediu.extend(feito);
            });
            meio.acoes.append(&mut pediu);
            self.quadro_em = match entrou < 1.0 {
                true => agora,
                false => agora + espera.as_secs_f64(),
            };
        }
        self.quadro_em.min(self.conferir_em).min(ate)
    }

    /// As ondas só escutam enquanto há música tocando.
    fn cuidar_das_ondas(&mut self, meio: &Meio) {
        let o = &meio.escolhas.ondas;
        if !o.ligado {
            (self.ondas, self.escolhas_das_ondas) = (None, None);
        } else if !meio.cena().toca() {
            if self.ondas.take().is_some() {
                self.escolhas_das_ondas = None;
                self.refazer();
            }
        } else if self.ondas.is_none() || self.escolhas_das_ondas.as_ref() != Some(o) {
            self.ondas = Some(Ondas::ouvir(o, meio.avisar.clone()));
            self.escolhas_das_ondas = Some(o.clone());
        }
    }

    fn olhar_a_barra(&mut self, meio: &Meio) {
        // SAFETY: a pergunta vale até para uma janela que já se foi.
        let sumiu = unsafe { IsWindow(self.barra as HWND) } == 0;
        let barra = barra_de(&meio.tela()) as isize;
        if barra == 0 || sumiu || barra != self.barra {
            self.vidro = None;
            self.vista = None;
            self.barra = barra;
            self.vezes = 0;
            *self.partes.lock().unwrap_or_else(|e| e.into_inner()) = Partes::default();
        }
        if barra == 0 {
            return;
        }
        let mut onde = VAZIO;
        // SAFETY: a consulta escreve num valor que vive aqui.
        unsafe { GetWindowRect(barra as HWND, &mut onde) };
        let moldura = self
            .partes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .moldura;
        let onde = moldura.unwrap_or(lados(&onde));
        let (largura, altura) = (onde[2] - onde[0], onde[3] - onde[1]);
        let escala = escala_de(barra as HWND);
        let em_pe = altura > largura;
        let area = meio.tela().inteira;
        let jeito = Jeito {
            fina: (if em_pe { largura } else { altura } as f32) < FINA * escala,
            em_pe,
            na_direita: em_pe && onde[0] - area[0] > area[2] - onde[2],
            clara: windows_claro(),
        };
        let vista = Some((onde, jeito, escala));
        if vista != self.vista {
            self.vista = vista;
            self.vezes = 0;
            self.refazer();
        }
        if self.vezes.is_multiple_of(PERGUNTA) {
            self.perguntar(meio);
        }
        self.vezes += 1;
    }

    /// Pergunta ao Windows pelos botões da barra. Ele pode demorar: é feito fora daqui.
    fn perguntar(&self, meio: &Meio) {
        if self.perguntando.swap(true, Ordering::AcqRel) {
            return;
        }
        let (barra, partes) = (self.barra, self.partes.clone());
        let (perguntando, avisar) = (self.perguntando.clone(), meio.avisar.clone());
        meio.tarefas.spawn_blocking(move || {
            let novas = partes_da_barra(barra).unwrap_or_default();
            let mudou = {
                let mut partes = partes.lock().unwrap_or_else(|e| e.into_inner());
                std::mem::replace(&mut *partes, novas) != novas
            };
            perguntando.store(false, Ordering::Release);
            if mudou {
                avisar(Aviso::Barra);
            }
        });
    }

    /// Põe a janelinha no lugar, do tamanho do que ela mostra.
    fn encaixar(&mut self, meio: &Meio, jeito: Jeito, escala: f32) {
        let Some((onde, ..)) = self.vista else { return };
        let o = &meio.escolhas;
        let com_ondas = o.ondas.ligado;
        let so_o_widget = tamanho(&meio.ctx, &o.barra, jeito, &meio.cena());
        let tamanho = com_as_ondas(so_o_widget, com_ondas, jeito);
        let (l, a) = pixels(tamanho, escala);
        let partes = *self.partes.lock().unwrap_or_else(|e| e.into_inner());
        let em = |v: f32| (v * escala).round() as i32;

        // No sentido da barra: onde ela começa, o comprimento dela e o do widget.
        let i = usize::from(jeito.em_pe);
        let (inicio, inteira) = (onde[i], onde[i + 2] - onde[i]);
        let comprido = if jeito.em_pe { a } else { l };
        let meio_da_barra = inicio + inteira / 2;
        let widgets = partes.widgets.filter(|_| o.barra.desviar);
        let ao_longo = match o.barra.ponta {
            Ponta::Comeco => {
                let depois = widgets.filter(|w| w[i + 2] < meio_da_barra);
                depois.map_or(20, |w| w[i + 2] - inicio + 2)
            }
            Ponta::Meio => (inteira - comprido) / 2,
            Ponta::Fim => {
                let antes = widgets.filter(|w| !jeito.em_pe && w[0] > meio_da_barra);
                let bandeja = partes.bandeja.or_else(|| bandeja_de(self.barra));
                let bandeja = bandeja.filter(|b| b[i] > meio_da_barra);
                match antes.or(bandeja) {
                    Some(proximo) => proximo[i] - inicio - comprido - em(4.0),
                    None => inteira - comprido - 20,
                }
            }
        };
        let ao_longo = ao_longo + o.barra.empurrar;
        let largura = onde[3 - i] - onde[1 - i];
        let atravessado = (largura - if jeito.em_pe { l } else { a }) / 2;
        let canto = match jeito.em_pe {
            true => (onde[0] + atravessado, onde[1] + ao_longo),
            false => (onde[0] + ao_longo, onde[1] + atravessado),
        };
        let mut canto = POINT {
            x: canto.0,
            y: canto.1,
        };
        if self.vidro.is_none() {
            self.vidro = Vidro::novo("Unjam na barra de tarefas", Some(self.barra as HWND));
            self.quadro_em = 0.0;
        }
        let Some(vidro) = &mut self.vidro else { return };
        // SAFETY: o ponto vive durante a chamada.
        unsafe { ScreenToClient(self.barra as HWND, &mut canto) };
        vidro.mudar_escala(escala);
        let lugar = [canto.x, canto.y, canto.x + l, canto.y + a];
        if vidro.lugar() != lugar {
            vidro.por(lugar);
            self.quadro_em = 0.0;
        }
        if meio.agora + CONFERE - self.conferir_em < 0.001 {
            // O Explorer às vezes se põe por cima de quem mora dentro dele.
            vidro.para_cima();
        }
    }
}

/// O widget com as ondas ao lado ou, numa barra em pé, embaixo.
pub fn com_as_ondas(widget: Vec2, ondas: bool, jeito: Jeito) -> Vec2 {
    match (ondas, jeito.em_pe) {
        (false, _) => widget,
        (_, false) => widget + vec2(ondas::ESPACO.x, 0.0),
        (_, true) => widget + vec2(0.0, ondas::ESPACO.x),
    }
}

pub fn widget_e_ondas(
    ui: &Ui,
    escolhas: &Paineis,
    jeito: Jeito,
    cena: &Cena,
    momento: Momento,
    barras: &Option<Vec<f32>>,
) -> Vec<Acao> {
    let (o, tudo) = (&escolhas.ondas, ui.max_rect());
    if !o.ligado {
        return desenhar(ui, tudo, &escolhas.barra, jeito, cena, momento);
    }
    let espaco = ondas::ESPACO.x;
    let (primeiro, segundo) = match (jeito.em_pe, o.antes) {
        (true, true) => tudo.split_top_bottom_at_y(tudo.top() + espaco),
        (true, false) => tudo.split_top_bottom_at_y(tudo.bottom() - espaco),
        (false, true) => tudo.split_left_right_at_x(tudo.left() + espaco),
        (false, false) => tudo.split_left_right_at_x(tudo.right() - espaco),
    };
    let (widget, das_ondas) = if o.antes {
        (segundo, primeiro)
    } else {
        (primeiro, segundo)
    };
    let mut pediu = desenhar(ui, widget, &escolhas.barra, jeito, cena, momento);
    let vazias = vec![0.0; o.quantas.clamp(1, 20) as usize];
    let barras = barras.as_ref().unwrap_or(&vazias);
    if ondas::a_vista(o, barras) {
        if o.clicavel {
            let id = ui.scope_id().with("ondas");
            let r = ui.interact(das_ondas, id, Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Personalizar as ondas"));
            realcar(ui, das_ondas, jeito, &r);
            if r.clicked() {
                pediu.push(Acao::Personalizar);
            }
        }
        let p = ui.painter();
        ondas::desenhar(p, das_ondas, o, barras, cena.destaque, jeito.base());
    }
    pediu
}

/// A barra de tarefas do monitor escolhido.
fn barra_de(tela: &Tela) -> HWND {
    let mut achada: HWND = null_mut();
    for classe in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        let classe = em_letras(classe);
        let mut barra: HWND = null_mut();
        loop {
            // SAFETY: o texto termina em zero e vive durante a chamada.
            unsafe {
                barra = FindWindowExW(null_mut(), barra, classe.as_ptr(), null());
                if barra.is_null() {
                    break;
                }
                if achada.is_null() {
                    achada = barra;
                }
                if MonitorFromWindow(barra, MONITOR_DEFAULTTONEAREST) as isize == tela.monitor {
                    return barra;
                }
            }
        }
    }
    // Sem barra naquele monitor, vale a principal.
    achada
}

/// O relógio e os ícones do fim da barra, quando o Windows não respondeu de outro jeito.
fn bandeja_de(barra: isize) -> Option<Area> {
    let classe = em_letras("TrayNotifyWnd");
    let mut onde = VAZIO;
    // SAFETY: o texto termina em zero, e a consulta escreve num valor que vive aqui.
    let achou = unsafe {
        let bandeja = FindWindowExW(barra as HWND, null_mut(), classe.as_ptr(), null());
        !bandeja.is_null() && GetWindowRect(bandeja, &mut onde) != 0
    };
    achou.then(|| lados(&onde))
}

fn partes_da_barra(barra: isize) -> windows::core::Result<Partes> {
    use windows::Win32::Foundation::HWND;
    // SAFETY: chamadas comuns a objetos do Windows, guardados enquanto são usados.
    unsafe {
        let guia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let raiz = guia.ElementFromHandle(HWND(barra as _))?;
        let achar = |nome: &str| -> Option<Area> {
            let nome = VARIANT::from(nome);
            let igual = guia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &nome);
            let parte = raiz.FindFirst(TreeScope_Descendants, &igual.ok()?).ok()?;
            let r = parte.CurrentBoundingRectangle().ok()?;
            let r = [r.left, r.top, r.right, r.bottom];
            (r[2] > r[0] && r[3] > r[1]).then_some(r)
        };
        Ok(Partes {
            moldura: achar("TaskbarFrame"),
            widgets: achar("WidgetsButton"),
            bandeja: achar("SystemTrayIcon"),
        })
    }
}

/// A barra de tarefas está no tema claro.
pub fn windows_claro() -> bool {
    let pasta = em_letras(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let nome = em_letras("SystemUsesLightTheme");
    let (mut claro, mut tamanho) = (0u32, 4u32);
    // SAFETY: os textos terminam em zero, e a resposta é um número que cabe em `claro`.
    let erro = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            pasta.as_ptr(),
            nome.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut claro).cast(),
            &mut tamanho,
        )
    };
    erro == 0 && claro != 0
}

/// Para o desenho de exemplo: uma barra de tarefas comum.
pub const EXEMPLO: Jeito = Jeito {
    fina: false,
    em_pe: false,
    na_direita: false,
    clara: false,
};
