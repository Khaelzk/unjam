//! Os botões em cima das curtidas e das playlists: as mais ouvidas, as novas e os gêneros.
use super::acervo::{Fonte, Itens};
use super::tema;
use super::{Tela, simples};
use crate::generos::Generos;
use crate::registro::Tipo;
use crate::spotify::Faixa;
use eframe::egui::{Align2, Id, Popup, Rect, Ui, pos2};
use futures_util::future::join_all;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Quanto a fileira ocupa no cabeçalho.
pub const FILEIRA: f32 = 46.0;
const ENTRE_FICHAS: f32 = 8.0;
/// De quantos artistas perguntar o gênero por vez.
const DE_UMA_VEZ: usize = 3;
/// Depois deste tempo, em segundos, as mais ouvidas são lidas de novo.
const RANKING_VELHO: f64 = 3600.0;

/// Em que ordem mostrar a lista, quando não é a dela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ordem {
    /// Só as que a pessoa mais ouve, da primeira para baixo.
    MaisOuvidas,
    /// As que entraram por último na lista vêm antes.
    Recentes,
}

/// O que está ligado na fileira.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Escolha {
    pub ordem: Option<Ordem>,
    /// Os gêneros estão à mostra.
    generos: bool,
    genero: Option<String>,
}

impl Escolha {
    /// Se a lista à vista não é a inteira, na ordem dela.
    pub fn ativa(&self) -> bool {
        self.ordem.is_some() || self.genero.is_some()
    }
}

/// Do que a lista à vista foi feita: mudando algo aqui, ela é refeita.
#[derive(PartialEq)]
pub struct Receita {
    texto: String,
    quantas: usize,
    escolha: Escolha,
    versao: u32,
}

/// Os gêneros de uma lista, do que tem mais músicas para o que tem menos.
#[derive(Default)]
pub struct Contagem {
    /// Quantas músicas havia e o que se sabia quando ela foi feita.
    de: (usize, u32),
    generos: Vec<(String, usize)>,
    /// Os artistas de quem ainda não se sabe, começando pelos que mais aparecem.
    faltam: Vec<String>,
}

/// O que já se sabe para filtrar qualquer lista.
pub struct Filtros {
    /// O lugar de cada música entre as mais ouvidas, e quando ele foi lido.
    ranking: Option<(HashMap<String, usize>, f64)>,
    lendo: bool,
    generos: Arc<Generos>,
    perguntando: bool,
    /// Até quando não perguntar nenhum gênero.
    calma_ate: f64,
    versao: u32,
}

impl Filtros {
    pub fn em(arquivo: Option<PathBuf>) -> Filtros {
        Filtros {
            ranking: None,
            lendo: false,
            generos: Arc::new(Generos::em(arquivo)),
            perguntando: false,
            calma_ate: f64::MIN,
            versao: 1,
        }
    }

    fn lugar(&self, faixa: &Faixa) -> Option<usize> {
        self.ranking.as_ref()?.0.get(&chave(faixa)).copied()
    }
}

/// A mesma música em outro disco tem outro endereço, mas continua sendo a mais ouvida.
fn chave(faixa: &Faixa) -> String {
    format!("{}\n{}", simples(&faixa.nome), simples(&faixa.artistas))
}

impl Tela {
    /// Se a página aberta tem a fileira de filtros.
    pub(super) fn tem_fichas(&self) -> bool {
        let vista = self.vista();
        matches!(vista.abas[0].fonte, Fonte::Curtidas | Fonte::Playlist(_))
    }

    /// Acha as que passam nos filtros. Só refaz quando algum deles ou a lista mudam.
    pub(super) fn filtrar(&mut self) {
        let vista = self.vista();
        let escolha = &vista.escolha;
        let texto = simples(vista.filtro.trim());
        let faixas = match &vista.abas[vista.aba].itens {
            Some(Itens::Faixas(faixas)) if !texto.is_empty() || escolha.ativa() => faixas,
            _ => {
                self.vista_mut().filtradas = None;
                return;
            }
        };
        let receita = Receita {
            texto,
            quantas: faixas.len(),
            escolha: escolha.clone(),
            versao: self.filtros.versao,
        };
        if vista.filtradas.as_ref().is_some_and(|(r, _)| *r == receita) {
            return;
        }
        let com_o_texto = |f: &Faixa| {
            let album = f.album.as_deref().unwrap_or_default();
            let tudo = || simples(&format!("{} {} {album}", f.nome, f.artistas));
            receita.texto.is_empty() || tudo().contains(&receita.texto)
        };
        let do_genero = |f: &Faixa| {
            escolha.genero.is_none()
                || self.filtros.generos.de(f.primeiro_artista()).flatten() == escolha.genero
        };
        let passam = faixas.iter().enumerate();
        let passam = passam.filter(|(_, f)| do_genero(f) && com_o_texto(f));
        let mut quais: Vec<usize> = passam.map(|(i, _)| i).collect();
        match escolha.ordem {
            Some(Ordem::MaisOuvidas) => {
                let lugares = quais.into_iter();
                let lugares = lugares.filter_map(|i| Some((self.filtros.lugar(&faixas[i])?, i)));
                let mut lugares: Vec<(usize, usize)> = lugares.collect();
                lugares.sort_unstable();
                quais = lugares.into_iter().map(|(_, i)| i).collect();
            }
            Some(Ordem::Recentes) => {
                quais.sort_by(|a, b| faixas[*b].adicionada.cmp(&faixas[*a].adicionada));
            }
            None => {}
        }
        self.vista_mut().filtradas = Some((receita, quais));
    }

    /// Por que a lista filtrada está vazia.
    pub(super) fn nada_passou(&self) -> String {
        let vista = self.vista();
        let texto = vista.filtro.trim();
        match vista.escolha.ordem {
            _ if !texto.is_empty() => format!("Nada com “{texto}” nesta lista."),
            Some(Ordem::MaisOuvidas) if self.filtros.lendo => "Carregando…".into(),
            Some(Ordem::MaisOuvidas) => "Nenhuma das que você mais ouve está nesta lista.".into(),
            _ => "Nenhuma música desta lista passa no filtro.".into(),
        }
    }

    pub(super) fn fichas(&mut self, ui: &mut Ui, linha: Rect) {
        let escolha = self.vista().escolha.clone();
        let mut nova = escolha.clone();
        let mut x = linha.left();
        let mut ordens = vec![(
            Ordem::MaisOuvidas,
            "Mais ouvidas",
            "As desta lista que você mais ouve, primeiro as das últimas semanas",
        )];
        // As curtidas já vêm nesta ordem.
        if matches!(self.vista().abas[0].fonte, Fonte::Playlist(_)) {
            let explica = "As que entraram por último na lista vêm primeiro";
            ordens.push((Ordem::Recentes, "Recém-adicionadas", explica));
        }
        for (ordem, nome, explica) in ordens {
            let ligada = escolha.ordem == Some(ordem);
            let id = Id::unique(("filtro", nome));
            let r = tema::ficha(ui, pos2(x, linha.top()), id, nome, ligada);
            x = r.rect.right() + ENTRE_FICHAS;
            if r.clicked() {
                nova.ordem = (!ligada).then_some(ordem);
            }
            tema::balao(r, explica);
        }
        let id = Id::unique(("filtro", "Gêneros"));
        let r = tema::ficha(ui, pos2(x, linha.top()), id, "Gêneros", escolha.generos);
        x = r.rect.right() + ENTRE_FICHAS;
        if r.clicked() {
            (nova.generos, nova.genero) = (!escolha.generos, None);
        }
        tema::balao(
            r,
            "Quem conta o gênero é a Apple, que recebe só o nome dos artistas",
        );
        if escolha.generos {
            self.contar_generos(ui.rect_contains_pointer(linha));
            self.perguntar_generos();
            let resto = linha.with_min_x(x + ENTRE_FICHAS);
            if let Some(genero) = self.fichas_dos_generos(ui, resto, escolha.genero.as_deref()) {
                nova.genero = (escolha.genero.as_ref() != Some(&genero)).then_some(genero);
            }
        }
        if nova.ordem == Some(Ordem::MaisOuvidas) {
            self.ler_ranking();
        }
        self.vista_mut().escolha = nova;
    }

    /// Os que cabem ao lado; o resto vai num menu. Devolve o que foi clicado.
    fn fichas_dos_generos(&self, ui: &mut Ui, linha: Rect, ligado: Option<&str>) -> Option<String> {
        let contagem = &self.vista().contagem;
        let generos = &contagem.generos;
        if generos.is_empty() {
            let texto = match contagem.faltam.is_empty() {
                true if self.carregando_a_lista() => "Procurando…",
                true => "Nenhum gênero encontrado",
                false if self.filtros.calma_ate > self.relogio.agora => "Sem resposta agora",
                false => "Procurando…",
            };
            let onde = pos2(linha.left(), linha.top() + tema::ALTURA_FICHA / 2.0);
            let (fonte, cor) = (tema::normal(13.0), tema::cores().secundario);
            let ancora = Align2::LEFT_CENTER;
            tema::escrever(ui.painter(), onde, ancora, texto, fonte, cor, linha.width());
            return None;
        }
        let largura = |nome: &str| tema::largura_da_ficha(ui.painter(), nome) + ENTRE_FICHAS;
        let mais = largura("Mais");
        let quantos_cabem = |ordem: &[&(String, usize)]| {
            let mut usado = 0.0;
            let passa = ordem.iter().enumerate().position(|(i, (nome, _))| {
                usado += largura(nome);
                let sobra = if i + 1 == ordem.len() { 0.0 } else { mais };
                usado + sobra > linha.width() + ENTRE_FICHAS
            });
            passa.unwrap_or(ordem.len())
        };
        let mut ordem: Vec<&(String, usize)> = generos.iter().collect();
        let mut cabem = quantos_cabem(&ordem);
        // O ligado fica sempre à vista, mesmo vindo do menu.
        let ligado_em = ordem.iter().position(|(g, _)| Some(g.as_str()) == ligado);
        if let Some(i) = ligado_em.filter(|i| *i >= cabem) {
            let ele = ordem.remove(i);
            ordem.insert(0, ele);
            cabem = quantos_cabem(&ordem);
        }
        let mut clicado = None;
        let mut x = linha.left();
        for (nome, quantas) in &ordem[..cabem] {
            let id = Id::unique(("genero", nome));
            let escolhido = Some(nome.as_str()) == ligado;
            let r = tema::ficha(ui, pos2(x, linha.top()), id, nome, escolhido);
            x = r.rect.right() + ENTRE_FICHAS;
            if r.clicked() {
                clicado = Some(nome.clone());
            }
            tema::balao(r, &super::quantidade(*quantas as u64));
        }
        if cabem < ordem.len() {
            let id = Id::unique(("genero", "mais opções"));
            let r = tema::ficha(ui, pos2(x, linha.top()), id, "Mais", false);
            Popup::menu(&r).show(|ui| {
                tema::menu(ui, 170.0);
                for (nome, _) in &ordem[cabem..] {
                    if ui.button(nome).clicked() {
                        clicado = Some(nome.clone());
                    }
                }
            });
        }
        clicado
    }

    fn carregando_a_lista(&self) -> bool {
        let vista = self.vista();
        vista.abas[vista.aba].itens.is_none()
    }

    /// Com o mouse na fileira, os que já estão nela não trocam de lugar.
    fn contar_generos(&mut self, parados: bool) {
        let vista = self.vista();
        let Some(Itens::Faixas(faixas)) = &vista.abas[vista.aba].itens else {
            return;
        };
        let de = (faixas.len(), self.filtros.versao);
        if vista.contagem.de == de {
            return;
        }
        let mut artistas: HashMap<&str, usize> = HashMap::new();
        for faixa in faixas {
            *artistas.entry(faixa.primeiro_artista()).or_default() += 1;
        }
        // Os arquivos do próprio PC podem não dizer de quem são.
        artistas.remove("");
        let mut generos: HashMap<String, usize> = HashMap::new();
        let mut faltam: Vec<(&str, usize)> = Vec::new();
        for (artista, quantas) in artistas {
            match self.filtros.generos.de(artista) {
                Some(Some(genero)) => *generos.entry(genero).or_default() += quantas,
                Some(None) => {}
                None => faltam.push((artista, quantas)),
            }
        }
        // Empatados, em ordem alfabética: senão trocariam de lugar sozinhos.
        faltam.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let faltam = faltam.into_iter().map(|(a, _)| a.to_string()).collect();
        let mut generos: Vec<(String, usize)> = generos.into_iter().collect();
        let antes = &vista.contagem.generos;
        let lugar = |genero: &str| match parados {
            true => antes.iter().position(|(g, _)| g == genero),
            false => None,
        };
        generos.sort_by_cached_key(|(genero, quantas)| {
            let lugar = lugar(genero).unwrap_or(usize::MAX);
            (lugar, Reverse(*quantas), genero.clone())
        });
        self.vista_mut().contagem = Contagem {
            de,
            generos,
            faltam,
        };
    }

    /// Alguns artistas por vez, enquanto os gêneros estiverem à mostra.
    fn perguntar_generos(&mut self) {
        let faltam = &self.vista().contagem.faltam;
        if self.filtros.perguntando || faltam.is_empty() {
            return;
        }
        let calma = self.filtros.calma_ate - self.relogio.agora;
        if calma > 0.0 {
            let calma = Duration::from_secs_f64(calma);
            return self.ctx.request_repaint_after(calma);
        }
        let artistas: Vec<String> = faltam.iter().take(DE_UMA_VEZ).cloned().collect();
        let generos = self.filtros.generos.clone();
        self.filtros.perguntando = true;
        let ler = async move {
            let respostas = join_all(artistas.iter().map(|a| generos.buscar(a))).await;
            generos.guardar();
            respostas.into_iter().find_map(Result::err)
        };
        self.pedir(ler, |t, falha| {
            t.filtros.perguntando = false;
            t.filtros.versao += 1;
            if let Some(falha) = falha {
                let texto = format!("os gêneros não vieram: {}", falha.erro);
                t.nucleo.registro.anotar(Tipo::Alerta, texto);
                t.filtros.calma_ate = t.relogio.agora + falha.espera as f64;
            }
        });
    }

    fn ler_ranking(&mut self) {
        let lido_em = self.filtros.ranking.as_ref().map(|(_, em)| *em);
        let em_dia = lido_em.is_some_and(|em| self.relogio.agora - em < RANKING_VELHO);
        if em_dia || self.filtros.lendo {
            return;
        }
        self.filtros.lendo = true;
        let nucleo = self.nucleo.clone();
        let ler = async move { nucleo.spotify.ranking().await };
        self.pedir(ler, |t, resposta| {
            t.filtros.lendo = false;
            t.filtros.versao += 1;
            match resposta {
                Ok(faixas) => {
                    let mut lugares = HashMap::new();
                    for (lugar, faixa) in faixas.iter().enumerate() {
                        lugares.entry(chave(faixa)).or_insert(lugar);
                    }
                    t.filtros.ranking = Some((lugares, t.relogio.agora));
                }
                Err(e) => {
                    // Desligado, o próximo clique tenta de novo.
                    for vista in &mut t.vistas {
                        if vista.escolha.ordem == Some(Ordem::MaisOuvidas) {
                            vista.escolha.ordem = None;
                        }
                    }
                    t.reclamar(e.to_string());
                }
            }
        });
    }
}
