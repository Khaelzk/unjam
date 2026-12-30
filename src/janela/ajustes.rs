//! A página dos painéis flutuantes: cada um desenhado de verdade. As opções dele só abrem quando a
//! pessoa quer, e a explicação de cada uma, quando o mouse para em cima do nome.
use super::Tela;
use super::inicio::MARGEM;
use super::paineis::{self, Modelo, exemplos};
use super::tema::{self, cores, medio, normal};
use crate::preferencias::paineis::{
    Andamento, Fundo, Lugar, Paineis, Ponta, Rodinha, Seguir, Volume,
};
use eframe::egui::{
    Align2, CursorIcon, FontId, Id, Pos2, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, emath::Rot2, pos2, vec2,
};
use std::ops::RangeInclusive;

const LINHA: f32 = 44.0;
const VAO: f32 = 6.0;
const FOLGA: f32 = 20.0;
/// O espaço em volta do painel de exemplo.
const PALCO: f32 = 22.0;
const MAIS_LARGA: f32 = 760.0;
/// O espaço da chave de ligar, no fim da linha.
const CHAVE: f32 = 60.0;
/// O espaço do "i" ao lado de um nome, e o do botão que abre as opções.
const DO_SINAL: f32 = 24.0;
const PERSONALIZAR: f32 = 138.0;
const VIDRO: &str = "Deixa ver, embaçado, o que está atrás. Só funciona com os efeitos de \
    transparência do Windows ligados.";

impl Tela {
    /// Desenha a página inteira e devolve onde ela termina.
    pub(super) fn ajustes(&mut self, ui: &mut Ui, origem: Pos2, largura: f32) -> f32 {
        let pagina = largura;
        let largura = (pagina - 2.0 * MARGEM).min(MAIS_LARGA);
        // Numa janela larga, sobra o mesmo tanto dos dois lados.
        let canto = origem + vec2(((pagina - largura) / 2.0).round(), 0.0);
        let (ancora, cor) = (Align2::LEFT_CENTER, cores().texto);
        let titulo = canto + vec2(0.0, 30.0);
        let p = ui.painter();
        let (nome, fonte) = ("Painéis flutuantes", tema::titulo(30.0));
        tema::escrever(p, titulo, ancora, nome, fonte, cor, largura);
        let texto = "Aparecem por cima dos outros programas, mesmo com o Unjam minimizado.";
        let onde = canto + vec2(0.0, 56.0);
        let apagado = cores().secundario;
        let r = tema::paragrafo(p, onde, texto, normal(14.0), apagado, largura, 2);

        let mut novo = self.preferencias.paineis.clone();
        let mut mexe = Mexe {
            onde: Rect::from_min_size(pos2(canto.x, r.bottom() + 20.0), vec2(largura, 0.0)),
            mudou: false,
            soltou: false,
            exemplo: None,
            cartao: "",
        };
        self.da_musica(ui, &mut mexe, &mut novo);
        self.do_a_seguir(ui, &mut mexe, &mut novo);
        self.das_travas(ui, &mut mexe, &mut novo);
        self.do_volume(ui, &mut mexe, &mut novo);
        self.do_widget(ui, &mut mexe, &mut novo);
        self.das_ondas(ui, &mut mexe, &mut novo);
        self.da_miniatura(ui, &mut mexe, &mut novo);
        self.de_todos(ui, &mut mexe, &mut novo);

        if mexe.mudou {
            self.preferencias.paineis = novo;
            self.nucleo.espiar(self.preferencias.paineis.acompanham());
            self.paineis.escolher(&self.preferencias);
        }
        if mexe.soltou {
            self.guardar_preferencias();
        }
        if let Some(modelo) = mexe.exemplo {
            self.paineis.exemplo(modelo);
        }
        mexe.onde.top() + 24.0
    }

    /// Um cartão com o painel desenhado em cima e as opções embaixo.
    fn cartao_de_ajustes(
        &self,
        ui: &mut Ui,
        mexe: &mut Mexe,
        nome: &'static str,
        exemplo: Option<(Vec2, Option<Modelo>)>,
        desenhar: impl FnOnce(&mut Ui),
        opcoes: impl FnOnce(&mut Ui, &mut Mexe),
    ) {
        let fundo = ui.painter().add(eframe::egui::Shape::Noop);
        let cartao = mexe.onde;
        let mut y = cartao.top();
        if let Some((tamanho, modelo)) = exemplo {
            let palco = Rect::from_min_size(
                pos2(cartao.left(), y),
                vec2(cartao.width(), tamanho.y + 2.0 * PALCO),
            );
            // O espaço embaixo do exemplo já separa ele do nome.
            y = palco.bottom() - PALCO;
            if ui.is_rect_visible(palco) {
                let id = Id::unique(("palco", nome));
                let dentro = Rect::from_center_size(palco.center(), tamanho);
                let escopo = UiBuilder::new().max_rect(dentro).id_salt(id);
                desenhar(&mut ui.new_child(escopo));
                self.no_palco(ui, mexe, palco, id, nome, modelo);
            }
        }
        mexe.onde = Rect::from_min_size(
            pos2(cartao.left() + FOLGA, y + 10.0),
            vec2(cartao.width() - 2.0 * FOLGA, 0.0),
        );
        mexe.cartao = nome;
        let forca = ui.opacity();
        opcoes(ui, mexe);
        ui.set_opacity(forca);
        let fim = mexe.onde.top() + 10.0;
        let inteiro = cartao.with_max_y(fim);
        let forma =
            eframe::egui::epaint::RectShape::filled(inteiro, tema::RAIO_CAIXA, exemplos::chao());
        ui.painter().set(fundo, forma);
        mexe.onde = Rect::from_min_size(pos2(cartao.left(), fim + 16.0), cartao.size());
    }

    /// O exemplo inteiro é um botão que mostra o painel no lugar de verdade.
    fn no_palco(
        &self,
        ui: &Ui,
        mexe: &mut Mexe,
        palco: Rect,
        id: Id,
        nome: &str,
        modelo: Option<Modelo>,
    ) {
        let Some(modelo) = modelo else {
            // Cobre o desenho, para os botões dele não responderem.
            ui.interact(palco, id, Sense::click());
            return;
        };
        let r = ui.interact(palco, id, Sense::click());
        let rotulo = format!("Mostrar na tela: {nome}");
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &rotulo));
        tema::foco(ui.painter(), &r, tema::RAIO_CAIXA);
        let r = r.on_hover_text("Mostrar na tela");
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            mexe.exemplo = Some(modelo);
        }
    }

    fn cena(&self, o: &Paineis) -> exemplos::Cena {
        exemplos::Cena::nova(&self.visao, o.cor_da_capa)
    }

    fn da_musica(&self, ui: &mut Ui, mexe: &mut Mexe, tudo: &mut Paineis) {
        let cena = self.cena(tudo);
        let antes = tudo.musica.clone();
        let exemplo = Some((exemplos::tamanho_da_musica(&antes), Some(Modelo::Musica)));
        let desenhar = |ui: &mut Ui| exemplos::musica(ui, &self.capas, &self.foto, &cena, &antes);
        let o = &mut tudo.musica;
        self.cartao_de_ajustes(ui, mexe, "Painel de música", exemplo, desenhar, |ui, m| {
            let quando = "Aparece quando você usa as teclas de mídia ou muda o volume.";
            if !m.titulo(ui, quando, &mut o.ligado) {
                return;
            }
            m.lugar(ui, &mut o.lugar);
            let fundos = [
                ("Nenhum", Fundo::Nenhum),
                ("Brilho de Capa", Fundo::BrilhoDaCapa),
                ("Brilho Ascendente", Fundo::BrilhoAscendente),
                ("Desfoque", Fundo::Desfoque),
            ];
            let explica = "Pinta o fundo do painel com as cores da capa.";
            m.fichas(ui, "Fundo", explica, &fundos, &mut o.fundo);
            let explica = "Um painel menor, sem os botões de repetir e aleatório.";
            m.chave(ui, "Layout compacto", explica, &mut o.compacto);
            let explica = "Mostra em que parte da música você está. Dá para arrastar.";
            m.chave(ui, "Barra de posição", explica, &mut o.posicao);
            if !o.compacto {
                let explica = "Repete a lista ou só esta música.";
                m.chave(ui, "Botão de repetir", explica, &mut o.repetir);
                let explica = "Toca a lista fora de ordem.";
                m.chave(ui, "Botão de aleatório", explica, &mut o.aleatorio);
                let explica = "O nome e a foto do programa que está tocando, no canto do painel.";
                m.chave(ui, "Mostrar quem está tocando", explica, &mut o.quem_toca);
            }
            let explica = "Desligado, eles ficam encostados na capa.";
            let nome = "Centralizar o nome e o artista";
            m.chave(ui, nome, explica, &mut o.centralizado);
            m.chave(ui, "Fundo de vidro", VIDRO, &mut o.vidro);
            let explica = "Mudar o volume não abre mais o painel.";
            m.chave(ui, "Só com as teclas de mídia", explica, &mut o.sem_volume);
            let explica = "O painel só some quando você clica no botão de fechar.";
            m.chave(ui, "Sempre visível", explica, &mut o.sempre);
            if !o.sempre {
                m.segundos(ui, &mut o.duracao);
            }
        });
    }

    fn do_a_seguir(&self, ui: &mut Ui, mexe: &mut Mexe, tudo: &mut Paineis) {
        let cena = self.cena(tudo);
        let tamanho = exemplos::tamanho_do_a_seguir(&self.ctx, &self.capas, &self.foto, &cena);
        let desenhar = |ui: &mut Ui| exemplos::a_seguir(ui, &self.capas, &self.foto, &cena);
        let exemplo = Some((tamanho, Some(Modelo::Seguir)));
        let antes = tudo.lugar_do_a_seguir();
        let Seguir {
            ligado,
            lugar,
            duracao,
            vidro,
        } = &mut tudo.seguir;
        self.cartao_de_ajustes(ui, mexe, "A seguir", exemplo, desenhar, |ui, m| {
            let quando = "Aparece quando a música troca e o Unjam não está na frente.";
            if m.titulo(ui, quando, ligado) {
                let mut novo = antes;
                m.lugar(ui, &mut novo);
                if novo != antes {
                    *lugar = Some(novo);
                }
                m.chave(ui, "Fundo de vidro", VIDRO, vidro);
                m.segundos(ui, duracao);
            }
        });
    }

    fn das_travas(&self, ui: &mut Ui, mexe: &mut Mexe, tudo: &mut Paineis) {
        let cena = self.cena(tudo);
        let antes = tudo.travas.clone();
        let tamanho = exemplos::tamanho_das_travas(&self.ctx, &antes);
        let desenhar = |ui: &mut Ui| exemplos::travas(ui, &self.capas, &self.foto, &cena, &antes);
        let exemplo = Some((tamanho, Some(Modelo::Travas)));
        let o = &mut tudo.travas;
        let nome = "Caps Lock e outras teclas";
        self.cartao_de_ajustes(ui, mexe, nome, exemplo, desenhar, |ui, m| {
            let quando = "Um aviso rápido quando você aperta uma destas teclas. Bom para teclado \
                sem luzinha.";
            if !m.titulo(ui, quando, &mut o.ligado) {
                return;
            }
            let explica = "A tecla que deixa tudo em MAIÚSCULAS.";
            m.chave(ui, "Avisar do Caps Lock", explica, &mut o.caps);
            let explica = "A tecla que liga e desliga os números do lado direito do teclado.";
            m.chave(ui, "Avisar do Num Lock", explica, &mut o.num);
            let explica = "Uma tecla antiga que quase nada usa. No Excel, faz as setas rolarem a \
                planilha.";
            m.chave(ui, "Avisar do Scroll Lock", explica, &mut o.scroll);
            let explica = "Em alguns programas, essa tecla faz o que você digita apagar o que vem \
                depois. O aviso só mostra que ela foi apertada.";
            m.chave(ui, "Avisar do Insert", explica, &mut o.insert);
            m.lugar(ui, &mut o.lugar);
            let explica = "Deixa o aviso mais fácil de ler.";
            m.chave(ui, "Letra e cadeado mais grossos", explica, &mut o.negrito);
            let explica = "O cadeado abre e fecha se mexendo. Desligado, ele troca de uma vez.";
            m.chave(ui, "Cadeado animado", explica, &mut o.animado);
            m.chave(ui, "Fundo de vidro", VIDRO, &mut o.vidro);
            m.segundos(ui, &mut o.duracao);
        });
    }

    fn do_volume(&self, ui: &mut Ui, mexe: &mut Mexe, tudo: &mut Paineis) {
        let cena = self.cena(tudo);
        let antes = tudo.volume.clone();
        let tamanho = exemplos::tamanho_do_volume(&antes);
        let desenhar = |ui: &mut Ui| exemplos::volume(ui, &self.capas, &self.foto, &cena, &antes);
        let exemplo = Some((tamanho, Some(Modelo::Volume)));
        let Volume {
            ligado,
            duracao,
            com_a_musica,
            mixer,
            realcar,
            atalho,
            vidro,
        } = &mut tudo.volume;
        self.cartao_de_ajustes(ui, mexe, "Painel de volume", exemplo, desenhar, |ui, m| {
            let quando = "Aparece quando o volume do computador muda, no lugar do aviso do \
                Windows.";
            if !m.titulo(ui, quando, ligado) {
                return;
            }
            let explica = "Quando os dois estão na tela, um fica encostado no outro, na mesma \
                largura.";
            m.chave(ui, "Juntar com o painel de música", explica, com_a_musica);
            let explica = "Uma setinha no painel abre a lista de programas, e dá para mudar o \
                volume de um sem mexer nos outros.";
            m.chave(ui, "Volume de cada programa", explica, mixer);
            if *mixer {
                let explica = "Na lista, pinta os programas que estão fazendo som agora.";
                m.chave(ui, "Destacar quem está com som", explica, realcar);
                let explica = "Aperte as três teclas juntas para abrir a lista de programas.";
                m.chave(ui, "Abrir a lista com Ctrl+Alt+V", explica, atalho);
            }
            m.chave(ui, "Fundo de vidro", VIDRO, vidro);
            m.segundos(ui, duracao);
        });
    }

    fn do_widget(&self, ui: &mut Ui, mexe: &mut Mexe, tudo: &mut Paineis) {
        let cena = self.cena(tudo);
        let antes = tudo.clone();
        let largura = mexe.onde.width();
        let exemplo = Some((vec2(largura, exemplos::ALTURA_DA_BARRA), None));
        let desenhar = |ui: &mut Ui| exemplos::widget(ui, &self.capas, &self.foto, &cena, &antes);
        let o = &mut tudo.barra;
        let nome = "Música na barra de tarefas";
        self.cartao_de_ajustes(ui, mexe, nome, exemplo, desenhar, |ui, m| {
            let quando = "A capa e o nome da música dentro da barra do Windows. Clique neles para \
                abrir o painel de música.";
            if !m.titulo(ui, quando, &mut o.ligado) {
                return;
            }
            m.parte(ui, "Lugar", "");
            let pontas = [
                ("No começo", Ponta::Comeco),
                ("No meio", Ponta::Meio),
                ("No fim", Ponta::Fim),
            ];
            let explica = "Numa barra em pé, o começo é em cima e o fim é embaixo.";
            m.fichas(ui, "Posição na barra", explica, &pontas, &mut o.ponta);
            let explica = "Empurra para a direita ou para a esquerda. Na barra em pé, para baixo \
                ou para cima.";
            let faixa = -400..=400;
            m.numero(ui, "Ajuste fino", explica, &mut o.empurrar, faixa, " px");
            let explica = "Se a barra tem o botão de tempo e notícias, a música fica ao lado dele.";
            let nome = "Não cobrir o tempo e as notícias";
            m.chave(ui, nome, explica, &mut o.desviar);

            m.parte(ui, "Controles", "");
            let rodinhas = [
                ("Nenhum", Rodinha::Nada),
                ("Do computador", Rodinha::DoPc),
                ("Só do Unjam", Rodinha::DoUnjam),
            ];
            let explica = "Qual volume muda quando você gira a rodinha com o mouse em cima da \
                música.";
            let nome = "Volume na rodinha do mouse";
            m.fichas(ui, nome, explica, &rodinhas, &mut o.rodinha);
            let explica = "Dá para mexer na música direto da barra.";
            let nome = "Botões de voltar, tocar e pular";
            m.chave(ui, nome, explica, &mut o.controles);
            if o.controles {
                let explica = "Desligado, os botões ficam no fim.";
                m.chave(ui, "Botões antes da capa", explica, &mut o.controles_antes);
            }

            m.parte(ui, "Aparência", "");
            let andamentos = [
                ("Não mostrar", Andamento::Nenhum),
                ("Linha embaixo", Andamento::Linha),
                ("Em volta da capa", Andamento::NaCapa),
            ];
            let explica = "Um risco que vai enchendo com a música. A linha embaixo não aparece na \
                barra em pé.";
            let nome = "Quanto já tocou";
            m.fichas(ui, nome, explica, &andamentos, &mut o.andamento);
            let explica = "Pinta o fundo com as cores da capa da música.";
            m.chave(ui, "Capa borrada no fundo", explica, &mut o.desfoque);
            let explica = "A foto do gato, bem pequena, no canto da capa.";
            m.chave(ui, "Gatinho do Unjam na capa", explica, &mut o.gato);
            let explica = "Com a música pausada, a capa fica apagada, com o sinal de pausa em \
                cima.";
            m.chave(ui, "Sinal de pausa na capa", explica, &mut o.aviso_de_pausa);

            let explica = "Numa barra em pé só cabe a capa: o nome não aparece, e estas opções não \
                mudam nada.";
            m.parte(ui, "Nome da música", explica);
            let explica = "Desligado, o espaço cresce e encolhe conforme o nome.";
            m.chave(ui, "Sempre do mesmo tamanho", explica, &mut o.largura_fixa);
            let explica = "O nome da próxima música entra deslizando.";
            m.chave(ui, "Animar a troca de música", explica, &mut o.animado);
            let explica = "Quando o nome não cabe, ele anda para dar para ler inteiro.";
            m.chave(ui, "Nome comprido andando", explica, &mut o.letreiro);
            if o.letreiro {
                let explica = "Desligado, o nome vai até o fim e volta.";
                let nome = "Andar sempre para o mesmo lado";
                m.chave(ui, nome, explica, &mut o.sem_fim);
                let mut ritmo = o.ritmo as i32;
                let explica = "Quanto maior, mais rápido ele anda.";
                m.numero(ui, "Velocidade do nome", explica, &mut ritmo, 5..=100, "");
                o.ritmo = ritmo as u32;
            }

            m.parte(ui, "Sumir da barra", "");
            let explica = "Some logo depois da pausa e volta quando a música volta.";
            m.chave(ui, "Quando eu pausar", explica, &mut o.some_na_pausa);
            let explica = "Desligado, fica uma notinha musical no lugar da capa.";
            m.chave(ui, "Quando não tem música", explica, &mut o.some_sem_musica);
        });
    }

    fn das_ondas(&self, ui: &mut Ui, mexe: &mut Mexe, tudo: &mut Paineis) {
        let cena = self.cena(tudo);
        let antes = tudo.ondas.clone();
        let exemplo = Some((exemplos::TAMANHO_DAS_ONDAS, None));
        let desenhar = |ui: &mut Ui| exemplos::ondas(ui, &self.capas, &self.foto, &cena, &antes);
        let o = &mut tudo.ondas;
        self.cartao_de_ajustes(ui, mexe, "Ondas do som", exemplo, desenhar, |ui, m| {
            let quando = "Barrinhas que dançam com o som do computador, ao lado da música na barra \
                de tarefas. Só aparecem se ela estiver ligada.";
            if !m.titulo(ui, quando, &mut o.ligado) {
                return;
            }
            for (nome, explica, valor, faixa) in [
                (
                    "Quantas barrinhas",
                    "Quanto mais, mais fininhas elas ficam.",
                    &mut o.quantas,
                    4..=20,
                ),
                (
                    "Sensibilidade",
                    "Quanto maior, mais elas se mexem com som baixo.",
                    &mut o.sensibilidade,
                    1..=3,
                ),
                (
                    "Som para chegar no topo",
                    "Quanto maior, mais alto o som precisa estar para elas subirem até o fim.",
                    &mut o.pico,
                    1..=3,
                ),
            ] {
                let mut novo = *valor as i32;
                m.numero(ui, nome, explica, &mut novo, faixa, "");
                *valor = novo as u32;
            }
            let explica = "Desligado, elas ficam depois da capa e do nome.";
            m.chave(ui, "Ondas antes da música", explica, &mut o.antes);
            let explica = "Elas saem do meio. Desligado, crescem para um lado só.";
            let nome = "Crescer para os dois lados";
            m.chave(ui, nome, explica, &mut o.centralizadas);
            let explica = "A barrinha sem som vira um risquinho em vez de sumir.";
            m.chave(ui, "Deixar um risquinho", explica, &mut o.linha_de_base);
            if o.linha_de_base {
                let explica = "Se nada estiver com som, o risquinho some também.";
                m.chave(
                    ui,
                    "Sumir no silêncio total",
                    explica,
                    &mut o.esconder_linha,
                );
            }
            let explica = "Um atalho para mudar estas opções.";
            let nome = "Clicar nas ondas abre esta página";
            m.chave(ui, nome, explica, &mut o.clicavel);
        });
    }

    fn da_miniatura(&self, ui: &mut Ui, mexe: &mut Mexe, tudo: &mut Paineis) {
        let cena = self.cena(tudo);
        let desenhar = |ui: &mut Ui| exemplos::miniatura(ui, &self.capas, &self.foto, &cena);
        let exemplo = Some((exemplos::TAMANHO_DA_MINIATURA, None));
        let ligado = &mut tudo.miniatura.ligado;
        let nome = "Mouse no ícone do Unjam";
        self.cartao_de_ajustes(ui, mexe, nome, exemplo, desenhar, |ui, m| {
            let explica = "A música e os botões de voltar, tocar e pular, quando o mouse para no \
                ícone do Unjam na barra de tarefas. Desligado, aparece a janela em miniatura.";
            m.so_a_chave(ui, explica, ligado);
        });
    }

    fn de_todos(&self, ui: &mut Ui, mexe: &mut Mexe, tudo: &mut Paineis) {
        let nome = "Todos os painéis";
        self.cartao_de_ajustes(ui, mexe, nome, None, |_| {}, |ui, m| {
            if !m.nome(ui, "O que muda aqui vale para todos os de cima.") {
                return;
            }
            let velocidades = Paineis::VELOCIDADES.map(|(nome, _)| nome);
            let velocidades: Vec<_> = velocidades.into_iter().zip(0..).collect();
            let explica = "Quanto um painel demora para entrar e sair da tela.";
            let nome = "Velocidade da animação";
            m.fichas(ui, nome, explica, &velocidades, &mut tudo.velocidade);
            let curvas: Vec<_> = Paineis::CURVAS.into_iter().zip(0..).collect();
            let explica = "Se o painel chega de uma vez ou vai parando devagarinho.";
            m.fichas(ui, "Freada da animação", explica, &curvas, &mut tudo.curva);
            let telas = paineis::quantas_telas();
            if telas > 1 {
                let nomes: Vec<String> = (1..=telas).map(|i| format!("Monitor {i}")).collect();
                let nomes: Vec<_> = nomes.iter().map(String::as_str).zip(0..).collect();
                let explica = "Onde os painéis aparecem. O Monitor 1 é o principal.";
                m.fichas(ui, "Em qual monitor", explica, &nomes, &mut tudo.tela);
            }
            let antes = (f32::from(tudo.cobertura) / 2.55).round() as i32;
            let mut cobertura = antes;
            let explica = "Em 0% dá para ver bem o que está atrás do vidro. Em 100% não dá para \
                ver nada.";
            let nome = "Cor por cima do vidro";
            m.numero(ui, nome, explica, &mut cobertura, 0..=100, "%");
            if cobertura != antes {
                tudo.cobertura = (cobertura as f32 * 2.55).round() as u8;
            }
            let explica = "Os detalhes coloridos usam a cor da capa da música, e não a do tema.";
            m.chave(ui, "Usar a cor da capa", explica, &mut tudo.cor_da_capa);
            let explica = "Nenhum painel aparece por cima de um jogo em tela cheia. Jogo em janela \
                sem borda não conta.";
            m.chave(ui, "Não atrapalhar jogos", explica, &mut tudo.respeitar_jogos);
        });
    }
}

/// Põe uma opção embaixo da outra e anota o que a pessoa mexeu.
struct Mexe {
    /// Onde entra a próxima.
    onde: Rect,
    mudou: bool,
    /// Já dá para guardar: ninguém está arrastando nada.
    soltou: bool,
    exemplo: Option<Modelo>,
    /// O nome do cartão que está sendo feito.
    cartao: &'static str,
}

impl Mexe {
    fn linha(&mut self, altura: f32) -> Rect {
        let linha = Rect::from_min_size(self.onde.min, vec2(self.onde.width(), altura));
        self.onde = self.onde.translate(vec2(0.0, altura));
        linha
    }

    fn mexeu(&mut self) {
        (self.mudou, self.soltou) = (true, true);
    }

    /// Cada opção tem o seu, mesmo que outro cartão tenha uma de mesmo nome.
    fn id(&self, nome: &str) -> Id {
        Id::unique(("ajuste", self.cartao, nome))
    }

    /// O nome de uma opção, numa linha limpa. `sobra` é o espaço que fica livre à direita. Devolve
    /// a linha e onde o nome ficou nela.
    fn escrito(
        &mut self,
        ui: &Ui,
        nome: &str,
        fonte: FontId,
        sobra: f32,
        altura: f32,
    ) -> (Rect, Rect) {
        let linha = self.linha(altura);
        let (onde, ancora) = (linha.left_center(), Align2::LEFT_CENTER);
        let (largura, cor) = (linha.width() - sobra - DO_SINAL, cores().texto);
        let r = tema::escrever(ui.painter(), onde, ancora, nome, fonte, cor, largura);
        (linha, r)
    }

    /// Com o mouse na linha surge um "i" ao lado do nome; parado no nome, a explicação. Vem depois
    /// do que se clica na linha, senão o egui não vê o mouse aqui.
    fn explicar(&self, ui: &Ui, (linha, escrito): (Rect, Rect), nome: &str, explica: &str) {
        if explica.is_empty() || !ui.is_rect_visible(linha) {
            return;
        }
        let id = self.id(nome).with("explica");
        let zona = linha.with_max_x(escrito.right() + DO_SINAL);
        let r = ui.interact(zona, id, Sense::hover());
        let perto = ui.rect_contains_pointer(linha);
        let quanto = ui.ctx().animate_bool_with_time(id, perto, 0.12);
        if quanto > 0.0 {
            let cor = match r.hovered() {
                true => cores().texto,
                false => cores().secundario,
            };
            let centro = pos2(escrito.right() + 15.0, linha.center().y);
            tema::sinal(ui.painter(), centro, cor.gamma_multiply(quanto));
        }
        tema::balao(r, explica);
    }

    /// O nome do cartão, com a chave que liga o painel. Devolve se é para mostrar as opções dele.
    fn titulo(&mut self, ui: &mut Ui, explica: &str, valor: &mut bool) -> bool {
        let (nome, sobra) = (self.cartao, CHAVE + PERSONALIZAR);
        let onde = self.escrito(ui, nome, tema::forte(17.0), sobra, 56.0);
        self.interruptor(ui, onde.0, nome, explica, valor);
        self.explicar(ui, onde, nome, explica);
        *valor && self.personalizar(ui, onde.0.with_max_x(onde.0.right() - CHAVE))
    }

    /// O nome de um cartão que só liga e desliga.
    fn so_a_chave(&mut self, ui: &Ui, explica: &str, valor: &mut bool) {
        let nome = self.cartao;
        let onde = self.escrito(ui, nome, tema::forte(17.0), CHAVE, 56.0);
        self.interruptor(ui, onde.0, nome, explica, valor);
        self.explicar(ui, onde, nome, explica);
    }

    /// O nome de um cartão que não se desliga.
    fn nome(&mut self, ui: &mut Ui, explica: &str) -> bool {
        let nome = self.cartao;
        let onde = self.escrito(ui, nome, tema::forte(17.0), PERSONALIZAR, 56.0);
        self.explicar(ui, onde, nome, explica);
        self.personalizar(ui, onde.0)
    }

    /// O botão que abre e fecha as opções do cartão, no fim de `linha`. Devolve se estão abertas.
    fn personalizar(&mut self, ui: &mut Ui, linha: Rect) -> bool {
        let id = self.id("Personalizar");
        let mut aberto = ui.data(|d| d.get_temp(id)).unwrap_or(false);
        let onde = Rect::from_min_max(
            pos2(linha.right() - PERSONALIZAR + 8.0, linha.center().y - 15.0),
            pos2(linha.right(), linha.center().y + 15.0),
        );
        if ui.is_rect_visible(onde) {
            let r = ui.interact(onde, id, Sense::click());
            let rotulo = format!("Personalizar: {}", self.cartao);
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, aberto, &rotulo));
            if r.clicked() {
                aberto = !aberto;
                ui.data_mut(|d| d.insert_temp(id, aberto));
            }
            let p = ui.painter();
            let (fundo, cor) = match (r.hovered(), aberto) {
                (true, _) => (cores().botao_realce, cores().texto),
                (_, true) => (cores().botao, cores().texto),
                _ => (cores().botao, cores().secundario),
            };
            p.rect_filled(onde, 15.0, fundo);
            let (texto, ancora) = (onde.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER);
            tema::escrever(p, texto, ancora, "Personalizar", medio(13.0), cor, 90.0);
            let virou = ui.ctx().animate_bool_with_time(id, aberto, 0.16);
            let volta = Rot2::from_angle(std::f32::consts::PI * virou);
            let centro = pos2(onde.right() - 17.0, onde.center().y);
            let ponta = |x: f32, y: f32| centro + volta * vec2(x, y);
            let seta = vec![ponta(-4.0, -2.0), ponta(0.0, 2.0), ponta(4.0, -2.0)];
            p.line(seta, Stroke::new(1.5, cor));
            tema::foco(p, &r, 15.0);
            r.on_hover_cursor(CursorIcon::PointingHand);
        }
        if aberto {
            // As opções surgem aos poucos, junto com a volta da seta.
            ui.multiply_opacity(ui.ctx().animate_bool_with_time(id, true, 0.16));
            let risco = self.linha(12.0);
            let traco = Stroke::new(1.0, cores().botao);
            ui.painter()
                .hline(risco.x_range(), risco.top() + 4.0, traco);
        }
        aberto
    }

    /// Separa as opções de um cartão grande em grupos.
    fn parte(&mut self, ui: &Ui, nome: &str, explica: &str) {
        self.linha(10.0);
        let linha = self.linha(28.0);
        let (onde, ancora) = (linha.left_center(), Align2::LEFT_CENTER);
        let (fonte, cor) = (tema::forte(12.0), cores().secundario);
        let largura = linha.width() - DO_SINAL;
        let r = tema::escrever(ui.painter(), onde, ancora, nome, fonte, cor, largura);
        self.explicar(ui, (linha, r), nome, explica);
    }

    fn chave(&mut self, ui: &Ui, nome: &str, explica: &str, valor: &mut bool) {
        let onde = self.escrito(ui, nome, medio(14.0), CHAVE, LINHA);
        self.interruptor(ui, onde.0, nome, explica, valor);
        self.explicar(ui, onde, nome, explica);
    }

    /// A linha inteira liga e desliga.
    fn interruptor(&mut self, ui: &Ui, linha: Rect, nome: &str, explica: &str, valor: &mut bool) {
        if !ui.is_rect_visible(linha) {
            return;
        }
        let r = ui.interact(linha, self.id(nome), Sense::click());
        let ligada = *valor;
        r.widget_info(|| WidgetInfo::selected(Role::Switch, true, ligada, nome));
        descrever(ui, r.id, explica);
        interruptor(ui, &r, pos2(linha.right() - 21.0, linha.center().y), ligada);
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *valor = !ligada;
            self.mexeu();
        }
    }

    /// Uma escolha entre várias, em fichas que quebram de linha quando não cabem.
    fn fichas<T: Copy + PartialEq>(
        &mut self,
        ui: &Ui,
        nome: &str,
        explica: &str,
        opcoes: &[(&str, T)],
        valor: &mut T,
    ) {
        let onde = self.escrito(ui, nome, medio(14.0), 0.0, 36.0);
        self.explicar(ui, onde, nome, explica);
        self.fileira(ui, nome, opcoes, valor);
        self.linha(6.0);
    }

    fn fileira<T: Copy + PartialEq>(
        &mut self,
        ui: &Ui,
        nome: &str,
        opcoes: &[(&str, T)],
        valor: &mut T,
    ) {
        let mut canto = self.onde.min;
        let id = self.id(nome);
        for (opcao, cada) in opcoes {
            let largura = tema::largura_da_ficha(ui.painter(), opcao);
            if canto.x > self.onde.left() && canto.x + largura > self.onde.right() {
                canto = pos2(self.onde.left(), canto.y + tema::ALTURA_FICHA + VAO);
            }
            let r = tema::ficha(ui, canto, id.with(opcao), opcao, valor == cada);
            canto.x = r.rect.right() + VAO;
            if r.clicked() && valor != cada {
                *valor = *cada;
                self.mexeu();
            }
        }
        self.onde.min.y = canto.y + tema::ALTURA_FICHA + VAO;
        self.onde.max.y = self.onde.min.y;
    }

    /// Uma fileira para o alto da tela, uma para os lados e outra para baixo.
    fn lugar(&mut self, ui: &Ui, valor: &mut Lugar) {
        let (nome, explica) = ("Posição na tela", "Em que parte da tela ele aparece.");
        let onde = self.escrito(ui, nome, medio(14.0), 0.0, 36.0);
        self.explicar(ui, onde, nome, explica);
        for fileira in Lugar::FILEIRAS {
            self.fileira(ui, nome, fileira, valor);
        }
        self.linha(6.0);
    }

    fn segundos(&mut self, ui: &Ui, ms: &mut u32) {
        let mut decimos = (*ms / 100) as i32;
        let texto = |v: i32| format!("{},{} s", v / 10, v % 10);
        let (nome, explica) = ("Tempo na tela", "Depois disso, some sozinho.");
        self.regua(ui, nome, explica, &mut decimos, 5..=100, texto);
        *ms = decimos as u32 * 100;
    }

    fn numero(
        &mut self,
        ui: &Ui,
        nome: &str,
        explica: &str,
        valor: &mut i32,
        faixa: RangeInclusive<i32>,
        unidade: &str,
    ) {
        self.regua(ui, nome, explica, valor, faixa, |v| format!("{v}{unidade}"));
    }

    fn regua(
        &mut self,
        ui: &Ui,
        nome: &str,
        explica: &str,
        valor: &mut i32,
        faixa: RangeInclusive<i32>,
        texto: impl Fn(i32) -> String,
    ) {
        const NUMERO: f32 = 64.0;
        let largura = (self.onde.width() * 0.4).min(260.0);
        let sobra = largura + NUMERO + 20.0;
        let escrito = self.escrito(ui, nome, medio(14.0), sobra, LINHA);
        self.explicar(ui, escrito, nome, explica);
        let linha = escrito.0;
        if !ui.is_rect_visible(linha) {
            return;
        }
        let onde = Rect::from_center_size(
            pos2(linha.right() - NUMERO - largura / 2.0, linha.center().y),
            vec2(largura, 24.0),
        );
        let (de, ate) = (*faixa.start() as f32, *faixa.end() as f32);
        let id = self.id(nome);
        let parte = (*valor as f32 - de) / (ate - de);
        let (novo, r) = trilho(ui, onde, id, nome, parte);
        descrever(ui, id, explica);
        // As setas do teclado também mudam, de um em um.
        let setas = match r.has_focus() {
            true => ui.input(|i| {
                use eframe::egui::Key;
                i32::from(i.key_pressed(Key::ArrowRight)) - i32::from(i.key_pressed(Key::ArrowLeft))
            }),
            false => 0,
        };
        let novo = novo.map_or(*valor, |parte| (de + parte * (ate - de)).round() as i32);
        let novo = (novo + setas).clamp(*faixa.start(), *faixa.end());
        if novo != *valor {
            (*valor, self.mudou) = (novo, true);
            self.soltou |= setas != 0;
        }
        self.soltou |= r.drag_stopped() || r.clicked();
        let (fim, cor) = (linha.right_center(), cores().secundario);
        let ancora = Align2::RIGHT_CENTER;
        tema::escrever(
            ui.painter(),
            fim,
            ancora,
            &texto(novo),
            medio(13.0),
            cor,
            NUMERO,
        );
    }
}

/// Quem usa leitor de tela também ouve a explicação.
fn descrever(ui: &Ui, id: Id, explica: &str) {
    ui.ctx()
        .accesskit_node_builder(id, |no| no.set_description(explica));
}

fn interruptor(ui: &Ui, r: &Response, centro: Pos2, ligado: bool) {
    let passou = ui.ctx().animate_bool_with_time(r.id, ligado, 0.14);
    let onde = Rect::from_center_size(centro, vec2(42.0, 24.0));
    let p = ui.painter();
    let desligado = match r.hovered() {
        true => cores().secundario,
        false => cores().trilho,
    };
    let fundo = desligado.lerp_to_gamma(cores().destaque, passou);
    p.rect_filled(onde, 12.0, fundo);
    let x = onde.left() + 12.0 + 18.0 * passou;
    let bolinha = cores().texto.lerp_to_gamma(tema::ESCURO, passou);
    p.circle_filled(
        pos2(x, centro.y),
        8.0 + 0.6 * f32::from(u8::from(r.hovered())),
        bolinha,
    );
    if r.has_focus() {
        tema::foco(p, &r.clone().with_new_rect(onde), 12.0);
    }
}

/// O mesmo trilho do volume do Unjam. Devolve onde a pessoa o segura, de 0 a 1.
fn trilho(ui: &Ui, onde: Rect, id: Id, nome: &str, valor: f32) -> (Option<f32>, Response) {
    let r = ui.interact(onde, id, Sense::click_and_drag());
    r.widget_info(|| WidgetInfo::slider(true, f64::from(valor), nome));
    let novo = r.interact_pointer_pos().map(|m| {
        let parte = (m.x - onde.left() - 6.0) / (onde.width() - 12.0);
        parte.clamp(0.0, 1.0)
    });
    let valor = novo.unwrap_or(valor).clamp(0.0, 1.0);
    let linha = Rect::from_center_size(onde.center(), vec2(onde.width(), 4.0));
    let p = ui.painter();
    p.rect_filled(linha, 2.0, cores().trilho);
    let x = onde.left() + 6.0 + valor * (onde.width() - 12.0);
    let em_uso = r.hovered() || r.dragged() || r.has_focus();
    let cor = if em_uso {
        cores().destaque
    } else {
        cores().texto
    };
    p.rect_filled(linha.with_max_x(x), 2.0, cor);
    p.circle_filled(pos2(x, onde.center().y), 6.0, cores().texto);
    tema::foco(p, &r, 6.0);
    (novo, r.on_hover_cursor(CursorIcon::PointingHand))
}
