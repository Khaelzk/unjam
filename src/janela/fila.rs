//! A fila: quem está na Jam, o que sumiu, o que foi pedido e o que vem depois.
use super::lateral::em_portugues;
use super::movimento::{Destino, ENCOSTA, Voo, suave};
use super::tema::{self, BotaoIcone, Icone};
use super::{Tela, minutos, movimento};
use crate::acompanhar::{Enviada, Situacao};
use crate::nucleo::{Fonte, Proxima};
use crate::programa::Membro;
use crate::spotify::Faixa;
use eframe::egui::{
    Align2, Color32, CursorIcon, Id, LayerId, Order, Pos2, Rect, Role, ScrollArea, Sense, Ui,
    UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use std::collections::{HashMap, HashSet};

const LINHA: f32 = 54.0;
const PESSOA: f32 = 40.0;
/// O disco da música de agora, com o efeito de vinil.
const DISCO: f32 = 124.0;
/// Segundos para confirmar uma expulsão antes de o botão voltar ao normal.
const CONFIRMA_EM: f64 = 4.0;

/// Mandada agora há pouco; o Spotify ainda não respondeu.
pub struct Pendente {
    faixa: Faixa,
    numero: u64,
}

enum Saida {
    /// Tocou, foi pulada ou tirada por alguém.
    ParaOLado,
    /// Foi embora na limpeza.
    Cai,
}

/// Uma linha que já saiu da fila, terminando de ir embora.
pub struct Fantasma {
    faixa: Faixa,
    onde: Rect,
    desde: f64,
    saida: Saida,
}

struct Linha {
    chave: Id,
    faixa: Faixa,
    minha: bool,
    /// O Spotify ainda não confirmou que ela está na fila.
    a_caminho: bool,
    /// Na fila do Unjam, que deixa tirar e mudar de lugar.
    numero: Option<u64>,
}

/// O que uma linha precisa saber para ser desenhada.
struct NaFila {
    faixa: Faixa,
    minha: bool,
    a_caminho: bool,
    numero: Option<u64>,
}

impl NaFila {
    fn confirmada(p: &Proxima) -> NaFila {
        NaFila {
            faixa: p.faixa.clone(),
            minha: p.minha,
            a_caminho: false,
            numero: p.numero,
        }
    }

    fn a_caminho(faixa: &Faixa) -> NaFila {
        NaFila {
            faixa: faixa.clone(),
            minha: true,
            a_caminho: true,
            numero: None,
        }
    }
}

/// Dá a cada linha uma chave que continua a mesma quando a lista anda, até com música repetida.
fn com_chaves(lista: &'static str, faixas: impl Iterator<Item = NaFila>) -> Vec<Linha> {
    let mut vezes: HashMap<String, usize> = HashMap::new();
    faixas
        .map(|f| {
            let vez = vezes.entry(f.faixa.uri.clone()).or_default();
            *vez += 1;
            Linha {
                chave: Id::unique((lista, &f.faixa.uri, *vez)),
                faixa: f.faixa,
                minha: f.minha,
                a_caminho: f.a_caminho,
                numero: f.numero,
            }
        })
        .collect()
}

impl Tela {
    /// Põe na fila do Spotify; a capa sai de `capa` e vai até o lugar dela.
    pub(super) fn mandar(&mut self, faixa: Faixa, capa: Rect) {
        // Um clique duplo não manda duas vezes.
        if self.pendentes.iter().any(|p| p.faixa.uri == faixa.uri) {
            return;
        }
        self.contador += 1;
        let numero = self.contador;
        self.pendentes.push(Pendente {
            faixa: faixa.clone(),
            numero,
        });
        self.na_fila.insert(faixa.uri.clone());
        let chave = self.pedidas().into_iter().rev();
        let chave = chave.into_iter().find(|l| l.faixa.uri == faixa.uri);
        if let Some(linha) = chave.filter(|_| !self.relogio.parado) {
            let (url, nome) = (faixa.capa.clone(), faixa.nome.clone());
            let (para, agora) = (Destino::NaFila(linha.chave), self.relogio.agora);
            self.voos.push(Voo::novo(url, nome, capa, para, agora));
        }
        let nucleo = self.nucleo.clone();
        let enviar = async move { nucleo.enviar(faixa).await };
        self.pedir(enviar, move |t, resposta| {
            t.pendentes.retain(|p| p.numero != numero);
            if let Err(e) = resposta {
                t.reclamar(e.to_string());
            }
            // Na mesma hora a lista do núcleo assume a linha, que não chega a piscar.
            t.versao = None;
            t.atualizar_visao();
        });
    }

    /// As que o núcleo já conta não precisam mais do lugar provisório.
    pub(super) fn conferir_pendentes(&mut self) {
        // O envio aceito tira a pendente na própria resposta; aqui só some o que já não existe.
        let esperando: HashSet<Id> = self.pedidas().iter().map(|l| l.chave).collect();
        self.voos.retain(|v| match &v.para {
            Destino::NaFila(chave) => esperando.contains(chave),
            _ => true,
        });
    }

    pub(super) fn minhas_na_fila(&self) -> HashSet<String> {
        let na_fila = self.visao.proximas.iter().filter(|p| p.minha);
        let enviadas = self.visao.enviadas.iter().filter(|e| esperando(e));
        na_fila
            .map(|p| p.faixa.uri.clone())
            .chain(enviadas.map(|e| e.faixa.uri.clone()))
            .chain(self.pendentes.iter().map(|p| p.faixa.uri.clone()))
            .collect()
    }

    /// Tudo o que foi pedido, na ordem, contando o que ainda está a caminho.
    fn pedidas(&self) -> Vec<Linha> {
        let confirmadas = self.visao.proximas.iter().filter(|p| p.pedida);
        let confirmadas = confirmadas.map(NaFila::confirmada);
        let enviadas = self.visao.enviadas.iter().filter(|e| esperando(e));
        let enviadas = enviadas.map(|e| NaFila::a_caminho(&e.faixa));
        let pendentes = self.pendentes.iter().map(|p| NaFila::a_caminho(&p.faixa));
        com_chaves("pedida", confirmadas.chain(enviadas).chain(pendentes))
    }

    pub(super) fn fila(&mut self, ui: &mut Ui, painel: Rect) {
        let p = ui.painter_at(painel);
        p.rect_filled(painel, 0.0, tema::cores().vidro);
        let titulo = painel.min + vec2(18.0, 31.0);
        let (fonte, ancora) = (tema::titulo(19.0), Align2::LEFT_CENTER);
        tema::escrever(
            &p,
            titulo,
            ancora,
            "Fila",
            fonte,
            tema::cores().texto,
            200.0,
        );
        self.botao_jam(ui, pos2(painel.right() - 14.0, titulo.y));

        let lista = Rect::from_min_max(
            pos2(painel.left() + 16.0, painel.top() + 58.0),
            painel.max - vec2(2.0, 0.0),
        );
        // As capas que vêm voando miram dentro do painel, mesmo se a linha estiver mais abaixo.
        self.lugares.retain(|d, _| !d.na_fila());
        let escopo = UiBuilder::new().max_rect(lista).id_salt("fila");
        ui.scope_builder(escopo, |ui| {
            let rolagem = ScrollArea::vertical().auto_shrink(false);
            rolagem.show_viewport(ui, |ui, _| {
                let origem = ui.max_rect().min;
                // A barra de rolagem fica na folga da direita, sem cobrir os botões.
                let largura = ui.max_rect().width() - 12.0;
                let altura = self.conteudo_fila(ui, origem, largura, lista);
                ui.set_min_size(vec2(largura, altura));
            });
        });
        for (destino, lugar) in &mut self.lugares {
            if destino.na_fila() {
                let y = lugar.top().clamp(lista.top(), lista.bottom() - 50.0);
                *lugar = Rect::from_min_size(pos2(lugar.left(), y), lugar.size());
            }
        }
        self.mostrar_fantasmas(ui, painel);
    }

    /// Desenha as seções uma embaixo da outra e devolve a altura de tudo.
    fn conteudo_fila(&mut self, ui: &mut Ui, origem: Pos2, largura: f32, tela: Rect) -> f32 {
        let mut y = 0.0;
        y = self.faixa_etapa(ui, origem, largura, y);
        y = self.cartao_preparo(ui, origem, largura, y);
        y = self.recado_de_volta(ui, origem, largura, y);
        y = self.recado_spotify(ui, origem, largura, y);
        y = self.secao_jam(ui, origem, largura, y);
        y = self.secao_sumiram(ui, origem, largura, y);
        y = self.secao_tocando(ui, origem, largura, y);

        let pedidas = self.pedidas();
        let topo = self.titulo_secao(
            ui,
            origem,
            "a-seguir",
            "A seguir",
            tema::cores().texto,
            &mut y,
        );
        self.botao_limpar(ui, pos2(origem.x + largura, topo), !pedidas.is_empty());
        y = self.caixa_limpeza(ui, origem, largura, y);
        if pedidas.is_empty() {
            let recado = match (self.visao.leu, self.visao.fonte) {
                (_, Fonte::Sozinho) => "Nada na fila. Clique numa música para pôr aqui.",
                (true, _) => "Ninguém colocou música na fila.",
                (false, _) => "Consultando o Spotify…",
            };
            let id = Id::unique("ninguem");
            let topo = self.deslizes.altura(id, y, &mut self.relogio);
            let onde = origem + vec2(2.0, topo + 2.0);
            let (fonte, cor) = (tema::normal(12.5), tema::cores().secundario);
            // Espera as que saíram terminarem de cair.
            let mut p = ui.painter().clone();
            p.multiply_opacity(self.deslizes.entrada(id, 0.45, &mut self.relogio));
            tema::escrever(&p, onde, Align2::LEFT_TOP, recado, fonte, cor, largura);
            y += 26.0;
        }
        let mut agora = HashMap::new();
        let primeira = pedidas.iter().position(|l| l.numero.is_some());
        let topo_minhas = origem.y + y + primeira.unwrap_or(0) as f32 * LINHA;
        for (i, linha) in pedidas.iter().enumerate() {
            let onde = pos2(origem.x, y);
            self.linha_fila(ui, linha, onde, origem.y, largura, i, tela, &mut agora);
            y += LINHA;
        }
        self.soltar_ou_mover(ui, topo_minhas, &pedidas);

        let resto = self.visao.proximas.iter().filter(|p| !p.pedida);
        let proximas = com_chaves("proxima", resto.map(NaFila::confirmada));
        if !proximas.is_empty() {
            y += 22.0;
            let titulo = match &self.visao.contexto {
                Some(nome) => format!("Próximas de: {}", em_portugues(nome)),
                None => "Próximas".into(),
            };
            self.titulo_secao(ui, origem, "proximas", &titulo, tema::cores().texto, &mut y);
            for (i, linha) in proximas.iter().enumerate() {
                let onde = pos2(origem.x, y);
                self.linha_fila(ui, linha, onde, origem.y, largura, i, tela, &mut agora);
                y += LINHA;
            }
        }
        self.quem_saiu(agora);
        y + 18.0
    }

    /// Título que desliza junto com as linhas. Devolve o meio dele e avança `y`.
    fn titulo_secao(
        &mut self,
        ui: &Ui,
        origem: Pos2,
        id: &str,
        texto: &str,
        cor: Color32,
        y: &mut f32,
    ) -> f32 {
        let id = Id::unique(("secao", id));
        let meio = origem.y + self.deslizes.altura(id, *y, &mut self.relogio) + 16.0;
        let mut p = ui.painter().clone();
        p.multiply_opacity(self.deslizes.entrada(id, 0.12, &mut self.relogio));
        *y += 36.0;
        let onde = pos2(origem.x + 2.0, meio);
        let (fonte, ancora) = (tema::forte(14.5), Align2::LEFT_CENTER);
        let largura = ui.max_rect().width() - 4.0;
        tema::escrever(&p, onde, ancora, texto, fonte, cor, largura);
        meio
    }

    /// A música de agora, no alto da fila.
    fn secao_tocando(&mut self, ui: &Ui, origem: Pos2, largura: f32, mut y: f32) -> f32 {
        let Some((faixa, tocando)) =
            (self.visao.tocando.as_ref()).map(|t| (t.faixa.clone(), t.tocando))
        else {
            return y;
        };
        let cor = tema::cores().texto;
        self.titulo_secao(ui, origem, "tocando", "Tocando agora", cor, &mut y);
        let id = Id::unique("tocando-agora");
        let topo = origem.y + self.deslizes.altura(id, y, &mut self.relogio);
        let altura = if self.preferencias.vinil {
            DISCO
        } else {
            LINHA
        };
        let espaco = Rect::from_min_size(pos2(origem.x, topo), vec2(largura, altura));
        let r = ui.interact(espaco, id, Sense::click());
        r.widget_info(|| {
            let rotulo = format!("Tocando agora: {}", faixa.titulo());
            WidgetInfo::labeled(Role::Button, true, rotulo)
        });
        let em_cima = r.hovered() || r.has_focus();
        let em_cima = (ui.ctx()).animate_bool_with_time(id.with("em cima"), em_cima, 0.14);
        if em_cima > 0.0 {
            let realce = tema::cores().escolhido.gamma_multiply(em_cima);
            let fundo = espaco.expand2(vec2(6.0, 0.0));
            ui.painter().rect_filled(fundo, tema::RAIO_LINHA, realce);
        }
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.abrir_ou_fechar_musica();
        }
        let mut p = ui.painter().clone();
        p.multiply_opacity(self.deslizes.entrada(id, 0.0, &mut self.relogio));
        if self.preferencias.vinil {
            self.no_toca_discos(&p, espaco, &faixa);
            return y + altura + 20.0;
        }
        let capa = Rect::from_min_size(espaco.min + vec2(2.0, 5.0), Vec2::splat(44.0));
        let url = faixa.capa.as_deref();
        let raio = tema::raio_capa(44.0);
        self.capas.desenhar(&p, capa, raio, url, &faixa.nome, 1.0);
        p.rect_filled(capa, raio, Color32::from_black_alpha(130));
        self.barrinhas(&p, capa.center(), tocando);
        self.textos_linha(&p, espaco.min, largura, &faixa, tema::cores().destaque);
        y + altura + 20.0
    }

    /// A música de agora num disco grande, com o nome ao lado.
    fn no_toca_discos(&self, p: &eframe::egui::Painter, espaco: Rect, faixa: &Faixa) {
        let disco = Rect::from_min_size(espaco.min, Vec2::splat(espaco.height()));
        let capa = (faixa.capa.as_deref(), faixa.nome.as_str());
        self.disco(p, disco, Some(capa));
        let cores = tema::cores();
        let texto = disco.right() + 16.0;
        let largura = espaco.right() - texto;
        let (fonte, cor) = (tema::medio(15.0), cores.destaque);
        let nome = tema::bloco(p, &faixa.nome, fonte, cor, largura, 3);
        let (fonte, cor) = (tema::normal(12.5), cores.secundario);
        let artistas = tema::bloco(p, &faixa.artistas, fonte, cor, largura, 2);
        let junto = nome.size().y + 5.0 + artistas.size().y;
        let onde = pos2(texto, disco.center().y - junto / 2.0);
        let abaixo = onde + vec2(0.0, nome.size().y + 5.0);
        p.galley(onde, nome, cores.destaque);
        p.galley(abaixo, artistas, cores.secundario);
    }

    /// Quando falta algo para a fila e a Jam funcionarem por completo.
    fn recado_spotify(&mut self, ui: &mut Ui, origem: Pos2, largura: f32, mut y: f32) -> f32 {
        if self.visao.fonte == Fonte::Sozinho || self.visao.etapa.is_some() {
            return y;
        }
        let sem_programa = self.visao.programa_ok == Some(false);
        let sem_nada = self.visao.leu && self.visao.tocando.is_none();
        let recado = match (&self.visao.aviso, sem_programa) {
            (Some(aviso), _) => format!("O Spotify não respondeu: {aviso}"),
            (_, true) if self.mostra_cartao() => {
                "Enquanto isso, abra o Spotify neste PC: é ele que toca.".into()
            }
            (_, true) => "Abra o Spotify neste PC: é ele que toca e deixa ver a Jam e limpar a \
                          fila."
                .into(),
            _ if sem_nada && self.visao.programa_ok.is_none() => {
                "Abra o Spotify neste PC para a música ter onde tocar.".into()
            }
            _ => return y,
        };
        let onde = origem + vec2(2.0, y);
        let (fonte, cor) = (tema::normal(12.5), tema::SUMIU);
        let texto = tema::paragrafo(ui.painter(), onde, &recado, fonte, cor, largura - 4.0, 4);
        y += texto.height() + 8.0;
        let canto = origem + vec2(0.0, y);
        let id = Id::unique("abrir-spotify");
        let topo = Align2::LEFT_TOP;
        if self.visao.aviso.is_some() {
            if tema::botao(ui, canto, topo, id, "Tentar de novo", false).clicked() {
                self.nucleo.olhar_ja();
            }
        } else if tema::botao(ui, canto, topo, id, "Abrir o Spotify", false).clicked() {
            self.abrir_spotify();
        }
        y + 32.0 + 18.0
    }

    fn secao_jam(&mut self, ui: &mut Ui, origem: Pos2, largura: f32, mut y: f32) -> f32 {
        let Some(jam) = self.visao.jam.clone() else {
            return y;
        };
        let titulo = match jam.members.len() {
            1 => "Na Jam: só você".to_string(),
            n => format!("Na Jam: {n} pessoas"),
        };
        self.titulo_secao(ui, origem, "jam", &titulo, tema::cores().texto, &mut y);
        for pessoa in &jam.members {
            let id = Id::unique(("pessoa", &pessoa.username));
            let topo = origem.y + self.deslizes.altura(id, y, &mut self.relogio);
            let linha = Rect::from_min_size(pos2(origem.x, topo), vec2(largura, PESSOA));
            self.linha_pessoa(ui, linha, id, pessoa, jam.is_session_owner);
            y += PESSOA;
        }
        let id = Id::unique("acoes-da-jam");
        let topo = origem.y + self.deslizes.altura(id, y + 6.0, &mut self.relogio);
        let canto = pos2(origem.x + 2.0, topo);
        self.acoes_da_jam(ui, canto, jam.convite(), jam.is_session_owner);
        y + 6.0 + 32.0 + 22.0
    }

    fn linha_pessoa(&mut self, ui: &mut Ui, linha: Rect, id: Id, pessoa: &Membro, dono: bool) {
        let surge = self.deslizes.entrada(id, 0.0, &mut self.relogio);
        let mut p = ui.painter().clone();
        p.multiply_opacity(surge);
        let foto = Rect::from_center_size(linha.left_center() + vec2(16.0, 0.0), Vec2::splat(28.0));
        let url = pessoa.image_url.as_deref();
        self.capas
            .desenhar(&p, foto, 14.0, url, &pessoa.display_name, 1.0);
        let nome = match pessoa.is_current_user {
            true => format!("{} (você)", pessoa.display_name),
            false => pessoa.display_name.clone(),
        };
        let onde = foto.right_center() + vec2(10.0, 0.0);
        let largura = linha.right() - onde.x - if dono { 100.0 } else { 4.0 };
        let (fonte, ancora) = (tema::normal(14.0), Align2::LEFT_CENTER);
        tema::escrever(&p, onde, ancora, &nome, fonte, tema::cores().texto, largura);
        // Só quem abriu a Jam pode tirar alguém.
        if !dono || pessoa.is_current_user {
            return;
        }
        let confirmando = self.expulsar.as_ref().is_some_and(|(quem, em)| {
            *quem == pessoa.username && self.relogio.agora - em < CONFIRMA_EM
        });
        let direita = linha.right_center();
        if confirmando {
            let botao = id.with("confirmar");
            let ancora = Align2::RIGHT_CENTER;
            if tema::botao(ui, direita, ancora, botao, "Expulsar", true).clicked() {
                self.expulsar = None;
                let quem = pessoa.username.clone();
                self.comandar(|n| async move { n.expulsar(&quem).await });
            }
            return;
        }
        let espaco = Rect::from_center_size(direita - vec2(16.0, 0.0), Vec2::splat(32.0));
        let rotulo = format!("Expulsar {} da Jam", pessoa.display_name);
        let botao = BotaoIcone::novo(Icone::Expulsar, &rotulo);
        if botao.mostrar(ui, espaco, id.with("expulsar")).clicked() {
            self.expulsar = Some((pessoa.username.clone(), self.relogio.agora));
        }
    }

    fn secao_sumiram(&mut self, ui: &mut Ui, origem: Pos2, largura: f32, mut y: f32) -> f32 {
        let sumiu = |e: &&Enviada| e.situacao == Situacao::Sumiu;
        let sumiram: Vec<Enviada> = self.visao.enviadas.iter().filter(sumiu).cloned().collect();
        if sumiram.is_empty() {
            return y;
        }
        self.titulo_secao(
            ui,
            origem,
            "sumiram",
            "Sumiram da fila",
            tema::SUMIU,
            &mut y,
        );
        for e in &sumiram {
            let id = Id::unique(("sumiu", e.n));
            let topo = origem.y + self.deslizes.altura(id, y, &mut self.relogio);
            let surge = self.deslizes.entrada(id, 0.0, &mut self.relogio);
            let onde = pos2(origem.x + 24.0 * (1.0 - surge), topo);
            let mut p = ui.painter().clone();
            p.multiply_opacity(surge);
            self.capa_e_textos(&p, onde, largura, &e.faixa);
            let canto = pos2(onde.x + 54.0, topo + LINHA);
            let ancora = Align2::LEFT_TOP;
            let de_novo = tema::botao(
                ui,
                canto,
                ancora,
                id.with("de-novo"),
                "Mandar de novo",
                true,
            );
            let n = e.n;
            if de_novo.clicked() {
                self.comandar(|nucleo| async move { nucleo.reenviar(n).await.map(drop) });
            }
            let ao_lado = de_novo.rect.right_top() + vec2(8.0, 0.0);
            if tema::botao(ui, ao_lado, ancora, id.with("tirar"), "Deixar", false).clicked() {
                self.nucleo.esquecer(n);
            }
            y += LINHA + 40.0;
        }
        y + 18.0
    }

    fn botao_limpar(&mut self, ui: &Ui, direita: Pos2, ha_pedidas: bool) {
        if !ha_pedidas || self.visao.limpando.is_some() {
            return;
        }
        let id = Id::unique("limpar-fila");
        let ancora = Align2::RIGHT_CENTER;
        if tema::texto_botao(ui, direita, ancora, id, "Limpar fila").clicked() {
            let nucleo = self.nucleo.clone();
            self.pedir(nucleo.limpar(), |t, resposta| {
                if let Err(e) = resposta {
                    t.reclamar(e.to_string());
                }
            });
            // Já aparece como limpando, sem esperar a próxima mudança.
            self.versao = None;
        }
    }

    /// Conta a limpeza enquanto ela anda e, no fim, oferece desfazer.
    fn caixa_limpeza(&mut self, ui: &mut Ui, origem: Pos2, largura: f32, y: f32) -> f32 {
        let texto = match (self.visao.limpando, self.visao.tiradas) {
            (Some((_, 0)), _) => "Limpando a fila…".to_string(),
            (Some((feitas, total)), _) => format!("Limpando a fila… {feitas} de {total}"),
            (None, 0) => return y,
            (None, 1) => "1 música saiu da fila.".into(),
            (None, n) => format!("{n} músicas saíram da fila."),
        };
        let id = Id::unique("limpeza");
        let topo = origem.y + self.deslizes.altura(id, y, &mut self.relogio);
        let caixa = Rect::from_min_size(pos2(origem.x, topo), vec2(largura, 50.0));
        let surge = self.deslizes.entrada(id, 0.1, &mut self.relogio);
        let mut p = ui.painter().clone();
        p.multiply_opacity(surge);
        p.rect_filled(caixa, tema::RAIO_CAIXA, tema::cores().realce);
        if let Some((feitas, total)) = self.visao.limpando.filter(|(_, total)| *total > 0) {
            let parte = ui.ctx().animate_value_with_time(
                id.with("parte"),
                feitas as f32 / total as f32,
                0.25,
            );
            let faixa = caixa
                .shrink2(vec2(12.0, 6.0))
                .with_min_y(caixa.bottom() - 9.0);
            p.rect_filled(faixa, 1.5, tema::cores().trilho);
            let cheia = faixa.with_max_x(faixa.left() + faixa.width() * parte);
            p.rect_filled(cheia, 1.5, tema::cores().destaque);
        }
        let onde = caixa.left_center() + vec2(12.0, 0.0);
        let (fonte, ancora) = (tema::normal(12.5), Align2::LEFT_CENTER);
        tema::escrever(
            &p,
            onde,
            ancora,
            &texto,
            fonte,
            tema::cores().texto,
            largura - 120.0,
        );
        if self.visao.limpando.is_none() {
            let direita = caixa.right_center() - vec2(9.0, 0.0);
            let ancora = Align2::RIGHT_CENTER;
            if tema::botao(ui, direita, ancora, id.with("desfazer"), "Desfazer", false).clicked() {
                self.comandar(|n| async move { n.desfazer().await });
            }
        }
        y + 62.0
    }

    /// Enquanto uma música é arrastada, as outras abrem lugar para ela.
    fn soltar_ou_mover(&mut self, ui: &Ui, topo: f32, pedidas: &[Linha]) {
        let Some((n, _)) = self.levando else { return };
        let minhas: Vec<u64> = pedidas.iter().filter_map(|l| l.numero).collect();
        let mouse = ui.input(|i| {
            i.pointer
                .interact_pos()
                .filter(|_| i.pointer.primary_down())
        });
        let (Some(mouse), Some(de)) = (mouse, minhas.iter().position(|m| *m == n)) else {
            self.levando = None;
            return;
        };
        let para = ((mouse.y - topo) / LINHA).floor().max(0.0) as usize;
        let para = para.min(minhas.len() - 1);
        if para != de {
            self.nucleo.mover(n, para);
            self.versao = None;
        }
        self.relogio.mexendo = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn linha_fila(
        &mut self,
        ui: &mut Ui,
        linha: &Linha,
        onde: Pos2,
        base: f32,
        largura: f32,
        ordem: usize,
        tela: Rect,
        agora: &mut HashMap<Id, (Rect, Faixa)>,
    ) {
        let topo = base + self.deslizes.altura(linha.chave, onde.y, &mut self.relogio);
        let espaco = Rect::from_min_size(pos2(onde.x, topo), vec2(largura, LINHA));
        let destino = Destino::NaFila(linha.chave);
        let chegando = self.chegando(&destino);
        let capa = Rect::from_min_size(espaco.min + vec2(2.0, 5.0), Vec2::splat(44.0));
        if chegando.is_some() {
            self.lugares.insert(destino, capa);
        }
        if espaco.intersects(tela) {
            agora.insert(linha.chave, (espaco, linha.faixa.clone()));
        } else {
            return;
        }
        let sentido = match linha.numero {
            Some(_) => Sense::drag(),
            None => Sense::hover(),
        };
        let r = ui.interact(espaco, linha.chave, sentido);
        r.widget_info(|| {
            let rotulo = format!("Na fila: {} · {}", linha.faixa.nome, linha.faixa.artistas);
            WidgetInfo::labeled(Role::ListItem, true, rotulo)
        });
        if let Some(n) = linha.numero {
            // Só depois de mexer de verdade: senão, apertar o botão de tirar já levantaria a linha.
            let origem = ui.input(|i| {
                let origem = i.pointer.press_origin();
                origem.filter(|_| i.pointer.is_decidedly_dragging())
            });
            if r.dragged()
                && self.levando.is_none()
                && let Some(onde) = origem
            {
                self.levando = Some((n, onde.y - espaco.top()));
            }
            if self.levando.is_some_and(|(levada, _)| levada == n) {
                return self.linha_levada(ui, linha, espaco, tela);
            }
        }

        let mut p = ui.painter().clone();
        let forca = if linha.a_caminho { 0.55 } else { 1.0 };
        let forca = ui
            .ctx()
            .animate_value_with_time(linha.chave.with("forca"), forca, 0.3);
        if let Some(t) = chegando.filter(|t| *t < 1.0) {
            // O lugar da capa espera vazio, e o texto sai de trás dela quando ela encosta.
            p.rect_filled(capa, tema::raio_capa(44.0), tema::cores().realce);
            let sai = suave((t - ENCOSTA) / (1.0 - ENCOSTA));
            if t > ENCOSTA {
                let mut p =
                    p.with_clip_rect(p.clip_rect().intersect(espaco.with_min_x(capa.right())));
                p.multiply_opacity(sai * forca);
                let desvio = -70.0 * (1.0 - sai);
                let canto = espaco.min + vec2(desvio, 0.0);
                self.textos_linha(&p, canto, largura, &linha.faixa, tema::cores().texto);
            }
            return;
        }
        let atraso = ordem.min(12) as f32 * 0.028;
        let voou = chegando.is_some();
        let surge = match voou {
            true => 1.0,
            false => self
                .deslizes
                .entrada(linha.chave, atraso, &mut self.relogio),
        };
        p.multiply_opacity(surge * forca);
        let canto = espaco.min - vec2(16.0 * (1.0 - surge), 0.0);
        let sobra = match linha.minha || linha.numero.is_some() {
            true => 30.0,
            false if linha.faixa.duracao_ms > 0 => 42.0,
            false => 0.0,
        };
        let em_cima = ui.ctx().animate_bool_with_time(
            linha.chave.with("em cima"),
            r.contains_pointer(),
            0.14,
        );
        if em_cima > 0.0 {
            let fundo = espaco.expand2(vec2(6.0, 0.0));
            p.rect_filled(
                fundo,
                tema::RAIO_LINHA,
                tema::cores().escolhido.gamma_multiply(em_cima),
            );
        }
        let url = linha.faixa.capa.as_deref();
        let capa = capa.translate(canto - espaco.min);
        let zoom = 1.0 + 0.09 * em_cima;
        self.capas.desenhar(
            &p,
            capa,
            tema::raio_capa(44.0),
            url,
            &linha.faixa.nome,
            zoom,
        );
        self.textos_linha(
            &p,
            canto,
            largura - sobra,
            &linha.faixa,
            tema::cores().texto,
        );
        if let Some(n) = linha.numero {
            let espaco =
                Rect::from_center_size(espaco.right_center() - vec2(14.0, 0.0), Vec2::splat(28.0));
            let rotulo = format!("Tirar da fila: {}", linha.faixa.nome);
            let mut botao = BotaoIcone::novo(Icone::Fechar, &rotulo);
            botao.lado = 15.0;
            if botao
                .mostrar(ui, espaco, linha.chave.with("tirar"))
                .clicked()
            {
                self.nucleo.tirar(n);
                self.versao = None;
            }
        } else if linha.minha
            && let Some(eu) = &self.eu
        {
            let centro = espaco.right_center() - vec2(13.0, 0.0);
            let foto = Rect::from_center_size(centro, Vec2::splat(22.0));
            self.capas
                .desenhar(&p, foto, 11.0, eu.foto.as_deref(), &eu.nome, 1.0);
        } else if sobra > 0.0 {
            let onde = espaco.right_center() - vec2(4.0, 0.0);
            let (fonte, ancora) = (tema::normal(12.5), Align2::RIGHT_CENTER);
            let tempo = minutos(linha.faixa.duracao_ms);
            tema::escrever(
                &p,
                onde,
                ancora,
                &tempo,
                fonte,
                tema::cores().secundario,
                40.0,
            );
        }
    }

    /// A linha que a pessoa está segurando acompanha o mouse, por cima das outras.
    fn linha_levada(&self, ui: &Ui, linha: &Linha, espaco: Rect, tela: Rect) {
        let mouse = ui.input(|i| i.pointer.interact_pos());
        let (Some(mouse), Some((_, segurada))) = (mouse, self.levando) else {
            return;
        };
        let topo = mouse.y - segurada;
        let topo = topo.clamp(tela.top(), (tela.bottom() - LINHA).max(tela.top()));
        let onde = Rect::from_min_size(pos2(espaco.left(), topo), espaco.size());
        let camada = LayerId::new(Order::Foreground, Id::unique("linha-levada"));
        let p = ui.ctx().layer_painter(camada);
        p.rect_filled(
            onde.expand2(vec2(4.0, 0.0)),
            tema::RAIO_LINHA,
            tema::cores().botao,
        );
        self.capa_e_textos(&p, onde.min, onde.width(), &linha.faixa);
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }

    fn textos_linha(
        &self,
        p: &eframe::egui::Painter,
        canto: Pos2,
        largura: f32,
        faixa: &Faixa,
        cor: Color32,
    ) {
        let texto = canto + vec2(56.0, LINHA / 2.0);
        let largura = largura - 58.0;
        let ancora = Align2::LEFT_CENTER;
        let (nome, embaixo) = (texto - vec2(0.0, 9.0), texto + vec2(0.0, 9.0));
        tema::escrever(
            p,
            nome,
            ancora,
            &faixa.nome,
            tema::medio(14.0),
            cor,
            largura,
        );
        let (fonte, cor) = (tema::normal(12.5), tema::cores().secundario);
        tema::escrever(p, embaixo, ancora, &faixa.artistas, fonte, cor, largura);
    }

    pub(super) fn capa_e_textos(
        &self,
        p: &eframe::egui::Painter,
        canto: Pos2,
        largura: f32,
        faixa: &Faixa,
    ) {
        let capa = Rect::from_min_size(canto + vec2(2.0, 5.0), Vec2::splat(44.0));
        let url = faixa.capa.as_deref();
        self.capas
            .desenhar(p, capa, tema::raio_capa(44.0), url, &faixa.nome, 1.0);
        self.textos_linha(p, canto, largura, faixa, tema::cores().texto);
    }

    /// Compara com o quadro anterior: quem saiu vai para o player, cai ou desliza para fora.
    fn quem_saiu(&mut self, agora: HashMap<Id, (Rect, Faixa)>) {
        let antes = std::mem::replace(&mut self.linhas_antes, agora);
        if self.relogio.parado {
            return;
        }
        // Rolar a lista tira linhas da tela sem que elas saiam da fila.
        let ainda: HashSet<&str> = (self.visao.proximas.iter().map(|p| p.faixa.uri.as_str()))
            .chain(self.visao.enviadas.iter().map(|e| e.faixa.uri.as_str()))
            .collect();
        let limpando = self.visao.limpando.is_some() || self.visao.tiradas > 0;
        let desde = self.relogio.agora;
        let mut foi_tocar = false;
        for (chave, (onde, faixa)) in antes {
            if self.linhas_antes.contains_key(&chave) {
                continue;
            }
            let tocando = self.visao.tocando.as_ref();
            if !foi_tocar && tocando.is_some_and(|t| t.faixa.mesma_que(&faixa)) {
                foi_tocar = true;
                let capa = Rect::from_min_size(onde.min + vec2(2.0, 5.0), Vec2::splat(44.0));
                let voo = Voo::novo(faixa.capa, faixa.nome, capa, Destino::Tocando, desde);
                self.voos.retain(|v| v.para != Destino::Tocando);
                self.voos.push(voo);
            } else if !ainda.contains(faixa.uri.as_str()) {
                let saida = match limpando {
                    true => Saida::Cai,
                    false => Saida::ParaOLado,
                };
                self.fantasmas.push(Fantasma {
                    faixa,
                    onde,
                    desde,
                    saida,
                });
            }
        }
    }

    fn mostrar_fantasmas(&mut self, ui: &Ui, painel: Rect) {
        let mut fantasmas = std::mem::take(&mut self.fantasmas);
        fantasmas.retain(|f| {
            let duracao = match f.saida {
                Saida::Cai => 0.56,
                Saida::ParaOLado => 0.32,
            };
            let t = self.relogio.passo(f.desde, duracao);
            if t >= 1.0 {
                return false;
            }
            let desvio = match f.saida {
                // Dá um pulinho antes de cair.
                Saida::Cai if t < 0.25 => vec2(0.0, -6.0 * (t / 0.25)),
                Saida::Cai => vec2(10.0 * t, -6.0 + 120.0 * ((t - 0.25) / 0.75).powi(2)),
                Saida::ParaOLado => vec2(70.0 * movimento::suave(t), 0.0),
            };
            let mut p = ui.painter_at(painel);
            p.multiply_opacity(0.9 * (1.0 - t));
            let largura = f.onde.width();
            self.capa_e_textos(&p, f.onde.min + desvio, largura, &f.faixa);
            true
        });
        self.fantasmas = fantasmas;
    }
}

/// Mandada e ainda não vista na fila, ou que a última leitura não mostrou: a fila da Jam pisca,
/// e a linha não pode piscar junto.
fn esperando(e: &Enviada) -> bool {
    match e.situacao {
        Situacao::Enviada => true,
        Situacao::NaFila => e.faltas > 0,
        _ => false,
    }
}
