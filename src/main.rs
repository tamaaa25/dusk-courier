#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod game;
mod particles;
mod player;
mod renderer;
mod terrain;
mod updater;

use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "Dusk Courier".to_owned(),
        window_width: 1280,
        window_height: 720,
        window_resizable: true,
        high_dpi: true,
        sample_count: 4,
        platform: macroquad::miniquad::conf::Platform {
            linux_wm_class: "io.github.tamaaa25.DuskCourier",
            ..Default::default()
        },
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut game = game::Game::new();
    game.run().await;
}
