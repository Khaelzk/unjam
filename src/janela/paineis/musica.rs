//! O painel da música: aparece com as teclas de mídia e com o volume.
use super::pecas::{self, APAGADO, Botao, Trilho, quadrado};
use super::{Acao, Cena, icones};
use crate::janela::tema::{self, cores, escrever, painel, painel_medio};
use crate::preferencias::paineis::{Fundo, Musica};
use crate::spotify::Repetir;
use eframe::egui::epaint::{RectShape, Vertex};
use eframe::egui::{
    Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, TextureId, Ui, Vec2, pos2, vec2,
};

const CAPA: f32 = 82.0;
const FOLGA: f32 = 16.0;
/// Onde o texto e os botões começam.
const TEXTO: f32 = 112.0;
const BOTAO: f32 = 28.0;
const TOCAR: f32 = 36.0;
const VAO: f32 = 8.0;
const LINHA_DA_POSICAO: f32 = 36.0;
const QUEM_TOCA: f32 = 90.0;

pub fn tamanho(o: &Musica) -> Vec2 {
    let mais_baixo = if o.posicao { LINHA_DA_POSICAO } else { 0.0 };
    if o.compacto {
        return vec2(400.0, 60.0 + mais_baixo);
    }
    let conta = |sim: bool, largura: f32| if sim { largura } else { 0.0 };
    let ao_lado = conta(o.repetir, BOTAO + VAO)
        + conta(o.aleatorio, BOTAO + VAO)
        + conta(o.quem_toca, QUEM_TOCA);
    vec2(238.0 + ao_lado.max(72.0), 112.0 + mais_baixo)
}

/// Preenche o painel e devolve o que a pessoa pediu. `arrasto` guarda onde ela segura a bolinha.
pub fn desenhar(ui: &Ui, o: &Musica, cena: &Cena, arrasto: &mut Option<f32>) -> Option<Acao> {
    let onde = ui.max_rect();
    let url = cena.faixa().and_then(|f| f.capa.as_deref());
    if let Some(borroes) = url.and_then(|url| cena.capas.borroes(url)) {
        brilho(ui.painter(), onde, o.fundo, borroes.map(|b| b.id()));
    }
    let mut pediu = match o.compacto {
        true => compacto(ui, o, cena, onde),
        false => normal(ui, o, cena, onde),
    };
    if o.posicao {
        let linha = onde.with_min_y(onde.bottom() - LINHA_DA_POSICAO - 2.0);
        pediu = posicao(ui, cena, linha, arrasto).or(pediu);
    }
    pediu
}

fn normal(ui: &Ui, o: &Musica, cena: &Cena, onde: Rect) -> Option<Acao> {
    let mut pediu = None;
    let capa = Rect::from_min_size(onde.min + Vec2::splat(FOLGA), Vec2::splat(CAPA));
    capa_ou_nota(ui.painter(), cena, capa, 6.0, 40.0);

    let ate = onde.right() - FOLGA;
    let texto = Rect::from_min_max(
        pos2(onde.left() + TEXTO, onde.top() + 16.0),
        pos2(ate - if o.sempre { 20.0 } else { 0.0 }, onde.top() + 54.0),
    );
    titulo_e_artista(ui.painter(), cena, texto, o.centralizado);
    if o.sempre {
        let canto = quadrado(onde.right_top() + vec2(-22.0, 22.0), BOTAO);
        if fechar(ui, canto) {
            pediu = Some(Acao::Fechar);
        }
    }

    let y = onde.top() + 80.0;
    let quantos = usize::from(o.repetir) + usize::from(o.aleatorio);
    let largura = 2.0 * BOTAO + 32.0 + 2.0 * VAO + quantos as f32 * (BOTAO + VAO);
    let mut x = match o.centralizado && !o.quem_toca {
        true => (texto.left() + ate - largura) / 2.0,
        false => texto.left(),
    };
    pediu = tocar_e_pular(ui, cena, &mut x, y).or(pediu);
    let mut proximo = || {
        let lugar = quadrado(pos2(x + BOTAO / 2.0, y), BOTAO);
        x += BOTAO + VAO;
        lugar
    };
    if o.repetir {
        let (icone, rotulo) = match cena.repetir {
            Repetir::Nada => (icones::NAO_REPETIR, "Repetir a lista"),
            Repetir::Tudo => (icones::REPETIR, "Repetir só esta música"),
            Repetir::Uma => (icones::REPETIR_UMA, "Parar de repetir"),
        };
        let ligado = cena.repetir != Repetir::Nada;
        if modo(cena, icone, rotulo, ligado)
            .mostrar(ui, proximo())
            .clicked()
        {
            pediu = Some(Acao::Repetir(cena.repetir.proximo()));
        }
    }
    if o.aleatorio {
        let ligado = cena.aleatorio;
        let (icone, rotulo) = match ligado {
            true => (icones::ALEATORIO, "Desligar o aleatório"),
            false => (icones::SEM_ALEATORIO, "Ligar o aleatório"),
        };
        if modo(cena, icone, rotulo, ligado)
            .mostrar(ui, proximo())
            .clicked()
        {
            pediu = Some(Acao::Aleatorio(!ligado));
        }
    }
    if o.quem_toca && quem_toca(ui, cena, pos2(ate, y)) {
        pediu = Some(Acao::AbrirOUnjam);
    }
    pediu
}

fn compacto(ui: &Ui, o: &Musica, cena: &Cena, onde: Rect) -> Option<Acao> {
    let mut pediu = None;
    let capa = Rect::from_min_size(onde.min + vec2(10.0, 12.0), vec2(CAPA, 36.0));
    capa_ou_nota(ui.painter(), cena, capa, 6.0, 20.0);
    let com_fechar = if o.sempre { BOTAO + VAO } else { 0.0 };
    let texto = Rect::from_min_size(onde.min + vec2(100.0, 11.0), vec2(176.0 - com_fechar, 38.0));
    titulo_e_artista(ui.painter(), cena, texto, o.centralizado);
    let mut x = onde.left() + 284.0 - com_fechar;
    let y = onde.top() + 30.0;
    pediu = tocar_e_pular(ui, cena, &mut x, y).or(pediu);
    if o.sempre && fechar(ui, quadrado(pos2(x + BOTAO / 2.0, y), BOTAO)) {
        pediu = Some(Acao::Fechar);
    }
    pediu
}

/// Voltar, tocar e pular, a partir de `x`, que fica onde vem o próximo botão.
fn tocar_e_pular(ui: &Ui, cena: &Cena, x: &mut f32, y: f32) -> Option<Acao> {
    let mut pediu = None;
    let ligado = cena.tocando.is_some();
    let botao = |icone, rotulo| Botao {
        ligado,
        ..Botao::novo(icone, rotulo)
    };
    let mut lugar = |largura: f32, lado: f32| {
        let centro = pos2(*x + largura / 2.0, y);
        *x += largura + VAO;
        quadrado(centro, lado)
    };
    if botao(icones::VOLTAR, "Voltar")
        .mostrar(ui, lugar(BOTAO, BOTAO))
        .clicked()
    {
        pediu = Some(Acao::Voltar);
    }
    let toca = cena.toca();
    let tocar = match toca {
        true => botao(icones::PAUSAR, "Pausar"),
        false => botao(icones::TOCAR, "Tocar"),
    };
    if tocar.cheio(ui, lugar(32.0, TOCAR), cena.destaque).clicked() {
        pediu = Some(Acao::Tocar(!toca));
    }
    if botao(icones::PULAR, "Próxima música")
        .mostrar(ui, lugar(BOTAO, BOTAO))
        .clicked()
    {
        pediu = Some(Acao::Pular);
    }
    pediu
}

/// Repetir e aleatório: apagados enquanto desligados.
fn modo<'a>(cena: &Cena, icone: tema::Desenho, rotulo: &'a str, aceso: bool) -> Botao<'a> {
    let forca = if aceso { 1.0 } else { APAGADO };
    Botao {
        lado: 18.0,
        cor: cores().texto.gamma_multiply(forca),
        ligado: cena.tocando.is_some(),
        ..Botao::novo(icone, rotulo)
    }
}

fn fechar(ui: &Ui, onde: Rect) -> bool {
    Botao::novo(icones::FECHAR, "Fechar o painel")
        .mostrar(ui, onde)
        .clicked()
}

fn titulo_e_artista(p: &Painter, cena: &Cena, onde: Rect, no_meio: bool) {
    let (x, ancora) = match no_meio {
        true => (onde.center().x, Align2::CENTER_CENTER),
        false => (onde.left(), Align2::LEFT_CENTER),
    };
    let faixa = cena.faixa();
    let nome = faixa.map_or("Nada tocando", |f| f.nome.as_str());
    let artistas = faixa.map_or("Unjam", |f| f.artistas.as_str());
    let (texto, fonte) = (cores().texto, painel_medio(14.0));
    let em_cima = pos2(x, onde.top() + 9.5);
    escrever(p, em_cima, ancora, nome, fonte.clone(), texto, onde.width());
    let embaixo = pos2(x, onde.top() + 28.5);
    let apagado = texto.gamma_multiply(APAGADO);
    escrever(p, embaixo, ancora, artistas, fonte, apagado, onde.width());
}

/// O gato e o nome, encostados à direita. `true` quando clicados.
fn quem_toca(ui: &Ui, cena: &Cena, direita: Pos2) -> bool {
    let p = ui.painter();
    let nome = if cena.na_jam { "Unjam na Jam" } else { "Unjam" };
    let cor = cores().texto.gamma_multiply(APAGADO);
    let nome = tema::bloco(p, nome, painel(10.0), cor, 48.0, 2);
    let tamanho = vec2(nome.size().x + 26.0, BOTAO);
    let onde = Rect::from_min_size(direita - vec2(tamanho.x, BOTAO / 2.0), tamanho);
    let r = pecas::tocavel(ui, onde, "Abrir o Unjam", true);
    if r.hovered() {
        p.rect_filled(onde, 4.0, cores().texto.gamma_multiply(0.09));
    }
    let gato = quadrado(onde.left_center() + vec2(11.0, 0.0), 14.0);
    redondo(p, gato, cena.foto.id());
    let texto = onde.left_center() + vec2(22.0, -nome.size().y / 2.0);
    p.galley(texto, nome, cor);
    r.clicked()
}

pub fn redondo(p: &Painter, onde: Rect, textura: TextureId) {
    let tudo = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    let raio = onde.width() / 2.0;
    p.add(RectShape::filled(onde, raio, Color32::WHITE).with_texture(textura, tudo));
}

fn posicao(ui: &Ui, cena: &Cena, onde: Rect, arrasto: &mut Option<f32>) -> Option<Acao> {
    let duracao = cena.faixa().map_or(0, |f| f.duracao_ms);
    let passou = cena.tocando.map_or(0, |t| t.posicao_ms());
    let inteira = duracao.max(1) as f32;
    let valor = arrasto.unwrap_or(passou as f32 / inteira);
    let y = onde.top() + 14.0;
    let trilho = Rect::from_center_size(
        pos2(onde.center().x, y),
        vec2(onde.width() - 2.0 * (FOLGA + 46.0), 18.0),
    );
    let ms = |parte: f32| (f64::from(parte.clamp(0.0, 1.0)) * duracao as f64) as u64;
    let mut pediu = None;
    let id = ui.scope_id().with("posição da música");
    let mut mostrar = valor;
    match pecas::trilho(ui, trilho, id, "Posição na música", valor, cena.destaque) {
        Trilho::Quieto => *arrasto = None,
        Trilho::Arrastando(parte) => {
            (*arrasto, mostrar) = (Some(parte), parte);
        }
        Trilho::Soltou(parte) => {
            (*arrasto, mostrar) = (None, parte);
            pediu = (duracao > 0).then(|| Acao::IrPara(ms(parte)));
        }
    }
    let (p, cor) = (ui.painter(), cores().texto.gamma_multiply(APAGADO));
    let (esquerda, direita) = (onde.left() + FOLGA, onde.right() - FOLGA);
    for (x, ancora, texto) in [
        (esquerda, Align2::LEFT_CENTER, relogio(ms(mostrar))),
        (direita, Align2::RIGHT_CENTER, relogio(duracao)),
    ] {
        escrever(p, pos2(x, y), ancora, &texto, painel(12.0), cor, 46.0);
    }
    if cena.toca() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
    pediu
}

/// Sempre com dois números em cada parte.
fn relogio(ms: u64) -> String {
    let s = ms / 1000;
    match s / 3600 {
        0 => format!("{:02}:{:02}", s / 60, s % 60),
        horas => format!("{horas}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

/// A capa cortada para caber, ou uma nota musical enquanto não há uma.
pub fn capa_ou_nota(p: &Painter, cena: &Cena, onde: Rect, raio: f32, nota: f32) {
    let Some(faixa) = cena.faixa() else {
        tema::desenhar(
            p,
            quadrado(onde.center(), nota),
            icones::NOTA,
            cena.destaque,
        );
        return;
    };
    cena.capas
        .cortada(p, onde, raio, faixa.capa.as_deref(), &faixa.nome);
}

/// A capa embaçada atrás de tudo, que some para as bordas.
pub fn brilho(p: &Painter, onde: Rect, qual: Fundo, [borrao, muito]: [TextureId; 2]) {
    // Que parte da imagem fica em cada ponto do painel, de 0 a 1.
    let na_imagem = |ponto: Pos2, lados: Vec2| {
        let do_meio = ponto - onde.center();
        pos2(0.5 + do_meio.x / lados.x, 0.5 + do_meio.y / lados.y)
    };
    let largura = onde.width();
    let forca: Box<dyn Fn(Pos2) -> (Pos2, f32)> = match qual {
        Fundo::Nenhum => return,
        Fundo::BrilhoDaCapa => Box::new(move |ponto| {
            let uv = na_imagem(ponto, Vec2::splat(largura * 1.2));
            let longe = radial(uv, pos2(0.1, 0.5), vec2(0.7, 0.3), 0.1);
            (uv, 1.0 - longe / 0.75)
        }),
        Fundo::BrilhoAscendente => Box::new(move |ponto| {
            let uv = na_imagem(ponto, onde.size() * 1.8);
            let longe = radial(uv, pos2(0.5, 1.0), vec2(0.4, 0.7), 0.0);
            (uv, 0.8 * (1.0 - longe))
        }),
        Fundo::Desfoque => {
            Box::new(move |ponto| (na_imagem(ponto, Vec2::splat(largura * 1.2)), 0.3))
        }
    };
    let textura = match qual {
        Fundo::BrilhoAscendente => muito,
        _ => borrao,
    };
    const COLUNAS: u32 = 32;
    const LINHAS: u32 = 16;
    let mut malha = Mesh::with_texture(textura);
    for j in 0..=LINHAS {
        for i in 0..=COLUNAS {
            let parte = vec2(i as f32 / COLUNAS as f32, j as f32 / LINHAS as f32);
            let pos = onde.min + parte * onde.size();
            let (uv, forca) = forca(pos);
            let color = Color32::WHITE.gamma_multiply(forca.clamp(0.0, 1.0));
            malha.vertices.push(Vertex { pos, uv, color });
            if i < COLUNAS && j < LINHAS {
                let a = j * (COLUNAS + 1) + i;
                malha.add_triangle(a, a + 1, a + COLUNAS + 1);
                malha.add_triangle(a + 1, a + COLUNAS + 1, a + COLUNAS + 2);
            }
        }
    }
    p.add(Shape::mesh(malha));
}

/// Quanto falta para a beira de uma mancha oval, de 0 no ponto mais forte a 1. O ponto mais forte
/// fica `desvio` à direita do centro.
fn radial(ponto: Pos2, centro: Pos2, raios: Vec2, desvio: f32) -> f32 {
    let foco = desvio / raios.x;
    let d = (ponto - centro) / raios - vec2(foco, 0.0);
    let ao_longo = d.x * foco;
    let resto = 1.0 - foco * foco;
    (ao_longo + (ao_longo * ao_longo + d.length_sq() * resto).sqrt()) / resto
}
