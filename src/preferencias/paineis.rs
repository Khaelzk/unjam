//! O que a pessoa escolheu para os painéis flutuantes. As opções são as do FluentFlyout.
use serde::{Deserialize, Serialize};

/// Em que ponta da tela um painel aparece.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Lugar {
    BaixoEsquerda,
    BaixoCentro,
    BaixoDireita,
    AltoEsquerda,
    AltoCentro,
    AltoDireita,
    LateralEsquerda,
    LateralDireita,
}

/// Para que lado um painel sai de cena, na horizontal e na vertical.
pub type Saida = (i32, i32);
pub const PARA_CIMA: Saida = (0, -1);
pub const PARA_BAIXO: Saida = (0, 1);

impl Lugar {
    /// De cima para baixo, como na tela.
    pub const FILEIRAS: [&'static [(&'static str, Lugar)]; 3] = [
        &[
            ("Superior esquerdo", Lugar::AltoEsquerda),
            ("Superior central", Lugar::AltoCentro),
            ("Superior direito", Lugar::AltoDireita),
        ],
        &[
            ("Lateral esquerda", Lugar::LateralEsquerda),
            ("Lateral direita", Lugar::LateralDireita),
        ],
        &[
            ("Inferior esquerdo", Lugar::BaixoEsquerda),
            ("Inferior central", Lugar::BaixoCentro),
            ("Inferior direito", Lugar::BaixoDireita),
        ],
    ];

    pub fn no_alto(self) -> bool {
        matches!(
            self,
            Lugar::AltoEsquerda | Lugar::AltoCentro | Lugar::AltoDireita
        )
    }

    /// Pela borda mais perto.
    pub fn saida(self) -> Saida {
        match self {
            Lugar::LateralEsquerda => (-1, 0),
            Lugar::LateralDireita => (1, 0),
            _ if self.no_alto() => PARA_CIMA,
            _ => PARA_BAIXO,
        }
    }
}

/// O que fica atrás do painel da música.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Fundo {
    Nenhum,
    BrilhoDaCapa,
    BrilhoAscendente,
    Desfoque,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Musica {
    pub ligado: bool,
    pub compacto: bool,
    pub lugar: Lugar,
    /// Em milissegundos.
    pub duracao: u32,
    pub sempre: bool,
    pub centralizado: bool,
    pub fundo: Fundo,
    pub vidro: bool,
    pub quem_toca: bool,
    pub repetir: bool,
    pub aleatorio: bool,
    pub posicao: bool,
    /// Só as teclas de mídia chamam; mexer no volume, não.
    pub sem_volume: bool,
}

impl Default for Musica {
    fn default() -> Musica {
        Musica {
            ligado: true,
            compacto: false,
            lugar: Lugar::BaixoCentro,
            duracao: 3000,
            sempre: false,
            centralizado: false,
            fundo: Fundo::BrilhoDaCapa,
            vidro: true,
            quem_toca: true,
            repetir: true,
            aleatorio: true,
            posicao: true,
            sem_volume: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Seguir {
    pub ligado: bool,
    /// Sem escolha, fica onde o painel da música aparece.
    pub lugar: Option<Lugar>,
    pub duracao: u32,
    pub vidro: bool,
}

impl Default for Seguir {
    fn default() -> Seguir {
        Seguir {
            ligado: true,
            lugar: None,
            duracao: 2000,
            vidro: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Travas {
    pub ligado: bool,
    pub caps: bool,
    pub num: bool,
    pub scroll: bool,
    pub insert: bool,
    pub lugar: Lugar,
    pub duracao: u32,
    pub negrito: bool,
    pub animado: bool,
    pub vidro: bool,
}

impl Default for Travas {
    fn default() -> Travas {
        Travas {
            ligado: true,
            caps: true,
            num: true,
            scroll: true,
            insert: true,
            lugar: Lugar::BaixoCentro,
            duracao: 2000,
            negrito: false,
            animado: true,
            vidro: true,
        }
    }
}

/// O volume do computador, no lugar do aviso do Windows.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Volume {
    pub ligado: bool,
    pub duracao: u32,
    /// Encostado no painel da música, com a mesma largura.
    pub com_a_musica: bool,
    pub mixer: bool,
    /// Pinta os programas que estão fazendo som.
    pub realcar: bool,
    /// Ctrl+Alt+V abre o mixer.
    pub atalho: bool,
    pub vidro: bool,
}

impl Default for Volume {
    fn default() -> Volume {
        Volume {
            ligado: false,
            duracao: 3000,
            com_a_musica: false,
            mixer: true,
            realcar: false,
            atalho: false,
            vidro: true,
        }
    }
}

/// Em que ponta da barra de tarefas o widget fica.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Ponta {
    Comeco,
    Meio,
    Fim,
}

/// Onde o widget mostra o andamento da música.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Andamento {
    Nenhum,
    Linha,
    NaCapa,
}

/// O volume que a rodinha do mouse muda em cima do widget.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Rodinha {
    Nada,
    DoPc,
    DoUnjam,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Barra {
    pub ligado: bool,
    pub ponta: Ponta,
    /// Desvia do botão de widgets do Windows.
    pub desviar: bool,
    /// Empurra o widget tantos pixels.
    pub empurrar: i32,
    pub controles: bool,
    pub controles_antes: bool,
    pub andamento: Andamento,
    pub desfoque: bool,
    pub gato: bool,
    pub aviso_de_pausa: bool,
    pub largura_fixa: bool,
    pub animado: bool,
    pub letreiro: bool,
    /// Pontos por segundo.
    pub ritmo: u32,
    pub sem_fim: bool,
    pub rodinha: Rodinha,
    pub some_na_pausa: bool,
    pub some_sem_musica: bool,
}

impl Default for Barra {
    fn default() -> Barra {
        Barra {
            ligado: true,
            ponta: Ponta::Comeco,
            desviar: true,
            empurrar: 0,
            controles: false,
            controles_antes: false,
            andamento: Andamento::NaCapa,
            desfoque: false,
            gato: true,
            aviso_de_pausa: true,
            largura_fixa: false,
            animado: true,
            letreiro: false,
            ritmo: 20,
            sem_fim: false,
            rodinha: Rodinha::DoPc,
            some_na_pausa: false,
            some_sem_musica: true,
        }
    }
}

/// As barrinhas que dançam ao lado do widget.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Ondas {
    pub ligado: bool,
    pub antes: bool,
    pub quantas: u32,
    pub centralizadas: bool,
    pub linha_de_base: bool,
    /// A linha de base some no silêncio.
    pub esconder_linha: bool,
    pub sensibilidade: u32,
    pub pico: u32,
    pub clicavel: bool,
}

impl Default for Ondas {
    fn default() -> Ondas {
        Ondas {
            ligado: true,
            antes: false,
            quantas: 10,
            centralizadas: false,
            linha_de_base: false,
            esconder_linha: false,
            sensibilidade: 2,
            pico: 3,
            clicavel: true,
        }
    }
}

/// O cartão e os botões que aparecem com o mouse no ícone do app, na barra de tarefas.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Miniatura {
    pub ligado: bool,
}

impl Default for Miniatura {
    fn default() -> Miniatura {
        Miniatura { ligado: true }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Paineis {
    pub musica: Musica,
    pub seguir: Seguir,
    pub travas: Travas,
    pub volume: Volume,
    pub barra: Barra,
    pub ondas: Ondas,
    pub miniatura: Miniatura,
    /// De 0, sem movimento, a 5, devagar.
    pub velocidade: usize,
    pub curva: usize,
    /// Não aparece por cima de jogos em tela cheia.
    pub respeitar_jogos: bool,
    /// Quanto a cor do tema cobre o vidro, até 255.
    pub cobertura: u8,
    pub cor_da_capa: bool,
    /// Em qual monitor, a contar do principal.
    pub tela: usize,
}

impl Default for Paineis {
    fn default() -> Paineis {
        Paineis {
            musica: Musica::default(),
            seguir: Seguir::default(),
            travas: Travas::default(),
            volume: Volume::default(),
            barra: Barra::default(),
            ondas: Ondas::default(),
            miniatura: Miniatura::default(),
            velocidade: 2,
            curva: 2,
            respeitar_jogos: true,
            cobertura: 175,
            cor_da_capa: false,
            tela: 0,
        }
    }
}

impl Paineis {
    pub const VELOCIDADES: [(&'static str, f32); 6] = [
        ("Sem animação", 0.0),
        ("Bem rápida", 0.15),
        ("Normal", 0.3),
        ("Calma", 0.45),
        ("Lenta", 0.6),
        ("Bem lenta", 0.9),
    ];
    /// Linear, senoidal, quadrática e cúbica.
    pub const CURVAS: [&'static str; 4] = ["Sem frear", "Freia pouco", "Normal", "Freia muito"];

    /// Quanto dura cada movimento, em segundos.
    pub fn movimento(&self) -> f32 {
        Self::VELOCIDADES
            .get(self.velocidade)
            .map_or(0.3, |(_, segundos)| *segundos)
    }

    pub fn lugar_do_a_seguir(&self) -> Lugar {
        self.seguir.lugar.unwrap_or(self.musica.lugar)
    }

    /// Algum painel precisa saber na hora quando a música troca.
    pub fn acompanham(&self) -> bool {
        self.musica.ligado || self.seguir.ligado || self.barra.ligado || self.miniatura.ligado
    }
}
