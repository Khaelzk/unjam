//! O som do Windows: o volume do computador, o de cada programa e o painel de mídia dele. Fica
//! numa linha de execução só dele, porque o Windows às vezes demora a responder.
//!
//! Esconder o aviso de volume do Windows vem do HideVolumeOSD, pelo FluentFlyout:
//! https://github.com/gpkgpk/HideVolumeOSD. Copyright (c) 2022 gpkgpk
use super::vidro::{VAZIO, em_letras, lados};
use super::{Avisar, Aviso};
use crate::midia::Midia;
use crate::nucleo::{Nucleo, Visao};
use eframe::egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, AudioSessionStateActive, AudioSessionStateExpired,
    DEVICE_STATE, EDataFlow, ERole, Headphones, Headset, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, ISimpleAudioVolume, MMDeviceEnumerator,
    PKEY_AudioEndpoint_FormFactor, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::core::{GUID, Interface, PCWSTR, PWSTR, Result, implement};
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, SelectObject,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DestroyIcon, DrawIconEx, FindWindowExW, GetWindowRect, IsWindowVisible, SW_HIDE,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, ShowWindowAsync,
};

/// Marca as mudanças de volume que saíram daqui, para o aviso delas não abrir painel nenhum.
const NOSSA: GUID = GUID::from_u128(0x7a3c5c1e_52a1_4a6b_9d0f_0b6b1f6e9d21);
const RITMO_DA_LISTA: Duration = Duration::from_secs(1);
/// Com o nosso painel aberto, de quanto em quanto tempo vê se o aviso do Windows voltou.
const RITMO_DO_AVISO: Duration = Duration::from_millis(25);
/// Para onde vai o aviso de volume do Windows quando ele é do tipo que ocupa a tela inteira.
const LONGE: i32 = -99999;

#[derive(Clone)]
pub struct Programa {
    pub id: String,
    pub nome: String,
    pub icone: Option<TextureHandle>,
    pub volume: f32,
    pub mudo: bool,
    /// Está fazendo som agora.
    pub tocando: bool,
}

#[derive(Clone, Default)]
pub struct Retrato {
    /// O volume do computador, de 0 a 1, e se está mudo. Sem caixa de som, não há um.
    pub volume: Option<(f32, bool)>,
    pub fone: bool,
    pub programas: Vec<Programa>,
}

type Guardado = Arc<Mutex<Retrato>>;

enum Pedido {
    Contar(Box<Visao>),
    Volume(f32),
    Mudo(bool),
    VolumeDe(String, f32),
    MudoDe(String, bool),
    Listar(bool),
    AvisoDoWindows(bool),
    TrocouACaixa,
    Fim,
}

pub struct Som {
    pedidos: Sender<Pedido>,
    retrato: Guardado,
    linha: Option<JoinHandle<()>>,
}

fn abrir(retrato: &Guardado) -> MutexGuard<'_, Retrato> {
    retrato.lock().unwrap_or_else(|e| e.into_inner())
}

impl Som {
    /// `alca` é a janela do app, que o Windows liga às teclas de mídia.
    pub fn ligar(
        ctx: Context,
        alca: Option<isize>,
        nucleo: Arc<Nucleo>,
        tarefas: Handle,
        avisar: Avisar,
    ) -> Som {
        let (pedidos, chegam) = channel();
        let retrato = Guardado::default();
        let (da_linha, volta) = (retrato.clone(), pedidos.clone());
        let viver = move || {
            // O que é do Windows nasce e morre nesta linha.
            let ouvido = Ouvido {
                ctx,
                avisar,
                retrato: da_linha,
                pedidos: volta,
                caixa: None,
                icones: HashMap::new(),
                do_windows: None,
            };
            ouvido.viver(&chegam, alca, nucleo, tarefas);
        };
        let linha = std::thread::Builder::new().name("som".into()).spawn(viver);
        Som {
            pedidos,
            retrato,
            linha: linha.ok(),
        }
    }

    pub fn retrato(&self) -> Retrato {
        abrir(&self.retrato).clone()
    }

    pub fn volume(&self) -> Option<(f32, bool)> {
        abrir(&self.retrato).volume
    }

    fn pedir(&self, pedido: Pedido) {
        // Sem a linha do som, o app segue sem volume.
        let _ = self.pedidos.send(pedido);
    }

    pub fn contar(&self, visao: &Visao) {
        self.pedir(Pedido::Contar(Box::new(visao.clone())));
    }

    /// Já aparece no lugar novo, sem esperar o Windows. No zero, fica mudo.
    pub fn mudar_volume(&self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        abrir(&self.retrato).volume = Some((volume, volume == 0.0));
        self.pedir(Pedido::Volume(volume));
    }

    pub fn emudecer(&self, mudo: bool) {
        if let Some(volume) = &mut abrir(&self.retrato).volume {
            volume.1 = mudo;
        }
        self.pedir(Pedido::Mudo(mudo));
    }

    pub fn mudar_volume_de(&self, id: String, volume: f32) {
        self.no_programa(&id, |p| p.volume = volume);
        self.pedir(Pedido::VolumeDe(id, volume));
    }

    pub fn emudecer_um(&self, id: String, mudo: bool) {
        self.no_programa(&id, |p| p.mudo = mudo);
        self.pedir(Pedido::MudoDe(id, mudo));
    }

    fn no_programa(&self, id: &str, mudar: impl Fn(&mut Programa)) {
        let mut retrato = abrir(&self.retrato);
        let deste = retrato.programas.iter_mut().filter(|p| p.id == id);
        deste.for_each(mudar);
    }

    /// Mantém a lista de programas em dia enquanto alguém a vê.
    pub fn listar(&self, sim: bool) {
        self.pedir(Pedido::Listar(sim));
    }

    pub fn esconder_o_do_windows(&self, sim: bool) {
        self.pedir(Pedido::AvisoDoWindows(!sim));
    }
}

impl Drop for Som {
    fn drop(&mut self) {
        self.pedir(Pedido::Fim);
        if let Some(linha) = self.linha.take() {
            let _ = linha.join();
        }
    }
}

struct Ouvido {
    ctx: Context,
    avisar: Avisar,
    retrato: Guardado,
    pedidos: Sender<Pedido>,
    caixa: Option<Caixa>,
    /// O nome e o ícone de cada programa, pelo arquivo dele.
    icones: HashMap<PathBuf, (String, Option<TextureHandle>)>,
    /// O aviso de volume do Windows, enquanto está escondido.
    do_windows: Option<isize>,
}

/// A caixa de som ou o fone em uso.
struct Caixa {
    aparelho: IMMDevice,
    volume: IAudioEndpointVolume,
    ouvinte: IAudioEndpointVolumeCallback,
}

impl Drop for Caixa {
    fn drop(&mut self) {
        // SAFETY: desfaz o registro feito em `ligar_caixa`, com o mesmo ouvinte.
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.ouvinte) };
    }
}

impl Ouvido {
    fn viver(
        mut self,
        chegam: &Receiver<Pedido>,
        alca: Option<isize>,
        nucleo: Arc<Nucleo>,
        tarefas: Handle,
    ) {
        // SAFETY: a linha é nova, e fica ligada ao COM até acabar.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        devolver_o_esquecido();
        let avisar = self.avisar.clone();
        let tecla = Arc::new(move || avisar(Aviso::Tecla));
        let mut midia = alca.and_then(|a| Midia::ligar(a, nucleo, tarefas, tecla).ok());
        // SAFETY: cria um objeto do próprio Windows.
        let aparelhos: Option<IMMDeviceEnumerator> =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
        let vigia: IMMNotificationClient = Vigia(self.pedidos.clone()).into();
        if let Some(a) = &aparelhos {
            // SAFETY: `vigia` vive até o registro ser desfeito, no fim desta função.
            let _ = unsafe { a.RegisterEndpointNotificationCallback(&vigia) };
            self.ligar_caixa(a);
        }
        let (mut listando, mut escondendo) = (false, false);
        let mut listou_em = Instant::now();
        loop {
            let pedido = match (escondendo, listando) {
                (true, _) => chegam.recv_timeout(RITMO_DO_AVISO),
                (_, true) => chegam.recv_timeout(RITMO_DA_LISTA),
                _ => chegam.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match pedido {
                Ok(Pedido::Contar(visao)) => {
                    if let Some(m) = &mut midia {
                        // Sem isto o app toca igual: só o painel do Windows fica desatualizado.
                        let _ = m.contar(&visao);
                    }
                }
                Ok(Pedido::Volume(v)) => self.no_volume(|c| {
                    // SAFETY: `NOSSA` vive para sempre.
                    unsafe {
                        c.SetMasterVolumeLevelScalar(v, &NOSSA)?;
                        c.SetMute(v == 0.0, &NOSSA)
                    }
                }),
                Ok(Pedido::Mudo(mudo)) => {
                    // SAFETY: `NOSSA` vive para sempre.
                    self.no_volume(|c| unsafe { c.SetMute(mudo, &NOSSA) });
                }
                Ok(Pedido::VolumeDe(id, v)) => self.no_programa(&id, |p| {
                    // SAFETY: `NOSSA` vive para sempre.
                    unsafe { p.SetMasterVolume(v.clamp(0.0, 1.0), &NOSSA) }
                }),
                Ok(Pedido::MudoDe(id, mudo)) => {
                    // SAFETY: `NOSSA` vive para sempre.
                    self.no_programa(&id, |p| unsafe { p.SetMute(mudo, &NOSSA) });
                }
                Ok(Pedido::Listar(sim)) => {
                    if sim && !listando {
                        self.listar();
                        listou_em = Instant::now();
                    }
                    listando = sim;
                }
                Ok(Pedido::AvisoDoWindows(a_vista)) => {
                    escondendo = !a_vista;
                    self.aviso_do_windows(a_vista);
                }
                Ok(Pedido::TrocouACaixa) => {
                    self.caixa = None;
                    if let Some(a) = &aparelhos {
                        self.ligar_caixa(a);
                    }
                    (self.avisar)(Aviso::Retrato);
                }
                Err(RecvTimeoutError::Timeout) => {
                    if escondendo {
                        self.aviso_do_windows(false);
                    }
                    if listando && listou_em.elapsed() >= RITMO_DA_LISTA {
                        self.listar();
                        listou_em = Instant::now();
                    }
                }
                Ok(Pedido::Fim) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.aviso_do_windows(true);
        if let Some(a) = &aparelhos {
            // SAFETY: o mesmo vigia registrado acima.
            let _ = unsafe { a.UnregisterEndpointNotificationCallback(&vigia) };
        }
    }

    fn ligar_caixa(&mut self, aparelhos: &IMMDeviceEnumerator) {
        let ouvinte = Ouvinte {
            avisar: self.avisar.clone(),
            retrato: self.retrato.clone(),
        };
        let ouvinte: IAudioEndpointVolumeCallback = ouvinte.into();
        // SAFETY: `ouvinte` fica guardado até o registro ser desfeito, quando a caixa é largada.
        let nova = unsafe {
            aparelhos
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .and_then(|aparelho| {
                    let volume: IAudioEndpointVolume = aparelho.Activate(CLSCTX_ALL, None)?;
                    volume.RegisterControlChangeNotify(&ouvinte)?;
                    let agora = (
                        volume.GetMasterVolumeLevelScalar()?,
                        volume.GetMute()?.as_bool(),
                    );
                    Ok((aparelho, volume, agora))
                })
        };
        let mut retrato = abrir(&self.retrato);
        let Ok((aparelho, volume, agora)) = nova else {
            (retrato.volume, retrato.programas) = (None, Vec::new());
            return;
        };
        (retrato.volume, retrato.fone) = (Some(agora), eh_fone(&aparelho).unwrap_or(false));
        self.caixa = Some(Caixa {
            aparelho,
            volume,
            ouvinte,
        });
    }

    fn no_volume(&self, mudar: impl FnOnce(&IAudioEndpointVolume) -> Result<()>) {
        if let Some(caixa) = &self.caixa {
            // A caixa de som pode ter acabado de ser desligada; o aviso da troca vem em seguida.
            let _ = mudar(&caixa.volume);
        }
    }

    fn no_programa(&self, id: &str, mudar: impl Fn(&ISimpleAudioVolume) -> Result<()>) {
        for sessao in self.sessoes() {
            if quem(&sessao).is_ok_and(|q| q == id)
                && let Ok(volume) = sessao.cast::<ISimpleAudioVolume>()
            {
                let _ = mudar(&volume);
            }
        }
    }

    /// Os programas que usaram a caixa de som e ainda estão abertos.
    fn sessoes(&self) -> Vec<IAudioSessionControl2> {
        let ler = || -> Result<Vec<IAudioSessionControl2>> {
            let Some(caixa) = &self.caixa else {
                return Ok(Vec::new());
            };
            // SAFETY: chamadas comuns a objetos do Windows, guardados enquanto são usados.
            unsafe {
                let gerente: IAudioSessionManager2 = caixa.aparelho.Activate(CLSCTX_ALL, None)?;
                let lista = gerente.GetSessionEnumerator()?;
                let uma = |i| lista.GetSession(i)?.cast::<IAudioSessionControl2>();
                let todas = (0..lista.GetCount()?).filter_map(|i| uma(i).ok());
                Ok(todas
                    .filter(|s| s.GetState().is_ok_and(|e| e != AudioSessionStateExpired))
                    .collect())
            }
        };
        ler().unwrap_or_default()
    }

    fn listar(&mut self) {
        let mut programas = Vec::new();
        for sessao in self.sessoes() {
            // SAFETY: chamadas comuns a um objeto do Windows, guardado enquanto é usado.
            let lido = unsafe {
                sessao.cast::<ISimpleAudioVolume>().and_then(|volume| {
                    let tocando = sessao.GetState()? == AudioSessionStateActive;
                    let agora = (volume.GetMasterVolume()?, volume.GetMute()?.as_bool());
                    // O dos sons do Windows não tem um programa só, e devolve zero.
                    Ok((agora, tocando, sessao.GetProcessId().unwrap_or(0)))
                })
            };
            let (Ok((agora, tocando, programa)), Ok(id)) = (lido, quem(&sessao)) else {
                continue;
            };
            let (nome, icone) = match arquivo_de(programa) {
                Some(arquivo) => self.cara_de(arquivo),
                None if programa == 0 => ("Sons do sistema".into(), None),
                None => ("Programa".into(), None),
            };
            let (volume, mudo) = agora;
            programas.push(Programa {
                id,
                nome,
                icone,
                volume,
                mudo,
                tocando,
            });
        }
        abrir(&self.retrato).programas = programas;
        (self.avisar)(Aviso::Retrato);
    }

    fn cara_de(&mut self, arquivo: PathBuf) -> (String, Option<TextureHandle>) {
        let ctx = &self.ctx;
        let cara = self.icones.entry(arquivo).or_insert_with_key(|arquivo| {
            let do_arquivo = || {
                arquivo
                    .file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
            };
            let nome = descricao(arquivo).or_else(do_arquivo).unwrap_or_default();
            let icone = icone_de(arquivo);
            let icone = icone.map(|i| ctx.load_texture("programa", i, TextureOptions::LINEAR));
            (nome, icone)
        });
        cara.clone()
    }

    /// Tira da frente o aviso de volume do próprio Windows, ou o devolve.
    fn aviso_do_windows(&mut self, a_vista: bool) {
        if a_vista {
            if let Some(janela) = self.do_windows.take() {
                mover(janela as HWND, 0);
            }
            return;
        }
        let Some((janela, [x, y, ..])) = aviso_do_windows() else {
            return;
        };
        if (x, y) == (0, 0) {
            mover(janela, LONGE);
            self.do_windows = Some(janela as isize);
        } else if x > LONGE {
            // O Explorer mostra de novo este tipo a cada tecla: não há o que desfazer depois.
            // SAFETY: se a janela já se foi, só devolve erro.
            unsafe { ShowWindowAsync(janela, SW_HIDE) };
        }
    }
}

fn mover(janela: HWND, para: i32) {
    let como = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    // SAFETY: se a janela já se foi, só devolve erro.
    unsafe { SetWindowPos(janela, null_mut(), para, para, 0, 0, como) };
}

/// Se o Unjam foi fechado à força da outra vez, o aviso do Windows ficou longe da tela.
fn devolver_o_esquecido() {
    if let Some((janela, _)) = aviso_do_windows().filter(|(_, onde)| onde[0] <= LONGE) {
        mover(janela, 0);
    }
}

/// A janela do Explorer que está mostrando o volume, e onde ela está.
fn aviso_do_windows() -> Option<(HWND, [i32; 4])> {
    let ilha = em_letras("XamlExplorerHostIslandWindow");
    let ponte = em_letras("Windows.UI.Composition.DesktopWindowContentBridge");
    let titulo = em_letras("DesktopWindowXamlSource");
    let miolo = em_letras("Windows.UI.Input.InputSite.WindowClass");
    let mut janela = null_mut();
    loop {
        // SAFETY: os textos terminam em zero e vivem durante as chamadas, e as consultas escrevem em
        // valores que vivem aqui.
        unsafe {
            janela = FindWindowExW(null_mut(), janela, ilha.as_ptr(), null());
            if janela.is_null() {
                return None;
            }
            if IsWindowVisible(janela) == 0 {
                continue;
            }
            let ponte = FindWindowExW(janela, null_mut(), ponte.as_ptr(), titulo.as_ptr());
            if ponte.is_null() {
                continue;
            }
            let miolo = FindWindowExW(ponte, null_mut(), miolo.as_ptr(), null());
            let (mut dele, mut onde) = (VAZIO, VAZIO);
            // As outras janelas do mesmo tipo, como a do Alt+Tab, têm o miolo zerado.
            if !miolo.is_null()
                && GetWindowRect(miolo, &mut dele) != 0
                && lados(&dele) != [0; 4]
                && GetWindowRect(janela, &mut onde) != 0
            {
                return Some((janela, lados(&onde)));
            }
        }
    }
}

fn eh_fone(aparelho: &IMMDevice) -> Result<bool> {
    // SAFETY: a chave vive para sempre, e o valor é solto por quem o recebe.
    let forma = unsafe {
        let dados = aparelho.OpenPropertyStore(STGM_READ)?;
        dados.GetValue(&PKEY_AudioEndpoint_FormFactor)?
    };
    let forma = u32::try_from(&forma)?;
    Ok([Headphones.0, Headset.0].contains(&(forma as i32)))
}

/// O nome que o Windows dá a cada programa que faz som.
fn quem(sessao: &IAudioSessionControl2) -> Result<String> {
    // SAFETY: o texto recebido é copiado e devolvido ao Windows.
    unsafe { sessao.GetSessionInstanceIdentifier().map(|t| copiar(t)) }
}

unsafe fn copiar(texto: PWSTR) -> String {
    // SAFETY: quem chama garante que o texto veio do Windows, que espera ele de volta.
    unsafe {
        let copia = texto.to_string().unwrap_or_default();
        CoTaskMemFree(Some(texto.0.cast()));
        copia
    }
}

fn arquivo_de(programa: u32) -> Option<PathBuf> {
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

/// Como o programa se apresenta, em "Descrição do arquivo".
fn descricao(arquivo: &std::path::Path) -> Option<String> {
    let nome = em_letras(arquivo.to_str()?);
    // SAFETY: os textos terminam em zero, e o que é lido aponta para dentro de `dados`.
    unsafe {
        let tamanho = GetFileVersionInfoSizeW(nome.as_ptr(), null_mut());
        let mut dados = vec![0u8; tamanho as usize];
        if tamanho == 0
            || GetFileVersionInfoW(nome.as_ptr(), 0, tamanho, dados.as_mut_ptr().cast()) == 0
        {
            return None;
        }
        let ler = |qual: &str| -> Option<&[u16]> {
            let (qual, mut onde, mut quanto) = (em_letras(qual), null_mut::<c_void>(), 0u32);
            let achou =
                VerQueryValueW(dados.as_ptr().cast(), qual.as_ptr(), &mut onde, &mut quanto);
            (achou != 0 && quanto > 0)
                .then(|| std::slice::from_raw_parts(onde.cast::<u16>(), quanto as usize))
        };
        let lingua = ler(r"\VarFileInfo\Translation")?;
        let qual = format!(
            r"\StringFileInfo\{:04x}{:04x}\FileDescription",
            lingua.first()?,
            lingua.get(1).copied().unwrap_or(0x4b0)
        );
        let texto = String::from_utf16_lossy(ler(&qual)?);
        let texto = texto.trim_end_matches('\0').trim();
        (!texto.is_empty()).then(|| texto.to_owned())
    }
}

fn icone_de(arquivo: &std::path::Path) -> Option<ColorImage> {
    const LADO: i32 = 32;
    let nome = em_letras(arquivo.to_str()?);
    // SAFETY: tudo o que é criado aqui é devolvido antes de sair, e os pixels são copiados antes.
    unsafe {
        let mut sobre: SHFILEINFOW = std::mem::zeroed();
        let tamanho = size_of::<SHFILEINFOW>() as u32;
        let como = SHGFI_ICON | SHGFI_LARGEICON;
        if SHGetFileInfoW(nome.as_ptr(), 0, &mut sobre, tamanho, como) == 0 {
            return None;
        }
        let mut feitio: BITMAPINFO = std::mem::zeroed();
        feitio.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: LADO,
            biHeight: -LADO,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mem = CreateCompatibleDC(null_mut());
        let mut pontos = null_mut::<c_void>();
        let mapa = CreateDIBSection(mem, &feitio, DIB_RGB_COLORS, &mut pontos, null_mut(), 0);
        let mut imagem = None;
        if !mapa.is_null() && !pontos.is_null() {
            let antes = SelectObject(mem, mapa);
            DrawIconEx(mem, 0, 0, sobre.hIcon, LADO, LADO, 0, null_mut(), DI_NORMAL);
            let pontos =
                std::slice::from_raw_parts(pontos.cast::<[u8; 4]>(), (LADO * LADO) as usize);
            // Um ícone antigo não guarda opacidade nenhuma.
            let antigo = pontos.iter().all(|p| p[3] == 0);
            let cor = |&[b, g, r, a]: &[u8; 4]| match antigo && [b, g, r] != [0; 3] {
                true => Color32::from_rgb(r, g, b),
                false => Color32::from_rgba_premultiplied(r, g, b, a),
            };
            let lados = [LADO as usize; 2];
            imagem = Some(ColorImage::new(lados, pontos.iter().map(cor).collect()));
            SelectObject(mem, antes);
        }
        DeleteObject(mapa);
        DeleteDC(mem);
        DestroyIcon(sobre.hIcon);
        imagem
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct Ouvinte {
    avisar: Avisar,
    retrato: Guardado,
}

impl IAudioEndpointVolumeCallback_Impl for Ouvinte_Impl {
    fn OnNotify(&self, novo: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: o Windows garante o que manda até esta função voltar.
        let Some(novo) = (unsafe { novo.as_ref() }) else {
            return Ok(());
        };
        abrir(&self.retrato).volume = Some((novo.fMasterVolume, novo.bMuted.as_bool()));
        (self.avisar)(match novo.guidEventContext == NOSSA {
            true => Aviso::Retrato,
            false => Aviso::Volume,
        });
        Ok(())
    }
}

/// Conta quando o fone é ligado ou a caixa de som muda.
#[implement(IMMNotificationClient)]
struct Vigia(Sender<Pedido>);

impl IMMNotificationClient_Impl for Vigia_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, som: EDataFlow, uso: ERole, _: &PCWSTR) -> Result<()> {
        if som == eRender && uso == eMultimedia {
            let _ = self.0.send(Pedido::TrocouACaixa);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
