//! O que a pessoa escolheu para a janela: a cor, o fundo e a ordem das playlists.
//! Fica ao lado do login, num arquivo só dele, para uma escolha de cor nunca mexer no token.
pub mod paineis;

use crate::config;
use crate::erro::Erro;
use paineis::Paineis;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Preferencias {
    /// O nome do tema; vazio, vale o primeiro.
    pub tema: String,
    /// Vermelho, verde e azul da cor de destaque; sem ela, vale a do tema.
    pub cor: Option<[u8; 3]>,
    /// O céu estrelado atrás dos painéis.
    pub estrelas: bool,
    /// A capa da música que toca vira um disco que gira.
    pub vinil: bool,
    pub paineis: Paineis,
    /// As playlists como a pessoa deixou; vazia, vale a ordem do Spotify.
    pub ordem: Vec<String>,
    /// Sem arquivo, valem só enquanto a janela está aberta.
    #[serde(skip)]
    arquivo: Option<PathBuf>,
}

impl Preferencias {
    pub fn caminho_padrao() -> Option<PathBuf> {
        let login = config::caminho_padrao().ok()?;
        Some(login.with_file_name("preferencias.json"))
    }

    /// Sem arquivo, ou com ele ilegível, começa do padrão.
    pub fn em(arquivo: Option<PathBuf>) -> Preferencias {
        let texto = arquivo
            .as_ref()
            .and_then(|a| std::fs::read_to_string(a).ok());
        let lidas = texto.and_then(|t| serde_json::from_str(&t).ok());
        Preferencias {
            arquivo,
            ..lidas.unwrap_or_default()
        }
    }

    /// Outro arquivo da pessoa, na mesma pasta deste.
    pub fn ao_lado(&self, nome: &str) -> Option<PathBuf> {
        Some(self.arquivo.as_ref()?.with_file_name(nome))
    }

    pub fn salvar(&self) -> Result<(), Erro> {
        match &self.arquivo {
            Some(arquivo) => config::gravar(arquivo, self),
            None => Ok(()),
        }
    }

    /// Põe na ordem escolhida. Uma playlist nova fica logo depois da vizinha que tem no Spotify,
    /// e a que ele põe em primeiro lugar entra no alto.
    pub fn ordenar<T>(&self, itens: Vec<T>, id: impl Fn(&T) -> &str) -> Vec<T> {
        if self.ordem.is_empty() {
            return itens;
        }
        let lugares = self.ordem.iter().enumerate();
        let lugares: HashMap<&str, usize> = lugares.map(|(i, id)| (id.as_str(), i)).collect();
        let mut vizinha = None;
        let mut com_lugar: Vec<_> = itens
            .into_iter()
            .enumerate()
            .map(|(i, item)| {
                let lugar = lugares.get(id(&item)).copied();
                vizinha = lugar.or(vizinha);
                let depois = if lugar.is_some() { 0 } else { i + 1 };
                ((vizinha, depois), item)
            })
            .collect();
        com_lugar.sort_by_key(|(lugar, _)| *lugar);
        com_lugar.into_iter().map(|(_, item)| item).collect()
    }
}
