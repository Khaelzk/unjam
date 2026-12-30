//! O que aparece quando o mouse para no ícone do Unjam na barra de tarefas: um cartão com a música
//! e, embaixo dele, os botões de voltar, tocar e pular. É o próprio Windows quem mostra os dois.
//! Com o mouse em cima do cartão, ele mostra a janela inteira, e também pede a imagem dela aqui.
use super::flutuante::NUNCA;
use super::musica::{brilho, capa_ou_nota, redondo};
use super::pecas::quadrado;
use super::vidro::{Estampa, em_letras, escala_de};
use super::widget::windows_claro;
use super::{Acao, Avisar, Aviso, Cena, Meio};
use crate::janela::tema::{self, Icone, cores, escrever, painel, painel_medio};
use crate::preferencias::paineis::Fundo;
use eframe::egui::{Align2, Color32, Painter, Rect, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use std::cell::Cell;
use std::ptr::null;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::{
    ITaskbarList3, THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_DISABLED, THBF_ENABLED, THBF_HIDDEN,
    THUMBBUTTON, TaskbarList,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWM_SIT_DISPLAYFRAME, DWMWA_FORCE_ICONIC_REPRESENTATION, DWMWA_HAS_ICONIC_BITMAP,
    DwmInvalidateIconicBitmaps, DwmSetIconicLivePreviewBitmap, DwmSetIconicThumbnail,
    DwmSetWindowAttribute,
};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, THBN_CLICKED,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, HICON, IsIconic, RegisterWindowMessageW, SIZE_MINIMIZED, WINDOWPOS, WM_COMMAND,
    WM_DWMSENDICONICLIVEPREVIEWBITMAP, WM_DWMSENDICONICTHUMBNAIL, WM_SIZE, WM_WINDOWPOSCHANGING,
};

/// De quanto em quanto tempo o cartão anda, enquanto está à vista.
const ANDA: f64 = 1.0;
/// O menor tempo entre um cartão e outro, para a capa que surge aos poucos.
const DEPRESSA: f64 = 0.1;
/// Lado dos ícones, em pontos.
const ICONE: f32 = 16.0;
/// Os cantos do cartão e os da capa.
const RAIO: f32 = 8.0;
const VOLTAR: u32 = 1;
const TOCAR: u32 = 2;
const PULAR: u32 = 3;
/// Para onde o Windows leva as janelas minimizadas.
const LONGE: i32 = -32000;
/// Se a pessoa quer o cartão. Sem ele, o Windows cuida da imagem da janela sozinho.
static LIGADO: AtomicBool = AtomicBool::new(false);

/// O que a barra de tarefas disse à janela do app.
pub enum Pedido {
    /// O ícone acabou de surgir nela, sem botões.
    Surgiu,
    Botao(u32),
    /// Quer um cartão, que caiba nestes pixels.
    Cartao([i32; 2]),
}

/// Escuta esses pedidos, que só chegam à janela do app. Vive na linha de execução dela.
pub struct Escuta {
    janela: HWND,
    ouvinte: *mut Ouvinte,
}

struct Ouvinte {
    avisar: Avisar,
    /// A janela como estava ao ser minimizada: depois disso não há mais o que copiar.
    retrato: Cell<Option<Estampa>>,
}

impl Ouvinte {
    /// Entrega ao Windows a imagem da janela inteira.
    fn mostrar_janela(&self, j: HWND) {
        // SAFETY: só pergunta como a janela está.
        let minimizada = unsafe { IsIconic(j) } != 0;
        let retrato = match minimizada {
            true => self.retrato.take(),
            false => Estampa::da_janela(j),
        };
        let Some(retrato) = retrato else { return };
        // SAFETY: a janela é deste programa, e o Windows copia a imagem antes de voltar.
        unsafe {
            DwmSetIconicLivePreviewBitmap(j, retrato.mapa(), null(), DWM_SIT_DISPLAYFRAME);
        }
        self.retrato.set(minimizada.then_some(retrato));
    }
}

impl Escuta {
    pub fn nova(janela: isize, avisar: Avisar) -> Escuta {
        let escuta = Escuta {
            janela: janela as HWND,
            ouvinte: Box::into_raw(Box::new(Ouvinte {
                avisar,
                retrato: Cell::new(None),
            })),
        };
        // SAFETY: a janela é desta linha de execução, e `ouvinte` só é solto depois do registro
        // ser desfeito, em `drop`.
        unsafe { SetWindowSubclass(escuta.janela, Some(ouvir), 1, escuta.ouvinte as usize) };
        escuta
    }
}

impl Drop for Escuta {
    fn drop(&mut self) {
        // SAFETY: desfaz o que foi feito em `nova`; se a janela já se foi, só devolve erro.
        unsafe {
            RemoveWindowSubclass(self.janela, Some(ouvir), 1);
            drop(Box::from_raw(self.ouvinte));
        }
    }
}

/// O aviso de que o ícone surgiu não tem número fixo: o Windows dá um quando perguntam.
fn surgiu() -> u32 {
    static NUMERO: OnceLock<u32> = OnceLock::new();
    *NUMERO.get_or_init(|| {
        let nome = em_letras("TaskbarButtonCreated");
        // SAFETY: o texto termina em zero e vive durante a chamada.
        unsafe { RegisterWindowMessageW(nome.as_ptr()) }
    })
}

unsafe extern "system" fn ouvir(
    j: HWND,
    aviso: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    ouvinte: usize,
) -> LRESULT {
    // SAFETY: `ouvinte` vive enquanto a janela é escutada.
    let ouvinte = unsafe { &*(ouvinte as *const Ouvinte) };
    let avisar = |pedido| (ouvinte.avisar)(Aviso::Miniatura(pedido));
    let (alto, baixo) = (|v: usize| (v >> 16) & 0xffff, |v: usize| v & 0xffff);
    match aviso {
        WM_COMMAND if alto(w) == THBN_CLICKED as usize => {
            avisar(Pedido::Botao(baixo(w) as u32));
            return 0;
        }
        WM_DWMSENDICONICTHUMBNAIL => {
            let l = l as usize;
            avisar(Pedido::Cartao([alto(l) as i32, baixo(l) as i32]));
            // Do ícone, o mouse costuma subir para o cartão. Pedida só nessa hora, a janela
            // inteira apareceria em branco por um instante.
            ouvinte.mostrar_janela(j);
            return 0;
        }
        WM_DWMSENDICONICLIVEPREVIEWBITMAP => {
            ouvinte.mostrar_janela(j);
            return 0;
        }
        WM_WINDOWPOSCHANGING if LIGADO.load(Ordering::Relaxed) => {
            // SAFETY: neste aviso, `l` é o lugar para onde a janela vai.
            let vai = unsafe { &*(l as *const WINDOWPOS) };
            // A janela já conta como minimizada, mas ainda tem o tamanho e a imagem de antes.
            if (vai.x, vai.y) == (LONGE, LONGE)
                && let Some(retrato) = Estampa::da_janela(j)
            {
                ouvinte.retrato.set(Some(retrato));
            }
        }
        // De volta à tela, o retrato ficou velho.
        WM_SIZE if w != SIZE_MINIMIZED as usize => ouvinte.retrato.set(None),
        outro if outro == surgiu() => avisar(Pedido::Surgiu),
        _ => {}
    }
    // SAFETY: repassa à janela o que o Windows mandou.
    unsafe { DefSubclassProc(j, aviso, w, l) }
}

/// O que muda nos botões.
#[derive(Clone, Copy, PartialEq)]
struct Jeito {
    ligado: bool,
    com_musica: bool,
    toca: bool,
    claro: bool,
    disco: Color32,
    escala: f32,
}

pub struct Miniatura {
    janela: Option<isize>,
    barra: Option<ITaskbarList3>,
    /// Os botões como o Windows os conhece. Sem isto, ele ainda não tem nenhum.
    botoes: Option<Jeito>,
    tentar: bool,
    /// O cartão está no lugar da foto da janela.
    com_cartao: bool,
    pediu: Option<[i32; 2]>,
    /// O Windows guarda o último cartão até alguém dizer que mudou.
    entregue: bool,
    trocar_em: f64,
}

impl Miniatura {
    pub fn nova(janela: Option<isize>) -> Miniatura {
        // SAFETY: a linha dos painéis fica ligada ao COM até acabar, e o objeto é do Windows.
        let barra = unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                .and_then(|b| b.HrInit().map(|()| b))
        };
        Miniatura {
            janela,
            barra: barra.ok(),
            botoes: None,
            tentar: true,
            com_cartao: false,
            pediu: None,
            entregue: false,
            trocar_em: NUNCA,
        }
    }

    /// Devolve o que a pessoa quis, se foi um botão.
    pub fn receber(&mut self, pedido: Pedido, cena: &Cena) -> Option<Acao> {
        match pedido {
            Pedido::Surgiu => (self.botoes, self.tentar) = (None, true),
            Pedido::Cartao(lados) => self.pediu = Some(lados).filter(|[l, a]| *l > 0 && *a > 0),
            Pedido::Botao(VOLTAR) => return Some(Acao::Voltar),
            Pedido::Botao(TOCAR) => return Some(Acao::Tocar(!cena.toca())),
            Pedido::Botao(PULAR) => return Some(Acao::Pular),
            Pedido::Botao(_) => {}
        }
        None
    }

    /// O desenho mudou.
    pub fn refazer(&mut self) {
        self.tentar = true;
        if self.entregue {
            self.trocar_em = 0.0;
        }
    }

    pub fn passo(&mut self, meio: &mut Meio) -> f64 {
        let Some(janela) = self.janela else {
            return NUNCA;
        };
        let janela = janela as HWND;
        let ligado = meio.escolhas.miniatura.ligado;
        LIGADO.store(ligado, Ordering::Relaxed);
        let tocando = meio.visao.tocando.as_ref();
        // Sem música, a foto da janela diz mais do que um cartão vazio.
        self.mostrar_cartao(janela, ligado && tocando.is_some());
        if let Some(url) = tocando
            .and_then(|t| t.faixa.capa.as_deref())
            .filter(|_| ligado)
        {
            // Pede a capa antes, para o cartão já nascer com ela.
            meio.capas.borroes(url);
        }
        if std::mem::take(&mut self.tentar) || self.pediu.is_some() {
            self.vestir_botoes(janela, meio);
        }
        if let Some(lados) = self.pediu.take().filter(|_| self.com_cartao) {
            let volta = self.entregar(janela, lados, meio);
            self.trocar_em = meio.agora + volta;
        }
        if meio.agora >= self.trocar_em {
            (self.trocar_em, self.entregue) = (NUNCA, false);
            // SAFETY: a janela é deste programa. Se o cartão está à vista, o Windows pede outro.
            unsafe { DwmInvalidateIconicBitmaps(janela) };
        }
        self.trocar_em
    }

    fn mostrar_cartao(&mut self, janela: HWND, sim: bool) {
        if self.com_cartao == sim {
            return;
        }
        (self.com_cartao, self.entregue, self.trocar_em) = (sim, false, NUNCA);
        let valor = i32::from(sim);
        for qual in [DWMWA_HAS_ICONIC_BITMAP, DWMWA_FORCE_ICONIC_REPRESENTATION] {
            // SAFETY: a janela é deste programa, e o valor vive durante a chamada.
            unsafe { DwmSetWindowAttribute(janela, qual as u32, (&raw const valor).cast(), 4) };
        }
    }

    /// Desenha o cartão e devolve daqui a quantos segundos ele fica velho.
    fn entregar(&mut self, janela: HWND, lados: [i32; 2], meio: &mut Meio) -> f64 {
        let escala = escala_de(janela);
        let p = meio.partes();
        let feito = Estampa::nova(
            "Unjam: miniatura",
            lados,
            escala,
            (p.ctx, p.pincel, p.agora),
            |ui| cartao(ui.painter(), ui.max_rect(), &p.cena),
        );
        let Some((mut cartao, volta)) = feito else {
            return NUNCA;
        };
        cartao.arredondar(RAIO * escala);
        // SAFETY: a janela é deste programa, e o Windows copia a imagem antes de voltar.
        self.entregue = unsafe { DwmSetIconicThumbnail(janela, cartao.mapa(), 0) } >= 0;
        let volta = volta.as_secs_f64().max(DEPRESSA);
        if p.cena.toca() {
            volta.min(ANDA)
        } else {
            volta
        }
    }

    fn vestir_botoes(&mut self, janela: HWND, meio: &mut Meio) {
        let Some(barra) = &self.barra else { return };
        let jeito = Jeito {
            ligado: meio.escolhas.miniatura.ligado,
            com_musica: meio.visao.tocando.is_some(),
            toca: meio.cena().toca(),
            claro: windows_claro(),
            disco: meio.cena().destaque,
            escala: escala_de(janela),
        };
        if self.botoes == Some(jeito) || (self.botoes.is_none() && !jeito.ligado) {
            return;
        }
        let (icone, dica) = tocar_ou_pausar(jeito.toca);
        let com = jeito.com_musica;
        let botoes = [
            (VOLTAR, Icone::Voltar, "Voltar", com),
            (TOCAR, icone, dica, true),
            (PULAR, Icone::Pular, "Próxima música", com),
        ];
        let botoes = botoes.map(|(id, icone, dica, vale)| {
            let mut botao = THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: id,
                hIcon: windows::Win32::UI::WindowsAndMessaging::HICON(em_icone(meio, icone, jeito)),
                dwFlags: match (jeito.ligado, vale) {
                    (false, _) => THBF_HIDDEN,
                    (_, true) => THBF_ENABLED,
                    (_, false) => THBF_DISABLED,
                },
                ..Default::default()
            };
            for (letra, da_dica) in botao.szTip.iter_mut().zip(em_letras(dica)) {
                *letra = da_dica;
            }
            botao
        });
        let janela = windows::Win32::Foundation::HWND(janela);
        // SAFETY: a janela é deste programa, e o Windows copia os ícones antes de voltar.
        let deu = unsafe {
            match self.botoes {
                Some(_) => barra.ThumbBarUpdateButtons(janela, &botoes),
                None => barra.ThumbBarAddButtons(janela, &botoes),
            }
        };
        if deu.is_ok() {
            self.botoes = Some(jeito);
        }
        for botao in botoes {
            // SAFETY: cada ícone foi feito aqui e ninguém mais o usa.
            unsafe { DestroyIcon(botao.hIcon.0) };
        }
    }
}

/// Voltar e pular são lisos; o do meio é um disco na cor do tema, como o do app.
fn botao(p: &Painter, onde: Rect, qual: Icone, tinta: Color32, disco: Color32) {
    if matches!(qual, Icone::Voltar | Icone::Pular) {
        tema::icone(p, onde, qual, tinta);
        return;
    }
    p.circle_filled(onde.center(), onde.width() / 2.0, disco);
    let dentro = quadrado(onde.center(), onde.width() * 0.75);
    tema::icone(p, dentro, qual, tema::ESCURO);
}

fn tocar_ou_pausar(toca: bool) -> (Icone, &'static str) {
    match toca {
        true => (Icone::Pausar, "Pausar"),
        false => (Icone::Tocar, "Tocar"),
    }
}

fn em_icone(meio: &mut Meio, qual: Icone, jeito: Jeito) -> HICON {
    let lado = (ICONE * jeito.escala).round() as i32;
    let tinta = match jeito.claro {
        true => Color32::from_gray(0x1c),
        false => Color32::WHITE,
    };
    let p = meio.partes();
    let feito = Estampa::nova(
        "Unjam: ícone",
        [lado; 2],
        jeito.escala,
        (p.ctx, p.pincel, p.agora),
        |ui| botao(ui.painter(), ui.max_rect(), qual, tinta, jeito.disco),
    );
    feito.map_or(std::ptr::null_mut(), |(mut icone, _)| icone.icone())
}

/// Para o exemplo: o cartão com o que o Windows 11 põe em volta dele.
const CARTAO: Vec2 = vec2(200.0, 108.0);
const EM_CIMA: f32 = 40.0;
const DOS_LADOS: f32 = 8.0;
const BOTAO: f32 = 24.0;
pub const COM_BOTOES: Vec2 = vec2(CARTAO.x + 2.0 * DOS_LADOS, CARTAO.y + 2.0 * EM_CIMA);

/// O cartão com o nome do app e os botões, como aparece na barra de tarefas.
pub fn com_botoes(ui: &Ui, cena: &Cena) {
    let (p, tudo) = (ui.painter(), ui.max_rect());
    let (cor, atras) = (cores().texto, cores().botao);
    p.rect_filled(tudo, RAIO, atras);
    let y = tudo.top() + EM_CIMA / 2.0;
    let gato = quadrado(pos2(tudo.left() + DOS_LADOS + 8.0, y), 16.0);
    redondo(p, gato, cena.foto.id());
    let (nome, ancora) = (pos2(gato.right() + 8.0, y), Align2::LEFT_CENTER);
    escrever(p, nome, ancora, "Unjam", painel(12.0), cor, 100.0);
    let onde = Rect::from_center_size(tudo.center(), CARTAO);
    cartao(p, onde, cena);
    // Os cantos retos somem debaixo da cor de trás.
    let borda = Stroke::new(RAIO * 0.45, atras);
    p.rect_stroke(onde, RAIO, borda, StrokeKind::Outside);
    let y = tudo.bottom() - EM_CIMA / 2.0;
    let (tocar, _) = tocar_ou_pausar(cena.toca());
    for (i, icone) in (0u8..).zip([Icone::Voltar, tocar, Icone::Pular]) {
        let centro = pos2(tudo.center().x + (f32::from(i) - 1.0) * (BOTAO + 4.0), y);
        p.rect_filled(quadrado(centro, BOTAO), 4.0, cor.gamma_multiply(0.12));
        botao(p, quadrado(centro, ICONE), icone, cor, cena.destaque);
    }
}

/// O cartão da música, do tamanho que o Windows der.
fn cartao(p: &Painter, onde: Rect, cena: &Cena) {
    p.rect_filled(onde, 0.0, cores().painel);
    let Some(faixa) = cena.faixa() else { return };
    let borroes = faixa.capa.as_deref().and_then(|u| cena.capas.borroes(u));
    if let Some(borroes) = borroes {
        brilho(p, onde, Fundo::BrilhoDaCapa, borroes.map(|b| b.id()));
    }
    let folga = 10.0;
    let trilho = Rect::from_min_max(
        pos2(onde.left() + folga, onde.bottom() - folga - 4.0),
        pos2(onde.right() - folga, onde.bottom() - folga),
    );
    let lado = trilho.top() - onde.top() - 2.0 * folga + 2.0;
    let capa = Rect::from_min_size(onde.min + Vec2::splat(folga), Vec2::splat(lado));
    capa_ou_nota(p, cena, capa, RAIO, lado / 2.0);

    let texto = Rect::from_min_max(
        pos2(capa.right() + folga, capa.top()),
        pos2(onde.right() - folga, capa.bottom()),
    );
    let (cor, apagado) = (cores().texto, cores().texto.gamma_multiply(0.7));
    let nome = tema::bloco(p, &faixa.nome, painel_medio(14.0), cor, texto.width(), 2);
    let artista = 18.0;
    let topo = texto.center().y - (nome.size().y + artista) / 2.0;
    let embaixo = topo + nome.size().y + artista / 2.0 + 1.0;
    p.galley(pos2(texto.left(), topo), nome, cor);
    escrever(
        p,
        pos2(texto.left(), embaixo),
        Align2::LEFT_CENTER,
        &faixa.artistas,
        painel(12.0),
        apagado,
        texto.width(),
    );
    p.rect_filled(trilho, 2.0, cores().texto.gamma_multiply(0.2));
    if let Some(parte) = cena.andamento() {
        // No começo da música já é uma bolinha, e não um risco cortado.
        let cheio = (parte * trilho.width()).max(trilho.height());
        let ate = trilho.left() + cheio;
        p.rect_filled(trilho.with_max_x(ate), 2.0, cena.destaque);
    }
}
