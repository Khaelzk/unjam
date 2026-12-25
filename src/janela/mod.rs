//! A janela do app: desenha o que o núcleo conta e manda para ele o que a pessoa pede.
mod acervo;
mod agora;
mod ajustes;
mod amigos;
mod aparencia;
mod barra;
mod capas;
mod coberta;
mod diario;
mod efeitos;
mod entrada;
mod figuras;
mod fila;
mod filtros;
mod inicio;
mod lateral;
mod movimento;
mod nova_playlist;
mod novidade;
mod paineis;
mod paletas;
mod preparo;
mod tema;
mod tutorial;

use crate::erro::Erro;
use crate::nucleo::{Nucleo, Visao};
use crate::preferencias::Preferencias;
use crate::spotify::{Aparelho, Cartao, Faixa, Pessoa, Playlist, Tipo};
use acervo::Vista;
use agora::Agora;
use amigos::{Amigos, Lado};
use capas::Capas;
use coberta::Coberta;
use efeitos::Giro;
use eframe::egui::{
    self, Align2, Color32, Context, Id, Key, LayerId, Modifiers, Order, PointerButton, Rect,
    TextureHandle, TextureOptions, Ui, ViewportId, epaint::RectShape, pos2, vec2,
};
use entrada::{Entrada, Resposta};
use fila::{Fantasma, Pendente};
use filtros::Filtros;
use lateral::{Estante, Guardados};
use movimento::{Deslizes, Destino, Relogio, Voo};
use nova_playlist::NovaPlaylist;
use novidade::Atualizacao;
use paineis::{NaJanela, Paineis};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::task::AbortHandle;

const FOTO: &[u8] = include_bytes!("../../ui/icone.png");
const ALTURA_BARRA: f32 = 88.0;
const LARGURA_LADO: f32 = 320.0;
/// Abaixo destas larguras, a lateral vira ícones e o painel da direita abre no lugar das
/// músicas.
const ESTREITA: f32 = 1080.0;
const MUITO_ESTREITA: f32 = 860.0;
const AVISO_DURA: f64 = 5.0;
/// Ao fechar a janela no meio da limpeza da fila, quanto esperar ela terminar.
const ESPERA_LIMPEZA: Duration = Duration::from_secs(15);

pub struct Janela {
    tarefas: Handle,
    sessao: Sessao,
    preferencias: Preferencias,
    /// O identificador da janela no Windows.
    alca: Option<isize>,
}

enum Sessao {
    Entrando(Entrada),
    Aberta(Box<Tela>),
}

impl Janela {
    /// Abre com a conta salva, ou pede para entrar.
    pub fn nova(cc: &eframe::CreationContext, tarefas: Handle) -> Janela {
        let ctx = &cc.egui_ctx;
        let preferencias = Preferencias::em(Preferencias::caminho_padrao());
        tema::vestir(ctx, &preferencias, animacoes_desligadas());
        let entrada = Entrada::nova(ctx.clone(), tarefas.clone());
        Janela {
            tarefas,
            sessao: Sessao::Entrando(entrada),
            preferencias,
            alca: alca(cc),
        }
    }
}

impl eframe::App for Janela {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        match &mut self.sessao {
            Sessao::Entrando(entrada) => {
                if let Some(Resposta::Entrou(nucleo)) = entrada.mostrar(ui) {
                    let ctx = ui.ctx().clone();
                    let parado = animacoes_desligadas();
                    let preferencias = self.preferencias.clone();
                    let mut tela = Tela::nova(
                        ctx,
                        self.tarefas.clone(),
                        nucleo,
                        preferencias,
                        parado,
                        self.alca,
                    );
                    if let Some(chave) = entrada.chave_do_player() {
                        tela.receber_chave(chave);
                    }
                    tela.procurar_atualizacao(false);
                    self.sessao = Sessao::Aberta(Box::new(tela));
                    ui.ctx().request_repaint();
                }
            }
            Sessao::Aberta(tela) => tela.mostrar(ui),
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        // Fechado no meio da Jam, o Spotify segue tocando: ele precisa voltar a aparecer.
        crate::bastidores::mostrar();
        if let Sessao::Aberta(tela) = &self.sessao {
            let nucleo = tela.nucleo.clone();
            // Fechar no meio não deixa a limpeza da fila pela metade.
            let termina = async {
                while nucleo.visao().limpando.is_some() {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            };
            let _ = self
                .tarefas
                .block_on(async { tokio::time::timeout(ESPERA_LIMPEZA, termina).await });
        }
    }
}

type Recado = Box<dyn FnOnce(&mut Tela) + Send>;

struct Aviso {
    texto: String,
    problema: bool,
    desde: f64,
}

/// A cor do topo da página, passando de uma para a outra.
struct CorTopo {
    de: Color32,
    para: Color32,
    desde: f64,
}

struct Tela {
    nucleo: Arc<Nucleo>,
    ctx: Context,
    tarefas: Handle,
    recados: (Sender<Recado>, Receiver<Recado>),
    foto: TextureHandle,
    fundo_curtidas: TextureHandle,
    capas: Capas,
    /// Os que aparecem fora da janela.
    paineis: Paineis,
    /// A janela estava na frente das outras, como os painéis ficaram sabendo.
    em_uso: Option<bool>,
    relogio: Relogio,
    deslizes: Deslizes,
    voos: Vec<Voo>,
    /// Onde cada destino de voo está neste quadro.
    lugares: HashMap<Destino, Rect>,

    visao: Visao,
    versao: Option<u64>,
    visao_em: f64,
    /// Endereços das músicas que você mandou e ainda estão na fila.
    na_fila: HashSet<String>,
    eu: Option<Pessoa>,
    avisos: Vec<Aviso>,

    playlists: Vec<Playlist>,
    playlists_erro: Option<String>,
    playlists_carregando: bool,
    estante: Estante,
    albuns: Guardados,
    artistas: Guardados,
    /// Texto do filtro da biblioteca, com o campo aberto.
    filtro: Option<String>,
    /// A playlist que está sendo criada, com a janelinha dela aberta.
    nova_playlist: Option<NovaPlaylist>,
    /// O campo da lateral acabou de abrir e deve receber o que a pessoa digitar.
    focar_lateral: bool,

    vistas: Vec<Vista>,
    /// As páginas de onde a pessoa voltou.
    adiante: Vec<Vista>,
    contador: u64,
    busca: String,
    buscar_em: Option<f64>,
    cor_topo: CorTopo,

    pendentes: Vec<Pendente>,
    fantasmas: Vec<Fantasma>,
    linhas_antes: HashMap<Id, (Rect, Faixa)>,
    /// Quem está prestes a ser expulso, esperando a confirmação.
    expulsar: Option<(String, f64)>,
    /// Quando pediram para encerrar a Jam, esperando a confirmação.
    encerrar: Option<f64>,
    /// A música da fila que está sendo arrastada: o número e onde ela foi segurada.
    levando: Option<(u64, f32)>,
    /// O que o painel da direita mostra.
    lado: Lado,
    /// Em janela estreita, ele está no lugar das músicas.
    lado_aberto: bool,
    /// Em janela larga, a pessoa fechou o painel.
    lado_escondido: bool,
    amigos: Amigos,
    /// A letra e o resto do painel da música que toca.
    agora: Agora,
    /// A chave do player, enquanto é colada.
    chave: String,
    /// A pessoa dispensou o convite para preparar o player.
    agora_nao: bool,
    /// Acabou de sair do passo a passo: o player é ligado à conta sem outro clique.
    ligar_a_conta: bool,

    /// Onde a pessoa está segurando a bolinha da posição, de 0 a 1.
    arrasto: Option<f32>,
    volume: Option<(u8, f64)>,
    volume_enviado: Option<(u8, f64)>,
    /// Volume de antes de tirar o som.
    volume_antes: u8,
    /// Se a música atual está curtida: endereço e resposta.
    curtida: Option<(String, Option<bool>)>,
    /// Quais músicas das listas estão curtidas; `None` enquanto a resposta não vem.
    salvas: HashMap<String, Option<bool>>,
    coracoes_em: f64,
    aparelhos: Option<Vec<Aparelho>>,

    diario_aberto: bool,
    preferencias: Preferencias,
    /// Matiz, viveza e brilho de onde os pinos do seletor de cor estão.
    matiz: (f32, f32, f32),
    /// A playlist que está sendo arrastada e onde ela foi segurada.
    levando_playlist: Option<(String, f32)>,
    filtros: Filtros,
    giro: Giro,
    coberta: Coberta,
    atualizacao: Atualizacao,
}

impl Tela {
    fn nova(
        ctx: Context,
        tarefas: Handle,
        nucleo: Arc<Nucleo>,
        preferencias: Preferencias,
        parado: bool,
        alca: Option<isize>,
    ) -> Tela {
        let recados: (Sender<Recado>, _) = channel();
        let (na_tela, avisar) = (recados.0.clone(), ctx.clone());
        let na_janela = move |pedido| {
            let _ = na_tela.send(Box::new(move |t| t.dos_paineis(pedido)));
            avisar.request_repaint_of(ViewportId::ROOT);
        };
        let (n, t) = (nucleo.clone(), tarefas.clone());
        let paineis = Paineis::abrir(alca, n, t, &preferencias, parado, na_janela);
        let (avisar, contar) = (ctx.clone(), paineis.avisador());
        nucleo.ao_mudar(move || {
            avisar.request_repaint_of(ViewportId::ROOT);
            contar();
        });
        nucleo.espiar(preferencias.paineis.acompanham());
        let mut tela = Tela {
            capas: Capas::nova(ctx.clone(), tarefas.clone(), nucleo.clone()),
            paineis,
            em_uso: None,
            foto: a_foto(&ctx),
            fundo_curtidas: ctx.load_texture(
                "curtidas",
                tema::fundo_das_curtidas(),
                TextureOptions::LINEAR,
            ),
            recados,
            relogio: Relogio {
                parado,
                ..Default::default()
            },
            deslizes: Deslizes::default(),
            voos: Vec::new(),
            lugares: HashMap::new(),
            visao: Visao::default(),
            versao: None,
            visao_em: 0.0,
            na_fila: HashSet::new(),
            eu: None,
            avisos: Vec::new(),
            playlists: Vec::new(),
            playlists_erro: None,
            playlists_carregando: false,
            estante: Estante::default(),
            albuns: Guardados::default(),
            artistas: Guardados::default(),
            filtro: None,
            nova_playlist: None,
            focar_lateral: false,
            vistas: Vec::new(),
            adiante: Vec::new(),
            contador: 0,
            busca: String::new(),
            buscar_em: None,
            cor_topo: CorTopo {
                de: tema::cores().painel,
                para: tema::cores().painel,
                desde: f64::MIN,
            },
            pendentes: Vec::new(),
            fantasmas: Vec::new(),
            linhas_antes: HashMap::new(),
            expulsar: None,
            encerrar: None,
            levando: None,
            lado: Lado::default(),
            lado_aberto: false,
            lado_escondido: false,
            amigos: Amigos::em(preferencias.ao_lado("amigos.dat")),
            filtros: Filtros::em(preferencias.ao_lado("generos.json")),
            agora: Agora::default(),
            chave: String::new(),
            agora_nao: false,
            ligar_a_conta: false,
            arrasto: None,
            volume: None,
            volume_enviado: None,
            volume_antes: 50,
            curtida: None,
            salvas: HashMap::new(),
            coracoes_em: f64::MIN,
            aparelhos: None,
            diario_aberto: false,
            preferencias,
            matiz: (0.0, 0.0, 0.0),
            levando_playlist: None,
            giro: Giro::default(),
            coberta: Coberta::da(alca),
            atualizacao: Atualizacao::default(),
            nucleo,
            ctx,
            tarefas,
        };
        tela.abrir_inicio();
        tela.carregar_playlists();
        let nucleo = tela.nucleo.clone();
        tela.pedir(async move { nucleo.eu().await }, |t, eu| t.eu = eu.ok());
        tela
    }

    /// Faz algo demorado fora da janela e, quando acabar, conta para ela. Devolve como desistir.
    fn pedir<T: Send + 'static>(
        &self,
        trabalho: impl Future<Output = T> + Send + 'static,
        depois: impl FnOnce(&mut Tela, T) + Send + 'static,
    ) -> AbortHandle {
        let (recados, ctx) = (self.recados.0.clone(), self.ctx.clone());
        let tarefa = self.tarefas.spawn(async move {
            let resultado = trabalho.await;
            // Se a janela já fechou, não há mais a quem contar.
            let _ = recados.send(Box::new(move |t| depois(t, resultado)));
            ctx.request_repaint();
        });
        tarefa.abort_handle()
    }

    /// Um comando simples: se der errado, a pessoa fica sabendo.
    fn comandar<F>(&self, comando: impl FnOnce(Arc<Nucleo>) -> F)
    where
        F: Future<Output = Result<(), Erro>> + Send + 'static,
    {
        self.pedir(comando(self.nucleo.clone()), |t, resposta| {
            if let Err(e) = resposta {
                t.reclamar(e.to_string());
            }
        });
    }

    fn avisar(&mut self, texto: impl Into<String>) {
        self.anunciar(texto.into(), false);
    }

    fn reclamar(&mut self, texto: impl Into<String>) {
        self.anunciar(texto.into(), true);
    }

    fn anunciar(&mut self, texto: String, problema: bool) {
        let mut letras = texto.chars();
        let texto = match letras.next() {
            Some(primeira) => primeira.to_uppercase().chain(letras).collect(),
            None => return,
        };
        self.avisos.retain(|a| a.texto != texto);
        let desde = self.relogio.agora;
        self.avisos.push(Aviso {
            texto,
            problema,
            desde,
        });
    }

    fn mostrar(&mut self, ui: &mut Ui) {
        self.relogio.agora = ui.input(|i| i.time);
        self.relogio.mexendo = false;
        self.coberta.conferir(self.relogio.agora);
        while let Ok(recado) = self.recados.1.try_recv() {
            recado(self);
        }
        self.nucleo.janela_a_vista();
        let em_uso = ui.input(|i| i.viewport().focused);
        if em_uso.is_some() && em_uso != self.em_uso {
            self.em_uso = em_uso;
            self.paineis.em_uso(em_uso == Some(true));
        }
        self.atualizar_visao();
        self.terminar_o_preparo();
        // Com a janelinha aberta, o teclado é todo dela.
        if self.nova_playlist.is_none() {
            self.teclado(ui);
        }

        let tudo = ui.max_rect();
        if self.preferencias.estrelas {
            self.ceu(ui, tudo);
        }
        if self.preferencias.vinil {
            self.girar(ui);
        }
        let (estreita, muito_estreita) = (tudo.width() <= ESTREITA, tudo.width() < MUITO_ESTREITA);
        let dentro = tudo.shrink(tema::VAO);
        let barra = dentro.with_min_y(dentro.bottom() - ALTURA_BARRA);
        let acima = dentro.with_max_y(barra.top() - tema::VAO);
        let mut paineis = Vec::new();
        let lateral = acima.with_max_x(acima.left() + if estreita { 72.0 } else { 250.0 });
        self.lateral(ui, lateral, estreita);
        paineis.push(lateral);
        let mut centro = acima.with_min_x(lateral.right() + tema::VAO);
        if self.diario_aberto {
            let altura = (tudo.height() * 0.32).max(120.0);
            let diario = centro.with_min_y(centro.bottom() - altura);
            centro.max.y = diario.top() - tema::VAO;
            self.diario(ui, diario);
            paineis.push(diario);
        }
        let ao_lado = !muito_estreita && !self.lado_escondido;
        if ao_lado {
            let lado = centro.with_min_x(centro.right() - LARGURA_LADO);
            centro.max.x = lado.left() - tema::VAO;
            self.mostrar_lado(ui, lado);
            paineis.push(lado);
        }
        let no_centro = muito_estreita && self.lado_aberto;
        match no_centro {
            true => self.mostrar_lado(ui, centro),
            false => self.acervo(ui, centro),
        }
        if self.lado != Lado::Fila || !(ao_lado || no_centro) {
            // Sem a fila à vista, a capa voa para o botão dela.
            self.linhas_antes.clear();
        }
        self.descansar_amigos();
        paineis.push(centro);
        for painel in paineis {
            tema::arredondar(ui.painter(), painel, |canto| {
                match self.preferencias.estrelas {
                    true => {
                        let [alto, pe] = tema::cores().ceu;
                        alto.lerp_to_gamma(pe, (canto.y - tudo.top()) / tudo.height())
                    }
                    false => tema::cores().janela,
                }
            });
        }
        self.barra(ui, barra, muito_estreita);
        self.voar(ui.max_rect());
        self.mostrar_avisos(barra);
        self.janela_da_playlist(ui.ctx());

        self.deslizes.arrumar(self.relogio.agora);
        let tocando = self.visao.tocando.as_ref().is_some_and(|t| t.tocando);
        if self.relogio.mexendo && !self.coberta.sim {
            self.ctx.request_repaint();
        } else {
            let espera = if tocando { 250 } else { 1000 };
            self.ctx
                .request_repaint_after(Duration::from_millis(espera));
        }
    }

    fn mostrar_lado(&mut self, ui: &mut Ui, onde: Rect) {
        match self.lado {
            Lado::Fila => self.fila(ui, onde),
            Lado::Amigos => self.painel_amigos(ui, onde),
            Lado::Musica => self.painel_da_musica(ui, onde),
        }
    }

    fn atualizar_visao(&mut self) {
        let versao = self.nucleo.versao();
        // O prazo para desfazer a limpeza passa sozinho: de vez em quando, olha de novo.
        if self.versao == Some(versao) && self.relogio.agora - self.visao_em < 1.0 {
            return;
        }
        (self.versao, self.visao_em) = (Some(versao), self.relogio.agora);
        let leu_antes = self.visao.leu;
        self.visao = self.nucleo.visao();
        if self.visao.leu && !leu_antes {
            // Na primeira vez nada se ajeita: tudo já entra no lugar certo.
            self.deslizes = Deslizes::default();
        }
        self.conferir_pendentes();
        self.na_fila = self.minhas_na_fila();
        self.conferir_curtida();
    }

    fn teclado(&mut self, ui: &Ui) {
        let livre = !ui.ctx().text_edit_focused();
        let sem_foco = ui.memory(|m| m.focused().is_none());
        let (buscar, voltar, adiantar, espaco) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::F)
                    || i.consume_key(Modifiers::COMMAND, Key::K),
                i.consume_key(Modifiers::ALT, Key::ArrowLeft)
                    || i.pointer.button_pressed(PointerButton::Extra1),
                i.consume_key(Modifiers::ALT, Key::ArrowRight)
                    || i.pointer.button_pressed(PointerButton::Extra2),
                livre && sem_foco && i.consume_key(Modifiers::NONE, Key::Space),
            )
        });
        if buscar {
            ui.memory_mut(|m| m.request_focus(acervo::campo_busca()));
        }
        if voltar {
            self.voltar_vista();
        }
        if adiantar {
            self.adiantar_vista();
        }
        if espaco {
            self.tocar_ou_pausar();
        }
    }

    /// Desenha as capas em viagem, por cima de tudo.
    fn voar(&mut self, tudo: Rect) {
        let camada = LayerId::new(Order::Foreground, Id::unique("voos"));
        let p = self.ctx.layer_painter(camada).with_clip_rect(tudo);
        let mut voos = std::mem::take(&mut self.voos);
        voos.retain(|voo| {
            let t = self.relogio.passo(voo.inicio, voo.duracao);
            // A linha da fila só é desenhada no quadro seguinte ao clique; até lá, espera na origem.
            let recente = self.relogio.agora - voo.inicio < 0.1;
            let para = self.lugares.get(&voo.para).copied();
            let Some(para) = para.or(recente.then_some(voo.de)) else {
                return false;
            };
            if t >= 1.0 {
                return false;
            }
            let lugar = voo.lugar(t, para);
            let sombra = egui::Shadow {
                offset: [0, 2],
                blur: 10,
                spread: 0,
                color: Color32::from_black_alpha(150),
            };
            let mut raio = tema::raio_capa(lugar.width());
            if self.preferencias.vinil && voo.para == Destino::Tocando {
                // Chega já redonda, para encaixar no disco.
                raio += (lugar.width() / 2.0 - raio) * movimento::suave(t);
            }
            p.add(sombra.as_shape(lugar, raio));
            self.capas
                .desenhar(&p, lugar, raio, voo.capa.as_deref(), &voo.nome, 1.0);
            true
        });
        // Um recado no meio do desenho pode ter mandado mais uma.
        voos.append(&mut self.voos);
        self.voos = voos;
    }

    /// Quanto falta para a capa que vai a `destino` chegar, se houver uma a caminho.
    fn chegando(&mut self, destino: &Destino) -> Option<f32> {
        let voo = self.voos.iter().find(|v| v.para == *destino)?;
        Some(self.relogio.passo(voo.inicio, voo.duracao))
    }

    fn mostrar_avisos(&mut self, barra: Rect) {
        let agora = self.relogio.agora;
        self.avisos.retain(|a| agora - a.desde < AVISO_DURA);
        let camada = LayerId::new(Order::Middle, Id::unique("avisos"));
        let p = self.ctx.layer_painter(camada);
        // Só o mais novo, e atrás dos menus.
        if let Some(a) = self.avisos.last() {
            let y = barra.top() - 14.0;
            let entra = movimento::suave(self.relogio.passo(a.desde, 0.28));
            let sai = 1.0 - self.relogio.passo(a.desde + AVISO_DURA - 0.4, 0.4);
            let largura = (barra.width() - 80.0).min(560.0);
            let cor = if a.problema {
                tema::SUMIU
            } else {
                tema::cores().texto
            };
            let mut p = p.clone();
            p.multiply_opacity(entra * sai);
            let texto = p.layout(a.texto.clone(), tema::forte(13.5), cor, largura);
            let caixa = Align2::CENTER_BOTTOM.anchor_size(
                pos2(barra.center().x, y + 12.0 * (1.0 - entra)),
                texto.size() + vec2(32.0, 20.0),
            );
            let caixa_fundo = RectShape::filled(caixa, tema::RAIO_CAIXA, tema::cores().botao);
            p.add(caixa_fundo);
            p.galley(caixa.min + vec2(16.0, 10.0), texto, cor);
        }
    }

    /// O que a pessoa pediu num painel flutuante e só a janela faz.
    fn dos_paineis(&mut self, pedido: NaJanela) {
        match pedido {
            NaJanela::Personalizar => self.abrir_atalho(tema::Icone::Paineis),
            NaJanela::EsconderWidget => {
                self.preferencias.paineis.barra.ligado = false;
                self.paineis.escolher(&self.preferencias);
                self.nucleo.espiar(self.preferencias.paineis.acompanham());
                self.guardar_preferencias();
            }
        }
    }

    fn guardar_preferencias(&mut self) {
        if let Err(e) = self.preferencias.salvar() {
            self.reclamar(format!("não deu para guardar a sua escolha: {e}"));
        }
    }

    fn tocar_ou_pausar(&mut self) {
        // Sem nada tocando, continua de onde parou ou começa pela fila.
        let tocar = !self.visao.tocando.as_ref().is_some_and(|t| t.tocando);
        self.comandar(|n| async move { n.tocar_ou_pausar(tocar).await });
    }

    fn minhas_playlists(&self) -> impl Iterator<Item = &Playlist> {
        let eu = self.eu.as_ref().map(|e| e.id.as_str());
        self.playlists
            .iter()
            .filter(move |p| p.colaborativa || Some(p.dono_id.as_str()) == eu)
    }

    fn abrir_artista(&mut self, artista: &crate::spotify::Referencia) {
        self.abrir_cartao(&Cartao {
            tipo: Tipo::Artista,
            id: artista.id.clone(),
            nome: artista.nome.clone(),
            detalhe: String::new(),
            capa: None,
        });
    }

    fn abrir_album(&mut self, faixa: &Faixa) {
        if let (Some(id), Some(nome)) = (&faixa.album_id, &faixa.album) {
            self.abrir_cartao(&Cartao {
                tipo: Tipo::Album,
                id: id.clone(),
                nome: nome.clone(),
                detalhe: faixa.artistas.clone(),
                capa: faixa.capa.clone(),
            });
        }
    }
}

/// O gato, para a janela e para os painéis.
fn a_foto(ctx: &Context) -> TextureHandle {
    let foto = image::load_from_memory(FOTO).expect("a foto vem junto com o app");
    let foto = foto.thumbnail(96, 96).to_rgba8();
    let lados = [foto.width() as usize, foto.height() as usize];
    let foto = egui::ColorImage::from_rgba_unmultiplied(lados, &foto);
    ctx.load_texture("foto", foto, capas::NITIDA)
}

fn alca(cc: &eframe::CreationContext) -> Option<isize> {
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(janela) => Some(janela.hwnd.get()),
        _ => None,
    }
}

/// A opção "Efeitos de animação" do Windows.
fn animacoes_desligadas() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
        };
        let mut ligadas: i32 = 1;
        // SAFETY: esta consulta escreve um BOOL no endereço passado, que vale durante a chamada.
        let respondeu = unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut ligadas).cast(), 0)
        };
        respondeu != 0 && ligadas == 0
    }
    #[cfg(not(windows))]
    false
}

/// Minutos e segundos.
fn minutos(ms: u64) -> String {
    let total = ms / 1000;
    format!("{}:{:02}", total / 60, total % 60)
}

fn quantidade(total: u64) -> String {
    let nome = if total == 1 { "música" } else { "músicas" };
    let numero = total.to_string();
    let mut com_pontos = String::new();
    for (i, c) in numero.chars().enumerate() {
        if i > 0 && (numero.len() - i).is_multiple_of(3) {
            com_pontos.push('.');
        }
        com_pontos.push(c);
    }
    format!("{com_pontos} {nome}")
}

/// Sem acento e em minúsculas, para filtrar.
pub fn simples(texto: &str) -> String {
    let sem_acento = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    };
    texto.to_lowercase().chars().map(sem_acento).collect()
}
