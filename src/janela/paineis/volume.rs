//! O volume do computador e o de cada programa, no lugar do aviso do Windows.
use super::flutuante::{Flutuante, MARGEM, NUNCA, encaixar};
use super::pecas::{self, APAGADO, Botao, Trilho, quadrado};
use super::som::{Programa, Retrato};
use super::{Acao, Meio, icones};
use crate::janela::tema::{self, cores, escrever, painel, painel_medio};
use crate::preferencias::paineis::{Lugar, PARA_BAIXO, PARA_CIMA, Saida, Volume as Escolhas};
use eframe::egui::{
    Align2, Color32, Rect, ScrollArea, Ui, UiBuilder, Vec2, emath::Rot2, pos2, vec2,
};
use std::f32::consts::PI;

const LARGURA: f32 = 240.0;
pub const FECHADO: f32 = 50.0;
const PROGRAMA: f32 = 32.0;
const TITULO: f32 = 40.0;
/// Daqui para cima, a lista rola.
const LISTA: f32 = 220.0;
/// O espaço entre este painel e o da música, quando andam juntos.
const VAO: f32 = 8.0;
/// Entre um aviso e outro, para a tecla segurada não ficar chamando.
const DESCANSO: f64 = 0.5;

pub struct Cena<'a> {
    pub retrato: &'a Retrato,
    pub destaque: Color32,
    /// De 0, só o volume geral, a 1, com a lista inteira.
    pub aberto: f32,
}

pub fn altura_aberta(programas: usize) -> f32 {
    FECHADO + (TITULO + programas as f32 * PROGRAMA + 8.0).min(LISTA)
}

pub fn desenhar(ui: &mut Ui, o: &Escolhas, cena: &Cena) -> Vec<Acao> {
    let mut pediu = Vec::new();
    let onde = ui.max_rect();
    let y = onde.top() + 24.0;
    let (volume, mudo) = cena.retrato.volume.unwrap_or((0.0, true));
    let icone = match (mudo, cena.retrato.fone, volume) {
        (true, ..) => icones::MUDO,
        (_, true, _) => icones::FONE,
        (.., v) if v < 0.1 => icones::SOM_BAIXO,
        (.., v) if v < 0.5 => icones::SOM_MEDIO,
        _ => icones::SOM_ALTO,
    };
    let rotulo = if mudo { "Ligar o som" } else { "Tirar o som" };
    let botao = Botao {
        lado: 16.0,
        ..Botao::novo(icone, rotulo)
    };
    let canto = quadrado(pos2(onde.left() + 24.0, y), 32.0);
    if botao.mostrar(ui, canto).clicked() {
        pediu.push(Acao::MudoDoPc(!mudo));
    }
    let mut direita = onde.right() - 12.0;
    if o.mixer {
        let seta = quadrado(pos2(direita - 12.0, y), 24.0);
        direita -= 24.0;
        let r = pecas::tocavel(ui, seta, "Mostrar o volume de cada programa", true);
        let forca = if r.hovered() { 0.14 } else { 0.08 };
        let p = ui.painter();
        p.rect_filled(seta, 4.0, cores().texto.gamma_multiply(forca));
        setinha(ui, seta, PI * cena.aberto);
        if r.clicked() {
            pediu.push(Acao::AbrirMixer(cena.aberto < 0.5));
        }
    }
    let numero = pos2(direita - 8.0 - 12.0, y);
    direita -= 40.0;
    let trilho = Rect::from_min_max(pos2(onde.left() + 44.0, y - 9.0), pos2(direita, y + 9.0));
    let id = ui.scope_id().with("volume do computador");
    let mut mostrar = volume;
    let fez = pecas::trilho(
        ui,
        trilho,
        id,
        "Volume do computador",
        volume,
        cena.destaque,
    );
    if let Trilho::Arrastando(v) | Trilho::Soltou(v) = fez {
        mostrar = v;
        pediu.push(Acao::VolumeDoPc(v));
    }
    porcento(ui, numero, mostrar, 14.0);
    if cena.aberto > 0.0 {
        let lista = onde.with_min_y(onde.top() + FECHADO);
        programas(ui, o, cena, lista, &mut pediu);
    }
    pediu
}

fn setinha(ui: &Ui, onde: Rect, angulo: f32) {
    let volta = Rot2::from_angle(angulo);
    let ponta = |x: f32, y: f32| onde.center() + volta * vec2(x, y);
    let traco = eframe::egui::Stroke::new(1.3, cores().texto);
    ui.painter().line(
        vec![ponta(-5.0, 2.5), ponta(0.0, -2.5), ponta(5.0, 2.5)],
        traco,
    );
}

fn porcento(ui: &Ui, onde: eframe::egui::Pos2, volume: f32, tamanho: f32) {
    let texto = format!("{}", (volume * 100.0).round());
    let (meio, cor) = (Align2::CENTER_CENTER, cores().texto);
    escrever(ui.painter(), onde, meio, &texto, painel(tamanho), cor, 30.0);
}

fn programas(ui: &mut Ui, o: &Escolhas, cena: &Cena, onde: Rect, pediu: &mut Vec<Acao>) {
    let risco = cores().texto.gamma_multiply(0.09);
    ui.painter().hline(onde.x_range(), onde.top(), (1.0, risco));
    let altura = TITULO + cena.retrato.programas.len() as f32 * PROGRAMA + 8.0;
    let mut dentro = ui.new_child(UiBuilder::new().max_rect(onde.with_min_y(onde.top() + 1.0)));
    ScrollArea::vertical()
        .id_salt("programas")
        .max_height(LISTA)
        .show(&mut dentro, |ui| {
            let (_, tudo) = ui.allocate_space(vec2(onde.width(), altura));
            let titulo = pos2(tudo.left() + 16.0, tudo.top() + 22.0);
            let (ancora, fonte) = (Align2::LEFT_CENTER, painel_medio(14.0));
            let texto = "Mixer de volume";
            let cor = cores().texto;
            escrever(ui.painter(), titulo, ancora, texto, fonte, cor, 200.0);
            for (i, programa) in cena.retrato.programas.iter().enumerate() {
                let canto = tudo.min + vec2(8.0, TITULO + i as f32 * PROGRAMA);
                let linha = Rect::from_min_size(canto, vec2(tudo.width() - 16.0, PROGRAMA));
                um_programa(ui, o, cena, programa, linha, pediu);
            }
        });
}

fn um_programa(
    ui: &Ui,
    o: &Escolhas,
    cena: &Cena,
    programa: &Programa,
    onde: Rect,
    pediu: &mut Vec<Acao>,
) {
    let p = ui.painter();
    if o.realcar && programa.tocando {
        p.rect_filled(onde, 4.0, cena.destaque.gamma_multiply(0.1));
    }
    let y = onde.center().y;
    let botao = quadrado(pos2(onde.left() + 16.0, y), PROGRAMA);
    let acao = if programa.mudo { "Ligar" } else { "Tirar" };
    let rotulo = format!("{acao} o som de {}", programa.nome);
    let r = pecas::tocavel(ui, botao, &rotulo, true);
    if r.hovered() {
        p.rect_filled(botao, 4.0, cores().texto.gamma_multiply(0.09));
    }
    let forca = if programa.mudo { APAGADO } else { 1.0 };
    let desenho = quadrado(botao.center(), 16.0);
    match &programa.icone {
        Some(imagem) => {
            let tudo = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.image(
                imagem.id(),
                desenho,
                tudo,
                Color32::WHITE.gamma_multiply(forca),
            );
        }
        None => {
            let cor = cores().texto.gamma_multiply(forca);
            tema::desenhar(p, desenho, icones::PROGRAMA, cor);
        }
    }
    if programa.mudo {
        let canto = quadrado(botao.center() + vec2(8.0, 8.0), 12.0);
        tema::desenhar(p, canto, icones::MUDO, cores().texto);
    }
    if r.clicked() {
        pediu.push(Acao::MudoDe(programa.id.clone(), !programa.mudo));
    }
    let trilho = Rect::from_min_max(
        pos2(onde.left() + 36.0, y - 9.0),
        pos2(onde.right() - 40.0, y + 9.0),
    );
    let rotulo = format!("Volume de {}", programa.nome);
    let id = ui.scope_id().with(&programa.id);
    let mut mostrar = programa.volume;
    let fez = pecas::trilho(ui, trilho, id, &rotulo, programa.volume, cena.destaque);
    if let Trilho::Arrastando(v) | Trilho::Soltou(v) = fez {
        mostrar = v;
        pediu.push(Acao::VolumeDe(programa.id.clone(), v));
    }
    porcento(ui, pos2(onde.right() - 20.0, y), mostrar, 12.0);
}

pub struct Volume {
    janela: Flutuante,
    aberto: bool,
    /// De 0 a 1 enquanto a lista abre.
    quanto: f32,
    andou_em: f64,
    chamado_em: f64,
}

impl Volume {
    pub fn novo() -> Volume {
        Volume {
            janela: Flutuante::novo("Unjam: volume"),
            aberto: false,
            quanto: 0.0,
            andou_em: 0.0,
            chamado_em: f64::MIN,
        }
    }

    pub fn janela(&mut self) -> &mut Flutuante {
        &mut self.janela
    }

    /// `musica` é onde o painel da música está, se está à vista.
    pub fn mostrar(&mut self, meio: &mut Meio, musica: Option<[i32; 4]>, com_mixer: bool) {
        let agora = meio.agora;
        if !com_mixer && self.janela.aberto() && agora - self.chamado_em < DESCANSO {
            self.janela.segurar(agora);
            self.janela.refazer();
            return;
        }
        self.chamado_em = agora;
        if !self.janela.a_vista() {
            (self.aberto, self.quanto) = (false, 0.0);
        }
        self.aberto |= com_mixer;
        let o = &meio.escolhas.volume;
        let (estilo, escala) = (meio.estilo(o.vidro), meio.tela().escala);
        let (alvo, saida) = self.alvo(meio, musica);
        let dura = f64::from(o.duracao) / 1000.0;
        self.janela
            .mostrar(estilo, escala, alvo, saida, dura, agora);
        meio.som.listar(o.mixer);
        meio.som.esconder_o_do_windows(true);
    }

    pub fn abrir_mixer(&mut self, meio: &mut Meio, abrir: bool) {
        (self.aberto, self.andou_em) = (abrir, meio.agora);
        self.janela.segurar(meio.agora);
        self.janela.refazer();
    }

    fn alvo(&self, meio: &Meio, musica: Option<[i32; 4]>) -> ([i32; 4], Saida) {
        let tela = meio.tela();
        let cheia = altura_aberta(meio.som.retrato().programas.len());
        let quanto = 1.0 - (1.0 - self.quanto).powi(2);
        let altura = FECHADO + (cheia - FECHADO) * quanto;
        let junto = musica.filter(|_| meio.escolhas.volume.com_a_musica);
        let Some([x0, y0, x1, y1]) = junto else {
            let tamanho = vec2(LARGURA, altura.round());
            let alvo = encaixar(&tela, Lugar::BaixoCentro, tamanho, MARGEM);
            return (alvo, PARA_BAIXO);
        };
        let em = |v: f32| (v * tela.escala).round() as i32;
        let (altura, vao) = (em(altura.round()), em(VAO));
        match meio.escolhas.musica.lugar.no_alto() {
            true => ([x0, y1 + vao, x1, y1 + vao + altura], PARA_CIMA),
            false => ([x0, y0 - vao - altura, x1, y0 - vao], PARA_BAIXO),
        }
    }

    pub fn passo(&mut self, meio: &mut Meio, musica: Option<[i32; 4]>) -> f64 {
        if !self.janela.a_vista() {
            return NUNCA;
        }
        // A lista abre um pouco mais depressa que o painel.
        let dura = meio.movimento() / 1.4;
        let passou = (meio.agora - self.andou_em).clamp(0.0, 0.05) as f32;
        self.andou_em = meio.agora;
        let anda = if dura > 0.0 { passou / dura } else { 1.0 };
        let alvo = f32::from(u8::from(self.aberto));
        let abrindo = self.quanto != alvo;
        self.quanto = match self.aberto {
            true => (self.quanto + anda).min(1.0),
            false => (self.quanto - anda).max(0.0),
        };
        if abrindo {
            self.janela.refazer();
        }
        let (alvo, _) = self.alvo(meio, musica);
        self.janela.mudar_alvo(alvo);

        let (aberto, mut pediu) = (self.quanto, Vec::new());
        let retrato = meio.som.retrato();
        let p = meio.partes();
        let o = &p.escolhas.volume;
        let cena = Cena {
            retrato: &retrato,
            destaque: p.cena.destaque,
            aberto,
        };
        let volta = self.janela.passo(p.ctx, p.pincel, p.agora, |ui| {
            super::fundo(ui, !o.vidro);
            pediu.append(&mut desenhar(ui, o, &cena));
        });
        meio.acoes.append(&mut pediu);
        if !self.janela.a_vista() {
            meio.som.listar(false);
            meio.som.esconder_o_do_windows(false);
        }
        if abrindo { meio.agora } else { volta }
    }
}

/// O tamanho do painel com tantos programas à vista, para o desenho de exemplo.
pub fn tamanho(programas: usize) -> Vec2 {
    vec2(LARGURA, altura_aberta(programas))
}
