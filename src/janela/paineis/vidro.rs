//! As janelinhas dos painéis, direto no Windows: não tomam o foco, ficam por cima dos outros
//! programas e, na barra de tarefas, moram dentro dela.
use super::pincel::{Folha, Pincel};
use eframe::egui::{
    Color32, Context, CursorIcon, Event, Modifiers, MouseWheelSource, MouseWheelUnit,
    PointerButton, Pos2, RawInput, Rect, TouchPhase, Ui, Vec2, ViewportId, ViewportInfo, pos2,
    vec2,
};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint,
    BitBlt, CreateBitmap, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, EndPaint, EnumDisplayMonitors, GetDC, GetMonitorInfoW, HBITMAP, HDC, HMONITOR,
    MONITORINFO, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetCursorPos, GetWindowRect, HICON, HWND_TOP, HWND_TOPMOST, ICONINFO, IDC_ARROW, IDC_HAND,
    IsWindow, LWA_ALPHA, LoadCursorW, MA_NOACTIVATE, MONITORINFOF_PRIMARY, PW_RENDERFULLCONTENT,
    RegisterClassW, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetCursor,
    SetLayeredWindowAttributes, SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_APP,
    WM_ERASEBKGND, WM_GETOBJECT, WM_IME_NOTIFY, WM_IME_SETCONTEXT, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SETCURSOR, WM_SHOWWINDOW, WM_WINDOWPOSCHANGING, WNDCLASSW, WS_CHILD,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// Uma linha de execução pede que a dos painéis olhe de novo.
pub const OLHAR: u32 = WM_APP + 1;
const LINHA_DA_RODA: f32 = 120.0;
pub const VAZIO: RECT = RECT {
    left: 0,
    top: 0,
    right: 0,
    bottom: 0,
};

/// O que o Windows contou sobre uma janelinha, guardado até a vez dela.
pub enum Recado {
    Mouse(i32, i32),
    Saiu,
    Botao(PointerButton, bool),
    Roda(f32),
    Repor,
}

thread_local! {
    /// O Windows chama `ouvir` no meio de outras funções: aqui só se anota, e quem cuida lê depois.
    static RECADOS: RefCell<Vec<(isize, Recado)>> = const { RefCell::new(Vec::new()) };
}

pub fn recados() -> Vec<(isize, Recado)> {
    RECADOS.take()
}

fn anotar(janela: HWND, recado: Recado) {
    RECADOS.with_borrow_mut(|r| r.push((janela as isize, recado)));
}

/// O que as janelinhas têm em comum.
fn comum(janela: HWND, aviso: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    let recado = match aviso {
        WM_MOUSEMOVE => {
            let mut pedido = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: janela,
                dwHoverTime: 0,
            };
            // SAFETY: o pedido vive durante a chamada.
            unsafe { TrackMouseEvent(&mut pedido) };
            Recado::Mouse(x, y)
        }
        WM_MOUSELEAVE => Recado::Saiu,
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            // SAFETY: a janela é desta linha de execução.
            unsafe { SetCapture(janela) };
            Recado::Botao(qual(aviso), true)
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            // SAFETY: larga o mouse que esta janela segurou.
            unsafe { ReleaseCapture() };
            Recado::Botao(qual(aviso), false)
        }
        WM_MOUSEWHEEL => Recado::Roda((w >> 16) as i16 as f32 / LINHA_DA_RODA),
        WM_MOUSEHWHEEL => return Some(0),
        // Nem um clique nos botões tira o foco do outro programa.
        WM_MOUSEACTIVATE => return Some(MA_NOACTIVATE as LRESULT),
        // A setinha é escolhida quando o desenho diz o que está embaixo dela.
        WM_SETCURSOR => return Some(1),
        WM_ERASEBKGND => return Some(1),
        _ => return None,
    };
    anotar(janela, recado);
    Some(0)
}

fn qual(aviso: u32) -> PointerButton {
    match aviso {
        WM_LBUTTONDOWN | WM_LBUTTONUP => PointerButton::Primary,
        _ => PointerButton::Secondary,
    }
}

unsafe extern "system" fn ouvir(j: HWND, aviso: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if aviso == WM_PAINT {
        // SAFETY: a janela é desta linha de execução; diz ao Windows que ela já será refeita.
        unsafe {
            let mut pintura = std::mem::zeroed();
            BeginPaint(j, &mut pintura);
            EndPaint(j, &pintura);
        }
        anotar(j, Recado::Repor);
        return 0;
    }
    // SAFETY: repassa ao Windows o que ele mandou.
    comum(j, aviso, w, l).unwrap_or_else(|| unsafe { DefWindowProcW(j, aviso, w, l) })
}

/// Dentro da barra de tarefas, programas que a espiam mandam perguntas para esta janela também.
/// Responder a elas pode travar a barra inteira.
unsafe extern "system" fn ouvir_na_barra(j: HWND, aviso: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match aviso {
        WM_GETOBJECT | WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_IME_SETCONTEXT | WM_IME_NOTIFY => {
            0
        }
        // SAFETY: repassa ao Windows o que ele mandou.
        _ => comum(j, aviso, w, l).unwrap_or_else(|| unsafe { DefWindowProcW(j, aviso, w, l) }),
    }
}

pub fn em_letras(texto: &str) -> Vec<u16> {
    texto.encode_utf16().chain([0]).collect()
}

/// A imagem que o Windows mostra na janelinha.
struct Papel {
    mem: HDC,
    mapa: HBITMAP,
    pontos: *mut u32,
    lados: [i32; 2],
}

impl Papel {
    fn novo(lados: [i32; 2]) -> Option<Papel> {
        // SAFETY: o tamanho é maior que zero, a descrição vive durante a chamada e o que foi criado
        // é devolvido em `drop`.
        unsafe {
            let mut feitio: BITMAPINFO = std::mem::zeroed();
            feitio.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: lados[0],
                // De cima para baixo.
                biHeight: -lados[1],
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut pontos = null_mut::<c_void>();
            let mem = CreateCompatibleDC(null_mut());
            let mapa = CreateDIBSection(mem, &feitio, DIB_RGB_COLORS, &mut pontos, null_mut(), 0);
            if mapa.is_null() || pontos.is_null() {
                DeleteDC(mem);
                return None;
            }
            SelectObject(mem, mapa);
            let pontos = pontos.cast();
            Some(Papel {
                mem,
                mapa,
                pontos,
                lados,
            })
        }
    }

    fn pontos(&mut self) -> &mut [u32] {
        let [l, a] = self.lados.map(|l| l as usize);
        // SAFETY: o Windows reservou exatamente esse tanto de pixels, que vivem com `self`.
        unsafe { std::slice::from_raw_parts_mut(self.pontos, l * a) }
    }

    /// Em branco, para desenhar.
    fn folha(&mut self, escala: f32) -> Folha<'_> {
        let lados = self.lados.map(|l| l as usize);
        let pontos = self.pontos();
        pontos.fill(0);
        Folha {
            pontos,
            lados,
            escala,
        }
    }

    /// Faz o desenho. Devolve a setinha que ele pede e daqui a quanto tempo quer ser refeito.
    fn pintar(
        &mut self,
        ctx: &Context,
        pincel: &mut Pincel,
        mut entrada: RawInput,
        escala: f32,
        desenhar: impl FnMut(&mut Ui),
    ) -> (CursorIcon, Duration) {
        let id = entrada.viewport_id;
        let sobre = ViewportInfo {
            native_pixels_per_point: Some(escala),
            ..Default::default()
        };
        let [l, a] = self.lados.map(|l| l as f32 / escala);
        entrada.viewports = [(id, sobre)].into_iter().collect();
        entrada.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(l, a)));
        entrada.max_texture_side = Some(2048);
        let mut saida = ctx.run_ui(entrada, desenhar);
        pincel.receber(&mut saida.textures_delta);
        let pecas = ctx.tessellate(saida.shapes, saida.pixels_per_point);
        pincel.pintar(&mut self.folha(escala), &pecas);
        pincel.largar(&mut saida.textures_delta);
        let volta = saida.viewport_output.get(&id);
        let volta = volta.map_or(Duration::MAX, |v| v.repaint_delay);
        (saida.platform_output.cursor_icon, volta)
    }
}

/// Um desenho sem janela, para entregar pronto ao Windows.
pub struct Estampa(Papel);

impl Estampa {
    /// Devolve também daqui a quanto tempo o desenho quer ser refeito.
    pub fn nova(
        nome: &str,
        lados: [i32; 2],
        escala: f32,
        (ctx, pincel, agora): (&Context, &mut Pincel, f64),
        desenhar: impl FnMut(&mut Ui),
    ) -> Option<(Estampa, Duration)> {
        let mut papel = Papel::novo(lados)?;
        let entrada = RawInput {
            viewport_id: ViewportId::from_hash_of(nome),
            time: Some(agora),
            ..Default::default()
        };
        let (_, volta) = papel.pintar(ctx, pincel, entrada, escala, desenhar);
        Some((Estampa(papel), volta))
    }

    /// O que a janela mostra agora, sem a moldura. Minimizada, ela não tem o que copiar.
    pub fn da_janela(janela: HWND) -> Option<Estampa> {
        let mut dentro = VAZIO;
        // SAFETY: `dentro` vive durante a chamada.
        unsafe { GetClientRect(janela, &mut dentro) };
        let lados = [dentro.right, dentro.bottom];
        if lados.contains(&0) {
            return None;
        }
        let mut papel = Papel::novo(lados)?;
        let como = PW_CLIENTONLY | PW_RENDERFULLCONTENT;
        // SAFETY: o papel é do tamanho da janela e vive durante a chamada.
        let deu = unsafe { PrintWindow(janela, papel.mem, como) } != 0;
        // A cópia vem sem dizer que é opaca.
        papel.pontos().iter_mut().for_each(|p| *p |= 0xff00_0000);
        deu.then_some(Estampa(papel))
    }

    /// Deixa ver o que está atrás dos quatro cantos. `raio` é em pixels.
    pub fn arredondar(&mut self, raio: f32) {
        let [l, a] = self.0.lados.map(|l| l as f32);
        for (i, ponto) in self.0.pontos().iter_mut().enumerate() {
            let (x, y) = (i as f32 % l, (i as f32 / l).floor());
            // Quanto o meio do pixel passa do centro da curva, em cada sentido.
            let passa = |v: f32, lado: f32| (raio - v - 0.5).max(v + 0.5 - (lado - raio)).max(0.0);
            let dentro = (raio + 0.5 - passa(x, l).hypot(passa(y, a))).clamp(0.0, 1.0);
            if dentro < 1.0 {
                let canais = ponto.to_le_bytes();
                *ponto = u32::from_le_bytes(canais.map(|c| (f32::from(c) * dentro) as u8));
            }
        }
    }

    pub fn mapa(&self) -> HBITMAP {
        self.0.mapa
    }

    /// Um ícone do Windows com este desenho. Quem pede é quem o joga fora.
    pub fn icone(&mut self) -> HICON {
        let [l, a] = self.0.lados;
        for ponto in self.0.pontos() {
            // Nos ícones, a cor não vem multiplicada pela opacidade.
            let [b, g, r, opaco] = ponto.to_le_bytes();
            let inteira = |c: u8| (u32::from(c) * 255 / u32::from(opaco.max(1))).min(255) as u8;
            *ponto = u32::from_le_bytes([inteira(b), inteira(g), inteira(r), opaco]);
        }
        // SAFETY: as imagens vivem durante a chamada, que faz cópias delas.
        unsafe {
            let mascara = CreateBitmap(l, a, 1, 1, null());
            let feitio = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mascara,
                hbmColor: self.0.mapa,
            };
            let icone = CreateIconIndirect(&feitio);
            DeleteObject(mascara);
            icone
        }
    }
}

impl Drop for Papel {
    fn drop(&mut self) {
        // SAFETY: os dois foram criados em `novo` e ninguém mais os usa.
        unsafe {
            DeleteDC(self.mem);
            DeleteObject(self.mapa);
        }
    }
}

/// Onde um painel pode ficar: a tela sem a barra de tarefas e quantos pixels há em cada ponto.
#[derive(Clone, Copy)]
pub struct Tela {
    pub area: Area,
    /// Contando a barra de tarefas.
    pub inteira: Area,
    pub escala: f32,
    pub monitor: isize,
    principal: bool,
}

/// Esquerda, topo, direita e baixo, em pixels.
pub type Area = [i32; 4];

pub fn lados(r: &RECT) -> Area {
    [r.left, r.top, r.right, r.bottom]
}

impl Tela {
    pub const NENHUMA: Tela = Tela {
        area: [0, 0, 1280, 720],
        inteira: [0, 0, 1280, 720],
        escala: 1.0,
        monitor: 0,
        principal: true,
    };
}

/// Onde o mouse está, em pixels.
pub fn mouse() -> (i32, i32) {
    let mut mouse = POINT { x: 0, y: 0 };
    // SAFETY: a consulta escreve num valor que vive aqui.
    unsafe { GetCursorPos(&mut mouse) };
    (mouse.x, mouse.y)
}

/// A principal primeiro, e as outras da esquerda para a direita.
pub fn telas() -> Vec<Tela> {
    unsafe extern "system" fn uma(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> i32 {
        // SAFETY: `l` é a lista de `telas`, que espera esta função acabar.
        unsafe {
            let mut sobre: MONITORINFO = std::mem::zeroed();
            sobre.cbSize = size_of::<MONITORINFO>() as u32;
            let (mut x, mut y) = (96, 96);
            if GetMonitorInfoW(m, &mut sobre) != 0 {
                GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
                (*(l as *mut Vec<Tela>)).push(Tela {
                    area: lados(&sobre.rcWork),
                    inteira: lados(&sobre.rcMonitor),
                    monitor: m as isize,
                    escala: x as f32 / 96.0,
                    principal: sobre.dwFlags & MONITORINFOF_PRIMARY != 0,
                });
            }
        }
        1
    }
    let mut todas: Vec<Tela> = Vec::new();
    // SAFETY: a lista vive até o fim da chamada, que só volta depois da última tela.
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(uma), &raw mut todas as LPARAM) };
    todas.sort_by_key(|t| (!t.principal, t.area[0]));
    todas
}

pub struct Vidro {
    pub janela: HWND,
    id: ViewportId,
    na_barra: bool,
    escala: f32,
    papel: Option<Papel>,
    eventos: Vec<Event>,
    mouse: Option<Pos2>,
    setinha: CursorIcon,
    /// O último lugar, para só mexer quando mudar.
    lugar: Area,
}

impl Vidro {
    /// Uma janelinha escondida. Com `dentro_de`, ela mora dentro da barra de tarefas.
    pub fn novo(nome: &str, dentro_de: Option<HWND>) -> Option<Vidro> {
        let na_barra = dentro_de.is_some();
        let feitio = em_letras(if na_barra {
            "UnjamNaBarra"
        } else {
            "UnjamPainel"
        });
        let titulo = em_letras(nome);
        let (por_cima, estilo) = match na_barra {
            true => (0, WS_CHILD),
            false => (WS_EX_TOPMOST, WS_POPUP),
        };
        let sempre = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        // SAFETY: os textos terminam em zero e vivem durante as chamadas; registrar de novo a mesma
        // classe só devolve erro.
        let janela = unsafe {
            let programa = GetModuleHandleW(null());
            let classe = WNDCLASSW {
                lpfnWndProc: Some(if na_barra { ouvir_na_barra } else { ouvir }),
                hInstance: programa,
                lpszClassName: feitio.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&classe);
            CreateWindowExW(
                sempre | por_cima,
                feitio.as_ptr(),
                titulo.as_ptr(),
                estilo,
                0,
                0,
                1,
                1,
                dentro_de.unwrap_or(null_mut()),
                null_mut(),
                programa,
                null(),
            )
        };
        if janela.is_null() {
            return None;
        }
        if !na_barra {
            let tudo = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            // SAFETY: a janela é desta linha de execução. O Windows 10 ignora os cantos redondos.
            unsafe {
                DwmExtendFrameIntoClientArea(janela, &tudo);
                let redonda = DWMWCP_ROUND;
                let qual = DWMWA_WINDOW_CORNER_PREFERENCE as u32;
                DwmSetWindowAttribute(janela, qual, (&raw const redonda).cast(), 4);
                SetLayeredWindowAttributes(janela, 0, 0, LWA_ALPHA);
            }
        }
        Some(Vidro {
            janela,
            id: ViewportId::from_hash_of(nome),
            na_barra,
            escala: 1.0,
            papel: None,
            eventos: Vec::new(),
            mouse: None,
            setinha: CursorIcon::Default,
            lugar: [0; 4],
        })
    }

    pub fn existe(&self) -> bool {
        // SAFETY: a pergunta vale até para uma janela que já se foi.
        unsafe { IsWindow(self.janela) != 0 }
    }

    /// Fica embaçado como vidro, na `cor` e com a opacidade dada, ou transparente sem ela.
    pub fn embacar(&self, vidro: Option<(Color32, u8)>, borda: Color32) {
        #[repr(C)]
        struct Acento {
            estado: u32,
            opcoes: u32,
            cor: u32,
            animacao: u32,
        }
        #[repr(C)]
        struct Pedido {
            qual: u32,
            dados: *mut c_void,
            tamanho: usize,
        }
        type Mudar = unsafe extern "system" fn(HWND, *mut Pedido) -> i32;
        let bgr = |c: Color32| u32::from_le_bytes([c.r(), c.g(), c.b(), 0]);
        const ACRILICO: u32 = 4;
        const ACENTO: u32 = 19;
        let mut acento = Acento {
            estado: if vidro.is_some() { ACRILICO } else { 0 },
            opcoes: 0,
            cor: vidro.map_or(0, |(c, forca)| bgr(c) | u32::from(forca) << 24),
            animacao: 0,
        };
        let mut pedido = Pedido {
            qual: ACENTO,
            dados: (&raw mut acento).cast(),
            tamanho: size_of::<Acento>(),
        };
        let user32 = em_letras("user32.dll");
        let borda = if borda.a() == 0 {
            DWMWA_COLOR_NONE
        } else {
            bgr(borda)
        };
        // SAFETY: a função existe com esta forma desde o Windows 10; sem ela, o painel só não fica
        // embaçado. Os dados vivem durante a chamada.
        unsafe {
            let achada = GetProcAddress(
                GetModuleHandleW(user32.as_ptr()),
                c"SetWindowCompositionAttribute".as_ptr().cast(),
            );
            if let Some(achada) = achada {
                type Qualquer = unsafe extern "system" fn() -> isize;
                std::mem::transmute::<Qualquer, Mudar>(achada)(self.janela, &mut pedido);
            }
            let qual = DWMWA_BORDER_COLOR as u32;
            DwmSetWindowAttribute(self.janela, qual, (&raw const borda).cast(), 4);
        }
    }

    pub fn opacidade(&self, quanto: f32) {
        let forca = (quanto.clamp(0.0, 1.0) * 255.0).round() as u8;
        // SAFETY: a janela é desta linha de execução.
        unsafe { SetLayeredWindowAttributes(self.janela, 0, forca, LWA_ALPHA) };
    }

    /// Põe a janelinha no lugar, à vista, sem tirar o foco de quem a pessoa está usando.
    pub fn por(&mut self, lugar: Area) {
        if self.lugar == lugar {
            return;
        }
        let [x, y, x1, y1] = lugar;
        let mudou_tamanho = (x1 - x, y1 - y) != self.tamanho();
        self.lugar = lugar;
        let (acima_de, mut como) = match self.na_barra {
            true => (HWND_TOP, SWP_NOACTIVATE),
            false => (HWND_TOPMOST, SWP_NOACTIVATE),
        };
        if !mudou_tamanho {
            como |= SWP_NOSIZE;
        }
        // SAFETY: a janela é desta linha de execução.
        unsafe {
            SetWindowPos(
                self.janela,
                acima_de,
                x,
                y,
                x1 - x,
                y1 - y,
                como | SWP_SHOWWINDOW,
            )
        };
    }

    pub fn tamanho(&self) -> (i32, i32) {
        let [x, y, x1, y1] = self.lugar;
        (x1 - x, y1 - y)
    }

    pub fn lugar(&self) -> Area {
        self.lugar
    }

    /// Volta para cima das outras janelas da barra de tarefas.
    pub fn para_cima(&self) {
        let como = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
        // SAFETY: a janela é desta linha de execução.
        unsafe { SetWindowPos(self.janela, HWND_TOP, 0, 0, 0, 0, como) };
    }

    pub fn esconder(&mut self) {
        self.lugar = [0; 4];
        (self.mouse, self.papel) = (None, None);
        self.eventos = vec![Event::PointerGone];
        // SAFETY: a janela é desta linha de execução.
        unsafe { ShowWindow(self.janela, SW_HIDE) };
    }

    pub fn escala(&self) -> f32 {
        self.escala
    }

    pub fn mudar_escala(&mut self, escala: f32) {
        self.escala = escala;
    }

    /// O mouse está em cima, mesmo que não tenha se mexido desde que a janelinha apareceu.
    pub fn com_mouse(&self) -> bool {
        let ((x, y), mut r) = (mouse(), VAZIO);
        // SAFETY: a consulta escreve num valor que vive aqui.
        let achou = unsafe { GetWindowRect(self.janela, &mut r) != 0 };
        achou && (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
    }

    pub fn receber(&mut self, recado: Recado) {
        let ponto = |x: i32, y: i32| pos2(x as f32, y as f32) / self.escala;
        match recado {
            Recado::Mouse(x, y) => {
                self.mouse = Some(ponto(x, y));
                self.eventos.push(Event::PointerMoved(ponto(x, y)));
            }
            Recado::Saiu => {
                self.mouse = None;
                self.eventos.push(Event::PointerGone);
            }
            Recado::Botao(button, pressed) => {
                if let Some(pos) = self.mouse {
                    self.eventos.push(Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
            Recado::Roda(quanto) => self.eventos.push(Event::MouseWheel {
                source: MouseWheelSource::Unknown,
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, quanto),
                phase: TouchPhase::Move,
                modifiers: Modifiers::NONE,
            }),
            Recado::Repor => {}
        }
    }

    pub fn tem_eventos(&self) -> bool {
        !self.eventos.is_empty()
    }

    /// Desenha e mostra. Devolve daqui a quanto tempo o desenho quer ser refeito.
    pub fn quadro(
        &mut self,
        ctx: &Context,
        pincel: &mut Pincel,
        agora: f64,
        desenhar: impl FnMut(&mut Ui),
    ) -> Duration {
        let (l, a) = self.tamanho();
        if l <= 0 || a <= 0 {
            return Duration::MAX;
        }
        if self.papel.as_ref().is_none_or(|p| p.lados != [l, a]) {
            self.papel = Papel::novo([l, a]);
        }
        let Some(papel) = &mut self.papel else {
            return Duration::MAX;
        };
        let entrada = RawInput {
            viewport_id: self.id,
            time: Some(agora),
            events: std::mem::take(&mut self.eventos),
            ..Default::default()
        };
        let volta;
        (self.setinha, volta) = papel.pintar(ctx, pincel, entrada, self.escala, desenhar);
        self.repor();
        self.apontar();
        volta
    }

    fn apontar(&self) {
        if self.mouse.is_none() {
            return;
        }
        let qual = match self.setinha {
            CursorIcon::PointingHand => IDC_HAND,
            _ => IDC_ARROW,
        };
        // SAFETY: as setinhas do próprio Windows sempre existem.
        unsafe { SetCursor(LoadCursorW(null_mut(), qual)) };
    }

    /// Entrega ao Windows o último desenho.
    pub fn repor(&self) {
        let Some(papel) = &self.papel else { return };
        let [l, a] = papel.lados;
        // SAFETY: a janela e a imagem são desta linha de execução, e os valores vivem durante as
        // chamadas.
        unsafe {
            if self.na_barra {
                let (tamanho, zero) = (SIZE { cx: l, cy: a }, POINT { x: 0, y: 0 });
                let mistura = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                UpdateLayeredWindow(
                    self.janela,
                    null_mut(),
                    null(),
                    &tamanho,
                    papel.mem,
                    &zero,
                    0,
                    &mistura,
                    ULW_ALPHA,
                );
            } else {
                let janela = GetDC(self.janela);
                BitBlt(janela, 0, 0, l, a, papel.mem, 0, 0, SRCCOPY);
                ReleaseDC(self.janela, janela);
            }
        }
    }
}

impl Drop for Vidro {
    fn drop(&mut self) {
        // SAFETY: a janela é desta linha de execução; se o Windows já a fechou, só devolve erro.
        unsafe { DestroyWindow(self.janela) };
    }
}

/// Quantos pixels há em cada ponto numa janela de qualquer programa.
pub fn escala_de(janela: HWND) -> f32 {
    // SAFETY: para uma janela que já se foi, devolve zero.
    let pontos = unsafe { GetDpiForWindow(janela) };
    if pontos == 0 {
        1.0
    } else {
        pontos as f32 / 96.0
    }
}

/// Um tamanho em pontos, em pixels inteiros.
pub fn pixels(tamanho: Vec2, escala: f32) -> (i32, i32) {
    let em = |v: f32| (v * escala).round() as i32;
    (em(tamanho.x), em(tamanho.y))
}
