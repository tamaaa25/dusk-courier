//! Game state machine, input handling, run simulation and every screen of Dusk Courier.

use std::fs;
use std::path::PathBuf;

use macroquad::prelude::*;

use crate::particles::Particles;
use crate::player::{Player, PlayerInput};
use crate::renderer::{
    self as rnd, draw_button, draw_display, draw_display_centered, draw_display_right,
    draw_hud_shading, draw_menu_scrim, draw_panel, draw_pill, draw_scrim, fill_rounded_rect, mix,
    sky_palette, stroke_rounded_rect, with_alpha, wrap_text, Renderer, Viewport, CORAL, CREAM, GOLD,
    INK,
};
use crate::terrain::Terrain;
use crate::updater::{self, CheckState, UpdatePhase, Updater};

const DESIGN_W: f32 = 1280.0;
const DESIGN_H: f32 = 720.0;
const GROUND_Y: f32 = 560.0;
const PIXELS_PER_METER: f32 = 40.0;
const START_X: f32 = 260.0;
const MENU_COURIER_X: f32 = 700.0;
const MENU_SEED: u64 = 0x00D0_5C00_C0FF_EE01;
const COMBO_WINDOW: f32 = 4.0;
const MOMENTUM_PER_LANTERN: f32 = 0.085;
const SURGE_ON: f32 = 0.75;
const SURGE_OFF: f32 = 0.70;
const SURGE_SPEED_MULT: f32 = 1.06;

// ---------------------------------------------------------------------------
// Local save data (high score + settings)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct SaveData {
    high_score: u64,
    shake: bool,
}

impl Default for SaveData {
    fn default() -> Self {
        Self {
            high_score: 0,
            shake: true,
        }
    }
}

impl SaveData {
    fn load() -> Self {
        let mut data = Self::default();
        let Some(path) = save_file_path() else {
            return data;
        };
        let Ok(text) = fs::read_to_string(path) else {
            return data;
        };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "high_score" => {
                    if let Ok(v) = value.parse::<u64>() {
                        data.high_score = v;
                    }
                }
                "shake" => {
                    data.shake = matches!(value, "1" | "true" | "yes" | "on");
                }
                _ => {}
            }
        }
        data
    }

    fn save(&self) {
        let Some(path) = save_file_path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let content = format!(
            "high_score={}\nshake={}\n",
            self.high_score,
            if self.shake { 1 } else { 0 }
        );
        let _ = fs::write(path, content);
    }
}

fn save_file_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("DUSK_COURIER_DATA_DIR") {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir).join("save.txt"));
        }
    }
    default_data_dir().map(|d| d.join("save.txt"))
}

#[cfg(target_os = "windows")]
fn default_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|v| PathBuf::from(v).join("DuskCourier"))
}

#[cfg(target_os = "macos")]
fn default_data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
    Some(PathBuf::from(home).join("Library/Application Support/DuskCourier"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn default_data_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("dusk-courier"));
        }
    }
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
    Some(PathBuf::from(home).join(".local/share/dusk-courier"))
}

#[cfg(not(any(unix, target_os = "windows")))]
fn default_data_dir() -> Option<PathBuf> {
    None
}

// ---------------------------------------------------------------------------
// Small formatting and text helpers
// ---------------------------------------------------------------------------

/// Formats an integer using Indonesian thousands separators (`12.345`).
fn format_number(value: u64) -> String {
    let digits = value.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

fn sky_phase(time: f32) -> f32 {
    (0.015 + time * 0.0080).rem_euclid(1.0)
}

/// Draws body text with `top` as the top edge of the glyphs (macroquad uses the baseline).
fn text_top(text: &str, x: f32, top: f32, size: f32, color: Color) {
    let fs = size.round().max(1.0) as u16;
    let d = measure_text(text, None, fs, 1.0);
    draw_text_ex(
        text,
        x,
        top + d.offset_y,
        TextParams {
            font_size: fs,
            font_scale: 1.0,
            color,
            ..Default::default()
        },
    );
}

fn text_top_centered(text: &str, cx: f32, top: f32, size: f32, color: Color) {
    let fs = size.round().max(1.0) as u16;
    let d = measure_text(text, None, fs, 1.0);
    draw_text_ex(
        text,
        cx - d.width * 0.5,
        top + d.offset_y,
        TextParams {
            font_size: fs,
            font_scale: 1.0,
            color,
            ..Default::default()
        },
    );
}

fn text_lines_top(
    lines: &[String],
    x: f32,
    top: f32,
    size: f32,
    line_h: f32,
    color: Color,
) -> f32 {
    let mut y = top;
    for line in lines {
        if !line.is_empty() {
            text_top(line, x, y, size, color);
        }
        y += line_h;
    }
    y
}

// ---------------------------------------------------------------------------
// State enums
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Menu,
    Playing,
    Paused,
    GameOver,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeathCause {
    Rock,
    Chasm,
    Wall,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Start,
    Controls,
    CheckUpdate,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PauseAction {
    Resume,
    Restart,
    Controls,
    Menu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OverAction {
    Retry,
    Menu,
}

// ---------------------------------------------------------------------------
// Frame layout (deterministic rects shared by input and drawing)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct ControlsLayout {
    panel: Rect,
    close: Rect,
    shake_toggle: Rect,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProgressKind {
    None,
    Download,
    Installing,
    Relaunch,
}

#[derive(Clone)]
struct PopupLayout {
    panel: Rect,
    eyebrow_y: f32,
    title: String,
    title_y: f32,
    sub: String,
    sub_y: f32,
    divider_y: f32,
    notes_heading_y: f32,
    notes_lines: Vec<String>,
    notes_y: f32,
    message_lines: Vec<String>,
    message_y: f32,
    message_warning: bool,
    has_message: bool,
    progress_y: Option<f32>,
    progress_kind: ProgressKind,
    primary: Option<(Rect, &'static str)>,
    secondary: Option<(Rect, &'static str)>,
}

#[derive(Clone)]
struct Layout {
    menu: Vec<(MenuAction, Rect)>,
    pause: Vec<(PauseAction, Rect)>,
    over: Vec<(OverAction, Rect)>,
    controls: Option<ControlsLayout>,
    popup: Option<PopupLayout>,
}

fn menu_layout(view: &Viewport) -> Vec<(MenuAction, Rect)> {
    let x = view.ox + 84.0;
    let y0 = view.oy + 372.0;
    let w = 300.0;
    let h = 52.0;
    let gap = 12.0;
    [
        MenuAction::Start,
        MenuAction::Controls,
        MenuAction::CheckUpdate,
        MenuAction::Quit,
    ]
    .iter()
    .enumerate()
    .map(|(i, action)| {
        (
            *action,
            Rect::new(x, y0 + i as f32 * (h + gap), w, h),
        )
    })
    .collect()
}

fn pause_panel(view: &Viewport) -> Rect {
    view.centered_rect(480.0, 412.0)
}

fn pause_layout(view: &Viewport) -> Vec<(PauseAction, Rect)> {
    let panel = pause_panel(view);
    let w = 340.0;
    let h = 48.0;
    let gap = 11.0;
    let x = panel.x + (panel.w - w) * 0.5;
    let y0 = panel.y + 146.0;
    [
        PauseAction::Resume,
        PauseAction::Restart,
        PauseAction::Controls,
        PauseAction::Menu,
    ]
    .iter()
    .enumerate()
    .map(|(i, action)| {
        (
            *action,
            Rect::new(x, y0 + i as f32 * (h + gap), w, h),
        )
    })
    .collect()
}

fn over_panel(view: &Viewport) -> Rect {
    view.centered_rect(580.0, 430.0)
}

fn over_layout(view: &Viewport) -> Vec<(OverAction, Rect)> {
    let panel = over_panel(view);
    let w = 248.0;
    let h = 50.0;
    let gap = 16.0;
    let y = panel.y + 310.0;
    vec![
        (OverAction::Retry, Rect::new(panel.x + 34.0, y, w, h)),
        (
            OverAction::Menu,
            Rect::new(panel.x + 34.0 + w + gap, y, w, h),
        ),
    ]
}

fn build_controls_layout(view: &Viewport) -> ControlsLayout {
    let panel = view.centered_rect(740.0, 548.0);
    let close = Rect::new(
        panel.x + (panel.w - 220.0) * 0.5,
        panel.y + 474.0,
        220.0,
        46.0,
    );
    let shake_toggle = Rect::new(panel.x + panel.w - 44.0 - 118.0, panel.y + 404.0, 118.0, 34.0);
    ControlsLayout {
        panel,
        close,
        shake_toggle,
    }
}

fn build_popup_layout(view: &Viewport, updater: &Updater) -> Option<PopupLayout> {
    let phase = updater.phase.as_ref()?;
    let info = phase.info();
    let ux = view.ox;
    let uy = view.oy;
    let panel_w = 580.0_f32;
    let pad = 34.0_f32;
    let inner_w = panel_w - pad * 2.0;
    let line_h = 21.0_f32;

    let notes_raw = wrap_text(&info.notes, 15.0, inner_w);
    let mut notes_lines: Vec<String> = if notes_raw.is_empty() {
        vec!["Tidak ada catatan rilis untuk versi ini.".to_string()]
    } else {
        notes_raw
    };
    if notes_lines.len() > 10 {
        notes_lines.truncate(10);
        if let Some(last) = notes_lines.last_mut() {
            last.push_str(" ...");
        }
    }
    let notes_block = notes_lines.len() as f32 * line_h;

    let eyebrow_y = 30.0_f32;
    let title_y = 50.0_f32;
    let sub_y = 94.0_f32;
    let divider_y = 122.0_f32;
    let notes_heading_y = 140.0_f32;
    let notes_y = 162.0_f32;
    let mut cursor = notes_y + notes_block;

    let mut message_lines: Vec<String> = Vec::new();
    let mut message_warning = false;
    let mut has_message = false;
    let mut message_y = 0.0_f32;
    let mut progress_y: Option<f32> = None;
    let mut progress_kind = ProgressKind::None;
    let mut primary_label: Option<&'static str> = None;
    let mut secondary_label: Option<&'static str> = None;

    match phase {
        UpdatePhase::Available { note, .. } => {
            if let Some(note) = note {
                let lines = wrap_text(note, 15.0, inner_w);
                if !lines.is_empty() {
                    cursor += 14.0;
                    message_y = cursor;
                    has_message = true;
                    message_lines = lines;
                    cursor += message_lines.len() as f32 * line_h;
                }
            }
            primary_label = Some("UPDATE SEKARANG");
            secondary_label = Some("NANTI");
        }
        UpdatePhase::Downloading { .. } => {
            cursor += 18.0;
            progress_y = Some(cursor);
            progress_kind = ProgressKind::Download;
            cursor += 46.0;
            secondary_label = Some("BATAL");
        }
        UpdatePhase::Installing { .. } => {
            cursor += 18.0;
            progress_y = Some(cursor);
            progress_kind = ProgressKind::Installing;
            cursor += 46.0;
        }
        UpdatePhase::ReadyToRelaunch { .. } => {
            cursor += 18.0;
            progress_y = Some(cursor);
            progress_kind = ProgressKind::Relaunch;
            cursor += 46.0;
        }
        UpdatePhase::NeedsBrowser { message, .. } => {
            let lines = wrap_text(message, 15.0, inner_w);
            cursor += 14.0;
            message_y = cursor;
            has_message = true;
            message_lines = lines;
            cursor += message_lines.len() as f32 * line_h;
            primary_label = Some("BUKA HALAMAN RILIS");
            secondary_label = Some("TUTUP");
        }
        UpdatePhase::Failed { message, .. } => {
            let lines = wrap_text(message, 15.0, inner_w);
            cursor += 14.0;
            message_y = cursor;
            has_message = true;
            message_warning = true;
            message_lines = lines;
            cursor += message_lines.len() as f32 * line_h;
            primary_label = Some("COBA LAGI");
            secondary_label = Some("NANTI");
        }
    }

    let btn_h = 46.0_f32;
    let gap = 14.0_f32;
    let has_buttons = primary_label.is_some() || secondary_label.is_some();
    let buttons_top = cursor + 24.0;
    let panel_h = if has_buttons {
        buttons_top + btn_h + 28.0
    } else {
        cursor + 30.0
    };
    let panel_x = (ux + (DESIGN_W - panel_w) * 0.5).round();
    let panel_y = (uy + ((DESIGN_H - panel_h) * 0.5).max(14.0)).round();
    let panel = Rect::new(panel_x, panel_y, panel_w, panel_h);

    let mut primary = None;
    let mut secondary = None;
    match (primary_label, secondary_label) {
        (Some(p), Some(s)) => {
            let w = (panel_w - pad * 2.0 - gap) * 0.5;
            secondary = Some((Rect::new(panel_x + pad, panel_y + buttons_top, w, btn_h), s));
            primary = Some((
                Rect::new(panel_x + pad + w + gap, panel_y + buttons_top, w, btn_h),
                p,
            ));
        }
        (Some(p), None) => {
            let w = 260.0;
            primary = Some((
                Rect::new(panel_x + (panel_w - w) * 0.5, panel_y + buttons_top, w, btn_h),
                p,
            ));
        }
        (None, Some(s)) => {
            let w = 220.0;
            secondary = Some((
                Rect::new(panel_x + (panel_w - w) * 0.5, panel_y + buttons_top, w, btn_h),
                s,
            ));
        }
        (None, None) => {}
    }

    Some(PopupLayout {
        panel,
        eyebrow_y,
        title: format!("DUSK COURIER {}", info.version),
        title_y,
        sub: format!(
            "Kamu memakai v{}  -  versi baru v{}",
            updater::CURRENT_VERSION,
            info.version
        ),
        sub_y,
        divider_y,
        notes_heading_y,
        notes_lines,
        notes_y,
        message_lines,
        message_y,
        message_warning,
        has_message,
        progress_y,
        progress_kind,
        primary,
        secondary,
    })
}

/// Camera that maps logical canvas coordinates (x right, y down, origin top-left)
/// onto the screen. `Camera2D::from_display_rect` expects a y-up rect, so the
/// height must be negative for macroquad's y-down world to appear upright.
fn build_camera(view: &Viewport) -> Camera2D {
    Camera2D::from_display_rect(Rect::new(0.0, view.height, view.width, -view.height))
}

fn build_layout(view: &Viewport, g: &Game) -> Layout {
    Layout {
        menu: menu_layout(view),
        pause: pause_layout(view),
        over: over_layout(view),
        controls: if g.controls_open {
            Some(build_controls_layout(view))
        } else {
            None
        },
        popup: build_popup_layout(view, &g.updater),
    }
}

// ---------------------------------------------------------------------------
// Game state
// ---------------------------------------------------------------------------

pub struct Game {
    renderer: Renderer,
    particles: Particles,
    terrain: Terrain,
    player: Player,
    updater: Updater,
    save: SaveData,
    screen: Screen,
    controls_open: bool,
    time: f32,
    run_time: f32,
    run_index: u32,
    score: u64,
    combo: u32,
    combo_timer: f32,
    best_combo: u32,
    lanterns_collected: u32,
    momentum: f32,
    surge: bool,
    surge_banner: f32,
    shake: f32,
    hitstop: f32,
    cam: Vec2,
    death_cause: DeathCause,
    new_record: bool,
    distance_m: f32,
    over_lock: f32,
    menu_focus: usize,
    mouse: Vec2,
    block_input: bool,
}

impl Game {
    pub fn new() -> Self {
        let terrain = Terrain::new(GROUND_Y, MENU_SEED);
        let ground = terrain.initial_y();
        let mut player = Player::new(vec2(MENU_COURIER_X, ground), 0.0);
        player.reset_idle(vec2(MENU_COURIER_X, ground));
        let save = SaveData::load();
        let mut updater = Updater::new();
        updater.maybe_auto_check();
        let mut game = Self {
            renderer: Renderer::new(),
            particles: Particles::new(),
            terrain,
            player,
            updater,
            save,
            screen: Screen::Menu,
            controls_open: false,
            time: 0.0,
            run_time: 0.0,
            run_index: 0,
            score: 0,
            combo: 0,
            combo_timer: 0.0,
            best_combo: 0,
            lanterns_collected: 0,
            momentum: 0.0,
            surge: false,
            surge_banner: 0.0,
            shake: 0.0,
            hitstop: 0.0,
            cam: vec2(-180.0, 0.0),
            death_cause: DeathCause::Rock,
            new_record: false,
            distance_m: 0.0,
            over_lock: 0.0,
            menu_focus: 0,
            mouse: Vec2::ZERO,
            block_input: true,
        };
        game.enter_menu();
        game
    }

    pub async fn run(&mut self) {
        loop {
            let dt = get_frame_time().clamp(0.0005, 0.05);
            self.time += dt;

            let view = Viewport::from_screen(screen_width(), screen_height());
            let camera = build_camera(&view);
            let (mx, my) = mouse_position();
            self.mouse = vec2(mx, my) / view.scale;
            self.updater.handle_events();

            let layout = build_layout(&view, self);
            self.handle_input(&view, &layout);
            self.update(dt, &view);
            let layout = build_layout(&view, self);

            set_camera(&camera);
            self.draw(&view, &layout);

            next_frame().await;

            if let Some(path) = self.updater.take_relaunch() {
                let _ = updater::relaunch(&path);
                std::process::exit(0);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Transitions
    // -----------------------------------------------------------------------

    fn enter_menu(&mut self) {
        self.screen = Screen::Menu;
        self.controls_open = false;
        self.terrain.reset(GROUND_Y, MENU_SEED);
        self.terrain.ensure_ahead(3600.0);
        let ground = self.terrain.initial_y();
        self.player.reset_idle(vec2(MENU_COURIER_X, ground));
        self.particles.clear_transients();
        self.score = 0;
        self.combo = 0;
        self.combo_timer = 0.0;
        self.momentum = 0.0;
        self.surge = false;
        self.surge_banner = 0.0;
        self.shake = 0.0;
        self.hitstop = 0.0;
        self.distance_m = 0.0;
        self.new_record = false;
        self.over_lock = 0.0;
        self.block_input = true;
    }

    fn start_run(&mut self, view: &Viewport) {
        self.run_index = self.run_index.wrapping_add(1);
        let seed = MENU_SEED
            ^ 0xA5A5_5A5A_1234_9876u64
            ^ (self.run_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.terrain.reset(GROUND_Y, seed);
        self.terrain.ensure_ahead(3200.0);
        let ground = self.terrain.initial_y();
        self.player.reset_run(vec2(START_X, ground), 335.0);
        self.particles.clear_transients();
        self.screen = Screen::Playing;
        self.controls_open = false;
        self.run_time = 0.0;
        self.score = 0;
        self.combo = 0;
        self.combo_timer = 0.0;
        self.best_combo = 0;
        self.lanterns_collected = 0;
        self.momentum = 0.0;
        self.surge = false;
        self.surge_banner = 0.0;
        self.shake = 0.0;
        self.hitstop = 0.0;
        self.new_record = false;
        self.distance_m = 0.0;
        self.over_lock = 0.0;
        self.death_cause = DeathCause::Rock;
        self.cam = vec2(START_X - (view.ox + 360.0), 0.0);
        self.block_input = true;
    }

    // -----------------------------------------------------------------------
    // Input
    // -----------------------------------------------------------------------

    fn handle_input(&mut self, view: &Viewport, layout: &Layout) {
        self.block_input = false;
        let clicked = is_mouse_button_pressed(MouseButton::Left);
        let mouse = self.mouse;

        // 1. Update popup has priority over everything else.
        if let Some(popup) = &layout.popup {
            self.block_input = true;
            if clicked {
                if let Some((rect, _)) = &popup.primary {
                    if rect.contains(mouse) {
                        self.updater.primary_action();
                        return;
                    }
                }
                if let Some((rect, _)) = &popup.secondary {
                    if rect.contains(mouse) {
                        self.updater.secondary_action();
                        return;
                    }
                }
            }
            if is_key_pressed(KeyCode::Escape) {
                if popup.secondary.is_some() {
                    self.updater.secondary_action();
                }
                return;
            }
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
                if popup.primary.is_some() {
                    self.updater.primary_action();
                }
                return;
            }
            return;
        }

        // 2. Controls / settings modal.
        if self.controls_open {
            self.block_input = true;
            if let Some(cl) = &layout.controls {
                if clicked {
                    if cl.shake_toggle.contains(mouse) {
                        self.save.shake = !self.save.shake;
                        if !self.save.shake {
                            self.shake = 0.0;
                        }
                        self.save.save();
                    } else if cl.close.contains(mouse) || !cl.panel.contains(mouse) {
                        self.controls_open = false;
                    }
                }
                if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Enter) {
                    self.controls_open = false;
                }
            }
            return;
        }

        // 3. Screen-specific input.
        match self.screen {
            Screen::Menu => self.input_menu(view, layout),
            Screen::Playing => self.input_playing(),
            Screen::Paused => self.input_paused(view, layout),
            Screen::GameOver => self.input_game_over(view, layout),
        }
    }

    fn input_menu(&mut self, view: &Viewport, layout: &Layout) {
        let mut hovered: Option<usize> = None;
        for (i, (_, rect)) in layout.menu.iter().enumerate() {
            if rect.contains(self.mouse) {
                hovered = Some(i);
            }
        }
        if let Some(i) = hovered {
            self.menu_focus = i;
        }
        if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
            self.menu_focus = (self.menu_focus + 1) % layout.menu.len();
        }
        if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
            self.menu_focus = (self.menu_focus + layout.menu.len() - 1) % layout.menu.len();
        }

        let mut activated: Option<MenuAction> = None;
        if is_mouse_button_pressed(MouseButton::Left) {
            for (action, rect) in &layout.menu {
                if rect.contains(self.mouse) {
                    activated = Some(*action);
                }
            }
        }
        if is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::KpEnter)
            || is_key_pressed(KeyCode::Space)
        {
            if let Some((action, _)) = layout.menu.get(self.menu_focus) {
                activated = Some(*action);
            }
        }
        if let Some(action) = activated {
            match action {
                MenuAction::Start => self.start_run(view),
                MenuAction::Controls => self.controls_open = true,
                MenuAction::CheckUpdate => self.updater.start_check(true),
                MenuAction::Quit => std::process::exit(0),
            }
            self.block_input = true;
        }
    }

    fn input_playing(&mut self) {
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
            self.screen = Screen::Paused;
            self.block_input = true;
        }
    }

    fn input_paused(&mut self, view: &Viewport, layout: &Layout) {
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
            self.screen = Screen::Playing;
            self.block_input = true;
            return;
        }
        if is_key_pressed(KeyCode::R) {
            self.start_run(view);
            return;
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            for (action, rect) in &layout.pause {
                if rect.contains(self.mouse) {
                    match action {
                        PauseAction::Resume => self.screen = Screen::Playing,
                        PauseAction::Restart => self.start_run(view),
                        PauseAction::Controls => self.controls_open = true,
                        PauseAction::Menu => self.enter_menu(),
                    }
                    self.block_input = true;
                    return;
                }
            }
        }
    }

    fn input_game_over(&mut self, view: &Viewport, layout: &Layout) {
        if self.over_lock > 0.0 {
            return;
        }
        if is_key_pressed(KeyCode::R)
            || is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::Enter)
        {
            self.start_run(view);
            return;
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            for (action, rect) in &layout.over {
                if rect.contains(self.mouse) {
                    match action {
                        OverAction::Retry => self.start_run(view),
                        OverAction::Menu => self.enter_menu(),
                    }
                    self.block_input = true;
                    return;
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Simulation
    // -----------------------------------------------------------------------

    fn update(&mut self, dt: f32, view: &Viewport) {
        match self.screen {
            Screen::Menu => {
                let sway = (self.time * 0.16).sin() * 26.0 + (self.time * 0.061).sin() * 12.0;
                self.cam.x = MENU_COURIER_X - (view.ox + 880.0) + sway;
                self.cam.y = (self.time * 0.45).sin() * 2.0;
                self.player.update_idle(dt, &self.terrain);
                self.terrain.ensure_ahead(self.cam.x + view.width + 800.0);
                self.terrain.cull_before(self.cam.x - 900.0);
                self.particles
                    .update_ambient(dt, self.time, view.width, view.height, self.cam.x);
                self.particles.update_world(dt);
                self.shake = 0.0;
                self.hitstop = 0.0;
            }
            Screen::Playing => {
                if self.updater.popup_open() || self.controls_open {
                    self.particles
                        .update_ambient(dt, self.time, view.width, view.height, self.cam.x);
                } else if self.hitstop > 0.0 {
                    self.hitstop = (self.hitstop - dt).max(0.0);
                    self.particles
                        .update_ambient(dt, self.time, view.width, view.height, self.cam.x);
                } else {
                    self.update_run(dt, view);
                }
            }
            Screen::Paused => {
                self.particles
                    .update_ambient(dt, self.time, view.width, view.height, self.cam.x);
            }
            Screen::GameOver => {
                self.over_lock = (self.over_lock - dt).max(0.0);
                self.particles
                    .update_ambient(dt, self.time, view.width, view.height, self.cam.x);
                if self.hitstop > 0.0 {
                    self.hitstop = (self.hitstop - dt).max(0.0);
                } else {
                    self.particles.update_world(dt);
                    self.shake *= (-dt * 6.0).exp();
                    if self.shake < 0.05 {
                        self.shake = 0.0;
                    }
                }
            }
        }
    }

    fn multiplier(&self) -> u32 {
        (1 + self.combo / 4).min(5)
    }

    fn add_shake(&mut self, amount: f32) {
        if self.save.shake {
            self.shake = self.shake.max(amount).min(11.0);
        }
    }

    fn die(&mut self, cause: DeathCause) {
        if !self.player.alive {
            return;
        }
        self.player.alive = false;
        self.death_cause = cause;
        let pos = self.player.body_center();
        self.particles
            .spawn_death_burst(pos, matches!(cause, DeathCause::Chasm));
        self.add_shake(9.0);
        self.hitstop = 0.16;
        let beaten = self.score > self.save.high_score;
        self.new_record = beaten && self.score > 0;
        if beaten {
            self.save.high_score = self.score;
            self.save.save();
        }
        self.screen = Screen::GameOver;
        self.over_lock = 0.18;
        self.controls_open = false;
        self.combo = 0;
        self.surge = false;
    }

    fn collect_lantern(&mut self, pos: Vec2) {
        self.combo += 1;
        self.combo_timer = COMBO_WINDOW;
        self.lanterns_collected += 1;
        self.best_combo = self.best_combo.max(self.combo);
        let mult = self.multiplier();
        let points = 25u64 * mult as u64;
        self.score += points;
        self.momentum = (self.momentum + MOMENTUM_PER_LANTERN).min(1.0);

        let strong = mult >= 2;
        self.particles.spawn_lantern_burst(pos, strong);
        self.particles.spawn_text(
            pos + vec2(0.0, -16.0),
            format!("+{points}"),
            if self.surge { GOLD } else { CREAM },
            if strong { 18.0 } else { 15.0 },
        );

        if self.combo % 5 == 0 {
            self.hitstop = self.hitstop.max(0.075);
            self.add_shake(2.1);
            let body = self.player.body_center();
            self.particles
                .spawn_ring(body, 12.0, 88.0, 0.38, with_alpha(CORAL, 0.85));
            self.particles
                .spawn_text(body + vec2(0.0, -74.0), format!("KOMBO X{mult}"), GOLD, 20.0);
        }

        if !self.surge && self.momentum >= SURGE_ON {
            self.surge = true;
            self.surge_banner = 2.0;
            self.add_shake(4.2);
            let body = self.player.body_center();
            self.particles.spawn_surge_burst(body);
            self.particles
                .spawn_text(body + vec2(0.0, -98.0), "ARUS SENJA!", CORAL, 24.0);
        }
    }

    fn update_run(&mut self, dt: f32, view: &Viewport) {
        self.run_time += dt;
        if self.surge_banner > 0.0 {
            self.surge_banner = (self.surge_banner - dt).max(0.0);
        }

        let input = if self.block_input {
            PlayerInput::default()
        } else {
            PlayerInput {
                jump_pressed: is_key_pressed(KeyCode::Space)
                    || is_key_pressed(KeyCode::Up)
                    || is_mouse_button_pressed(MouseButton::Left),
                jump_held: is_key_down(KeyCode::Space)
                    || is_key_down(KeyCode::Up)
                    || is_mouse_button_down(MouseButton::Left),
                dash_pressed: is_key_pressed(KeyCode::LeftShift)
                    || is_key_pressed(KeyCode::RightShift)
                    || is_key_pressed(KeyCode::Right),
            }
        };

        let meters = ((self.player.pos.x - START_X) / PIXELS_PER_METER).max(0.0);
        let base_speed = 335.0 + (meters * 0.105).min(165.0);
        let target_speed = base_speed * if self.surge { SURGE_SPEED_MULT } else { 1.0 };
        let events = self
            .player
            .update(dt, &self.terrain, input, target_speed, self.surge);

        if events.jumped {
            self.particles.spawn_jump_dust(self.player.pos);
        }
        if events.double_jumped {
            self.particles.spawn_double_jump(self.player.pos);
        }
        if events.dashed {
            self.particles.spawn_dash_burst(self.player.body_center());
            self.add_shake(2.4);
        }
        if let Some(impact) = events.landed {
            let strength = (impact / 1250.0).clamp(0.0, 1.0);
            self.particles.spawn_land_dust(self.player.pos, strength);
            if strength > 0.22 {
                self.add_shake(0.8 + strength * 3.0);
            }
        }
        if events.hit_wall {
            self.die(DeathCause::Wall);
            return;
        }

        // Lantern pickups.
        let center = self.player.body_center();
        let radius = if self.surge { 50.0 } else { 36.0 };
        let r2 = radius * radius;
        let mut picked: Vec<Vec2> = Vec::new();
        for lantern in &mut self.terrain.lanterns {
            if lantern.collected {
                continue;
            }
            let dx = lantern.x - center.x;
            let dy = lantern.y - center.y;
            if dx * dx + dy * dy <= r2 {
                lantern.collected = true;
                picked.push(vec2(lantern.x, lantern.y));
            }
        }
        for pos in picked {
            self.collect_lantern(pos);
        }

        // Sharp rocks: a dash smashes them, otherwise they end the run.
        let dashing = self.player.is_dashing();
        let invulnerable = self.player.is_invulnerable();
        let px0 = self.player.pos.x - 10.0;
        let px1 = self.player.pos.x + 10.0;
        let py0 = self.player.pos.y - 54.0;
        let py1 = self.player.pos.y;
        let mut smashed: Vec<(f32, f32, f32)> = Vec::new();
        let mut hit_rock = false;
        for hazard in &mut self.terrain.hazards {
            if hazard.broken {
                continue;
            }
            if (hazard.x - self.player.pos.x).abs() > 48.0 {
                continue;
            }
            let (hx0, hy0, hx1, hy1) = hazard.hit_box();
            if px1 > hx0 && px0 < hx1 && py1 > hy0 && py0 < hy1 {
                if dashing {
                    hazard.broken = true;
                    smashed.push((hazard.x, hazard.y, hazard.height));
                } else if !invulnerable {
                    hit_rock = true;
                    break;
                }
            }
        }
        if hit_rock {
            self.die(DeathCause::Rock);
            return;
        }
        for (x, y, height) in smashed {
            self.score += 20;
            self.particles.spawn_rock_burst(vec2(x, y), height);
            self.particles
                .spawn_text(vec2(x, y - height - 16.0), "+20", GOLD, 15.0);
            self.add_shake(3.4);
            self.hitstop = self.hitstop.max(0.04);
        }

        if self.player.pos.y > GROUND_Y + 430.0 {
            self.die(DeathCause::Chasm);
            return;
        }

        // Combo window, momentum and the Arus Senja surge (with hysteresis).
        if self.combo > 0 {
            self.combo_timer -= dt;
            if self.combo_timer <= 0.0 {
                self.combo = 0;
                self.combo_timer = 0.0;
                self.momentum = (self.momentum - 0.12).max(0.0);
            }
        }
        if self.surge {
            self.momentum -= 0.045 * dt;
            if self.momentum <= SURGE_OFF {
                self.surge = false;
            }
        } else {
            self.momentum = (self.momentum - 0.010 * dt).max(0.0);
        }
        self.momentum = self.momentum.clamp(0.0, 1.0);

        self.distance_m = ((self.player.pos.x - START_X) / PIXELS_PER_METER).max(0.0);

        // Stream terrain ahead and prune what was left behind.
        self.terrain
            .ensure_ahead(self.player.pos.x + view.width + 1000.0);
        self.terrain.cull_before(self.player.pos.x - 800.0);

        // Dash spark trail.
        if dashing {
            let p = self.player.body_center() + vec2(-12.0, 8.0);
            self.particles.spawn_spark_trail(p);
        }

        // Camera follow (lazier vertically for a floating horizon feel).
        let target_x = self.player.pos.x - (view.ox + 360.0);
        self.cam.x += (target_x - self.cam.x) * (1.0 - (-dt * 12.0).exp());
        let desired_y = ((self.player.pos.y - GROUND_Y) * 0.72).clamp(-105.0, 82.0);
        self.cam.y += (desired_y - self.cam.y) * (1.0 - (-dt * 4.5).exp());

        self.shake *= (-dt * 7.0).exp();
        if self.shake < 0.04 {
            self.shake = 0.0;
        }

        self.particles.update_world(dt);
        self.particles
            .update_ambient(dt, self.time, view.width, view.height, self.cam.x);
    }

    fn shake_offset(&self) -> Vec2 {
        if !self.save.shake || self.shake <= 0.01 {
            return Vec2::ZERO;
        }
        let t = self.time;
        let dx = (t * 61.0).sin() * 0.6 + (t * 113.0 + 1.7).sin() * 0.4;
        let dy = (t * 53.0 + 0.9).sin() * 0.6 + (t * 97.0 + 2.3).sin() * 0.4;
        vec2(dx, dy) * self.shake
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

impl Game {
    fn draw(&self, view: &Viewport, layout: &Layout) {
        let phase = sky_phase(self.time);
        let cam = self.cam + self.shake_offset();
        let speed_ratio = if self.screen == Screen::Playing
            && !self.updater.popup_open()
            && !self.controls_open
        {
            if self.player.is_dashing() {
                0.95
            } else if self.surge {
                0.5
            } else {
                0.0
            }
        } else {
            0.0
        };

        // Living world: sky, parallax scenery, terrain, courier and particles.
        self.renderer.draw_sky(view, phase, self.time, cam.x);
        self.renderer
            .draw_scenery_back(view, cam, phase, self.time);
        self.particles.draw_motes(view, self.time);
        self.renderer
            .draw_world(view, cam, &self.terrain, phase, self.time);
        if self.player.alive {
            self.renderer
                .draw_player(view, cam, &self.player, phase);
        }
        self.particles.draw_world(view, cam);
        self.particles
            .draw_fireflies(view, self.time, cam.x, phase);
        self.renderer
            .draw_scenery_foreground(view, cam, phase, self.time);
        self.renderer.draw_post(view, phase, speed_ratio);

        // Screen UI.
        match self.screen {
            Screen::Menu => self.draw_menu(view, layout, phase),
            Screen::Playing => {
                draw_hud_shading(view);
                self.draw_hud(view);
            }
            Screen::Paused => {
                draw_hud_shading(view);
                self.draw_hud(view);
                self.draw_pause(view, layout);
            }
            Screen::GameOver => self.draw_game_over(view, layout),
        }

        if self.controls_open {
            self.draw_controls(view, layout);
        }
        if let Some(popup) = &layout.popup {
            self.draw_update_popup(view, popup);
        }
    }

    fn menu_status(&self) -> Option<(String, Color)> {
        match &self.updater.check_state {
            CheckState::Checking => Some((
                "Memeriksa pembaruan...".to_string(),
                with_alpha(CREAM, 0.72),
            )),
            CheckState::Available => {
                let v = self
                    .updater
                    .available
                    .as_ref()
                    .map(|i| i.version.to_string())
                    .unwrap_or_default();
                Some((
                    format!("Versi baru v{v} tersedia. Klik CEK UPDATE untuk memasangnya."),
                    GOLD,
                ))
            }
            CheckState::UpToDate => self
                .updater
                .status_note
                .clone()
                .map(|s| (s, with_alpha(CREAM, 0.72))),
            CheckState::Error(_) => self
                .updater
                .status_note
                .clone()
                .map(|s| (s, Color::new(1.0, 0.62, 0.52, 0.95))),
            CheckState::Idle => None,
        }
    }

    fn draw_menu(&self, view: &Viewport, layout: &Layout, phase: f32) {
        draw_menu_scrim(view, phase);
        let ux = view.ox;
        let uy = view.oy;
        let pal = sky_palette(phase);

        // Eyebrow pill.
        let badge = Rect::new(ux + 84.0, uy + 82.0, 202.0, 30.0);
        draw_pill(
            badge,
            Color::new(0.04, 0.05, 0.12, 0.55),
            with_alpha(GOLD, 0.62),
        );
        draw_display_centered(
            "2D ENDLESS RUNNER",
            badge.x + badge.w * 0.5,
            badge.y + 9.5,
            12.0,
            GOLD,
            1.9,
        );

        // Display title.
        draw_display("DUSK", ux + 80.0, uy + 128.0, 84.0, CREAM, 6.0);
        draw_display(
            "COURIER",
            ux + 80.0,
            uy + 206.0,
            84.0,
            mix(GOLD, pal.sun, 0.32),
            6.0,
        );

        // Accent rule + subtitle.
        draw_line(ux + 84.0, uy + 320.0, ux + 142.0, uy + 320.0, 3.0, CORAL);
        draw_line(
            ux + 150.0,
            uy + 320.0,
            ux + 190.0,
            uy + 320.0,
            3.0,
            with_alpha(GOLD, 0.5),
        );
        text_top(
            "Bawa cahaya melintasi senja yang tak pernah diam.",
            ux + 84.0,
            uy + 336.0,
            18.0,
            with_alpha(CREAM, 0.88),
        );

        // Menu buttons.
        for (i, (action, rect)) in layout.menu.iter().enumerate() {
            let focused = self.menu_focus == i || rect.contains(self.mouse);
            match action {
                MenuAction::Start => draw_button(*rect, "MULAI", true, focused, true, 19.0),
                MenuAction::Controls => draw_button(*rect, "KONTROL", false, focused, true, 16.0),
                MenuAction::CheckUpdate => {
                    let checking = self.updater.check_state == CheckState::Checking;
                    let label = if checking { "MEMERIKSA..." } else { "CEK UPDATE" };
                    let enabled = self.updater.can_check();
                    draw_button(*rect, label, false, focused, enabled, 16.0);
                    if self.updater.is_available() && !checking {
                        let px = rect.x + rect.w - 24.0;
                        let py = rect.y + rect.h * 0.5;
                        draw_circle(px, py, 8.0, with_alpha(GOLD, 0.22));
                        draw_circle(px, py, 4.2, GOLD);
                    }
                }
                MenuAction::Quit => draw_button(*rect, "KELUAR", false, focused, true, 16.0),
            }
        }

        // Update / status note below the buttons.
        let mut y = uy + 636.0;
        if let Some((text, color)) = self.menu_status() {
            let lines = wrap_text(&text, 14.0, 452.0);
            for line in lines.iter().take(2) {
                text_top(line, ux + 84.0, y, 14.0, color);
                y += 19.0;
            }
        }

        // Footer version + hint.
        draw_display(
            &format!("V{}  /  RUST + MACROQUAD", updater::CURRENT_VERSION),
            ux + 84.0,
            uy + 694.0,
            10.0,
            with_alpha(CREAM, 0.42),
            1.6,
        );
        draw_display_right(
            "SPASI / ENTER UNTUK MEMILIH",
            ux + DESIGN_W - 52.0,
            uy + 694.0,
            10.0,
            with_alpha(CREAM, 0.38),
            1.5,
        );

        // Record pill top-right.
        if self.save.high_score > 0 {
            let label = format!("REKOR  {}", format_number(self.save.high_score));
            let w = rnd::display_width(&label, 13.0, 1.6) + 38.0;
            let pill = Rect::new(ux + DESIGN_W - 52.0 - w, uy + 38.0, w, 34.0);
            draw_pill(
                pill,
                Color::new(0.03, 0.04, 0.10, 0.55),
                with_alpha(GOLD, 0.45),
            );
            draw_display_centered(&label, pill.x + pill.w * 0.5, pill.y + 10.5, 13.0, GOLD, 1.6);
        }
    }

    fn draw_hud(&self, view: &Viewport) {
        let ux = view.ox;
        let uy = view.oy;

        // Score block (top-left).
        draw_display("SKOR", ux + 44.0, uy + 26.0, 10.0, with_alpha(CREAM, 0.72), 2.0);
        draw_display(&format_number(self.score), ux + 42.0, uy + 42.0, 34.0, CREAM, 2.2);
        let shown_best = self.save.high_score.max(self.score);
        text_top(
            &format!("Rekor {}", format_number(shown_best)),
            ux + 44.0,
            uy + 84.0,
            13.0,
            with_alpha(CREAM, 0.62),
        );

        // Momentum / Arus Senja gauge.
        let label = if self.surge {
            "ARUS SENJA AKTIF  +6%"
        } else {
            "ARUS SENJA"
        };
        let label_col = if self.surge { GOLD } else { with_alpha(CREAM, 0.72) };
        draw_display(label, ux + 44.0, uy + 112.0, 10.0, label_col, 1.8);
        let bar = Rect::new(ux + 44.0, uy + 130.0, 220.0, 10.0);
        fill_rounded_rect(bar, 5.0, Color::new(0.03, 0.04, 0.10, 0.72));
        stroke_rounded_rect(bar, 5.0, 1.2, with_alpha(CREAM, 0.22));
        if self.momentum > 0.004 {
            if self.surge {
                fill_rounded_rect(
                    Rect::new(bar.x - 4.0, bar.y - 4.0, bar.w + 8.0, bar.h + 8.0),
                    9.0,
                    with_alpha(GOLD, 0.18),
                );
            }
            let w = (bar.w - 4.0) * self.momentum.clamp(0.0, 1.0);
            let fill_rect = Rect::new(bar.x + 2.0, bar.y + 2.0, w.max(2.0), bar.h - 4.0);
            let fill_col = if self.surge {
                mix(GOLD, CORAL, 0.32)
            } else {
                mix(Color::new(1.0, 0.62, 0.36, 1.0), GOLD, 0.35)
            };
            fill_rounded_rect(fill_rect, 3.0, fill_col);
            draw_circle(
                fill_rect.x + fill_rect.w,
                fill_rect.y + fill_rect.h * 0.5,
                2.4,
                Color::new(1.0, 0.95, 0.82, 0.95),
            );
        }
        let tick_x = bar.x + 2.0 + (bar.w - 4.0) * SURGE_ON;
        draw_line(tick_x, bar.y - 4.0, tick_x, bar.y + bar.h + 4.0, 1.6, with_alpha(CREAM, 0.65));

        // Distance (top-right).
        draw_display_right("JARAK", ux + 1236.0, uy + 26.0, 10.0, with_alpha(CREAM, 0.72), 2.0);
        draw_display_right(
            &format!("{} M", self.distance_m.round() as u64),
            ux + 1236.0,
            uy + 42.0,
            24.0,
            CREAM,
            2.0,
        );
        draw_display_right(
            "ESC = JEDA",
            ux + 1236.0,
            uy + 672.0,
            10.0,
            with_alpha(CREAM, 0.45),
            1.5,
        );

        // Combo (top-centre).
        if self.combo > 0 {
            let cx = ux + DESIGN_W * 0.5;
            let mult = self.multiplier();
            draw_display_centered(
                &format!("KOMBO {}", self.combo),
                cx,
                uy + 28.0,
                13.0,
                with_alpha(CREAM, 0.85),
                2.0,
            );
            draw_display_centered(
                &format!("X{mult}"),
                cx,
                uy + 48.0,
                28.0,
                if mult >= 2 { GOLD } else { CREAM },
                2.4,
            );
            let frac = (self.combo_timer / COMBO_WINDOW).clamp(0.0, 1.0);
            let track = Rect::new(cx - 62.0, uy + 88.0, 124.0, 5.0);
            fill_rounded_rect(track, 2.5, Color::new(0.03, 0.04, 0.10, 0.66));
            if frac > 0.01 {
                fill_rounded_rect(
                    Rect::new(track.x, track.y, track.w * frac, track.h),
                    2.5,
                    if mult >= 2 { GOLD } else { CREAM },
                );
            }
        }

        // Surge banner.
        if self.surge_banner > 0.0 {
            let a = (self.surge_banner / 0.6).clamp(0.0, 1.0);
            let cx = ux + DESIGN_W * 0.5;
            let y = uy + 150.0 - (1.0 - a) * 8.0;
            draw_display_centered("ARUS SENJA AKTIF", cx, y, 18.0, with_alpha(GOLD, a), 3.2);
            draw_display_centered(
                "KECEPATAN +6%  /  JANGKAUAN LENTERA LEBIH LUAS",
                cx,
                y + 26.0,
                9.0,
                with_alpha(CREAM, a * 0.8),
                1.6,
            );
        }

        // Opening tutorial chips.
        let hint_alpha = if self.run_time < 0.7 {
            (self.run_time / 0.7).clamp(0.0, 1.0)
        } else if self.run_time < 4.6 {
            1.0
        } else {
            (1.0 - (self.run_time - 4.6) / 0.7).clamp(0.0, 1.0)
        };
        if hint_alpha > 0.01 {
            let cx = ux + DESIGN_W * 0.5;
            let y = uy + 652.0;
            let chip_a = "SPASI / KLIK = LOMPAT";
            let chip_b = "SHIFT / KANAN = DASH";
            let wa = rnd::display_width(chip_a, 11.0, 1.6) + 34.0;
            let wb = rnd::display_width(chip_b, 11.0, 1.6) + 34.0;
            let gap = 14.0;
            let x0 = cx - (wa + gap + wb) * 0.5;
            let a = Rect::new(x0, y, wa, 32.0);
            let b = Rect::new(x0 + wa + gap, y, wb, 32.0);
            draw_pill(
                a,
                Color::new(0.03, 0.04, 0.10, 0.62 * hint_alpha),
                with_alpha(GOLD, 0.42 * hint_alpha),
            );
            draw_display_centered(
                chip_a,
                a.x + a.w * 0.5,
                a.y + 10.5,
                11.0,
                with_alpha(CREAM, 0.95 * hint_alpha),
                1.6,
            );
            draw_pill(
                b,
                Color::new(0.03, 0.04, 0.10, 0.62 * hint_alpha),
                with_alpha(CORAL, 0.42 * hint_alpha),
            );
            draw_display_centered(
                chip_b,
                b.x + b.w * 0.5,
                b.y + 10.5,
                11.0,
                with_alpha(CREAM, 0.95 * hint_alpha),
                1.6,
            );
        }
    }

    fn draw_pause(&self, view: &Viewport, layout: &Layout) {
        draw_scrim(view, 0.58);
        let panel = pause_panel(view);
        draw_panel(
            panel,
            26.0,
            Color::new(0.045, 0.055, 0.125, 0.94),
            with_alpha(CREAM, 0.16),
        );
        let cx = panel.x + panel.w * 0.5;
        draw_display_centered("JEDA", cx, panel.y + 28.0, 11.0, GOLD, 2.6);
        draw_display_centered("ISTIRAHAT SEJENAK", cx, panel.y + 50.0, 30.0, CREAM, 2.4);
        text_top_centered(
            &format!(
                "Skor {}  -  Jarak {} m  -  Kombo x{}",
                format_number(self.score),
                self.distance_m.round() as u64,
                self.multiplier().max(1)
            ),
            cx,
            panel.y + 98.0,
            14.0,
            with_alpha(CREAM, 0.68),
        );
        for (action, rect) in &layout.pause {
            let hovered = rect.contains(self.mouse);
            match action {
                PauseAction::Resume => draw_button(*rect, "LANJUTKAN", true, hovered, true, 16.0),
                PauseAction::Restart => {
                    draw_button(*rect, "MULAI ULANG", false, hovered, true, 15.0)
                }
                PauseAction::Controls => draw_button(*rect, "KONTROL", false, hovered, true, 15.0),
                PauseAction::Menu => draw_button(*rect, "MENU UTAMA", false, hovered, true, 15.0),
            }
        }
    }

    fn draw_game_over(&self, view: &Viewport, layout: &Layout) {
        draw_scrim(view, 0.56);
        let panel = over_panel(view);
        draw_panel(
            panel,
            26.0,
            Color::new(0.045, 0.055, 0.125, 0.95),
            with_alpha(CREAM, 0.16),
        );
        let cx = panel.x + panel.w * 0.5;
        draw_display_centered("PERJALANAN BERAKHIR", cx, panel.y + 30.0, 11.0, CORAL, 2.6);
        draw_display_centered("LENTERA PADAM", cx, panel.y + 52.0, 38.0, CREAM, 3.0);
        let cause = match self.death_cause {
            DeathCause::Rock => "Kurir menabrak batu tajam.",
            DeathCause::Chasm => "Kurir terperosok ke dalam jurang.",
            DeathCause::Wall => "Kurir menabrak tebing di seberang.",
        };
        text_top_centered(cause, cx, panel.y + 104.0, 15.0, with_alpha(CREAM, 0.68));
        draw_display_centered("SKOR", cx, panel.y + 144.0, 10.0, with_alpha(GOLD, 0.9), 2.4);
        draw_display_centered(
            &format_number(self.score),
            cx,
            panel.y + 162.0,
            58.0,
            GOLD,
            3.2,
        );
        let best = format_number(self.save.high_score);
        if self.new_record {
            draw_display_centered(&format!("REKOR BARU!  {best}"), cx, panel.y + 238.0, 14.0, GOLD, 2.2);
        } else {
            draw_display_centered(
                &format!("REKOR TERBAIK  {best}"),
                cx,
                panel.y + 238.0,
                14.0,
                with_alpha(CREAM, 0.72),
                2.2,
            );
        }
        let stats = format!(
            "{} m  -  {} lentera  -  kombo terbaik {}",
            self.distance_m.round() as u64,
            self.lanterns_collected,
            self.best_combo
        );
        text_top_centered(&stats, cx, panel.y + 266.0, 14.0, with_alpha(CREAM, 0.62));

        for (action, rect) in &layout.over {
            let hovered = rect.contains(self.mouse) && self.over_lock <= 0.0;
            match action {
                OverAction::Retry => draw_button(*rect, "MAIN LAGI", true, hovered, true, 16.0),
                OverAction::Menu => draw_button(*rect, "MENU UTAMA", false, hovered, true, 15.0),
            }
        }
        text_top_centered(
            "Tekan R atau Spasi untuk mengulang",
            cx,
            panel.y + 380.0,
            14.0,
            with_alpha(CREAM, 0.55),
        );
    }

    fn draw_controls(&self, view: &Viewport, layout: &Layout) {
        let Some(cl) = &layout.controls else {
            return;
        };
        draw_scrim(view, 0.66);
        let panel = cl.panel;
        draw_panel(
            panel,
            26.0,
            Color::new(0.045, 0.055, 0.125, 0.96),
            with_alpha(CREAM, 0.16),
        );
        let cx = panel.x + panel.w * 0.5;
        draw_display_centered("PANDUAN KURIR", cx, panel.y + 28.0, 10.0, GOLD, 2.6);
        draw_display_centered("KONTROL", cx, panel.y + 48.0, 34.0, CREAM, 3.0);
        draw_line(
            panel.x + 44.0,
            panel.y + 102.0,
            panel.x + panel.w - 44.0,
            panel.y + 102.0,
            1.0,
            with_alpha(CREAM, 0.14),
        );

        let rows: [(&str, &str); 5] = [
            (
                "SPASI / KLIK / ATAS",
                "Lompat. Tahan tombolnya untuk lompat lebih tinggi.",
            ),
            (
                "SPASI LAGI DI UDARA",
                "Lompat ganda untuk melewati jurang yang lebar.",
            ),
            (
                "SHIFT / KANAN",
                "Dash singkat: kebal sesaat dan menghancurkan batu tajam.",
            ),
            ("ESC / P", "Jeda permainan kapan saja."),
            ("R", "Mulai ulang saat game over atau saat jeda."),
        ];
        for (i, (keys, desc)) in rows.iter().enumerate() {
            let row_y = panel.y + 122.0 + i as f32 * 54.0;
            let key_rect = Rect::new(panel.x + 44.0, row_y + 2.0, 246.0, 32.0);
            fill_rounded_rect(key_rect, 8.0, Color::new(0.02, 0.03, 0.08, 0.75));
            stroke_rounded_rect(key_rect, 8.0, 1.1, with_alpha(GOLD, 0.42));
            draw_display_centered(
                keys,
                key_rect.x + key_rect.w * 0.5,
                key_rect.y + 10.0,
                12.0,
                GOLD,
                1.2,
            );
            let desc_lines = wrap_text(desc, 15.0, panel.w - 318.0 - 44.0);
            text_lines_top(
                &desc_lines,
                panel.x + 318.0,
                row_y + 4.0,
                15.0,
                21.0,
                with_alpha(CREAM, 0.88),
            );
        }

        // Settings row.
        draw_line(
            panel.x + 44.0,
            panel.y + 398.0,
            panel.x + panel.w - 44.0,
            panel.y + 398.0,
            1.0,
            with_alpha(CREAM, 0.12),
        );
        text_top("Getaran layar", panel.x + 44.0, panel.y + 412.0, 16.0, CREAM);
        text_top(
            "Efek guncangan halus saat dash, mendarat, dan kombo.",
            panel.x + 176.0,
            panel.y + 414.0,
            13.0,
            with_alpha(CREAM, 0.55),
        );
        let toggle = cl.shake_toggle;
        let on = self.save.shake;
        let fill = if on {
            with_alpha(GOLD, 0.92)
        } else {
            Color::new(0.10, 0.12, 0.22, 0.9)
        };
        let border = if on {
            Color::new(1.0, 0.93, 0.78, 0.75)
        } else {
            with_alpha(CREAM, 0.3)
        };
        fill_rounded_rect(toggle, toggle.h * 0.5, fill);
        stroke_rounded_rect(toggle, toggle.h * 0.5, 1.2, border);
        draw_display_centered(
            if on { "AKTIF" } else { "NONAKTIF" },
            toggle.x + toggle.w * 0.5,
            toggle.y + 11.5,
            11.0,
            if on { INK } else { with_alpha(CREAM, 0.85) },
            1.5,
        );

        let hovered = cl.close.contains(self.mouse);
        draw_button(cl.close, "TUTUP", true, hovered, true, 16.0);
    }

    fn draw_update_popup(&self, view: &Viewport, popup: &PopupLayout) {
        draw_scrim(view, 0.62);
        let panel = popup.panel;
        draw_panel(
            panel,
            26.0,
            Color::new(0.045, 0.055, 0.125, 0.97),
            with_alpha(CREAM, 0.18),
        );
        let x = panel.x + 34.0;

        draw_display(
            "PEMBARUAN TERSEDIA",
            x,
            panel.y + popup.eyebrow_y,
            11.0,
            GOLD,
            2.6,
        );
        draw_display(&popup.title, x, panel.y + popup.title_y, 30.0, CREAM, 2.4);
        text_top(
            &popup.sub,
            x,
            panel.y + popup.sub_y,
            15.0,
            with_alpha(CREAM, 0.65),
        );
        draw_line(
            x,
            panel.y + popup.divider_y,
            panel.x + panel.w - 34.0,
            panel.y + popup.divider_y,
            1.0,
            with_alpha(CREAM, 0.14),
        );
        draw_display(
            "CATATAN RILIS",
            x,
            panel.y + popup.notes_heading_y,
            10.0,
            with_alpha(GOLD, 0.85),
            2.2,
        );
        text_lines_top(
            &popup.notes_lines,
            x,
            panel.y + popup.notes_y,
            15.0,
            21.0,
            with_alpha(CREAM, 0.86),
        );

        if popup.has_message {
            let col = if popup.message_warning {
                Color::new(1.0, 0.64, 0.54, 0.96)
            } else {
                with_alpha(CREAM, 0.85)
            };
            text_lines_top(
                &popup.message_lines,
                x,
                panel.y + popup.message_y,
                15.0,
                21.0,
                col,
            );
        }

        if let Some(py) = popup.progress_y {
            let py_abs = panel.y + py;
            let bar = Rect::new(x, py_abs + 22.0, panel.w - 68.0, 10.0);
            match popup.progress_kind {
                ProgressKind::Download => {
                    let (received, total) = match &self.updater.phase {
                        Some(UpdatePhase::Downloading { received, total, .. }) => (*received, *total),
                        _ => (0, None),
                    };
                    let frac = match total {
                        Some(t) if t > 0 => (received as f32 / t as f32).clamp(0.0, 1.0),
                        _ => 0.0,
                    };
                    let label = match total {
                        Some(t) if t > 0 => format!(
                            "Mengunduh pembaruan...  {}%  ({} / {} MB)",
                            (frac * 100.0).round() as u32,
                            format_mb(received),
                            format_mb(t)
                        ),
                        _ => format!("Mengunduh pembaruan...  {}", format_mb(received)),
                    };
                    text_top(&label, x, py_abs, 14.0, with_alpha(CREAM, 0.82));
                    draw_progress_track(bar);
                    let fill_w = (bar.w - 4.0) * frac;
                    if fill_w > 1.0 {
                        fill_rounded_rect(
                            Rect::new(bar.x + 2.0, bar.y + 2.0, fill_w.max(3.0), bar.h - 4.0),
                            3.0,
                            GOLD,
                        );
                        let cap_x = bar.x + 2.0 + fill_w;
                        draw_circle(cap_x, bar.y + bar.h * 0.5, 8.0, with_alpha(GOLD, 0.22));
                        draw_circle(
                            cap_x,
                            bar.y + bar.h * 0.5,
                            3.4,
                            Color::new(1.0, 0.96, 0.84, 0.95),
                        );
                    }
                }
                ProgressKind::Installing => {
                    text_top("Memasang pembaruan...", x, py_abs, 14.0, with_alpha(CREAM, 0.82));
                    draw_progress_track(bar);
                    self.draw_indeterminate(bar, 0.6);
                }
                ProgressKind::Relaunch => {
                    text_top(
                        "Pembaruan terpasang. Memulai ulang aplikasi...",
                        x,
                        py_abs,
                        14.0,
                        with_alpha(CREAM, 0.82),
                    );
                    draw_progress_track(bar);
                    self.draw_indeterminate(bar, 1.0);
                }
                ProgressKind::None => {}
            }
        }

        if let Some((rect, label)) = &popup.primary {
            draw_button(*rect, label, true, rect.contains(self.mouse), true, 15.0);
        }
        if let Some((rect, label)) = &popup.secondary {
            draw_button(*rect, label, false, rect.contains(self.mouse), true, 15.0);
        }
    }

    fn draw_indeterminate(&self, bar: Rect, alpha: f32) {
        let inner = Rect::new(bar.x + 2.0, bar.y + 2.0, bar.w - 4.0, bar.h - 4.0);
        let frac = (self.time * 0.85).fract();
        let w = 90.0f32.min(inner.w * 0.45);
        let span = inner.w + w;
        let x = inner.x - w + span * frac;
        let x0 = x.max(inner.x);
        let x1 = (x + w).min(inner.x + inner.w);
        if x1 > x0 + 1.0 {
            draw_rectangle(x0, inner.y, x1 - x0, inner.h, with_alpha(GOLD, 0.85 * alpha));
        }
    }
}

fn format_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 10.0 {
        format!("{mb:.0}")
    } else {
        format!("{mb:.1}").replace('.', ",")
    }
}

fn draw_progress_track(bar: Rect) {
    fill_rounded_rect(bar, bar.h * 0.5, Color::new(0.02, 0.03, 0.08, 0.8));
    stroke_rounded_rect(bar, bar.h * 0.5, 1.1, with_alpha(CREAM, 0.2));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_use_dot_thousands() {
        assert_eq!(format_number(0), "0");
        assert_eq!(format_number(999), "999");
        assert_eq!(format_number(1000), "1.000");
        assert_eq!(format_number(1234567), "1.234.567");
    }

    #[test]
    fn megabyte_labels_are_compact() {
        assert_eq!(format_mb(1024 * 1024), "1,0");
        assert_eq!(format_mb(4 * 1024 * 1024 + 512 * 1024), "4,5");
        assert_eq!(format_mb(24 * 1024 * 1024), "24");
    }

    #[test]
    fn camera_maps_logical_canvas_top_left_to_top_of_screen() {
        use macroquad::camera::Camera;
        let view = Viewport::from_screen(1280.0, 720.0);
        let m = build_camera(&view).matrix();
        let top_left = m.transform_point3(vec3(0.0, 0.0, 0.0));
        let bottom_right = m.transform_point3(vec3(view.width, view.height, 0.0));
        // NDC y = +1 is the top of the screen, -1 the bottom.
        assert!((top_left.x + 1.0).abs() < 1e-4);
        assert!((top_left.y - 1.0).abs() < 1e-4);
        assert!((bottom_right.x - 1.0).abs() < 1e-4);
        assert!((bottom_right.y + 1.0).abs() < 1e-4);
    }
}


