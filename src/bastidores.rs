//! O Spotify nos bastidores: aberto, mas sem janela nem ícone na barra de tarefas. Ele continua
//! perto do relógio, de onde a pessoa pode abrir a janela.
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::time::sleep;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible, SW_HIDE,
    SW_SHOWMINNOACTIVE, ShowWindowAsync,
};
use windows_sys::core::BOOL;

const PROGRAMA: &str = "Spotify.exe";
const ENTRE_OLHADAS: Duration = Duration::from_millis(100);
/// Enquanto termina de abrir, ele pode mostrar a janela outra vez.
const INSISTIR: Duration = Duration::from_secs(5);
const LIMITE: Duration = Duration::from_secs(60);

/// As janelas escondidas daqui. `None` se não é para esconder nada.
static ESCONDIDAS: Mutex<Option<Vec<isize>>> = Mutex::new(None);

/// Esconde o Spotify que está abrindo, assim que a janela dele aparece. Depois disso não mexe
/// mais: se a pessoa abrir a janela, ela fica.
pub async fn esconder() {
    *ESCONDIDAS.lock().unwrap() = Some(Vec::new());
    let desde = Instant::now();
    let mut primeira: Option<Instant> = None;
    while primeira.map_or(desde.elapsed() < LIMITE, |p| p.elapsed() < INSISTIR) {
        {
            let mut escondidas = ESCONDIDAS.lock().unwrap();
            let Some(escondidas) = escondidas.as_mut() else {
                return;
            };
            for janela in janelas() {
                // SAFETY: só pergunta e pede; o Windows confere se a janela ainda existe.
                let na_barra = unsafe {
                    IsWindowVisible(janela) != 0 && GetWindow(janela, GW_OWNER).is_null()
                };
                if na_barra && do_spotify(janela) {
                    // SAFETY: como acima.
                    unsafe { ShowWindowAsync(janela, SW_HIDE) };
                    if !escondidas.contains(&(janela as isize)) {
                        escondidas.push(janela as isize);
                    }
                    primeira.get_or_insert_with(Instant::now);
                }
            }
        }
        sleep(ENTRE_OLHADAS).await;
    }
}

/// Devolve à barra de tarefas o que foi escondido, sem trazer para a frente.
pub fn mostrar() {
    let escondidas = ESCONDIDAS.lock().unwrap().take();
    for janela in escondidas.into_iter().flatten() {
        let janela = janela as HWND;
        // O Spotify pode ter fechado, e o número da janela ser de outro programa agora.
        if do_spotify(janela) {
            // SAFETY: só pede; o Windows confere se a janela ainda existe.
            unsafe { ShowWindowAsync(janela, SW_SHOWMINNOACTIVE) };
        }
    }
}

fn janelas() -> Vec<HWND> {
    unsafe extern "system" fn juntar(janela: HWND, todas: LPARAM) -> BOOL {
        // SAFETY: é a lista de `janelas`, que espera a contagem terminar.
        unsafe { (*(todas as *mut Vec<HWND>)).push(janela) };
        1
    }
    let mut todas = Vec::new();
    // SAFETY: a lista vive até o fim da chamada, que só volta depois da última janela.
    unsafe { EnumWindows(Some(juntar), &raw mut todas as LPARAM) };
    todas
}

fn do_spotify(janela: HWND) -> bool {
    let mut programa = 0;
    // SAFETY: só pergunta; janela que não existe mais deixa o zero.
    unsafe { GetWindowThreadProcessId(janela, &mut programa) };
    let arquivo = arquivo_de(programa);
    let nome = arquivo.as_ref().and_then(|a| a.file_name()?.to_str());
    nome.is_some_and(|n| n.eq_ignore_ascii_case(PROGRAMA))
}

/// O arquivo do programa que está rodando com este número.
pub fn arquivo_de(programa: u32) -> Option<PathBuf> {
    if programa == 0 {
        return None;
    }
    let mut nome = [0u16; 1024];
    let mut tamanho = nome.len() as u32;
    // SAFETY: o texto cabe em `nome`, e o programa aberto para a consulta é fechado em seguida.
    let achou = unsafe {
        let aberto = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, programa);
        if aberto.is_null() {
            return None;
        }
        let modo = PROCESS_NAME_WIN32;
        let achou = QueryFullProcessImageNameW(aberto, modo, nome.as_mut_ptr(), &mut tamanho);
        CloseHandle(aberto);
        achou != 0
    };
    achou.then(|| String::from_utf16_lossy(&nome[..tamanho as usize]).into())
}
