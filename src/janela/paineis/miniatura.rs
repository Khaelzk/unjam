//! Os botões de voltar, tocar e pular que aparecem embaixo da miniatura da janela, quando o mouse
//! para no ícone do Unjam na barra de tarefas. É o próprio Windows quem os mostra.
use super::pecas::quadrado;
use super::vidro::{Estampa, em_letras, escala_de};
use super::widget::windows_claro;
use super::{Acao, Avisar, Aviso, Cena, Meio};
use crate::janela::tema::{self, Icone};
use eframe::egui::{Color32, Painter, Rect};
use std::sync::OnceLock;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::{
    ITaskbarList3, THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_DISABLED, THBF_ENABLED, THBF_HIDDEN,
    THUMBBUTTON, TaskbarList,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, THBN_CLICKED,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, HICON, RegisterWindowMessageW, WM_COMMAND,
};

/// Lado dos ícones, em pontos.
const ICONE: f32 = 16.0;
const VOLTAR: u32 = 1;
const TOCAR: u32 = 2;
const PULAR: u32 = 3;

/// O que a barra de tarefas disse à janela do app.
pub enum Pedido {
    /// O ícone acabou de surgir nela, sem botões.
    Surgiu,
    Botao(u32),
}

/// Escuta esses pedidos, que só chegam à janela do app. Vive na linha de execução dela.
pub struct Escuta {
    janela: HWND,
    avisar: *mut Avisar,
}

impl Escuta {
    pub fn nova(janela: isize, avisar: Avisar) -> Escuta {
        let escuta = Escuta {
            janela: janela as HWND,
            avisar: Box::into_raw(Box::new(avisar)),
        };
        // SAFETY: a janela é desta linha de execução, e `avisar` só é solto depois do registro
        // ser desfeito, em `drop`.
        unsafe { SetWindowSubclass(escuta.janela, Some(ouvir), 1, escuta.avisar as usize) };
        escuta
    }
}

impl Drop for Escuta {
    fn drop(&mut self) {
        // SAFETY: desfaz o que foi feito em `nova`; se a janela já se foi, só devolve erro.
        unsafe {
            RemoveWindowSubclass(self.janela, Some(ouvir), 1);
            drop(Box::from_raw(self.avisar));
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
    avisar: usize,
) -> LRESULT {
    let (alto, baixo) = (|v: usize| (v >> 16) & 0xffff, |v: usize| v & 0xffff);
    let pedido = match aviso {
        WM_COMMAND if alto(w) == THBN_CLICKED as usize => Pedido::Botao(baixo(w) as u32),
        outro => {
            if outro == surgiu() {
                // SAFETY: `avisar` vive enquanto a janela é escutada.
                unsafe { (*(avisar as *const Avisar))(Aviso::Miniatura(Pedido::Surgiu)) };
            }
            // SAFETY: repassa à janela o que o Windows mandou.
            return unsafe { DefSubclassProc(j, aviso, w, l) };
        }
    };
    // SAFETY: `avisar` vive enquanto a janela é escutada.
    unsafe { (*(avisar as *const Avisar))(Aviso::Miniatura(pedido)) };
    0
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
        }
    }

    /// Devolve o que a pessoa quis, se foi um botão.
    pub fn receber(&mut self, pedido: Pedido, cena: &Cena) -> Option<Acao> {
        match pedido {
            Pedido::Surgiu => (self.botoes, self.tentar) = (None, true),
            Pedido::Botao(VOLTAR) => return Some(Acao::Voltar),
            Pedido::Botao(TOCAR) => return Some(Acao::Tocar(!cena.toca())),
            Pedido::Botao(PULAR) => return Some(Acao::Pular),
            Pedido::Botao(_) => {}
        }
        None
    }

    /// Algo mudou: os botões podem ter ficado velhos.
    pub fn refazer(&mut self) {
        self.tentar = true;
    }

    pub fn passo(&mut self, meio: &mut Meio) {
        if let Some(janela) = self.janela
            && std::mem::take(&mut self.tentar)
        {
            self.vestir_botoes(janela as HWND, meio);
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
