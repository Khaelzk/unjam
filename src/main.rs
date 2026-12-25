//! Unjam: um Spotify feito em Rust, com uma fila de Jam que não some.
// Sem a janela preta atrás. No modo de desenvolvimento ela fica, para ver as mensagens.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod acompanhar;
mod assinatura;
mod atualizar;
mod auth;
mod bastidores;
mod cofre;
mod config;
mod erro;
mod generos;
mod instalar;
mod janela;
mod letras;
mod midia;
mod nucleo;
mod ouvindo;
mod preferencias;
mod programa;
mod registro;
mod soloist;
mod spotify;

use eframe::egui::ViewportBuilder;
use janela::Janela;

const FOTO: &[u8] = include_bytes!("../ui/icone.png");

fn main() -> eframe::Result {
    atualizar::limpar();
    let tarefas = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("o sistema não deixou criar as tarefas");
    let foto = eframe::icon_data::from_png_bytes(FOTO).expect("a foto vem junto com o app");
    let opcoes = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Unjam")
            .with_app_id("Unjam")
            .with_icon(foto)
            .with_inner_size([1280.0, 840.0])
            .with_min_inner_size([680.0, 520.0]),
        centered: true,
        ..Default::default()
    };
    let nas_tarefas = tarefas.handle().clone();
    let fechou = eframe::run_native(
        "Unjam",
        opcoes,
        Box::new(move |cc| Ok(Box::new(Janela::nova(cc, nas_tarefas)))),
    );
    // As tarefas param antes, para as duas versões não usarem a conta ao mesmo tempo.
    drop(tarefas);
    atualizar::reabrir();
    fechou
}
