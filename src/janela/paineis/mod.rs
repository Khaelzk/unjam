//! Os painéis que aparecem fora da janela do app: a música, a que acabou de entrar, as travas do
//! teclado, o volume e o widget da barra de tarefas com as ondas.
//!
//! São os do FluentFlyout (https://github.com/unchihugo/FluentFlyout), refeitos em Rust com as
//! medidas e as regras dele. Vivem numa linha de execução própria, que dorme quase o tempo todo:
//! nem a janela do app nem a barra de tarefas esperam por eles.
//!
//! Copyright (c) 2024-2026 The FluentFlyout Authors
//! Refeito em Rust para o Unjam em dezembro de 2026. SPDX-License-Identifier: GPL-3.0-or-later
mod a_seguir;
pub mod exemplos;
mod flutuante;
mod icones;
mod letreiro;
mod menu;
mod miniatura;
mod musica;
mod ondas;
mod pecas;
mod pincel;
mod som;
mod travas;
mod vidro;
mod volume;
mod widget;

use super::capas::Capas;
use super::movimento::Curva;
use super::tema::{self, cores};
use crate::nucleo::{Fonte, Nucleo, Tocando, Visao};
use crate::preferencias::Preferencias;
use crate::preferencias::paineis::{Lugar, Paineis as Escolhas};
use crate::spotify::{Faixa, Repetir};
use eframe::egui::{Color32, Context, TextureHandle, Ui};
use flutuante::{Estilo, Flutuante, MARGEM, NUNCA, encaixar};
use pincel::Pincel;
use som::Som;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use vidro::{OLHAR, Recado, Tela};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_V,
};
use windows_sys::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, IsIconic, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_NOREMOVE,
    PM_REMOVE, PeekMessageW, PostThreadMessageW, QS_ALLINPUT, SW_RESTORE, SetForegroundWindow,
    ShowWindow, WM_HOTKEY, WM_PAINT,
};

/// Embaixo no centro, sobra este espaço para o aviso de volume do Windows.
const DO_AVISO_DO_WINDOWS: f32 = 80.0;
/// Na Jam, de quanto em quanto tempo pede ao núcleo que olhe o Spotify.
const CUTUCA: f64 = 10.0;
/// Quanto cada passo da rodinha muda o volume.
const RODA: f32 = 0.02;
const ATALHO: i32 = 1;

/// O que a pessoa pediu num painel.
#[derive(Clone, Debug)]
pub enum Acao {
    Tocar(bool),
    Voltar,
    Pular,
    IrPara(u64),
    Repetir(Repetir),
    Aleatorio(bool),
    AbrirOUnjam,
    Personalizar,
    Fechar,
    AlternarMusica,
    Menu,
    EsconderWidget,
    VolumeDoPc(f32),
    MudoDoPc(bool),
    VolumeDe(String, f32),
    MudoDe(String, bool),
    AbrirMixer(bool),
    RodarVolumeDoPc(f32),
    RodarVolumeDoUnjam(f32),
}

/// O que só a janela do app sabe fazer.
#[derive(Clone, Copy)]
pub enum NaJanela {
    Personalizar,
    EsconderWidget,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Modelo {
    Musica,
    Seguir,
    Travas,
    Volume,
}

pub enum Aviso {
    /// O núcleo tem novidade.
    Nucleo,
    /// Alguém apertou uma tecla de mídia.
    Tecla,
    /// Alguém mexeu no volume do computador.
    Volume,
    /// O som do computador mudou sem ninguém pedir para ver.
    Retrato,
    Ondas,
    Barra,
    /// Uma capa chegou.
    Imagem,
    Escolhas(Box<Preferencias>),
    /// Mostra um painel, para a pessoa ver como ficou.
    Exemplo(Modelo),
    /// A barra de tarefas falou do ícone do app.
    Miniatura(miniatura::Pedido),
    /// A pessoa está usando a janela do app.
    EmUso(bool),
    Fim,
}

pub fn quantas_telas() -> usize {
    vidro::telas().len()
}

pub type Avisar = Arc<dyn Fn(Aviso) + Send + Sync>;

#[derive(Default)]
struct Caixa {
    avisos: Mutex<Vec<Aviso>>,
    linha: AtomicU32,
}

impl Caixa {
    fn avisar(&self, aviso: Aviso) {
        self.avisos
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(aviso);
        // SAFETY: só acorda a linha dos painéis; se ela ainda não começou, lê os avisos ao começar.
        unsafe { PostThreadMessageW(self.linha.load(Ordering::Acquire), OLHAR, 0, 0) };
    }

    fn tirar(&self) -> Vec<Aviso> {
        std::mem::take(&mut self.avisos.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

pub struct Paineis {
    caixa: Arc<Caixa>,
    _escuta: Option<miniatura::Escuta>,
    linha: Option<JoinHandle<()>>,
}

impl Paineis {
    /// `alca` é a janela do app, e `na_janela` leva a ela o que só ela faz.
    pub fn abrir(
        alca: Option<isize>,
        nucleo: Arc<Nucleo>,
        tarefas: Handle,
        preferencias: &Preferencias,
        parado: bool,
        na_janela: impl Fn(NaJanela) + Send + 'static,
    ) -> Paineis {
        let caixa = Arc::new(Caixa::default());
        let (da_linha, preferencias) = (caixa.clone(), preferencias.clone());
        let viver = move || {
            let mut palco = Palco::novo(
                da_linha.clone(),
                alca,
                nucleo,
                tarefas,
                preferencias,
                parado,
                Box::new(na_janela),
            );
            palco.viver(&da_linha);
        };
        let linha = std::thread::Builder::new()
            .name("paineis".into())
            .spawn(viver);
        let ouvinte = caixa.clone();
        let escuta = alca.map(|janela| {
            miniatura::Escuta::nova(janela, Arc::new(move |aviso| ouvinte.avisar(aviso)))
        });
        Paineis {
            caixa,
            _escuta: escuta,
            linha: linha.ok(),
        }
    }

    /// Para o núcleo chamar a cada mudança, de onde estiver.
    pub fn avisador(&self) -> impl Fn() + Send + Sync + 'static {
        let caixa = self.caixa.clone();
        move || caixa.avisar(Aviso::Nucleo)
    }

    pub fn escolher(&self, preferencias: &Preferencias) {
        let preferencias = Box::new(preferencias.clone());
        self.caixa.avisar(Aviso::Escolhas(preferencias));
    }

    pub fn exemplo(&self, modelo: Modelo) {
        self.caixa.avisar(Aviso::Exemplo(modelo));
    }

    pub fn em_uso(&self, sim: bool) {
        self.caixa.avisar(Aviso::EmUso(sim));
    }
}

impl Drop for Paineis {
    fn drop(&mut self) {
        self.caixa.avisar(Aviso::Fim);
        if let Some(linha) = self.linha.take() {
            let _ = linha.join();
        }
    }
}

/// O que os desenhos precisam saber da música.
pub struct Cena<'a> {
    pub capas: &'a Capas,
    pub foto: &'a TextureHandle,
    pub tocando: Option<&'a Tocando>,
    pub aleatorio: bool,
    pub repetir: Repetir,
    pub na_jam: bool,
    pub destaque: Color32,
}

impl<'a> Cena<'a> {
    pub fn nova(
        capas: &'a Capas,
        foto: &'a TextureHandle,
        visao: &'a Visao,
        cor_da_capa: bool,
    ) -> Cena<'a> {
        let tocando = visao.tocando.as_ref();
        let capa = tocando.and_then(|t| t.faixa.capa.as_deref());
        let da_capa = capa.filter(|_| cor_da_capa).and_then(|url| {
            // A cor vem junto com a capa grande.
            capas.borroes(url).and_then(|_| capas.cor(url))
        });
        Cena {
            capas,
            foto,
            tocando,
            aleatorio: visao.modos.aleatorio,
            repetir: visao.modos.repetir,
            na_jam: visao.jam.is_some(),
            destaque: da_capa.map_or(cores().destaque, tema::destacar),
        }
    }

    fn faixa(&self) -> Option<&'a Faixa> {
        self.tocando.map(|t| &t.faixa)
    }

    fn toca(&self) -> bool {
        self.tocando.is_some_and(|t| t.tocando)
    }

    /// Quanto da música já passou, de 0 a 1.
    fn andamento(&self) -> Option<f32> {
        let t = self.tocando.filter(|t| t.faixa.duracao_ms > 0)?;
        let parte = t.posicao_ms() as f32 / t.faixa.duracao_ms as f32;
        Some(parte.clamp(0.0, 1.0))
    }
}

/// O que todos os painéis usam.
pub struct Meio {
    /// Segundos desde que os painéis começaram.
    agora: f64,
    ctx: Context,
    pincel: Pincel,
    capas: Capas,
    foto: TextureHandle,
    visao: Visao,
    escolhas: Escolhas,
    parado: bool,
    telas: Vec<Tela>,
    som: Som,
    tarefas: Handle,
    avisar: Avisar,
    acoes: Vec<Acao>,
}

struct Partes<'a> {
    ctx: &'a Context,
    pincel: &'a mut Pincel,
    agora: f64,
    escolhas: &'a Escolhas,
    cena: Cena<'a>,
}

impl Meio {
    fn cena(&self) -> Cena<'_> {
        let da_capa = self.escolhas.cor_da_capa;
        Cena::nova(&self.capas, &self.foto, &self.visao, da_capa)
    }

    fn partes(&mut self) -> Partes<'_> {
        let da_capa = self.escolhas.cor_da_capa;
        Partes {
            ctx: &self.ctx,
            pincel: &mut self.pincel,
            agora: self.agora,
            escolhas: &self.escolhas,
            cena: Cena::nova(&self.capas, &self.foto, &self.visao, da_capa),
        }
    }

    /// O monitor escolhido, ou o principal se ele foi desligado.
    fn tela(&self) -> Tela {
        let escolhida = self.telas.get(self.escolhas.tela);
        *escolhida.or(self.telas.first()).unwrap_or(&Tela::NENHUMA)
    }

    /// Quanto dura cada movimento, em segundos.
    fn movimento(&self) -> f32 {
        if self.parado {
            0.0
        } else {
            self.escolhas.movimento()
        }
    }

    fn estilo(&self, vidro: bool) -> Estilo {
        let curva = Curva::TODAS.get(self.escolhas.curva);
        Estilo {
            vidro: vidro.then_some((cores().painel, self.escolhas.cobertura)),
            borda: cores().botao_realce,
            movimento: self.movimento(),
            curva: curva.copied().unwrap_or(Curva::Quadratica),
        }
    }

    fn acima_do_aviso_do_windows(&self) -> f32 {
        let v = &self.escolhas.volume;
        if v.ligado && v.com_a_musica {
            MARGEM
        } else {
            DO_AVISO_DO_WINDOWS
        }
    }

    /// Um jogo em tela cheia: não é hora de aparecer por cima.
    fn jogando(&self) -> bool {
        let mut estado = 0;
        // SAFETY: a consulta só escreve um número no endereço passado.
        let respondeu = unsafe { SHQueryUserNotificationState(&mut estado) } >= 0;
        self.escolhas.respeitar_jogos && respondeu && estado == QUNS_RUNNING_D3D_FULL_SCREEN
    }
}

/// Sem o vidro, a cor do tema cobre tudo.
fn fundo(ui: &Ui, solido: bool) {
    if solido {
        ui.painter().rect_filled(ui.max_rect(), 0.0, cores().painel);
    }
}

struct Palco {
    meio: Meio,
    nucleo: Arc<Nucleo>,
    alca: Option<isize>,
    na_janela: Box<dyn Fn(NaJanela)>,
    comecou: Instant,
    versao: Option<u64>,
    em_uso: bool,
    cutucar_em: f64,
    atalho: bool,
    musica: Flutuante,
    /// Onde a pessoa segura a bolinha da posição.
    arrasto: Option<f32>,
    seguir: a_seguir::ASeguir,
    travas: travas::Travas,
    volume: volume::Volume,
    widget: widget::Widget,
    miniatura: miniatura::Miniatura,
    menu: menu::Menu,
}

impl Palco {
    fn novo(
        caixa: Arc<Caixa>,
        alca: Option<isize>,
        nucleo: Arc<Nucleo>,
        tarefas: Handle,
        preferencias: Preferencias,
        parado: bool,
        na_janela: Box<dyn Fn(NaJanela)>,
    ) -> Palco {
        // SAFETY: a primeira consulta cria a fila de mensagens desta linha, para ela ser acordada.
        let linha = unsafe {
            let mut m: MSG = std::mem::zeroed();
            PeekMessageW(&mut m, null_mut(), 0, 0, PM_NOREMOVE);
            GetCurrentThreadId()
        };
        caixa.linha.store(linha, Ordering::Release);
        let ctx = Context::default();
        tema::vestir(&ctx, &preferencias, parado);
        ctx.add_font_provider(Arc::new(
            egui_system_font_provider::SystemFontProvider::new(),
        ));
        // A letra só fica pronta depois do primeiro desenho, e vem com ele.
        let mut pincel = Pincel::default();
        let mut primeiro = ctx.run_ui(Default::default(), |_| {});
        pincel.receber(&mut primeiro.textures_delta);
        let avisar: Avisar = {
            let caixa = caixa.clone();
            Arc::new(move |aviso| caixa.avisar(aviso))
        };
        let chegou = avisar.clone();
        ctx.set_request_repaint_callback(move |_| {
            // SAFETY: só pergunta quem está chamando. Os pedidos daqui mesmo voltam no desenho.
            if unsafe { GetCurrentThreadId() } != linha {
                chegou(Aviso::Imagem);
            }
        });
        let foto = super::a_foto(&ctx);
        let capas = Capas::dos_paineis(ctx.clone(), tarefas.clone(), nucleo.clone());
        let som = Som::ligar(
            ctx.clone(),
            alca,
            nucleo.clone(),
            tarefas.clone(),
            avisar.clone(),
        );
        let mut palco = Palco {
            meio: Meio {
                agora: 0.0,
                ctx,
                pincel,
                capas,
                foto,
                visao: Visao::default(),
                escolhas: preferencias.paineis,
                parado,
                telas: vidro::telas(),
                som,
                tarefas,
                avisar,
                acoes: Vec::new(),
            },
            nucleo,
            alca,
            na_janela,
            comecou: Instant::now(),
            versao: None,
            em_uso: true,
            cutucar_em: 0.0,
            atalho: false,
            musica: Flutuante::novo("Unjam: música"),
            arrasto: None,
            seguir: a_seguir::ASeguir::novo(),
            travas: travas::Travas::novas(),
            volume: volume::Volume::novo(),
            widget: widget::Widget::novo(),
            miniatura: miniatura::Miniatura::nova(alca),
            menu: menu::Menu::novo(),
        };
        palco.ligar_atalho();
        palco
    }

    fn viver(&mut self, caixa: &Caixa) {
        loop {
            // SAFETY: `m` vive durante as chamadas, e as janelas são desta linha.
            unsafe {
                let mut m: MSG = std::mem::zeroed();
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if m.message == WM_HOTKEY {
                        self.abrir_mixer();
                    }
                    DispatchMessageW(&m);
                    // É sempre a última da fila, e uma janelinha que ainda vai aparecer a repete.
                    if m.message == WM_PAINT {
                        break;
                    }
                }
            }
            self.meio.agora = self.comecou.elapsed().as_secs_f64();
            for (janela, recado) in vidro::recados() {
                self.entregar(janela, recado);
            }
            for aviso in caixa.tirar() {
                if matches!(aviso, Aviso::Fim) {
                    return;
                }
                self.ouvir(aviso);
            }
            let volta = self.passo();
            let espera = volta - self.comecou.elapsed().as_secs_f64();
            // SAFETY: as duas só esperam; a segunda acorda com qualquer mensagem.
            unsafe {
                if espera <= 0.0 {
                    if DwmFlush() < 0 {
                        std::thread::sleep(Duration::from_millis(8));
                    }
                } else {
                    let ms = (espera * 1000.0).ceil().min(60_000.0) as u32;
                    let como = MWMO_INPUTAVAILABLE;
                    MsgWaitForMultipleObjectsEx(0, std::ptr::null(), ms, QS_ALLINPUT, como);
                }
            }
        }
    }

    fn flutuantes(&mut self) -> [&mut Flutuante; 5] {
        [
            &mut self.musica,
            self.seguir.janela(),
            self.travas.janela(),
            self.volume.janela(),
            self.menu.janela(),
        ]
    }

    fn entregar(&mut self, janela: isize, recado: Recado) {
        if self.widget.dono_de(janela) {
            self.widget.receber(recado);
            return;
        }
        let agora = self.meio.agora;
        let dono = self.flutuantes().into_iter().find(|f| f.dono_de(janela));
        if let Some(f) = dono {
            f.receber(recado, agora);
        }
    }

    fn refazer_tudo(&mut self) {
        self.flutuantes().into_iter().for_each(Flutuante::refazer);
        self.widget.refazer();
        self.miniatura.refazer();
    }

    fn ouvir(&mut self, aviso: Aviso) {
        match aviso {
            Aviso::Nucleo => self.atualizar(),
            Aviso::Tecla => self.mostrar_musica(false),
            Aviso::Volume => {
                self.volume.janela().refazer();
                if self.meio.escolhas.volume.ligado && !self.meio.jogando() {
                    self.mostrar_volume(false);
                }
                if !self.meio.escolhas.musica.sem_volume && self.meio.cena().toca() {
                    self.mostrar_musica(false);
                }
            }
            Aviso::Retrato => self.volume.janela().refazer(),
            Aviso::Ondas => self.widget.refazer(),
            Aviso::Barra => {
                self.widget.conferir();
                self.widget.refazer();
            }
            Aviso::Imagem => self.refazer_tudo(),
            Aviso::Escolhas(preferencias) => {
                tema::pintar(&self.meio.ctx, &preferencias);
                self.meio.escolhas = preferencias.paineis;
                self.ligar_atalho();
                self.widget.conferir();
                self.refazer_tudo();
                let agora = self.meio.agora;
                if !self.meio.escolhas.musica.ligado {
                    self.musica.fechar(agora);
                }
                if !self.meio.escolhas.volume.ligado {
                    self.volume.janela().fechar(agora);
                }
            }
            Aviso::Exemplo(modelo) => match modelo {
                Modelo::Musica => self.mostrar_musica(true),
                Modelo::Seguir => self.seguir.mostrar(&mut self.meio),
                Modelo::Travas => self.travas.exemplo(&mut self.meio),
                Modelo::Volume => self.mostrar_volume(false),
            },
            Aviso::Miniatura(pedido) => {
                // Na Jam e em outros aparelhos, o que se sabe pode estar velho.
                self.nucleo.janela_a_vista();
                let acao = self.miniatura.receber(pedido, &self.meio.cena());
                self.meio.acoes.extend(acao);
            }
            Aviso::EmUso(sim) => self.em_uso = sim,
            Aviso::Fim => {}
        }
    }

    /// Guarda o que mudou no núcleo e mostra a música que acabou de entrar.
    fn atualizar(&mut self) {
        let versao = self.nucleo.versao();
        if self.versao.replace(versao) == Some(versao) {
            return;
        }
        let nova = self.nucleo.visao();
        self.meio.som.contar(&nova);
        let uri = |v: &Visao| v.tocando.as_ref().map(|t| t.faixa.uri.clone());
        let (antes, agora) = (uri(&self.meio.visao), uri(&nova));
        // Ao abrir o app, a primeira leitura não é novidade.
        let trocou = antes.is_some() && agora.is_some() && antes != agora;
        self.meio.visao = nova;
        self.refazer_tudo();
        if trocou
            && self.meio.escolhas.seguir.ligado
            && self.meio.cena().toca()
            && !self.musica.aberto()
            && !self.em_uso
            && !self.meio.jogando()
        {
            self.seguir.mostrar(&mut self.meio);
        }
    }

    /// `mesmo_assim` mostra até sem música, para a pessoa ver como ficou.
    fn mostrar_musica(&mut self, mesmo_assim: bool) {
        let meio = &self.meio;
        let o = &meio.escolhas.musica;
        let vale = o.ligado && meio.visao.tocando.is_some() && !meio.jogando();
        if !vale && !mesmo_assim {
            return;
        }
        // Na Jam e em outros aparelhos, o que se sabe pode estar velho.
        self.nucleo.janela_a_vista();
        let tela = meio.tela();
        let embaixo = match o.lugar {
            Lugar::BaixoCentro => meio.acima_do_aviso_do_windows(),
            _ => MARGEM,
        };
        let alvo = encaixar(&tela, o.lugar, musica::tamanho(o), embaixo);
        let dura = if o.sempre {
            NUNCA
        } else {
            f64::from(o.duracao) / 1000.0
        };
        let (estilo, saida) = (meio.estilo(o.vidro), o.lugar.saida());
        self.seguir.janela().fechar(meio.agora);
        self.musica
            .mostrar(estilo, tela.escala, alvo, saida, dura, meio.agora);
    }

    fn mostrar_volume(&mut self, com_mixer: bool) {
        let musica = self.musica.aberto().then(|| self.musica.alvo());
        self.volume.mostrar(&mut self.meio, musica, com_mixer);
    }

    fn abrir_mixer(&mut self) {
        if self.meio.escolhas.volume.ligado {
            self.mostrar_volume(self.meio.escolhas.volume.mixer);
        }
    }

    /// Ctrl+Alt+V, só enquanto a pessoa quer.
    fn ligar_atalho(&mut self) {
        let v = &self.meio.escolhas.volume;
        let quer = v.ligado && v.atalho;
        if quer == self.atalho {
            return;
        }
        self.atalho = quer;
        // SAFETY: o atalho é desta linha. Se outro programa já o usa, fica com ele.
        unsafe {
            match quer {
                true => {
                    let com = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
                    RegisterHotKey(null_mut(), ATALHO, com, u32::from(VK_V));
                }
                false => {
                    UnregisterHotKey(null_mut(), ATALHO);
                }
            }
        }
    }

    /// Faz tudo o que é para agora e devolve quando precisa voltar.
    fn passo(&mut self) -> f64 {
        let meio = &mut self.meio;
        let mut volta = self.travas.passo(meio);
        volta = volta.min(self.seguir.passo(meio));

        let (arrasto, mut pediu) = (&mut self.arrasto, None);
        let p = meio.partes();
        let o = &p.escolhas.musica;
        let quando = self.musica.passo(p.ctx, p.pincel, p.agora, |ui| {
            fundo(ui, !o.vidro);
            pediu = musica::desenhar(ui, o, &p.cena, arrasto).or(pediu.take());
        });
        volta = volta.min(quando);
        meio.acoes.extend(pediu);

        let musica = self.musica.aberto().then(|| self.musica.alvo());
        volta = volta.min(self.volume.passo(meio, musica));
        // Juntos, um espera o mouse sair do outro.
        if meio.escolhas.volume.com_a_musica
            && self.musica.aberto()
            && self.volume.janela().aberto()
        {
            let agora = meio.agora;
            if self.musica.com_mouse() {
                self.volume.janela().segurar(agora);
            } else if self.volume.janela().com_mouse() {
                self.musica.segurar(agora);
            }
        }
        volta = volta.min(self.menu.passo(meio));
        volta = volta.min(self.widget.passo(meio));
        volta = volta.min(self.miniatura.passo(meio));

        if meio.visao.fonte == Fonte::Spotify && meio.escolhas.barra.ligado {
            if meio.agora >= self.cutucar_em {
                self.cutucar_em = meio.agora + CUTUCA;
                self.nucleo.janela_a_vista();
            }
            volta = volta.min(self.cutucar_em);
        }
        let acoes = std::mem::take(&mut self.meio.acoes);
        if !acoes.is_empty() {
            acoes.into_iter().for_each(|a| self.agir(a));
            self.refazer_tudo();
            volta = 0.0;
        }
        volta
    }

    fn agir(&mut self, acao: Acao) {
        let agora = self.meio.agora;
        match acao {
            Acao::Tocar(sim) => self.comandar(move |n| async move { n.tocar_ou_pausar(sim).await }),
            Acao::Voltar => self.comandar(|n| async move { n.voltar().await }),
            Acao::Pular => self.comandar(|n| async move { n.pular().await }),
            Acao::IrPara(ms) => self.comandar(move |n| async move { n.ir_para(ms).await }),
            Acao::Repetir(r) => self.comandar(move |n| async move { n.mudar_repetir(r).await }),
            Acao::Aleatorio(s) => self.comandar(move |n| async move { n.mudar_aleatorio(s).await }),
            Acao::AbrirOUnjam => {
                self.menu.janela().fechar(agora);
                self.trazer_a_janela();
            }
            Acao::Personalizar => {
                self.menu.janela().fechar(agora);
                (self.na_janela)(NaJanela::Personalizar);
                self.trazer_a_janela();
            }
            Acao::EsconderWidget => {
                self.menu.janela().fechar(agora);
                (self.na_janela)(NaJanela::EsconderWidget);
            }
            Acao::Fechar => self.musica.fechar(agora),
            Acao::AlternarMusica => match self.musica.aberto() {
                true => {
                    self.musica.fechar(agora);
                    self.volume.janela().fechar(agora);
                }
                false => {
                    self.mostrar_musica(true);
                    if self.meio.escolhas.volume.ligado && self.meio.escolhas.volume.com_a_musica {
                        self.mostrar_volume(false);
                    }
                }
            },
            Acao::Menu => self.menu.mostrar(&mut self.meio),
            Acao::VolumeDoPc(v) => self.meio.som.mudar_volume(v),
            Acao::MudoDoPc(mudo) => self.meio.som.emudecer(mudo),
            Acao::VolumeDe(id, v) => self.meio.som.mudar_volume_de(id, v),
            Acao::MudoDe(id, mudo) => self.meio.som.emudecer_um(id, mudo),
            Acao::AbrirMixer(abrir) => self.volume.abrir_mixer(&mut self.meio, abrir),
            Acao::RodarVolumeDoPc(quanto) => {
                if let Some((volume, _)) = self.meio.som.volume() {
                    self.meio.som.mudar_volume(volume + quanto * RODA);
                    if self.meio.escolhas.volume.ligado {
                        self.mostrar_volume(false);
                    }
                }
            }
            Acao::RodarVolumeDoUnjam(quanto) => {
                if let Some(volume) = self.meio.visao.volume {
                    let novo = f32::from(volume) + quanto * RODA * 100.0;
                    let novo = novo.round().clamp(0.0, 100.0) as u8;
                    // Rodar depressa soma, sem esperar o núcleo responder.
                    self.meio.visao.volume = Some(novo);
                    self.comandar(move |n| async move { n.mudar_volume(novo).await });
                }
            }
        }
    }

    /// Se der errado, o núcleo já anota no log.
    fn comandar<F, T>(&self, comando: impl FnOnce(Arc<Nucleo>) -> F)
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        self.meio.tarefas.spawn(comando(self.nucleo.clone()));
    }

    fn trazer_a_janela(&self) {
        let Some(janela) = self.alca else { return };
        let janela = janela as HWND;
        // SAFETY: a janela é deste programa, e o clique que trouxe até aqui dá a vez a ele.
        unsafe {
            if IsIconic(janela) != 0 {
                ShowWindow(janela, SW_RESTORE);
            }
            SetForegroundWindow(janela);
        }
    }
}
