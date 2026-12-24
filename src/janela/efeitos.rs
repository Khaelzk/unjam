//! Os efeitos que se ligam no botão de tema: o céu estrelado atrás dos painéis e a capa que vira
//! disco. As ideias vêm dos temas StarryNight e Turntable, do Spicetify (`ui/Temas-licenca.txt`).
use super::Tela;
use super::tema;
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Ui, Vec2, lerp, pos2, vec2};
use std::f32::consts::{SQRT_2, TAU};
use std::time::Duration;

/// Uma estrela a cada tantos pontos quadrados de janela.
const CEU_POR_ESTRELA: f32 = 4000.0;
/// Segundos que uma estrela leva para apagar e acender.
const PISCADA: f64 = 5.0;
/// De quanto em quanto tempo cada estrela cadente passa e quanto dura a passagem, em segundos.
const CADENTES: [(f64, f64); 4] = [(9.0, 4.0), (13.0, 5.0), (17.0, 3.5), (23.0, 6.0)];
const CAMINHO: f32 = 1500.0;
const RASTRO: f32 = 260.0;

/// Segundos de uma volta do disco.
const VOLTA: f32 = 12.0;
/// Quanto do disco a capa ocupa.
const SELO: f32 = 0.66;

const LISO: Duration = Duration::from_millis(33);
/// Só com estrelas piscando, menos quadros já bastam.
const CALMO: Duration = Duration::from_millis(80);

/// O giro do disco, que embala e freia como um toca-discos.
#[derive(Default)]
pub struct Giro {
    angulo: f32,
    embalo: f32,
    visto_em: f64,
}

impl Giro {
    /// Leva o disco até `agora`. Devolve se ele ainda está se mexendo.
    fn passar(&mut self, ligado: bool, agora: f64) -> bool {
        // Depois de um tempo sem desenhar, segue de onde parou, sem pular.
        let passou = (agora - self.visto_em).clamp(0.0, 0.1) as f32;
        self.visto_em = agora;
        let alvo = if ligado { 1.0 } else { 0.0 };
        self.embalo += (alvo - self.embalo) * (passou * 4.0).min(1.0);
        if (alvo - self.embalo).abs() < 0.01 {
            self.embalo = alvo;
        }
        self.angulo = (self.angulo + self.embalo * passou * TAU / VOLTA) % TAU;
        ligado || self.embalo > 0.0
    }
}

impl Tela {
    /// Pede o próximo quadro de um efeito, menos com a janela minimizada ou coberta.
    fn animar(&self, ui: &Ui, espera: Duration) {
        if !self.coberta.sim && ui.input(|i| i.viewport().visible()) != Some(false) {
            self.ctx.request_repaint_after(espera);
        }
    }

    /// Pinta a janela inteira; os painéis de vidro vêm por cima.
    pub(super) fn ceu(&mut self, ui: &Ui, tudo: Rect) {
        let (p, cores) = (ui.painter(), tema::cores());
        tema::degrade(p, tudo, cores.ceu[0], cores.ceu[1]);
        let agora = match self.relogio.parado {
            true => 0.0,
            false => self.relogio.agora,
        };
        let luz = cores.texto.lerp_to_gamma(cores.destaque, 0.25);
        let quantas = (tudo.area() / CEU_POR_ESTRELA) as u64;
        for i in 0..quantas {
            let sorteio = |qual: u64| sorte(i * 8 + qual);
            let onde = tudo.min + tudo.size() * vec2(sorteio(0), sorteio(1));
            let forca = lerp(0.5..=1.0, sorteio(2));
            let raio = if sorteio(3) < 0.5 { 0.6 } else { 1.0 };
            // Uma em cada cinco pisca.
            if sorteio(4) < 0.2 {
                let jeito = (sorteio(5) * 4.0) as u32;
                let brilho = piscar((agora / PISCADA).fract() as f32, jeito) * forca;
                clarao(p, onde, 8.0, luz.gamma_multiply(0.5 * brilho));
            }
            p.circle_filled(onde, raio, cores.texto.gamma_multiply(forca));
        }
        if self.relogio.parado {
            return;
        }
        let mut passando = false;
        for i in 0..CADENTES.len() {
            if let Some((cabeca, forca)) = cadente(i, agora, tudo) {
                passando = true;
                rastro(p, cabeca, cores.texto.gamma_multiply(0.7 * forca));
                clarao(p, cabeca, 12.0, luz.gamma_multiply(0.45 * forca));
                p.circle_filled(cabeca, 1.8, cores.texto.gamma_multiply(forca));
            }
        }
        self.animar(ui, if passando { LISO } else { CALMO });
    }

    pub(super) fn girar(&mut self, ui: &Ui) {
        let tocando = self.visao.tocando.as_ref().is_some_and(|t| t.tocando);
        let ligado = tocando && !self.relogio.parado;
        if self.giro.passar(ligado, self.relogio.agora) {
            self.animar(ui, LISO);
        }
    }

    /// Onde a capa fica dentro de um disco.
    pub(super) fn selo_do_disco(disco: Rect) -> Rect {
        Rect::from_center_size(disco.center(), disco.size() * SELO)
    }

    /// O disco com a capa no meio. Sem ela, fica só o vinil, esperando a que vem voando.
    pub(super) fn disco(&self, p: &Painter, onde: Rect, capa: Option<(Option<&str>, &str)>) {
        let (centro, raio) = (onde.center(), onde.width() / 2.0);
        let selo = raio * SELO;
        p.circle_filled(centro, raio, Color32::from_rgb(0x0b, 0x0b, 0x0d));
        let sulcos = ((raio - selo) / 2.6) as usize;
        for i in 1..sulcos {
            let r = lerp(selo..=raio, i as f32 / sulcos as f32);
            p.circle_stroke(centro, r, Stroke::new(0.7, Color32::from_white_alpha(16)));
        }
        reflexo(p, centro, selo, raio);
        p.circle_stroke(centro, raio - 0.5, (1.0, Color32::from_white_alpha(46)));
        if let Some((url, nome)) = capa {
            let angulo = self.giro.angulo;
            self.capas.redonda(p, centro, selo, url, nome, angulo);
        }
        // Os contornos também escondem o serrilhado da capa.
        p.circle_stroke(centro, selo, (1.6, Color32::from_rgb(0x0b, 0x0b, 0x0d)));
        let furo = (raio * 0.07).max(2.4);
        p.circle(
            centro,
            furo,
            tema::cores().painel,
            Stroke::new(1.2, Color32::from_black_alpha(170)),
        );
    }
}

/// Um número de 0 a 1 que parece sorteado, mas é sempre o mesmo para a mesma semente.
fn sorte(semente: u64) -> f32 {
    let mut n = semente.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((n ^ (n >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// O brilho de 0 a 1 ao longo de uma piscada. São quatro jeitos, para o céu não piscar junto.
fn piscar(t: f32, jeito: u32) -> f32 {
    let t = if jeito % 2 == 1 { (t + 0.8) % 1.0 } else { t };
    let brilho = match t {
        ..0.2 => 1.0 - t / 0.2,
        ..0.6 => 0.0,
        ..0.8 => (t - 0.6) / 0.2,
        _ => 1.0,
    };
    if jeito >= 2 { 1.0 - brilho } else { brilho }
}

/// Onde a estrela cadente está e com que força, se ela estiver passando agora.
fn cadente(qual: usize, agora: f64, tudo: Rect) -> Option<(Pos2, f32)> {
    let (cada, dura) = CADENTES[qual];
    // Fora de compasso, para não saírem todas juntas.
    let conta = agora / cada + 0.37 * (qual + 1) as f64;
    let t = (conta.fract() * cada / dura) as f32;
    if t >= 1.0 {
        return None;
    }
    let vez = 1_000_000 + (conta as u64 * CADENTES.len() as u64 + qual as u64) * 4;
    let de = match sorte(vez) < 0.75 {
        true => pos2(
            tudo.right() - tudo.width() * 0.9 * sorte(vez + 1),
            tudo.top() - 4.0,
        ),
        false => pos2(
            tudo.right() + 4.0,
            tudo.top() + tudo.height() * 0.5 * sorte(vez + 1),
        ),
    };
    let forca = ((1.0 - t) / 0.3).min(1.0);
    Some((de + vec2(-1.0, 1.0) / SQRT_2 * CAMINHO * t, forca))
}

/// Uma luz que some para as beiradas.
fn clarao(p: &Painter, centro: Pos2, raio: f32, cor: Color32) {
    const LADOS: u32 = 14;
    let mut malha = Mesh::default();
    malha.colored_vertex(centro, cor);
    for i in 0..LADOS {
        let ponta = centro + raio * Vec2::angled(TAU * i as f32 / LADOS as f32);
        malha.colored_vertex(ponta, Color32::TRANSPARENT);
        malha.add_triangle(0, i + 1, (i + 1) % LADOS + 1);
    }
    p.add(Shape::mesh(malha));
}

/// A linha que a estrela cadente deixa, some para trás e para os lados.
fn rastro(p: &Painter, cabeca: Pos2, cor: Color32) {
    let para_tras = vec2(1.0, -1.0) / SQRT_2;
    let lado = para_tras.rot90() * 1.3;
    let fim = cabeca + para_tras * RASTRO;
    let mut malha = Mesh::default();
    malha.colored_vertex(cabeca, cor);
    malha.colored_vertex(cabeca + lado, Color32::TRANSPARENT);
    malha.colored_vertex(cabeca - lado, Color32::TRANSPARENT);
    malha.colored_vertex(fim, Color32::TRANSPARENT);
    malha.add_triangle(0, 1, 3);
    malha.add_triangle(0, 2, 3);
    p.add(Shape::mesh(malha));
}

/// A luz parada em cima do vinil, em dois lados opostos.
fn reflexo(p: &Painter, centro: Pos2, de: f32, ate: f32) {
    const PARTES: u32 = 48;
    let mut malha = Mesh::default();
    for i in 0..=PARTES {
        let angulo = TAU * i as f32 / PARTES as f32;
        let forca = (2.0 * (angulo - 0.9)).cos().max(0.0).powi(6);
        let cor = Color32::from_white_alpha((forca * 44.0) as u8);
        let raio = Vec2::angled(angulo);
        malha.colored_vertex(centro + de * raio, cor);
        malha.colored_vertex(centro + (ate - 1.0) * raio, cor);
        if i < PARTES {
            malha.add_triangle(2 * i, 2 * i + 1, 2 * i + 2);
            malha.add_triangle(2 * i + 1, 2 * i + 2, 2 * i + 3);
        }
    }
    p.add(Shape::mesh(malha));
}
