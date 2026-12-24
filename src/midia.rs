//! O que o Windows sabe da música: as teclas de mídia do teclado e o nome e a capa no painel de som
//! dele. Tudo por onde o Windows oferece: o Unjam nunca escuta o teclado.
use crate::nucleo::{Fonte, Nucleo, Visao};
use std::sync::Arc;
use tokio::runtime::Handle;
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls as Controles,
    SystemMediaTransportControlsButton as Tecla,
    SystemMediaTransportControlsButtonPressedEventArgs as Aperto,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, Ref, Result, factory};

/// Chamado de outra linha de execução quando alguém aperta uma tecla.
pub type Chamar = Arc<dyn Fn() + Send + Sync>;

pub struct Midia {
    controles: Controles,
    /// A música e se ela toca, como o Windows ficou sabendo.
    contado: Option<(String, bool)>,
}

impl Midia {
    /// `janela` é o identificador da janela do app.
    pub fn ligar(
        janela: isize,
        nucleo: Arc<Nucleo>,
        tarefas: Handle,
        chamar: Chamar,
    ) -> Result<Midia> {
        let fabrica = factory::<Controles, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: a janela é deste programa e fica aberta enquanto ele existir.
        let controles: Controles = unsafe { fabrica.GetForWindow(HWND(janela as _)) }?;
        controles.SetIsEnabled(false)?;
        controles.SetIsPlayEnabled(true)?;
        controles.SetIsPauseEnabled(true)?;
        controles.SetIsNextEnabled(true)?;
        controles.SetIsPreviousEnabled(true)?;
        let ao_apertar = move |_: Ref<Controles>, aperto: Ref<Aperto>| {
            let (tecla, n) = (aperto.ok()?.Button()?, nucleo.clone());
            tarefas.spawn(async move {
                // Se der errado, o núcleo já anota no log.
                let _ = match tecla {
                    Tecla::Play => n.tocar_ou_pausar(true).await,
                    Tecla::Pause => n.tocar_ou_pausar(false).await,
                    Tecla::Next => n.pular().await,
                    Tecla::Previous => n.voltar().await,
                    _ => Ok(()),
                };
            });
            chamar();
            Ok(())
        };
        controles.ButtonPressed(&TypedEventHandler::new(ao_apertar))?;
        Ok(Midia {
            controles,
            contado: None,
        })
    }

    /// Conta ao Windows o que está tocando. Na Jam quem conta é o Spotify, que faz o som.
    pub fn contar(&mut self, visao: &Visao) -> Result<()> {
        let tocando = visao.tocando.as_ref();
        let tocando = tocando.filter(|_| visao.fonte == Fonte::Sozinho);
        let novo = tocando.map(|t| (t.faixa.uri.clone(), t.tocando));
        if novo == self.contado {
            return Ok(());
        }
        let outra = novo.as_ref().map(|n| &n.0) != self.contado.as_ref().map(|n| &n.0);
        self.contado = novo;
        let Some(t) = tocando else {
            return self.controles.SetIsEnabled(false);
        };
        self.controles.SetIsEnabled(true)?;
        self.controles.SetPlaybackStatus(match t.tocando {
            true => MediaPlaybackStatus::Playing,
            false => MediaPlaybackStatus::Paused,
        })?;
        if outra {
            let quadro = self.controles.DisplayUpdater()?;
            quadro.ClearAll()?;
            quadro.SetType(MediaPlaybackType::Music)?;
            let musica = quadro.MusicProperties()?;
            musica.SetTitle(&HSTRING::from(&t.faixa.nome))?;
            musica.SetArtist(&HSTRING::from(&t.faixa.artistas))?;
            if let Some(album) = &t.faixa.album {
                musica.SetAlbumTitle(&HSTRING::from(album))?;
            }
            if let Some(capa) = &t.faixa.capa {
                // O próprio Windows baixa a capa.
                let capa = Uri::CreateUri(&HSTRING::from(capa))?;
                quadro.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&capa)?)?;
            }
            quadro.Update()?;
        }
        Ok(())
    }
}
