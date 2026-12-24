//! Os temas prontos. As cores dos que vêm do Spicetify são as do projeto deles
//! (`ui/Temas-licenca.txt`), aqui só na versão escura.
use eframe::egui::Color32;

pub struct Paleta {
    pub nome: &'static str,
    pub painel: Color32,
    pub texto: Color32,
    pub secundario: Color32,
    pub destaque: Color32,
    /// O painel também pega a cor de destaque.
    pub tingida: bool,
}

const fn cor(codigo: u32) -> Color32 {
    let [_, r, g, b] = codigo.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const fn paleta(
    nome: &'static str,
    painel: u32,
    texto: u32,
    secundario: u32,
    destaque: u32,
) -> Paleta {
    Paleta {
        nome,
        painel: cor(painel),
        texto: cor(texto),
        secundario: cor(secundario),
        destaque: cor(destaque),
        tingida: false,
    }
}

/// O primeiro é o de quem nunca escolheu.
pub const PALETAS: [Paleta; 15] = [
    paleta("Unjam", 0x14171b, 0xf2f4f6, 0xa9b1bc, 0xff4d4f),
    paleta("Preto", 0x0e0e0e, 0xf5f5f5, 0xb3b3b3, 0xff4d4f),
    Paleta {
        tingida: true,
        ..paleta("Da sua cor", 0x14171b, 0xf6f4f4, 0xb8b3b3, 0xff4d4f)
    },
    paleta("Catppuccin", 0x1e1e2e, 0xcdd6f4, 0xa6adc8, 0xcba6f7),
    paleta("Dracula", 0x282a36, 0xf8f8f2, 0x6272a4, 0x50fa7b),
    paleta("Nord", 0x2e3440, 0xeceff4, 0xd8dee9, 0x88c0d0),
    paleta("Tokyo Night", 0x1a1b26, 0xc0caf5, 0xa9b1d6, 0x7aa2f7),
    paleta("Rosé Pine", 0x191724, 0xe0def4, 0x908caa, 0xebbcba),
    paleta("Gruvbox", 0x292828, 0xfbf1c7, 0xd5c4a1, 0xfb4934),
    paleta("Kanagawa", 0x1f1f28, 0xdcd7ba, 0xc8c093, 0x7e9cd8),
    paleta("Everforest", 0x272e33, 0xd3c6aa, 0x859289, 0xa7c080),
    paleta("Blood Moon", 0x0d0d0f, 0xf4ecec, 0xb59b9e, 0xff2244),
    paleta("Matte", 0x1c2228, 0xb9bcc6, 0x7e8596, 0x01bfa5),
    paleta("Periwinkle", 0x383838, 0xf6f6f6, 0xd0d0d0, 0x7269d2),
    paleta("Blossom", 0x1e2226, 0xffffff, 0xaaaaaa, 0x6d80a3),
];

/// Um nome que não existe mais vira o padrão.
pub fn chamada(nome: &str) -> &'static Paleta {
    let achada = PALETAS.iter().find(|p| p.nome == nome);
    achada.unwrap_or(&PALETAS[0])
}

/// Cores de destaque para escolher com um clique.
pub const DESTAQUES: [(&str, Color32); 8] = [
    ("Vermelho", cor(0xff4d4f)),
    ("Laranja", cor(0xff8a3d)),
    ("Rosa", cor(0xff6fae)),
    ("Roxo", cor(0xa970ff)),
    ("Azul", cor(0x4d9dff)),
    ("Ciano", cor(0x2ecbd6)),
    ("Verde", cor(0x1ed760)),
    ("Branco", cor(0xe8eaed)),
];
