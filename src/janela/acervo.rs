//! O meio da janela: as listas de músicas, os álbuns, os artistas e a busca.
use super::filtros::{Contagem, Escolha, FILEIRA, Receita};
use super::inicio::MARGEM;
use super::lateral::CURTIDAS;
use super::movimento::{Destino, Voo, mola, suave};
use super::tema::{self, BotaoIcone, Icone};
use super::{CorTopo, Tela, minutos, quantidade};
use crate::erro::Erro;
use crate::nucleo::{EM_SEQUENCIA, Pedido};
use crate::spotify::{Cartao, Faixa, Pagina, Playlist, Spotify, Tipo};
use eframe::egui::{
    Align2, Color32, CursorIcon, Frame, Id, Key, OpenUrl, Painter, Popup, Pos2, Rect, Response,
    Role, ScrollArea, Sense, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

const COR_NEUTRA: Color32 = Color32::from_rgb(0x34, 0x34, 0x38);
const TOPO: f32 = 60.0;
const LINHA: f32 = 56.0;
const TITULOS: f32 = 36.0;
const RODAPE: f32 = 56.0;
/// Pausa entre as letras antes de perguntar ao Spotify, em segundos.
const PAUSA_BUSCA: f64 = 0.28;
const GUARDADAS: usize = 30;
/// Quantos corações perguntar de uma vez, e de quanto em quanto tempo, em segundos.
const CORACOES: usize = 40;
const CORACOES_CADA: f64 = 0.7;

pub fn campo_busca() -> Id {
    Id::unique("campo-busca")
}

/// De onde vem uma página de músicas ou de cartões.
#[derive(Debug, Clone, PartialEq)]
pub enum Fonte {
    Curtidas,
    Artistas,
    MaisOuvidas,
    Recentes,
    Albuns,
    Playlist(String),
    Album(Cartao),
    MusicasDoArtista(String),
    DiscosDoArtista(String),
    Busca(String),
    BuscaCartoes(Tipo, String),
}

pub enum Itens {
    Faixas(Vec<Faixa>),
    Cartoes(Vec<Cartao>),
}

impl Itens {
    pub fn quantos(&self) -> usize {
        match self {
            Itens::Faixas(f) => f.len(),
            Itens::Cartoes(c) => c.len(),
        }
    }
}

impl Fonte {
    async fn ler(&self, sp: &Spotify, inicio: u64) -> Result<Pagina<Itens>, Erro> {
        // Uma página com um só `Itens` dentro, para as duas espécies caberem no mesmo tipo.
        fn faixas(p: Pagina) -> Pagina<Itens> {
            Pagina {
                itens: vec![Itens::Faixas(p.itens)],
                proximo: p.proximo,
                total: p.total,
            }
        }
        fn cartoes(p: Pagina<Cartao>) -> Pagina<Itens> {
            Pagina {
                itens: vec![Itens::Cartoes(p.itens)],
                proximo: p.proximo,
                total: p.total,
            }
        }
        match self {
            Fonte::Curtidas => sp.curtidas(inicio).await.map(faixas),
            Fonte::MaisOuvidas => sp.mais_ouvidas(inicio).await.map(faixas),
            Fonte::Recentes => sp.recentes().await.map(faixas),
            Fonte::Albuns => sp.albuns(inicio).await.map(cartoes),
            Fonte::Artistas => sp.artistas_mais_ouvidos(inicio).await.map(cartoes),
            Fonte::Playlist(id) => sp.musicas_da_playlist(id, inicio).await.map(faixas),
            Fonte::Album(album) => sp.musicas_do_album(album, inicio).await.map(faixas),
            Fonte::MusicasDoArtista(nome) => {
                let busca = format!("artist:\"{}\"", nome.replace('"', ""));
                sp.buscar(&busca, inicio).await.map(faixas)
            }
            Fonte::DiscosDoArtista(id) => sp.albuns_do_artista(id, inicio).await.map(cartoes),
            Fonte::Busca(texto) => sp.buscar(texto, inicio).await.map(faixas),
            Fonte::BuscaCartoes(tipo, texto) => {
                sp.buscar_cartoes(*tipo, texto, inicio).await.map(cartoes)
            }
        }
    }
}

pub struct Aba {
    pub nome: &'static str,
    pub fonte: Fonte,
    pub itens: Option<Itens>,
    proximo: Option<u64>,
    total: Option<u64>,
    carregando: bool,
    pub erro: Option<String>,
    pub chegou_em: f64,
}

impl Aba {
    fn nova(nome: &'static str, fonte: Fonte) -> Aba {
        Aba {
            nome,
            fonte,
            itens: None,
            proximo: Some(0),
            total: None,
            carregando: false,
            erro: None,
            chegou_em: f64::MIN,
        }
    }
}

/// Uma página do meio da janela.
pub struct Vista {
    id: u64,
    titulo: String,
    icone: Icone,
    detalhe: String,
    capa: Option<String>,
    /// Playlist ou álbum que o Spotify toca inteiro, por URI.
    contexto: Option<String>,
    busca: Option<String>,
    redonda: bool,
    pub abas: Vec<Aba>,
    pub aba: usize,
    rolagem: f32,
    pub abriu_em: f64,
    /// O que escreveram para filtrar a lista.
    pub filtro: String,
    pub escolha: Escolha,
    /// As que passam nos filtros, na ordem de mostrar.
    pub filtradas: Option<(Receita, Vec<usize>)>,
    pub contagem: Contagem,
}

impl Vista {
    fn nova(titulo: &str, icone: Icone, abas: Vec<Aba>) -> Vista {
        Vista {
            id: 0,
            titulo: titulo.to_string(),
            icone,
            detalhe: String::new(),
            capa: None,
            contexto: None,
            busca: None,
            redonda: false,
            abas,
            aba: 0,
            rolagem: 0.0,
            abriu_em: 0.0,
            filtro: String::new(),
            escolha: Escolha::default(),
            filtradas: None,
            contagem: Contagem::default(),
        }
    }

    pub fn e_atalho(&self, icone: Icone) -> bool {
        self.icone == icone && icone != Icone::Musica && icone != Icone::Busca
    }

    pub fn e_playlist(&self, id: &str) -> bool {
        matches!(&self.abas[0].fonte, Fonte::Playlist(p) if p == id)
    }

    pub fn e_busca(&self) -> bool {
        self.busca.is_some()
    }

    pub fn e_contexto(&self, uri: &str) -> bool {
        self.contexto.as_deref() == Some(uri)
    }

    fn e_inicio(&self) -> bool {
        self.icone == Icone::Casa
    }

    fn e_ajustes(&self) -> bool {
        self.icone == Icone::Paineis
    }

    /// O nome pequeno em cima do título.
    fn especie(&self) -> &'static str {
        match &self.abas[0].fonte {
            Fonte::Curtidas | Fonte::Playlist(_) => "Playlist",
            Fonte::Album(_) => "Álbum",
            Fonte::MusicasDoArtista(_) | Fonte::DiscosDoArtista(_) => "Artista",
            Fonte::MaisOuvidas => "Últimas semanas",
            Fonte::Recentes => "Seu histórico",
            _ => "Biblioteca",
        }
    }

    /// Uma playlist nova só ganha capa quando tem músicas.
    fn sem_foto(&self) -> bool {
        self.capa.is_none() && matches!(self.abas[0].fonte, Fonte::Playlist(_))
    }

    fn cor(&self) -> Color32 {
        match self.icone {
            Icone::Casa | Icone::Paineis => tema::cores()
                .painel
                .lerp_to_gamma(tema::cores().destaque, 0.2),
            Icone::Curtidas => Color32::from_rgb(0x50, 0x38, 0xa0),
            Icone::MaisOuvidas => Color32::from_rgb(0x29, 0x45, 0x54),
            Icone::Recentes => Color32::from_rgb(0x3c, 0x50, 0x40),
            Icone::Discos => Color32::from_rgb(0x55, 0x3a, 0x3e),
            _ if self.sem_foto() => {
                tema::cor_do_nome(&self.titulo).lerp_to_gamma(Color32::BLACK, 0.25)
            }
            _ => COR_NEUTRA,
        }
    }
}

/// O que a pessoa fez numa linha, resolvido depois de desenhar a lista.
pub enum Gesto {
    Fila(Box<Faixa>, Rect),
    /// Tocar a partir de uma música: a aba e o lugar dela.
    Tocar(usize, usize),
}

impl Tela {
    pub(super) fn vista(&self) -> &Vista {
        self.vistas.last().expect("sempre há uma página aberta")
    }

    pub(super) fn vista_mut(&mut self) -> &mut Vista {
        self.vistas.last_mut().expect("sempre há uma página aberta")
    }

    fn abrir(&mut self, mut vista: Vista) {
        self.contador += 1;
        (vista.id, vista.abriu_em) = (self.contador, self.relogio.agora);
        self.busca = vista.busca.clone().unwrap_or_default();
        self.buscar_em = None;
        self.adiante.clear();
        self.vistas.push(vista);
        if self.vistas.len() > GUARDADAS {
            self.vistas.remove(0);
        }
        self.carregar();
    }

    pub(super) fn abrir_inicio(&mut self) {
        self.abrir_atalho(Icone::Casa);
    }

    pub(super) fn abrir_atalho(&mut self, icone: Icone) {
        if self.vistas.last().is_some_and(|v| v.e_atalho(icone)) {
            return;
        }
        if icone == Icone::Casa {
            let prateleiras = vec![
                Aba::nova("Tocadas recentemente", Fonte::Recentes),
                Aba::nova("Suas mais ouvidas", Fonte::MaisOuvidas),
                Aba::nova("Artistas que você mais ouve", Fonte::Artistas),
                Aba::nova("Seus álbuns", Fonte::Albuns),
            ];
            self.lado_aberto = false;
            return self.abrir(Vista::nova("Início", icone, prateleiras));
        }
        if icone == Icone::Paineis {
            self.lado_aberto = false;
            // Não há nada a buscar no Spotify.
            let vazia = Aba {
                proximo: None,
                ..Aba::nova("", Fonte::Recentes)
            };
            return self.abrir(Vista::nova("Painéis flutuantes", icone, vec![vazia]));
        }
        let (titulo, fonte) = match icone {
            Icone::Artistas => ("Seus artistas", Fonte::Artistas),
            Icone::MaisOuvidas => ("Mais ouvidas", Fonte::MaisOuvidas),
            Icone::Recentes => ("Tocadas recentemente", Fonte::Recentes),
            Icone::Discos => ("Seus álbuns", Fonte::Albuns),
            _ => ("Músicas curtidas", Fonte::Curtidas),
        };
        self.lado_aberto = false;
        self.abrir(Vista::nova(titulo, icone, vec![Aba::nova("", fonte)]));
    }

    /// `origem` é a capa clicada, que voa e vira a do cabeçalho.
    pub(super) fn abrir_playlist(&mut self, playlist: &Playlist, origem: Option<Rect>) {
        if self.vista().e_playlist(&playlist.id) {
            return;
        }
        let fonte = Fonte::Playlist(playlist.id.clone());
        let mut aba = Aba::nova("", fonte);
        aba.total = Some(playlist.total);
        let mut vista = Vista::nova(&playlist.nome, Icone::Musica, vec![aba]);
        vista.detalhe.clone_from(&playlist.dono);
        vista.capa.clone_from(&playlist.capa);
        vista.contexto = Some(format!("spotify:playlist:{}", playlist.id));
        self.lado_aberto = false;
        self.abrir(vista);
        self.voar_para_o_cabecalho(origem);
    }

    pub(super) fn abrir_cartao(&mut self, cartao: &Cartao) {
        self.abrir_cartao_de(cartao, None);
    }

    pub(super) fn abrir_cartao_de(&mut self, cartao: &Cartao, origem: Option<Rect>) {
        let id = cartao.id.clone();
        let (contexto, abas) = match cartao.tipo {
            Tipo::Album => (
                format!("spotify:album:{id}"),
                vec![Aba::nova("", Fonte::Album(cartao.clone()))],
            ),
            Tipo::Playlist => (
                format!("spotify:playlist:{id}"),
                vec![Aba::nova("", Fonte::Playlist(id.clone()))],
            ),
            Tipo::Artista => (
                format!("spotify:artist:{id}"),
                vec![
                    Aba::nova("Músicas", Fonte::MusicasDoArtista(cartao.nome.clone())),
                    Aba::nova("Discos", Fonte::DiscosDoArtista(id.clone())),
                ],
            ),
        };
        if self.vista().contexto.as_ref() == Some(&contexto) {
            return;
        }
        let mut vista = Vista::nova(&cartao.nome, Icone::Musica, abas);
        vista.detalhe.clone_from(&cartao.detalhe);
        vista.capa.clone_from(&cartao.capa);
        vista.contexto = Some(contexto.clone());
        vista.redonda = cartao.tipo == Tipo::Artista;
        self.lado_aberto = false;
        self.abrir(vista);
        self.voar_para_o_cabecalho(origem);
        if cartao.tipo == Tipo::Artista && cartao.capa.is_none() {
            let nucleo = self.nucleo.clone();
            let ler = async move { nucleo.spotify.artista(&id).await };
            self.pedir(ler, move |t, resposta| {
                let mut vistas = t.vistas.iter_mut();
                let dela = vistas.find(|v| v.contexto.as_ref() == Some(&contexto));
                if let (Ok(artista), Some(vista)) = (resposta, dela) {
                    vista.capa = artista.capa;
                }
            });
        }
    }

    fn voar_para_o_cabecalho(&mut self, origem: Option<Rect>) {
        let Some(origem) = origem.filter(|_| !self.relogio.parado) else {
            return;
        };
        let (capa, nome) = (self.vista().capa.clone(), self.vista().titulo.clone());
        if capa.is_some() {
            self.voos.retain(|v| v.para != Destino::Cabecalho);
            let agora = self.relogio.agora;
            self.voos
                .push(Voo::novo(capa, nome, origem, Destino::Cabecalho, agora));
        }
    }

    pub(super) fn voltar_vista(&mut self) {
        if self.vistas.len() < 2 {
            return;
        }
        let saiu = self.vistas.pop();
        self.adiante.extend(saiu);
        self.reabrir();
    }

    /// Desfaz o voltar.
    pub(super) fn adiantar_vista(&mut self) {
        if let Some(vista) = self.adiante.pop() {
            self.vistas.push(vista);
            self.reabrir();
        }
    }

    fn reabrir(&mut self) {
        let agora = self.relogio.agora;
        self.vista_mut().abriu_em = agora;
        self.busca = self.vista().busca.clone().unwrap_or_default();
        self.buscar_em = None;
        self.carregar();
    }

    /// Procura no Spotify inteiro; com o campo vazio, volta para a página de antes.
    fn pesquisar(&mut self) {
        self.buscar_em = None;
        let texto = self.busca.trim().to_string();
        let buscando = self.vista().busca.is_some();
        if texto.is_empty() {
            if buscando {
                self.voltar_vista();
            }
            return;
        }
        if self.vista().busca.as_deref().map(str::trim) == Some(texto.as_str()) {
            return;
        }
        let abas = vec![
            Aba::nova("Músicas", Fonte::Busca(texto.clone())),
            Aba::nova(
                "Artistas",
                Fonte::BuscaCartoes(Tipo::Artista, texto.clone()),
            ),
            Aba::nova("Álbuns", Fonte::BuscaCartoes(Tipo::Album, texto.clone())),
            Aba::nova(
                "Playlists",
                Fonte::BuscaCartoes(Tipo::Playlist, texto.clone()),
            ),
        ];
        let titulo = format!("Resultados para “{texto}”");
        let mut vista = Vista::nova(&titulo, Icone::Busca, abas);
        // Letra a letra, a busca nova toma o lugar da anterior, na mesma aba.
        let mut abriu_em = self.relogio.agora;
        if buscando {
            vista.aba = self.vista().aba;
            let antes = self.vistas.pop().expect("a busca anterior");
            abriu_em = antes.abriu_em;
            let aba = &mut vista.abas[vista.aba];
            // Enquanto a resposta não vem, o resultado anterior continua na tela.
            aba.itens = antes.abas.into_iter().nth(vista.aba).and_then(|a| a.itens);
        }
        vista.busca = Some(self.busca.clone());
        let digitado = self.busca.clone();
        self.abrir(vista);
        self.busca = digitado;
        // Escrever mais uma letra não faz a página inteira entrar de novo.
        self.vista_mut().abriu_em = abriu_em;
    }

    /// Busca a próxima página da aba aberta, ou as prateleiras que faltam no início.
    pub(super) fn carregar(&mut self) {
        if !self.vista().e_inicio() {
            return self.carregar_aba(self.vista().aba);
        }
        for qual in 0..self.vista().abas.len() {
            if self.vista().abas[qual].itens.is_none() {
                self.carregar_aba(qual);
            }
        }
    }

    /// Se houver mais e já não estiver a caminho.
    fn carregar_aba(&mut self, qual: usize) {
        let nucleo = self.nucleo.clone();
        let vista = self.vista_mut();
        let id = vista.id;
        let aba = &mut vista.abas[qual];
        let Some(inicio) = aba.proximo.filter(|_| !aba.carregando) else {
            return;
        };
        (aba.carregando, aba.erro) = (true, None);
        let fonte = aba.fonte.clone();
        let ler = async move { fonte.ler(&nucleo.spotify, inicio).await };
        self.pedir(ler, move |t, resposta| {
            let agora = t.relogio.agora;
            // A pessoa pode ter saído da página enquanto a resposta vinha.
            let Some(vista) = t.vistas.iter_mut().find(|v| v.id == id) else {
                return;
            };
            let aba = &mut vista.abas[qual];
            aba.carregando = false;
            match resposta {
                Err(e) => {
                    aba.erro = Some(e.to_string());
                    if inicio == 0 {
                        aba.itens = None;
                    }
                }
                Ok(pagina) => {
                    aba.total = pagina.total.or(aba.total);
                    aba.proximo = pagina.proximo.filter(|p| *p > inicio);
                    let novos = pagina.itens.into_iter().next();
                    if let Some(Itens::Faixas(novas)) = &novos {
                        t.nucleo.lembrar(novas);
                    }
                    match (&mut aba.itens, novos) {
                        (Some(Itens::Faixas(todas)), Some(Itens::Faixas(novas))) if inicio > 0 => {
                            todas.extend(novas);
                        }
                        (Some(Itens::Cartoes(todos)), Some(Itens::Cartoes(novos)))
                            if inicio > 0 =>
                        {
                            todos.extend(novos);
                        }
                        (itens, novos) => {
                            // Trocando de busca letra a letra, nada entra de novo.
                            if itens.is_none() {
                                aba.chegou_em = agora;
                            }
                            *itens = novos;
                        }
                    }
                }
            }
        });
    }

    /// Curtiu ou descurtiu: a lista de curtidas aberta precisa acompanhar.
    pub(super) fn curtida_mudou(&mut self, uri: &str, curtida: bool) {
        self.salvas.insert(uri.to_owned(), Some(curtida));
        for vista in self.vistas.iter_mut().chain(&mut self.adiante) {
            let aba = &mut vista.abas[0];
            if aba.fonte != Fonte::Curtidas {
                continue;
            }
            if curtida {
                // A nova entra em primeiro lugar; recarrega na próxima vez que aparecer.
                *aba = Aba::nova("", Fonte::Curtidas);
            } else if let Some(Itens::Faixas(faixas)) = &mut aba.itens {
                let antes = faixas.len();
                faixas.retain(|f| f.uri != uri);
                let sairam = (antes - faixas.len()) as u64;
                aba.total = aba.total.map(|t| t.saturating_sub(sairam));
                aba.proximo = aba.proximo.map(|p| p.saturating_sub(sairam));
            }
        }
        if self.vista().abas[self.vista().aba].itens.is_none() {
            self.carregar();
        }
    }

    pub(super) fn acervo(&mut self, ui: &mut Ui, painel: Rect) {
        self.colorir_topo();
        if self.buscar_em.is_some_and(|em| self.relogio.agora >= em) {
            self.pesquisar();
        } else if self.buscar_em.is_some() {
            self.relogio.mexendo = true;
        }
        let p = ui.painter_at(painel);
        p.rect_filled(painel, 0.0, tema::cores().vidro);

        let t = suave(self.relogio.passo(self.cor_topo.desde, 0.5));
        let cor = self.cor_topo.de.lerp_to_gamma(self.cor_topo.para, t);
        let lista = painel.with_min_y(painel.top() + TOPO);
        let altura = self.altura_cabecalho(ui, painel.width());
        let subiu = self.vista().rolagem;
        let fundo = Rect::from_min_size(
            painel.min - vec2(0.0, subiu),
            vec2(painel.width(), TOPO + altura),
        );
        // Com estrelas, a cor deixa passar um pouco do céu.
        let cor = match self.preferencias.estrelas {
            true => cor.gamma_multiply(0.75),
            false => cor,
        };
        tema::degrade(&p, fundo, cor, Color32::TRANSPARENT);

        let (id, rolagem) = (self.vista().id, self.vista().rolagem);
        let recem_aberta = self.vista().abriu_em == self.relogio.agora;
        let mut gesto = None;
        let escopo = UiBuilder::new().max_rect(lista).id_salt(("acervo", id));
        let saida = ui
            .scope_builder(escopo, |ui| {
                let mut area = ScrollArea::vertical().auto_shrink(false);
                if recem_aberta {
                    area = area.vertical_scroll_offset(rolagem);
                }
                area.show_viewport(ui, |ui, visivel| {
                    gesto = self.pagina(ui, visivel, altura, lista);
                })
            })
            .inner;
        // A página pode ter mudado com um clique; a rolagem é da que estava desenhada.
        if let Some(vista) = self.vistas.iter_mut().find(|v| v.id == id) {
            vista.rolagem = saida.state.clamped_offset().y;
        }
        self.barra_busca(ui, painel.with_max_y(lista.top()));
        match gesto {
            Some(Gesto::Fila(faixa, capa)) => self.mandar(*faixa, capa),
            Some(Gesto::Tocar(aba, i)) => self.tocar_daqui(aba, i),
            None => {}
        }
    }

    /// O topo pega a cor da capa assim que ela chega.
    fn colorir_topo(&mut self) {
        let vista = self.vista();
        let da_capa = vista.capa.as_deref().and_then(|url| self.capas.cor(url));
        let cor = da_capa.unwrap_or(vista.cor());
        if cor == self.cor_topo.para {
            return;
        }
        let t = suave(self.relogio.passo(self.cor_topo.desde, 0.5));
        self.cor_topo = CorTopo {
            de: self.cor_topo.de.lerp_to_gamma(self.cor_topo.para, t),
            para: cor,
            desde: self.relogio.agora,
        };
    }

    fn barra_busca(&mut self, ui: &mut Ui, onde: Rect) {
        let y = onde.center().y + 2.0;
        let mut x = onde.left() + MARGEM;
        let (ha_antes, ha_depois) = (self.vistas.len() > 1, !self.adiante.is_empty());
        let mut seta = |icone, rotulo, ligado| {
            let espaco = Rect::from_center_size(pos2(x + 16.0, y), Vec2::splat(32.0));
            x += 40.0;
            let mut botao = BotaoIcone::novo(icone, rotulo);
            (botao.fundo, botao.cor) = (Some(Color32::from_black_alpha(120)), tema::cores().texto);
            botao.ligado = ligado;
            botao.mostrar(ui, espaco, Id::unique(rotulo)).clicked()
        };
        let voltar = seta(Icone::Seta, "Voltar para a página anterior", ha_antes);
        let adiantar = seta(Icone::Adiante, "Ir para a página seguinte", ha_depois);
        x += 8.0;
        if voltar {
            self.voltar_vista();
        } else if adiantar {
            self.adiantar_vista();
        }

        let mut direita = onde.right() - 16.0;
        if let Some(eu) = &self.eu {
            let centro = pos2(direita - 16.0, y);
            direita -= 40.0;
            let p = ui.painter();
            p.circle_filled(centro, 19.0, Color32::from_black_alpha(120));
            let foto = Rect::from_center_size(centro, Vec2::splat(30.0));
            self.capas
                .desenhar(p, foto, 15.0, eu.foto.as_deref(), &eu.nome, 1.0);
            ui.interact(foto, Id::unique("perfil"), Sense::hover())
                .on_hover_text(&eu.nome);
        }
        let log = Rect::from_center_size(pos2(direita - 16.0, y), Vec2::splat(32.0));
        direita -= 40.0;
        let mut botao = BotaoIcone::novo(Icone::Log, "Log ao vivo");
        if self.diario_aberto {
            botao.cor = tema::cores().destaque;
        }
        if botao.mostrar(ui, log, Id::unique("abrir-log")).clicked() {
            self.diario_aberto = !self.diario_aberto;
        }
        let cores = Rect::from_center_size(pos2(direita - 16.0, y), Vec2::splat(32.0));
        direita -= 40.0;
        self.botao_tema(ui, cores);
        let flutuantes = Rect::from_center_size(pos2(direita - 16.0, y), Vec2::splat(32.0));
        direita -= 40.0;
        let mut botao = BotaoIcone::novo(Icone::Paineis, "Painéis flutuantes");
        if self.vista().e_ajustes() {
            botao.cor = tema::cores().destaque;
        }
        let id = Id::unique("abrir-paineis");
        if botao.mostrar(ui, flutuantes, id).clicked() {
            self.abrir_atalho(Icone::Paineis);
        }
        let atualizar = Rect::from_center_size(pos2(direita - 16.0, y), Vec2::splat(32.0));
        direita -= 40.0;
        self.botao_atualizar(ui, atualizar);

        let largura = (direita - x - 8.0).min(440.0);
        let campo = Rect::from_min_size(pos2(x, y - 18.0), vec2(largura, 36.0));
        // Clicar em qualquer ponto do campo já deixa escrever.
        let clique = ui.interact(campo, Id::unique("em-volta-da-busca"), Sense::click());
        let ativo = ui.memory(|m| m.has_focus(campo_busca()));
        let p = ui.painter();
        p.rect_filled(campo, 18.0, tema::cores().campo);
        if ativo {
            let contorno = (2.0, tema::cores().texto);
            let dentro = eframe::egui::StrokeKind::Inside;
            p.rect_stroke(campo, 18.0, contorno, dentro);
        }
        let lupa = Rect::from_center_size(campo.left_center() + vec2(20.0, 0.0), Vec2::splat(18.0));
        tema::icone(p, lupa, Icone::Busca, tema::cores().secundario);
        let com_texto = !self.busca.is_empty();
        let direita = if com_texto { 38.0 } else { 14.0 };
        let dentro =
            Rect::from_min_max(campo.min + vec2(38.0, 9.0), campo.max - vec2(direita, 7.0));
        let r = ui
            .scope_builder(UiBuilder::new().max_rect(dentro), |ui| {
                TextEdit::singleline(&mut self.busca)
                    .id(campo_busca())
                    .hint_text("O que você quer ouvir?")
                    .frame(Frame::NONE)
                    .desired_width(dentro.width())
                    .show(ui)
                    .response
            })
            .inner;
        if clique.clicked() {
            r.request_focus();
        }
        if r.changed() {
            let pausa = match self.busca.trim().is_empty() {
                true => 0.0,
                false => PAUSA_BUSCA,
            };
            self.buscar_em = Some(self.relogio.agora + pausa);
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.pesquisar();
        }
        if com_texto {
            let centro = campo.right_center() - vec2(20.0, 0.0);
            let espaco = Rect::from_center_size(centro, Vec2::splat(28.0));
            let mut limpar = BotaoIcone::novo(Icone::Fechar, "Limpar a busca");
            limpar.lado = 16.0;
            if limpar
                .mostrar(ui, espaco, Id::unique("limpar-busca"))
                .clicked()
            {
                self.busca.clear();
                self.pesquisar();
                r.request_focus();
            }
        }
    }

    /// Em janela baixa ela encolhe, para a primeira música continuar à vista.
    fn lado_da_capa(&self, largura: f32) -> f32 {
        let sobra = self.ctx.content_rect().height() - 440.0;
        (largura * 0.27).min(sobra).clamp(92.0, 212.0)
    }

    fn altura_cabecalho(&self, _: &Ui, largura: f32) -> f32 {
        let abas = if self.vista().abas.len() > 1 {
            46.0
        } else {
            0.0
        };
        if self.vista().e_inicio() || self.vista().e_ajustes() {
            return 200.0;
        }
        if self.vista().busca.is_some() {
            return 48.0 + abas;
        }
        let tocar = if self.da_para_tocar() { 88.0 } else { 0.0 };
        let fichas = if self.tem_fichas() { FILEIRA } else { 0.0 };
        14.0 + self.lado_da_capa(largura) + 24.0 + tocar + fichas + abas
    }

    /// Se a página é uma lista que dá para tocar inteira.
    fn da_para_tocar(&self) -> bool {
        let vista = self.vista();
        let discos = matches!(vista.abas[vista.aba].itens, Some(Itens::Cartoes(_)))
            || matches!(vista.abas[vista.aba].fonte, Fonte::Albuns);
        let discos = discos || matches!(vista.abas[vista.aba].fonte, Fonte::Artistas);
        vista.busca.is_none() && (vista.contexto.is_some() || !discos)
    }

    /// Tudo que rola: cabeçalho, abas e a lista.
    fn pagina(&mut self, ui: &mut Ui, visivel: Rect, altura: f32, tela: Rect) -> Option<Gesto> {
        let origem = ui.max_rect().min;
        let largura = ui.max_rect().width();
        if self.vista().e_inicio() {
            let (fim, gesto) = self.mural(ui, origem, largura);
            ui.set_min_size(vec2(largura, fim - origem.y));
            return gesto;
        }
        if self.vista().e_ajustes() {
            let fim = self.ajustes(ui, origem, largura);
            ui.set_min_size(vec2(largura, fim - origem.y));
            return None;
        }
        let topo = Rect::from_min_size(origem, vec2(largura, altura));
        self.cabecalho(ui, topo);
        self.filtrar();

        let vista = self.vista();
        let aba = &vista.abas[vista.aba];
        let quantos = match &vista.filtradas {
            Some((_, quais)) => quais.len(),
            None => aba.itens.as_ref().map_or(0, Itens::quantos),
        };
        let ha_mais = aba.proximo.is_some();
        let inicio = origem.y + altura;
        let mut gesto = None;
        let fim = match &aba.itens {
            Some(Itens::Faixas(f)) if !f.is_empty() && quantos > 0 => {
                gesto = self.lista_faixas(ui, inicio, visivel, tela);
                inicio + TITULOS + quantos as f32 * LINHA
            }
            Some(Itens::Cartoes(c)) if !c.is_empty() => {
                let onde = Rect::from_min_size(pos2(origem.x, inicio), vec2(largura, 0.0));
                self.grade(ui, onde)
            }
            _ => inicio,
        };
        self.rodape(ui, pos2(origem.x + MARGEM, fim + 12.0), quantos);
        ui.set_min_size(vec2(largura, fim - origem.y + RODAPE));

        // Perto do fim, a próxima página já vem.
        let falhou = self.vista().abas[self.vista().aba].erro.is_some();
        let embaixo = origem.y + visivel.bottom() + 12.0 * LINHA;
        if ha_mais && !falhou && embaixo > fim {
            self.carregar();
        }
        gesto
    }

    fn cabecalho(&mut self, ui: &mut Ui, onde: Rect) {
        let entrou = self.vista().abriu_em;
        let p = ui.painter().clone();
        let dentro = onde.shrink2(vec2(MARGEM, 0.0));
        let titulo = self.vista().titulo.clone();
        let mut y;
        if self.vista().busca.is_some() {
            let canto = dentro.min + vec2(0.0, 24.0);
            let (fonte, cor) = (tema::titulo(22.0), tema::cores().texto);
            let ancora = Align2::LEFT_CENTER;
            tema::escrever(&p, canto, ancora, &titulo, fonte, cor, dentro.width());
            y = onde.top() + 48.0;
        } else {
            let lado = self.lado_da_capa(onde.width());
            let capa = Rect::from_min_size(dentro.min + vec2(0.0, 14.0), Vec2::splat(lado));
            self.capa_cabecalho(&p, capa);
            let surge = suave(self.relogio.passo(entrou + 0.04, 0.32));
            let mut p = p.clone();
            p.multiply_opacity(surge);
            let desce = 8.0 * (1.0 - surge);
            let texto = capa.right_top() + vec2(24.0, 0.0);
            let largura = dentro.right() - texto.x;
            // O maior tamanho em que o nome cabe em duas linhas, com o resto em volta.
            let bloco = [72.0, 58.0, 46.0, 36.0, 28.0, 21.0]
                .into_iter()
                .find_map(|tamanho| {
                    let fonte = tema::titulo(tamanho);
                    let bloco = p.layout(titulo.clone(), fonte, tema::cores().texto, largura);
                    let linhas = if tamanho > 50.0 { 1 } else { 2 };
                    let cabe = bloco.rows.len() <= linhas && bloco.size().y < lado - 62.0;
                    (cabe || tamanho == 21.0).then_some(bloco)
                });
            let bloco = bloco.expect("o menor tamanho sempre serve");
            let altura = bloco.size().y;
            let embaixo = capa.bottom() - 14.0 + desce;
            let canto = pos2(texto.x - 1.0, embaixo - 16.0 - altura);
            p.with_clip_rect(p.clip_rect().intersect(onde.with_min_x(texto.x - 4.0)))
                .galley(canto, bloco, tema::cores().texto);
            let (fonte, ancora) = (tema::medio(13.0), Align2::LEFT_CENTER);
            let especie = pos2(texto.x, canto.y - 10.0);
            let nome = self.vista().especie();
            tema::escrever(
                &p,
                especie,
                ancora,
                nome,
                fonte,
                tema::cores().texto,
                largura,
            );
            self.detalhe_cabecalho(&p, pos2(texto.x, embaixo), largura);

            y = capa.bottom() + 24.0;
            if self.da_para_tocar() {
                let linha = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), 56.0));
                self.acoes_cabecalho(ui, linha);
                y += 88.0;
            }
            if self.tem_fichas() {
                let canto = pos2(dentro.left(), y - 8.0);
                let linha = Rect::from_min_size(canto, vec2(dentro.width(), tema::ALTURA_FICHA));
                self.fichas(ui, linha);
                y += FILEIRA;
            }
        }
        if self.vista().abas.len() > 1 {
            self.abas(ui, pos2(dentro.left(), y - 4.0));
        }
    }

    /// De quem é, quantas músicas e, com a lista toda lida, quanto dura.
    fn detalhe_cabecalho(&mut self, p: &Painter, onde: Pos2, largura: f32) {
        let vista = self.vista();
        let aba = &vista.abas[0];
        let total = aba.total.filter(|_| !vista.redonda);
        let mut partes = Vec::new();
        if let Some(total) = total {
            let mut texto = match aba.fonte {
                Fonte::Albuns if total == 1 => "1 álbum".to_string(),
                Fonte::Albuns => format!("{total} álbuns"),
                Fonte::Artistas => format!("{total} artistas"),
                _ => quantidade(total),
            };
            if let (Some(Itens::Faixas(f)), None) = (&aba.itens, aba.proximo) {
                let soma: u64 = f.iter().map(|f| f.duracao_ms).sum();
                texto = format!("{texto}, {}", duracao_longa(soma));
            }
            partes.push(texto);
        }
        let minha = vista.icone == Icone::Curtidas;
        let eu = self.eu.as_ref();
        let dono = match eu.filter(|_| minha) {
            Some(eu) => eu.nome.clone(),
            None => vista.detalhe.clone(),
        };
        let mut x = onde.x;
        let ancora = Align2::LEFT_CENTER;
        // A foto só existe para quem está conectado.
        if let Some(eu) = eu.filter(|eu| eu.nome == dono) {
            let foto = Rect::from_center_size(pos2(x + 11.0, onde.y), Vec2::splat(22.0));
            self.capas
                .desenhar(p, foto, 11.0, eu.foto.as_deref(), &eu.nome, 1.0);
            x += 29.0;
        }
        if !dono.is_empty() {
            let (fonte, sobra) = (tema::forte(13.5), onde.x + largura - x);
            let r = tema::escrever(
                p,
                pos2(x, onde.y),
                ancora,
                &dono,
                fonte,
                tema::cores().texto,
                sobra,
            );
            x = r.right() + 5.0;
            if !partes.is_empty() {
                partes[0].insert_str(0, "• ");
            }
        }
        let (fonte, sobra) = (tema::normal(13.5), onde.x + largura - x);
        let cor = tema::cores().texto.gamma_multiply(0.8);
        let texto = partes.join("");
        tema::escrever(p, pos2(x, onde.y), ancora, &texto, fonte, cor, sobra);
    }

    /// Tocar, aleatório, mais opções e o filtro da lista.
    fn acoes_cabecalho(&mut self, ui: &mut Ui, linha: Rect) {
        let centro = |x: f32| pos2(linha.left() + x, linha.center().y);
        let vista = self.vista();
        let daqui = match (&vista.filtradas, &vista.contexto) {
            (None, Some(_)) => self.toca_de(&vista.titulo),
            (None, None) => self.toca_de(&vista.titulo) || self.toca_da_lista_solta(),
            (Some(_), _) => self.toca_da_lista_solta(),
        };
        let tocando = daqui && self.visao.tocando.as_ref().is_some_and(|t| t.tocando);
        let (icone, rotulo) = match (tocando, daqui) {
            (true, _) => (Icone::Pausar, "Pausar a lista"),
            (_, true) => (Icone::Tocar, "Continuar a lista"),
            _ => (Icone::Tocar, "Tocar tudo"),
        };
        let mut tocar = BotaoIcone::novo(icone, rotulo);
        (tocar.fundo, tocar.cor) = (Some(tema::cores().destaque), tema::ESCURO);
        tocar.lado = 28.0;
        let espaco = Rect::from_center_size(centro(28.0), Vec2::splat(56.0));
        if tocar
            .mostrar(ui, espaco, Id::unique("tocar-tudo"))
            .clicked()
        {
            match daqui {
                true => self.tocar_ou_pausar(),
                false => self.tocar_tudo(false),
            }
        }
        let mut misturar = BotaoIcone::novo(Icone::Aleatorio, "Tocar misturado");
        misturar.lado = 27.0;
        let espaco = Rect::from_center_size(centro(92.0), Vec2::splat(40.0));
        if misturar
            .mostrar(ui, espaco, Id::unique("misturar"))
            .clicked()
        {
            self.tocar_tudo(true);
        }
        if let Some(endereco) = self.vista().contexto.as_deref().and_then(endereco) {
            let mut pontos = BotaoIcone::novo(Icone::Pontos, "Opções da lista");
            pontos.lado = 24.0;
            let espaco = Rect::from_center_size(centro(142.0), Vec2::splat(40.0));
            let botao = pontos.mostrar(ui, espaco, Id::unique("opcoes-da-lista"));
            Popup::menu(&botao).show(|ui| {
                tema::menu(ui, 190.0);
                if ui.button("Copiar link").clicked() {
                    ui.ctx().copy_text(endereco.clone());
                    self.avisar("Link copiado");
                }
                if ui.button("Abrir no Spotify").clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(endereco.clone()));
                }
            });
        }
        let vista = self.vista();
        if matches!(vista.abas[vista.aba].itens, Some(Itens::Faixas(_))) {
            self.campo_filtro(ui, linha);
        }
    }

    fn campo_filtro(&mut self, ui: &mut Ui, linha: Rect) {
        let largura = (linha.width() - 190.0).min(220.0);
        let campo = Rect::from_center_size(
            pos2(linha.right() - largura / 2.0, linha.center().y),
            vec2(largura, 34.0),
        );
        let id = Id::unique(("filtro-da-lista", self.vista().id));
        let clique = ui.interact(campo, id.with("em volta"), Sense::click());
        let p = ui.painter();
        p.rect_filled(campo, 17.0, tema::cores().campo);
        if ui.memory(|m| m.has_focus(id)) {
            let dentro = eframe::egui::StrokeKind::Inside;
            p.rect_stroke(campo, 17.0, (1.5, tema::cores().texto), dentro);
        }
        let lupa = Rect::from_center_size(campo.left_center() + vec2(18.0, 0.0), Vec2::splat(16.0));
        tema::icone(p, lupa, Icone::Busca, tema::cores().secundario);
        let dentro = Rect::from_min_max(campo.min + vec2(34.0, 8.0), campo.max - vec2(12.0, 6.0));
        let filtro = &mut self.vista_mut().filtro;
        let r = ui
            .scope_builder(UiBuilder::new().max_rect(dentro), |ui| {
                TextEdit::singleline(filtro)
                    .id(id)
                    .hint_text("Filtrar")
                    .frame(Frame::NONE)
                    .desired_width(dentro.width())
                    .show(ui)
                    .response
            })
            .inner;
        if clique.clicked() {
            r.request_focus();
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            filtro.clear();
        }
    }

    fn capa_cabecalho(&mut self, p: &Painter, capa: Rect) {
        self.lugares.insert(Destino::Cabecalho, capa);
        let entrou = self.vista().abriu_em;
        if self.chegando(&Destino::Cabecalho).is_some_and(|t| t < 1.0) {
            return;
        }
        let vista = self.vista();
        let raio = if vista.redonda {
            capa.width() / 2.0
        } else {
            tema::raio_capa(capa.width())
        };
        let voou = vista.capa.is_some() && self.relogio.agora - entrou < 0.7;
        let (url, nome, icone, cor) = (
            vista.capa.clone(),
            vista.titulo.clone(),
            vista.icone,
            vista.cor(),
        );
        let t = match voou {
            true => 1.0,
            false => self.relogio.passo(entrou, 0.42),
        };
        let capa = Rect::from_center_size(capa.center(), capa.size() * (0.88 + 0.12 * mola(t)));
        let mut p = p.clone();
        p.multiply_opacity(suave(t));
        let sombra = eframe::egui::Shadow {
            offset: [0, 6],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(130),
        };
        p.add(sombra.as_shape(capa, raio));
        if url.is_some() {
            self.capas
                .desenhar(&p, capa, raio, url.as_deref(), &nome, 1.0);
        } else if icone == Icone::Curtidas {
            self.capa_curtidas(&p, capa, raio);
        } else if self.vista().sem_foto() {
            tema::capa_sem_foto(&p, capa, raio, tema::cor_do_nome(&nome));
        } else {
            p.rect_filled(capa, raio, cor.lerp_to_gamma(Color32::WHITE, 0.08));
            let desenho = Rect::from_center_size(capa.center(), capa.size() * 0.46);
            tema::icone(&p, desenho, icone, tema::cores().texto);
        }
    }

    fn abas(&mut self, ui: &Ui, canto: eframe::egui::Pos2) {
        let mut x = canto.x;
        let nomes: Vec<&str> = self.vista().abas.iter().map(|a| a.nome).collect();
        for (i, nome) in nomes.into_iter().enumerate() {
            let escolhida = self.vista().aba == i;
            let id = Id::unique(("aba", i));
            let r = tema::ficha(ui, pos2(x, canto.y), id, nome, escolhida);
            x = r.rect.right() + 8.0;
            if r.clicked() && !escolhida {
                self.vista_mut().aba = i;
                self.carregar();
            }
        }
    }

    fn rodape(&mut self, ui: &mut Ui, onde: eframe::egui::Pos2, quantos: usize) {
        let vista = self.vista();
        let aba = &vista.abas[vista.aba];
        let erro = aba.erro.clone();
        let recado = match (&erro, aba.carregando, quantos, &vista.busca) {
            (Some(erro), ..) => erro.clone(),
            (_, true, ..) => "Carregando…".into(),
            _ if quantos == 0 && vista.filtradas.is_some() => self.nada_passou(),
            (_, _, 0, Some(busca)) => format!("O Spotify não achou nada para “{}”.", busca.trim()),
            (_, _, 0, _) if aba.proximo.is_none() => "Nada por aqui ainda.".into(),
            _ => return,
        };
        let largura = ui.max_rect().width() - 2.0 * MARGEM;
        let cor = if erro.is_some() {
            tema::SUMIU
        } else {
            tema::cores().secundario
        };
        let texto = tema::paragrafo(
            ui.painter(),
            onde,
            &recado,
            tema::normal(13.0),
            cor,
            largura,
            3,
        );
        if erro.is_some() {
            let botao = texto.left_bottom() + vec2(0.0, 10.0);
            let id = Id::unique("repetir-acervo");
            let topo = Align2::LEFT_TOP;
            if tema::botao(ui, botao, topo, id, "Tentar de novo", false).clicked() {
                self.carregar();
            }
            ui.allocate_rect(Rect::from_min_size(botao, vec2(10.0, 44.0)), Sense::hover());
        }
    }

    fn lista_faixas(
        &mut self,
        ui: &mut Ui,
        inicio: f32,
        visivel: Rect,
        tela: Rect,
    ) -> Option<Gesto> {
        let origem = ui.max_rect().min;
        let largura = ui.max_rect().width();
        let primeira = inicio + TITULOS;
        let desde = ((origem.y + visivel.top() - primeira) / LINHA).max(0.0) as usize;
        let ate = ((origem.y + visivel.bottom() - primeira) / LINHA)
            .ceil()
            .max(0.0) as usize;
        let vista = self.vista();
        let aba = &vista.abas[vista.aba];
        let Some(Itens::Faixas(faixas)) = &aba.itens else {
            return None;
        };
        let com_data = faixas.iter().any(|f| f.adicionada.is_some());
        let colunas = Colunas::em(origem.x + 16.0, largura - 32.0, com_data);
        let quais = vista.filtradas.as_ref().map(|(_, quais)| quais);
        let quantos = quais.map_or(faixas.len(), Vec::len);
        // A linha na tela, o lugar na lista inteira e a música.
        let visiveis: Vec<(usize, usize, Faixa)> = (desde..ate.min(quantos))
            .map(|linha| (linha, quais.map_or(linha, |q| q[linha])))
            .filter_map(|(linha, i)| Some((linha, i, faixas.get(i)?.clone())))
            .collect();
        // Em outra ordem, o número é o da linha: o da playlist sairia embaralhado.
        let outra_ordem = vista.escolha.ordem.is_some();
        let das_curtidas = aba.fonte == Fonte::Curtidas;
        let entrou = aba.chegou_em.max(vista.abriu_em);
        // Numa busca nova, a resposta de antes fica apagada até a certa chegar.
        let velhas = aba.carregando && aba.proximo == Some(0);
        let mut gesto = None;
        if !das_curtidas {
            self.perguntar_coracoes(visiveis.iter().map(|(.., f)| &f.uri));
        }
        // Os títulos param no alto, e a lista some ao chegar neles.
        let topo = inicio.max(tela.top());
        let inteira = ui.clip_rect();
        ui.set_clip_rect(inteira.with_min_y(inteira.top().max(topo + TITULOS)));
        for (n, i, faixa) in visiveis {
            let atraso = (n - desde).min(14) as f64 * 0.026;
            let surge = suave(self.relogio.passo(entrou + atraso, 0.32));
            let topo = primeira + n as f32 * LINHA + 8.0 * (1.0 - surge);
            let linha = Rect::from_min_size(
                pos2(colunas.esquerda, topo),
                vec2(colunas.direita - colunas.esquerda, LINHA),
            );
            let opacidade = surge * if velhas { 0.45 } else { 1.0 };
            let lugar = (i, if outra_ordem { n } else { i } + 1);
            if let Some(g) = self.linha_faixa(ui, linha, &colunas, lugar, &faixa, opacidade) {
                gesto = Some(g);
            }
        }
        ui.set_clip_rect(inteira);
        let faixa = Rect::from_min_size(pos2(origem.x, topo), vec2(largura, TITULOS));
        ui.interact(faixa, Id::unique("titulos"), Sense::click());
        let p = ui.painter();
        p.hline(
            colunas.esquerda + 8.0..=colunas.direita - 8.0,
            faixa.bottom() - 0.5,
            (1.0, tema::cores().traco),
        );
        let y = faixa.center().y;
        let cor = tema::cores().secundario;
        let escrever = |x: f32, ancora: Align2, texto: &str| {
            let fonte = tema::normal(11.5);
            tema::escrever(p, pos2(x, y), ancora, texto, fonte, cor, 200.0);
        };
        escrever(colunas.numero, Align2::CENTER_CENTER, "#");
        escrever(colunas.titulo, Align2::LEFT_CENTER, "TÍTULO");
        if let Some(album) = colunas.album {
            escrever(album, Align2::LEFT_CENTER, "ÁLBUM");
        }
        if let Some(data) = colunas.data {
            escrever(data, Align2::LEFT_CENTER, "ADICIONADA");
        }
        let relogio = pos2(colunas.duracao - 9.0, y);
        let relogio = Rect::from_center_size(relogio, Vec2::splat(15.0));
        tema::icone(p, relogio, Icone::Recentes, cor);
        gesto
    }

    /// Descobre quais das músicas à vista estão curtidas, sem encher o Spotify de perguntas.
    fn perguntar_coracoes<'a>(&mut self, uris: impl Iterator<Item = &'a String>) {
        let faltam: Vec<String> = uris
            .filter(|u| !self.salvas.contains_key(*u))
            .take(CORACOES)
            .cloned()
            .collect();
        if faltam.is_empty() {
            return;
        }
        if self.relogio.agora - self.coracoes_em < CORACOES_CADA {
            let depois = std::time::Duration::from_secs_f64(CORACOES_CADA);
            return self.ctx.request_repaint_after(depois);
        }
        self.coracoes_em = self.relogio.agora;
        for uri in &faltam {
            self.salvas.insert(uri.clone(), None);
        }
        let nucleo = self.nucleo.clone();
        let ler = async move {
            let resposta = nucleo.spotify.salvos(&faltam).await;
            (faltam, resposta)
        };
        self.pedir(ler, |t, (uris, resposta)| {
            // Sem resposta, a linha só fica sem o coração.
            for (uri, salva) in uris.into_iter().zip(resposta.unwrap_or_default()) {
                let guardada = t.salvas.entry(uri).or_default();
                guardada.get_or_insert(salva);
            }
        });
    }

    fn linha_faixa(
        &mut self,
        ui: &mut Ui,
        linha: Rect,
        colunas: &Colunas,
        (i, numero_dela): (usize, usize),
        faixa: &Faixa,
        opacidade: f32,
    ) -> Option<Gesto> {
        let id = Id::unique(("faixa", self.vista().id, self.vista().aba, i));
        let r = ui.interact(linha, id, Sense::click());
        let na_fila = self.na_fila.contains(&faixa.uri);
        r.widget_info(|| {
            let sobra = if na_fila { " · Na fila" } else { "" };
            let rotulo = format!(
                "Mandar para a fila: {} · {}{sobra}",
                faixa.nome, faixa.artistas
            );
            WidgetInfo::labeled(Role::Button, true, rotulo)
        });
        // O mouse em cima de um botão da linha ainda está em cima da linha.
        let em_cima = r.contains_pointer() || r.has_focus();
        let realce = ui
            .ctx()
            .animate_bool_with_time(id.with("em cima"), em_cima, 0.12);
        let mut p = ui.painter().clone();
        p.multiply_opacity(opacidade);
        if realce > 0.0 {
            p.rect_filled(
                linha,
                tema::RAIO_LINHA,
                tema::cores().realce.gamma_multiply(realce),
            );
        }

        let tocando = self.visao.tocando.as_ref();
        let atual = tocando
            .filter(|t| t.faixa.mesma_que(faixa))
            .map(|t| t.tocando);
        let y = linha.center().y;
        let mut gesto = None;
        let numero = Rect::from_center_size(pos2(colunas.numero, y), Vec2::splat(32.0));
        if em_cima {
            let botao = BotaoIcone::novo(Icone::Tocar, "Tocar agora");
            if botao.mostrar(ui, numero, id.with("tocar")).clicked() {
                gesto = Some(Gesto::Tocar(self.vista().aba, i));
            }
        } else if let Some(tocando) = atual {
            self.barrinhas(&p, numero.center(), tocando);
        } else {
            let (texto, fonte) = (numero_dela.to_string(), tema::normal(13.5));
            let meio = Align2::CENTER_CENTER;
            tema::escrever(
                &p,
                numero.center(),
                meio,
                &texto,
                fonte,
                tema::cores().secundario,
                40.0,
            );
        }

        let capa = Rect::from_center_size(pos2(colunas.titulo + 20.0, y), Vec2::splat(40.0));
        let zoom = 1.0 + 0.09 * realce;
        let url = faixa.capa.as_deref();
        let raio = tema::raio_capa(40.0);
        self.capas.desenhar(&p, capa, raio, url, &faixa.nome, zoom);

        let texto = capa.right_center() + vec2(12.0, 0.0);
        let marca = if na_fila { 24.0 } else { 0.0 };
        let largura = colunas.fim_titulo - texto.x - marca;
        let cor = match atual {
            Some(_) => tema::cores().destaque,
            None => tema::cores().texto,
        };
        let ancora = Align2::LEFT_CENTER;
        let (nome, embaixo) = (texto - vec2(0.0, 9.0), texto + vec2(0.0, 9.0));
        tema::escrever(
            &p,
            nome,
            ancora,
            &faixa.nome,
            tema::medio(14.0),
            cor,
            largura,
        );
        let mut embaixo = embaixo + vec2(0.0, 1.0);
        if faixa.explicita {
            let selo = Rect::from_center_size(embaixo + vec2(7.0, 0.0), Vec2::splat(14.0));
            p.rect_filled(selo, 4.0, tema::cores().secundario);
            let (fonte, meio) = (tema::forte(9.0), Align2::CENTER_CENTER);
            tema::escrever(&p, selo.center(), meio, "E", fonte, tema::ESCURO, 14.0);
            embaixo.x += 20.0;
        }
        let largura = colunas.fim_titulo - embaixo.x - marca;
        let (fonte, cor) = (tema::normal(12.5), tema::cores().secundario);
        let artistas = tema::escrever(&p, embaixo, ancora, &faixa.artistas, fonte, cor, largura);
        if na_fila {
            let onde = pos2(colunas.fim_titulo - 9.0, y);
            let certo = Rect::from_center_size(onde, Vec2::splat(17.0));
            tema::icone(&p, certo, Icone::Certo, tema::CERTO);
        }
        if em_cima && let Some(artista) = &faixa.artista {
            let clique = ui.interact(artistas, id.with("artista"), Sense::click());
            if clique.hovered() {
                let traco = (1.0, tema::cores().secundario);
                p.hline(artistas.x_range(), artistas.bottom() - 1.0, traco);
            }
            if clique.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.abrir_artista(artista);
            }
        }
        if let Some(x) = colunas.album {
            let largura = colunas.fim_album - x;
            let nome = faixa.album.as_deref().unwrap_or("–");
            let (fonte, cor) = (tema::normal(13.0), tema::cores().secundario);
            let album = tema::escrever(&p, pos2(x, y), ancora, nome, fonte, cor, largura);
            if em_cima && faixa.album_id.is_some() {
                let clique = ui.interact(album, id.with("album"), Sense::click());
                if clique.hovered() {
                    let traco = (1.0, tema::cores().secundario);
                    p.hline(album.x_range(), album.bottom() - 1.0, traco);
                }
                if clique.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.abrir_album(faixa);
                }
            }
        }
        if let (Some(x), Some(data)) = (colunas.data, &faixa.adicionada) {
            let quando = ha_quanto(data, chrono::Utc::now());
            let (fonte, cor) = (tema::normal(13.0), tema::cores().secundario);
            let largura = colunas.coracao - 20.0 - x;
            tema::escrever(&p, pos2(x, y), ancora, &quando, fonte, cor, largura);
        }
        self.coracao(ui, &p, pos2(colunas.coracao, y), id, faixa, em_cima);
        let (fonte, ancora) = (tema::normal(13.0), Align2::RIGHT_CENTER);
        let tempo = minutos(faixa.duracao_ms);
        let onde = pos2(colunas.duracao, y);
        tema::escrever(
            &p,
            onde,
            ancora,
            &tempo,
            fonte,
            tema::cores().secundario,
            60.0,
        );

        // O menu continua aberto mesmo quando o mouse sai da linha para alcançá-lo.
        let menu = Id::unique(("menu", id));
        let aberto = Popup::is_id_open(ui.ctx(), menu);
        if em_cima || aberto {
            let centro = pos2(colunas.duracao - 48.0, y);
            let espaco = Rect::from_center_size(centro, Vec2::splat(30.0));
            let pontos = BotaoIcone::novo(Icone::Pontos, "Mais opções");
            let botao = pontos.mostrar(ui, espaco, id.with("pontos"));
            Popup::menu(&botao).id(menu).show(|ui| {
                if let Some(g) = self.menu_faixa(ui, self.vista().aba, i, faixa, capa) {
                    gesto = Some(g);
                }
            });
        }
        tema::foco(&p, &r, tema::RAIO_LINHA);
        r.context_menu(|ui| {
            if let Some(g) = self.menu_faixa(ui, self.vista().aba, i, faixa, capa) {
                gesto = Some(g);
            }
        });
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            gesto = Some(Gesto::Fila(Box::new(faixa.clone()), capa));
        }
        gesto
    }

    /// O coração da linha: sempre à vista nas curtidas que estão em outras listas.
    fn coracao(&mut self, ui: &Ui, p: &Painter, onde: Pos2, id: Id, faixa: &Faixa, em_cima: bool) {
        let nas_curtidas = self.vista().abas[self.vista().aba].fonte == Fonte::Curtidas;
        let salva = match nas_curtidas {
            true => Some(true),
            false => self.salvas.get(&faixa.uri).copied().flatten(),
        };
        let Some(salva) = salva else { return };
        let espaco = Rect::from_center_size(onde, Vec2::splat(30.0));
        if em_cima {
            let (icone, rotulo, cor) = match salva {
                true => (
                    Icone::Curtidas,
                    format!("Tirar {} das curtidas", faixa.nome),
                    tema::cores().destaque,
                ),
                false => (
                    Icone::Coracao,
                    format!("Curtir {}", faixa.nome),
                    tema::cores().secundario,
                ),
            };
            let mut botao = BotaoIcone::novo(icone, &rotulo);
            (botao.lado, botao.cor) = (17.0, cor);
            if botao.mostrar(ui, espaco, id.with("curtir")).clicked() {
                self.curtir(faixa.uri.clone(), !salva);
            }
        } else if salva && !nas_curtidas {
            let desenho = Rect::from_center_size(onde, Vec2::splat(17.0));
            tema::icone(p, desenho, Icone::Curtidas, tema::cores().destaque);
        }
    }

    fn menu_faixa(
        &mut self,
        ui: &mut Ui,
        aba: usize,
        i: usize,
        faixa: &Faixa,
        capa: Rect,
    ) -> Option<Gesto> {
        tema::menu(ui, 210.0);
        let mut gesto = None;
        if ui.button("Tocar agora").clicked() {
            gesto = Some(Gesto::Tocar(aba, i));
        }
        if ui.button("Mandar para a fila").clicked() {
            gesto = Some(Gesto::Fila(Box::new(faixa.clone()), capa));
        }
        let nas_curtidas = self.vista().abas[aba].fonte == Fonte::Curtidas
            || self.salvas.get(&faixa.uri) == Some(&Some(true));
        let curtir = if nas_curtidas {
            "Tirar das curtidas"
        } else {
            "Curtir"
        };
        if ui.button(curtir).clicked() {
            self.curtir(faixa.uri.clone(), !nas_curtidas);
        }
        ui.menu_button("Pôr na playlist", |ui| {
            tema::menu(ui, 200.0);
            let minhas: Vec<Playlist> = self.minhas_playlists().cloned().collect();
            if minhas.is_empty() {
                ui.label("Você ainda não tem playlists.");
            }
            ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for playlist in &minhas {
                    if ui.button(&playlist.nome).clicked() {
                        self.por_na_playlist(playlist, faixa);
                        ui.close();
                    }
                }
            });
        });
        if faixa.album_id.is_some() && ui.button("Ir para o álbum").clicked() {
            self.abrir_album(faixa);
        }
        if let Some(artista) = &faixa.artista
            && ui.button("Ir para o artista").clicked()
        {
            self.abrir_artista(artista);
        }
        if ui.button("Copiar link").clicked() {
            ui.ctx().copy_text(link(&faixa.id));
            self.avisar("Link copiado");
        }
        if ui.button("Abrir no Spotify").clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(link(&faixa.id)));
        }
        gesto
    }

    fn por_na_playlist(&mut self, playlist: &Playlist, faixa: &Faixa) {
        let (nucleo, id, uri) = (self.nucleo.clone(), playlist.id.clone(), faixa.uri.clone());
        let recado = format!("“{}” está em {}", faixa.nome, playlist.nome);
        let por = async move {
            let resposta = nucleo.spotify.por_na_playlist(&id, &uri).await;
            resposta.map(|()| id)
        };
        self.pedir(por, move |t, resposta| match resposta {
            Ok(id) => {
                if let Some(p) = t.playlists.iter_mut().find(|p| p.id == id) {
                    p.total += 1;
                }
                // A página dela, se estiver guardada, relê na próxima vez.
                t.vistas.retain(|v| !v.e_playlist(&id));
                t.adiante.retain(|v| !v.e_playlist(&id));
                if t.vistas.is_empty() {
                    t.abrir_inicio();
                }
                t.avisar(recado);
            }
            Err(e) => t.reclamar(e.to_string()),
        });
    }

    /// As três barrinhas ao lado da música que está tocando.
    pub(super) fn barrinhas(&self, p: &Painter, centro: Pos2, tocando: bool) {
        let agora = self.relogio.agora as f32;
        for (i, (ritmo, alto)) in [(4.1, 1.0), (5.3, 0.75), (4.7, 0.85)]
            .into_iter()
            .enumerate()
        {
            let onda = match tocando && !self.relogio.parado {
                true => 0.68 + 0.32 * (agora * ritmo + i as f32 * 2.1).sin(),
                false => 0.65,
            };
            let altura = 16.0 * alto * onda;
            let x = centro.x - 6.5 + i as f32 * 5.0;
            let barra = Rect::from_min_size(pos2(x, centro.y + 8.0 - altura), vec2(3.0, altura));
            p.rect_filled(barra, 1.5, tema::cores().destaque);
        }
        if tocando && !self.relogio.parado && !self.coberta.sim {
            // Elas andam devagar: mais quadros que isto não se notam, e gastam.
            let vinte_por_segundo = std::time::Duration::from_millis(50);
            self.ctx.request_repaint_after(vinte_por_segundo);
        }
    }

    /// Os cartões de álbuns, artistas ou playlists. Devolve onde a grade termina.
    fn grade(&mut self, ui: &mut Ui, onde: Rect) -> f32 {
        const VAO: f32 = 8.0;
        let vista = self.vista();
        let aba = &vista.abas[vista.aba];
        let Some(Itens::Cartoes(cartoes)) = &aba.itens else {
            return onde.top();
        };
        let entrou = aba.chegou_em.max(vista.abriu_em);
        let velhos = aba.carregando && aba.proximo == Some(0);
        let cartoes = cartoes.clone();
        let dentro = onde.shrink2(vec2(MARGEM - 10.0, 0.0));
        let colunas = ((dentro.width() + VAO) / (150.0 + VAO)).floor().max(2.0) as usize;
        let largura = (dentro.width() - VAO * (colunas - 1) as f32) / colunas as f32;
        let altura = largura + 46.0;
        for (i, cartao) in cartoes.iter().enumerate() {
            let canto = dentro.min
                + vec2(
                    (i % colunas) as f32 * (largura + VAO),
                    (i / colunas) as f32 * (altura + VAO),
                );
            let espaco = Rect::from_min_size(canto, vec2(largura, altura));
            if !ui.is_rect_visible(espaco) {
                continue;
            }
            let atraso = i.min(14) as f64 * 0.024;
            let surge = suave(self.relogio.passo(entrou + atraso, 0.32));
            let opacidade = surge * if velhos { 0.45 } else { 1.0 };
            self.cartao(ui, espaco, cartao, opacidade);
        }
        dentro.top() + cartoes.len().div_ceil(colunas) as f32 * (altura + VAO)
    }

    pub(super) fn cartao(&mut self, ui: &Ui, espaco: Rect, cartao: &Cartao, opacidade: f32) {
        let id = Id::unique(("cartao", self.vista().id, cartao.tipo, &cartao.id));
        let rotulo = format!("{} · {}", cartao.nome, cartao.detalhe);
        let detalhe = match cartao.detalhe.as_str() {
            "" => cartao.tipo.nome(),
            detalhe => detalhe,
        };
        let peca = Peca {
            rotulo,
            nome: &cartao.nome,
            detalhe,
            capa: cartao.capa.as_deref(),
            redonda: cartao.tipo == Tipo::Artista,
            marcada: false,
        };
        let (r, capa, tocar) = self.desenhar_cartao(ui, espaco, id, &peca, opacidade);
        if tocar {
            self.tocar_contexto(cartao.nome.clone(), cartao.uri());
        } else if r.clicked() {
            self.abrir_cartao_de(cartao, Some(capa));
        }
    }

    /// Uma música em forma de cartão. Clicar manda para a fila, como nas listas.
    pub(super) fn cartao_faixa(
        &mut self,
        ui: &Ui,
        espaco: Rect,
        aba: usize,
        i: usize,
        faixa: &Faixa,
        opacidade: f32,
    ) -> Option<Gesto> {
        let id = Id::unique(("cartao-faixa", self.vista().id, aba, i));
        let na_fila = self.na_fila.contains(&faixa.uri);
        let sobra = if na_fila { " · Na fila" } else { "" };
        let peca = Peca {
            rotulo: format!(
                "Mandar para a fila: {} · {}{sobra}",
                faixa.nome, faixa.artistas
            ),
            nome: &faixa.nome,
            detalhe: &faixa.artistas,
            capa: faixa.capa.as_deref(),
            redonda: false,
            marcada: na_fila,
        };
        let (r, capa, tocar) = self.desenhar_cartao(ui, espaco, id, &peca, opacidade);
        let mut gesto = None;
        r.context_menu(|ui| gesto = self.menu_faixa(ui, aba, i, faixa, capa));
        if tocar {
            gesto = Some(Gesto::Tocar(aba, i));
        } else if r.clicked() {
            gesto = Some(Gesto::Fila(Box::new(faixa.clone()), capa));
        }
        gesto
    }

    /// Devolve o cartão, onde a capa ficou e se clicaram no botão de tocar.
    fn desenhar_cartao(
        &self,
        ui: &Ui,
        espaco: Rect,
        id: Id,
        peca: &Peca,
        opacidade: f32,
    ) -> (Response, Rect, bool) {
        let r = ui.interact(espaco, id, Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &peca.rotulo));
        let em_cima = r.contains_pointer() || r.has_focus();
        let realce = ui
            .ctx()
            .animate_bool_with_time(id.with("em cima"), em_cima, 0.16);
        let mut p = ui.painter().clone();
        p.multiply_opacity(opacidade);
        if realce > 0.0 {
            p.rect_filled(
                espaco,
                tema::RAIO_PAINEL,
                tema::cores().realce.gamma_multiply(realce),
            );
        }
        let lado = espaco.width() - 20.0;
        let capa = Rect::from_min_size(espaco.min + Vec2::splat(10.0), Vec2::splat(lado));
        let raio = match peca.redonda {
            true => lado / 2.0,
            false => tema::RAIO_CAIXA,
        };
        let zoom = 1.0 + 0.04 * realce;
        self.capas
            .desenhar(&p, capa, raio, peca.capa, peca.nome, zoom);
        let ancora = Align2::LEFT_CENTER;
        let nome = capa.left_bottom() + vec2(0.0, 16.0);
        let marca = if peca.marcada { 20.0 } else { 0.0 };
        let (fonte, largura) = (tema::medio(14.0), lado - marca);
        tema::escrever(
            &p,
            nome,
            ancora,
            peca.nome,
            fonte,
            tema::cores().texto,
            largura,
        );
        if peca.marcada {
            let certo = pos2(capa.right() - 8.0, nome.y);
            let certo = Rect::from_center_size(certo, Vec2::splat(16.0));
            tema::icone(&p, certo, Icone::Certo, tema::CERTO);
        }
        let detalhe = nome + vec2(0.0, 18.0);
        let (fonte, cor) = (tema::normal(12.5), tema::cores().secundario);
        tema::escrever(&p, detalhe, ancora, peca.detalhe, fonte, cor, lado);
        tema::foco(&p, &r, tema::RAIO_PAINEL);
        let mut tocou = false;
        if em_cima {
            let sobe = 6.0 * (1.0 - realce);
            let centro = capa.right_bottom() - vec2(28.0, 28.0 - sobe);
            let botao = Rect::from_center_size(centro, Vec2::splat(42.0));
            let mut tocar = BotaoIcone::novo(Icone::Tocar, "Tocar agora");
            (tocar.fundo, tocar.cor) = (Some(tema::cores().destaque), tema::ESCURO);
            tocou = tocar.mostrar(ui, botao, id.with("tocar")).clicked();
        }
        (r.on_hover_cursor(CursorIcon::PointingHand), capa, tocou)
    }

    /// Uma playlist, um álbum ou um artista inteiro.
    pub(super) fn tocar_contexto(&mut self, nome: String, uri: String) {
        self.tocar(Pedido {
            nome,
            contexto: Some(uri),
            ..Default::default()
        });
    }

    /// As curtidas não são uma playlist de verdade: vai a lista das mais novas.
    pub(super) fn tocar_curtidas(&mut self) {
        self.comandar(|n| async move {
            let pagina = n.spotify.curtidas(0).await?;
            let faixas = pagina.itens.into_iter().map(|f| f.uri).collect();
            n.tocar(Pedido {
                nome: CURTIDAS.into(),
                faixas,
                ..Default::default()
            })
            .await
        });
    }

    fn tocar(&mut self, pedido: Pedido) {
        self.comandar(|n| async move { n.tocar(pedido).await });
    }

    /// Com filtro, só o que está à vista.
    fn tocar_tudo(&mut self, misturado: bool) {
        let vista = self.vista();
        let aba = &vista.abas[vista.aba];
        let pedido = match (&vista.filtradas, &vista.contexto) {
            (None, Some(uri)) => Some(Pedido {
                nome: vista.titulo.clone(),
                contexto: Some(uri.clone()),
                ..Default::default()
            }),
            _ => self.pedido_solto(0),
        };
        let Some(mut pedido) = pedido else { return };
        if !misturado {
            pedido.faixas.truncate(EM_SEQUENCIA);
            return self.tocar(pedido);
        }
        let faltam = match (&vista.filtradas, &aba.fonte) {
            (None, Fonte::Curtidas) => aba.proximo.zip(aba.total),
            _ => None,
        };
        self.comandar(|n| async move {
            if let Some((desde, total)) = faltam {
                pedido.faixas.extend(n.sortear_curtidas(desde, total).await);
            }
            n.tocar_misturado(pedido).await
        });
    }

    /// Toca a música `i` da lista e segue dali.
    fn tocar_daqui(&mut self, aba: usize, i: usize) {
        if let Some(mut pedido) = self.pedido_daqui(aba, i) {
            pedido.faixas.truncate(EM_SEQUENCIA);
            self.tocar(pedido);
        }
    }

    fn pedido_daqui(&self, aba: usize, i: usize) -> Option<Pedido> {
        let vista = self.vista();
        // Em outra ordem, a próxima é a de baixo na tela, e não a da playlist.
        if let Some((_, quais)) = vista.filtradas.as_ref().filter(|_| vista.escolha.ativa()) {
            return self.pedido_solto(quais.iter().position(|q| *q == i)?);
        }
        let aba = vista.abas.get(aba)?;
        let Some(Itens::Faixas(faixas)) = &aba.itens else {
            return None;
        };
        let faixa = faixas.get(i)?;
        // O Spotify só começa no meio de playlists e álbuns; o resto vai como lista solta.
        let inteiro = matches!(aba.fonte, Fonte::Playlist(_) | Fonte::Album(_));
        Some(match vista.contexto.clone().filter(|_| inteiro) {
            Some(contexto) => Pedido {
                nome: faixa.titulo(),
                contexto: Some(contexto),
                comecar_em: Some(faixa.uri.clone()),
                ..Default::default()
            },
            None => Pedido {
                nome: faixa.titulo(),
                faixas: faixas[i..].iter().map(|f| f.uri.clone()).collect(),
                ..Default::default()
            },
        })
    }

    /// As que estão à vista, a partir da linha `desde`.
    fn pedido_solto(&self, desde: usize) -> Option<Pedido> {
        let a_vista: Vec<&Faixa> = self.a_vista().skip(desde).collect();
        Some(Pedido {
            nome: a_vista.first()?.titulo(),
            faixas: a_vista.iter().map(|f| f.uri.clone()).collect(),
            ..Default::default()
        })
    }

    fn a_vista(&self) -> impl Iterator<Item = &Faixa> {
        let vista = self.vista();
        let faixas = match &vista.abas[vista.aba].itens {
            Some(Itens::Faixas(faixas)) => faixas.as_slice(),
            _ => &[],
        };
        let quais: Vec<usize> = match &vista.filtradas {
            Some((_, quais)) => quais.clone(),
            None => (0..faixas.len()).collect(),
        };
        quais.into_iter().filter_map(|i| faixas.get(i))
    }

    /// Uma lista solta não tem nome: é a daqui se a música que toca está à vista.
    fn toca_da_lista_solta(&self) -> bool {
        let tocando = self.visao.tocando.as_ref();
        let tocando = tocando.filter(|_| self.visao.contexto.is_none());
        tocando.is_some_and(|t| self.a_vista().any(|f| f.uri == t.faixa.uri))
    }
}

fn link(id: &str) -> String {
    format!("https://open.spotify.com/track/{id}")
}

/// `spotify:playlist:abc` como endereço para abrir ou mandar para alguém.
fn endereco(uri: &str) -> Option<String> {
    let (tipo, id) = uri.strip_prefix("spotify:")?.split_once(':')?;
    Some(format!("https://open.spotify.com/{tipo}/{id}"))
}

/// Horas e minutos de uma lista inteira.
fn duracao_longa(ms: u64) -> String {
    let minutos = (ms + 30_000) / 60_000;
    match (minutos / 60, minutos % 60) {
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Há quanto tempo a música entrou na lista; as antigas mostram o dia.
fn ha_quanto(data: &str, agora: chrono::DateTime<chrono::Utc>) -> String {
    use chrono::Datelike;
    const MESES: [&str; 12] = [
        "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.",
        "dez.",
    ];
    let Ok(data) = chrono::DateTime::parse_from_rfc3339(data) else {
        return "–".into();
    };
    // Nas playlists feitas pelo Spotify vem o ano de 1970.
    if data.year() < 2006 {
        return "–".into();
    }
    let ha = |n: i64, um: &str, varios: &str| match n {
        1 => format!("há 1 {um}"),
        n => format!("há {n} {varios}"),
    };
    let passou = agora.signed_duration_since(data);
    match (passou.num_hours(), passou.num_days()) {
        (..1, _) => "agora há pouco".into(),
        (h, 0) => ha(h, "hora", "horas"),
        (_, d @ 1..7) => ha(d, "dia", "dias"),
        (_, d @ 7..30) => ha(d / 7, "semana", "semanas"),
        _ => format!(
            "{} de {} de {}",
            data.day(),
            MESES[data.month0() as usize],
            data.year()
        ),
    }
}

/// O que aparece num cartão de álbum, artista, playlist ou música.
struct Peca<'a> {
    rotulo: String,
    nome: &'a str,
    detalhe: &'a str,
    capa: Option<&'a str>,
    redonda: bool,
    marcada: bool,
}

/// Onde começa cada coluna da lista.
struct Colunas {
    esquerda: f32,
    numero: f32,
    titulo: f32,
    fim_titulo: f32,
    album: Option<f32>,
    fim_album: f32,
    data: Option<f32>,
    coracao: f32,
    duracao: f32,
    direita: f32,
}

impl Colunas {
    fn em(esquerda: f32, largura: f32, com_data: bool) -> Colunas {
        let direita = esquerda + largura;
        let duracao = direita - 14.0;
        // O coração e o menu de cada linha ficam antes da duração.
        let coracao = duracao - 80.0;
        let fim = coracao - 22.0;
        let data = (com_data && largura >= 780.0).then_some(fim - 124.0);
        let fim_album = data.map_or(fim, |d| d - 16.0);
        let album = (largura >= 560.0).then_some(fim_album - largura * 0.24);
        Colunas {
            esquerda,
            numero: esquerda + 24.0,
            titulo: esquerda + 48.0,
            fim_titulo: album.map_or(fim, |a| a - 16.0),
            album,
            fim_album,
            data,
            coracao,
            duracao,
            direita,
        }
    }
}
