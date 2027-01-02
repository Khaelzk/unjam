//! O que aparece em cima da fila: preparar o player do Unjam, ligar e desligar a Jam.
use super::Tela;
use super::tema;
use crate::nucleo::Fonte;
use crate::soloist::{PAGINA_DA_CHAVE, Preparo};
use eframe::egui::{
    Align2, Color32, Frame, Id, Pos2, Rect, Shape, Stroke, TextEdit, Ui, UiBuilder, Vec2,
    epaint::RectShape, pos2, vec2,
};

const FOLGA: f32 = 14.0;
/// Segundos para confirmar o fim da Jam antes de o botão voltar ao normal.
const CONFIRMA_EM: f64 = 4.0;

impl Tela {
    /// O botão de criar a Jam, no canto de cima da fila.
    pub(super) fn botao_jam(&mut self, ui: &Ui, direita: Pos2) {
        let v = &self.visao;
        // Sem saber como o Spotify está, ainda pode já haver uma Jam aberta.
        let livre = v.jam.is_none() && v.etapa.is_none() && v.leu;
        if !livre {
            return;
        }
        let (id, ancora) = (Id::unique("comecar-jam"), Align2::RIGHT_CENTER);
        if tema::botao(ui, direita, ancora, id, "Começar Jam", true).clicked() {
            self.comandar(|n| async move { n.comecar_jam().await });
        }
    }

    /// Embaixo de quem está na Jam: chamar mais gente e encerrar.
    pub(super) fn acoes_da_jam(
        &mut self,
        ui: &Ui,
        canto: Pos2,
        convite: Option<String>,
        dono: bool,
    ) {
        let topo = Align2::LEFT_TOP;
        let mut x = canto.x;
        if let Some(convite) = convite {
            let id = Id::unique("copiar-convite");
            let r = tema::botao(ui, canto, topo, id, "Copiar convite", false);
            x = r.rect.right() + 8.0;
            if r.clicked() {
                ui.ctx().copy_text(convite);
                self.avisar("convite copiado: é só mandar para os amigos");
            }
        }
        if self.visao.etapa.is_some() {
            return;
        }
        let agora = self.relogio.agora;
        let confirmando = self.encerrar.is_some_and(|em| agora - em < CONFIRMA_EM);
        let texto = match (confirmando, dono) {
            (true, true) => "Encerrar para todos",
            (true, false) => "Sair mesmo",
            (false, true) => "Encerrar Jam",
            (false, false) => "Sair da Jam",
        };
        let id = Id::unique("encerrar-jam");
        if tema::botao(ui, pos2(x, canto.y), topo, id, texto, confirmando).clicked() {
            if confirmando {
                self.encerrar = None;
                self.comandar(|n| async move { n.encerrar_jam().await });
            } else {
                self.encerrar = Some(agora);
            }
        }
    }

    /// O que está sendo feito agora, com uma rodinha.
    pub(super) fn faixa_etapa(&mut self, ui: &Ui, origem: Pos2, largura: f32, y: f32) -> f32 {
        let Some(texto) = self.visao.etapa.clone() else {
            return y;
        };
        let caixa = Rect::from_min_size(origem + vec2(0.0, y), vec2(largura, 44.0));
        let p = ui.painter();
        p.rect_filled(caixa, tema::RAIO_CAIXA, tema::cores().realce);
        self.rodinha(ui, caixa.left_center() + vec2(20.0, 0.0));
        let onde = caixa.left_center() + vec2(38.0, 0.0);
        let (fonte, ancora) = (tema::normal(13.0), Align2::LEFT_CENTER);
        tema::escrever(
            p,
            onde,
            ancora,
            &texto,
            fonte,
            tema::cores().texto,
            largura - 48.0,
        );
        y + 44.0 + 18.0
    }

    pub(super) fn rodinha(&mut self, ui: &Ui, centro: Pos2) {
        const PONTOS: usize = 18;
        let giro = match self.relogio.parado {
            true => 0.0,
            false => (self.relogio.agora * 5.0) as f32,
        };
        self.relogio.mexendo |= !self.relogio.parado;
        let ponto = |i: usize| {
            let angulo = giro + 4.4 * i as f32 / PONTOS as f32;
            centro + 7.0 * Vec2::angled(angulo)
        };
        let traco = Stroke::new(2.0, tema::cores().destaque);
        ui.painter()
            .add(Shape::line((0..=PONTOS).map(ponto).collect(), traco));
    }

    pub(super) fn receber_chave(&mut self, chave: &str) {
        let Some(soloist) = &self.nucleo.soloist else {
            return;
        };
        match soloist.usar_chave(chave) {
            Ok(()) => self.ligar_a_conta = true,
            Err(e) => self.reclamar(e.to_string()),
        }
    }

    /// Liga o player à conta assim que ele fica de pé, uma vez só. Se não der, o cartão continua
    /// lá para a pessoa tentar.
    pub(super) fn terminar_o_preparo(&mut self) {
        if !self.ligar_a_conta || self.visao.etapa.is_some() {
            return;
        }
        match self.visao.preparo {
            Some(Preparo::SemConta) => {
                self.ligar_a_conta = false;
                self.comandar(|n| async move { n.conectar_conta().await });
            }
            Some(Preparo::Pronto | Preparo::Falhou(_)) => self.ligar_a_conta = false,
            _ => {}
        }
    }

    /// O que falta para o Unjam tocar sozinho.
    pub(super) fn cartao_preparo(
        &mut self,
        ui: &mut Ui,
        origem: Pos2,
        largura: f32,
        y: f32,
    ) -> f32 {
        let Some(preparo) = self.visao.preparo.clone().filter(|_| self.mostra_cartao()) else {
            return y;
        };
        let canto = origem + vec2(0.0, y);
        // O tamanho da caixa só se sabe depois de escrever o que vai dentro.
        let fundo = ui.painter().add(Shape::Noop);
        let dentro =
            Rect::from_min_size(canto + vec2(FOLGA, FOLGA), vec2(largura - 2.0 * FOLGA, 0.0));
        let fim = match preparo {
            Preparo::SemChave => self.pedir_chave(ui, dentro),
            Preparo::Baixando(parte) => {
                let texto = format!("Baixando o player do Spotify… {parte}%");
                let y = dizer(ui, dentro, dentro.top(), &texto, tema::cores().texto);
                let trilho = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), 3.0));
                ui.painter().rect_filled(trilho, 1.5, tema::cores().trilho);
                let cheio = trilho.width() * f32::from(parte) / 100.0;
                let cheio = trilho.with_max_x(trilho.left() + cheio);
                ui.painter().rect_filled(cheio, 1.5, tema::cores().destaque);
                trilho.bottom()
            }
            Preparo::Ligando | Preparo::Pronto => {
                self.rodinha(ui, dentro.min + vec2(7.0, 9.0));
                let onde = dentro.with_min_x(dentro.left() + 24.0);
                dizer(
                    ui,
                    onde,
                    dentro.top(),
                    "Ligando o player…",
                    tema::cores().texto,
                ) - 8.0
            }
            Preparo::SemConta => self.pedir_conta(ui, dentro),
            Preparo::Falhou(motivo) => {
                let mut y = titulo(ui, dentro, "O player do Unjam não ligou");
                y = dizer(ui, dentro, y, &maiuscula(&motivo), tema::SUMIU);
                let (canto, topo) = (pos2(dentro.left(), y), Align2::LEFT_TOP);
                let id = Id::unique("religar");
                let de_novo = tema::botao(ui, canto, topo, id, "Tentar de novo", true);
                let ao_lado = de_novo.rect.right_top() + vec2(8.0, 0.0);
                let id = Id::unique("trocar-chave");
                let trocar = tema::botao(ui, ao_lado, topo, id, "Trocar a chave", false);
                if let Some(soloist) = &self.nucleo.soloist {
                    if de_novo.clicked() {
                        soloist.tentar_de_novo();
                    }
                    if trocar.clicked() {
                        soloist.trocar_chave();
                    }
                }
                de_novo.rect.bottom()
            }
        };
        let caixa = Rect::from_min_max(canto, pos2(canto.x + largura, fim + FOLGA));
        ui.painter().set(
            fundo,
            RectShape::filled(caixa, tema::RAIO_CAIXA, tema::cores().realce),
        );
        caixa.bottom() - origem.y + 18.0
    }

    pub(super) fn mostra_cartao(&self) -> bool {
        if self.visao.etapa.is_some() || self.visao.jam.is_some() {
            return false;
        }
        match self.visao.preparo {
            None | Some(Preparo::Pronto) => false,
            // Quem já usa o player só precisa saber se ele demorar.
            Some(Preparo::Ligando) => self.visao.fonte == Fonte::Sozinho,
            _ => !self.agora_nao,
        }
    }

    fn pedir_chave(&mut self, ui: &mut Ui, dentro: Rect) -> f32 {
        let mut y = titulo(ui, dentro, "Tocar sem o Spotify aberto");
        let texto = "O Unjam pode tocar sozinho e deixar o Spotify só para a Jam. Precisa do \
                     Premium e de uma chave sua, que você cria uma vez só.";
        y = dizer(ui, dentro, y, texto, tema::cores().secundario);
        let (canto, topo) = (pos2(dentro.left(), y), Align2::LEFT_TOP);
        let criar = Id::unique("criar-chave");
        let criar = tema::botao(ui, canto, topo, criar, "1. Criar a chave", false);
        if criar.clicked() {
            let _ = open::that_detached(PAGINA_DA_CHAVE);
        }
        y = criar.rect.bottom() + 10.0;
        let campo = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), 36.0));
        ui.painter().rect_filled(campo, 18.0, tema::cores().botao);
        let no_campo = campo.shrink2(vec2(14.0, 8.0));
        let mut enter = false;
        ui.scope_builder(UiBuilder::new().max_rect(no_campo), |ui| {
            let campo = TextEdit::singleline(&mut self.chave)
                .id(Id::unique("chave"))
                .hint_text("2. Cole a chave aqui")
                .password(true)
                .frame(Frame::NONE)
                .desired_width(no_campo.width())
                .show(ui);
            enter = campo.response.lost_focus()
                && ui.input(|i| i.key_pressed(eframe::egui::Key::Enter));
        });
        let canto = campo.left_bottom() + vec2(0.0, 10.0);
        let usar = Id::unique("usar-chave");
        let usar = tema::botao(ui, canto, topo, usar, "3. Preparar o player", true);
        if (usar.clicked() || enter)
            && let Some(soloist) = self.nucleo.soloist.clone()
        {
            match soloist.usar_chave(&self.chave) {
                Ok(()) => self.chave.clear(),
                Err(e) => self.reclamar(e.to_string()),
            }
        }
        self.botao_agora_nao(ui, pos2(dentro.right(), usar.rect.center().y));
        let onde = usar.rect.bottom() + 10.0;
        let texto = "Ele é baixado do site do Spotify (10 MB).";
        dizer(ui, dentro, onde, texto, tema::cores().secundario) - 8.0
    }

    fn pedir_conta(&mut self, ui: &mut Ui, dentro: Rect) -> f32 {
        let mut y = titulo(ui, dentro, "Falta ligar à sua conta");
        let texto = "É só esta vez: o Unjam usa o Spotify deste PC para entrar na sua conta. Até \
                     lá, quem toca é o Spotify: se ele fechar, a música para.";
        y = dizer(ui, dentro, y, texto, tema::cores().secundario);
        let (canto, topo) = (pos2(dentro.left(), y), Align2::LEFT_TOP);
        let id = Id::unique("ligar-conta");
        let ligar = tema::botao(ui, canto, topo, id, "Ligar à minha conta", true);
        if ligar.clicked() {
            self.comandar(|n| async move { n.conectar_conta().await });
        }
        self.botao_agora_nao(ui, pos2(dentro.right(), ligar.rect.center().y));
        let onde = ligar.rect.bottom() + 10.0;
        let texto = "Se não der certo, abra o Spotify no celular, na mesma rede deste PC, toque no \
                     ícone de aparelhos e escolha “Unjam”.";
        dizer(ui, dentro, onde, texto, tema::cores().secundario) - 8.0
    }

    fn botao_agora_nao(&mut self, ui: &Ui, direita: Pos2) {
        let (id, ancora) = (Id::unique("agora-nao"), Align2::RIGHT_CENTER);
        if tema::texto_botao(ui, direita, ancora, id, "Agora não").clicked() {
            self.agora_nao = true;
        }
    }

    /// Tocando pelo Spotify sem precisar: oferece voltar para o Unjam.
    pub(super) fn recado_de_volta(&mut self, ui: &Ui, origem: Pos2, largura: f32, y: f32) -> f32 {
        let v = &self.visao;
        let fora = v.fonte == Fonte::Spotify && v.preparo == Some(Preparo::Pronto);
        if !fora || v.jam.is_some() || v.etapa.is_some() {
            return y;
        }
        let onde = v.aparelho.clone().unwrap_or("Spotify".into());
        let texto = format!("Tocando pelo Spotify: {onde}");
        let caixa = Rect::from_min_size(origem + vec2(0.0, y), vec2(largura, 50.0));
        ui.painter()
            .rect_filled(caixa, tema::RAIO_CAIXA, tema::cores().realce);
        let esquerda = caixa.left_center() + vec2(12.0, 0.0);
        let (fonte, ancora) = (tema::normal(12.5), Align2::LEFT_CENTER);
        let sobra = largura - 160.0;
        tema::escrever(
            ui.painter(),
            esquerda,
            ancora,
            &texto,
            fonte,
            tema::cores().texto,
            sobra,
        );
        let direita = caixa.right_center() - vec2(9.0, 0.0);
        let (id, ancora) = (Id::unique("voltar-ao-unjam"), Align2::RIGHT_CENTER);
        if tema::botao(ui, direita, ancora, id, "Tocar no Unjam", false).clicked() {
            self.comandar(|n| async move { n.trazer_para_o_unjam().await });
        }
        y + 50.0 + 18.0
    }
}

fn titulo(ui: &Ui, dentro: Rect, texto: &str) -> f32 {
    let (fonte, ancora) = (tema::titulo(15.5), Align2::LEFT_TOP);
    let largura = dentro.width();
    tema::escrever(
        ui.painter(),
        dentro.min,
        ancora,
        texto,
        fonte,
        tema::cores().texto,
        largura,
    );
    dentro.top() + 26.0
}

/// Escreve um parágrafo e devolve onde o próximo começa.
fn dizer(ui: &Ui, dentro: Rect, y: f32, texto: &str, cor: Color32) -> f32 {
    let onde = pos2(dentro.left(), y);
    let fonte = tema::normal(12.5);
    tema::paragrafo(ui.painter(), onde, texto, fonte, cor, dentro.width(), 6).bottom() + 12.0
}

fn maiuscula(texto: &str) -> String {
    let mut letras = texto.chars();
    let primeira = letras.next().into_iter().flat_map(char::to_uppercase);
    primeira.chain(letras).collect()
}
