//! Saber se a janela está toda atrás de outras. O Windows não conta, e ela gastaria à toa se mexendo
//! sem ninguém ver.
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetWindowRect, WindowFromPoint,
};

/// De quanto em quanto tempo olha, em segundos.
const CONFERE: f64 = 0.25;
/// Em quantos lugares olha, em cada sentido.
const LUGARES: i32 = 6;

#[derive(Default)]
pub struct Coberta {
    alca: Option<isize>,
    pub sim: bool,
    conferiu_em: f64,
}

impl Coberta {
    /// `alca` é a janela do app. Sem ela, vale como à vista.
    pub fn da(alca: Option<isize>) -> Coberta {
        Coberta {
            alca,
            ..Default::default()
        }
    }

    pub fn conferir(&mut self, agora: f64) {
        if let Some(alca) = self.alca
            && agora - self.conferiu_em >= CONFERE
        {
            (self.sim, self.conferiu_em) = (!a_vista(alca as HWND), agora);
        }
    }
}

/// Se a janela aparece em algum dos lugares olhados.
fn a_vista(janela: HWND) -> bool {
    let mut r = RECT::default();
    // SAFETY: a consulta escreve num valor que vive aqui.
    if unsafe { GetWindowRect(janela, &mut r) } == 0 {
        return true;
    }
    let em = |de: i32, ate: i32, i: i32| de + (ate - de) * (2 * i + 1) / (2 * LUGARES);
    (0..LUGARES * LUGARES).any(|i| {
        let ponto = POINT {
            x: em(r.left, r.right, i % LUGARES),
            y: em(r.top, r.bottom, i / LUGARES),
        };
        // SAFETY: as duas só perguntam ao Windows, e aceitam uma janela que já se foi.
        unsafe { GetAncestor(WindowFromPoint(ponto), GA_ROOT) == janela }
    })
}
