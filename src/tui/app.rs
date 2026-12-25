use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};

use crate::audio::{
    AudioStream, AudioTarget, apply_audio_target, list_audio_streams, list_audio_targets,
    route_stream_to_target,
};
use crate::backend::DisplayBackend;
use crate::layout::{SnapDirection, find_overlaps, normalize_origin, nudge_output, snap_output};
use crate::model::{Output, WindowAction, WindowInfo};
use crate::persist::{
    ProfileStore, apply_saved_profile, default_profiles_path, load_profiles, save_profiles,
    snapshot_outputs,
};
use crate::tui::canvas::render_canvas;

const ROLLBACK_SECONDS: u64 = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
enum ModeState {
    Normal,
    Windows,
    Audio {
        streams: Vec<AudioStream>,
        targets: Vec<AudioTarget>,
        stream_cursor: usize,
        target_cursor: usize,
    },
    SnapSelect,
    ConfirmApply {
        deadline: Instant,
    },
    SaveProfile {
        input: String,
    },
    LoadProfile {
        names: Vec<String>,
        cursor: usize,
    },
}

pub struct App<'a> {
    backend: &'a dyn DisplayBackend,
    outputs: Vec<Output>,
    windows: Vec<WindowInfo>,
    snapshot_before_apply: Option<Vec<Output>>,
    selected: usize,
    selected_window: usize,
    target_output: usize,
    dry_run: bool,
    status: String,
    mode: ModeState,
}

impl<'a> App<'a> {
    pub fn new(backend: &'a dyn DisplayBackend, outputs: Vec<Output>, dry_run: bool) -> Self {
        let windows = backend.list_windows().unwrap_or_default();
        Self {
            backend,
            outputs,
            windows,
            snapshot_before_apply: None,
            selected: 0,
            selected_window: 0,
            target_output: 0,
            dry_run,
            status: format!(
                "Loaded {} output(s) via {}",
                if dry_run { "dry-run" } else { "live" },
                backend.name()
            ),
            mode: ModeState::Normal,
        }
    }

    pub fn run(&mut self) -> Result<(), String> {
        enable_raw_mode().map_err(|e| format!("failed to enable raw mode: {e}"))?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)
            .map_err(|e| format!("failed to enter alternate screen: {e}"))?;

        let backend = CrosstermBackend::new(stdout);
        let mut terminal =
            Terminal::new(backend).map_err(|e| format!("failed to init terminal: {e}"))?;

        let res = self.event_loop(&mut terminal);

        let _ = disable_raw_mode();
        let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
        let _ = terminal.show_cursor();

        res
    }

    fn event_loop(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    ) -> Result<(), String> {
        loop {
            if let ModeState::ConfirmApply { deadline } = self.mode
                && Instant::now() >= deadline
            {
                self.revert_apply();
            }

            terminal
                .draw(|f| self.draw(f))
                .map_err(|e| format!("draw failed: {e}"))?;

            if event::poll(Duration::from_millis(200)).map_err(|e| format!("poll failed: {e}"))?
                && let Event::Key(key) = event::read().map_err(|e| format!("read failed: {e}"))?
                && self.handle_key(key)?
            {
                return Ok(());
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> Result<bool, String> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Ok(true);
        }

        match &mut self.mode {
            ModeState::ConfirmApply { .. } => {
                match key.code {
                    KeyCode::Char('y') | KeyCode::Enter => {
                        self.snapshot_before_apply = None;
                        self.mode = ModeState::Normal;
                        self.status = "Layout confirmed".to_string();
                    }
                    KeyCode::Char('n') | KeyCode::Esc => {
                        self.revert_apply();
                    }
                    _ => {}
                }
                return Ok(false);
            }
            ModeState::SaveProfile { input } => {
                match key.code {
                    KeyCode::Esc => {
                        self.mode = ModeState::Normal;
                        self.status = "Save cancelled".to_string();
                    }
                    KeyCode::Enter => {
                        let name = input.trim().to_string();
                        self.mode = ModeState::Normal;
                        if !name.is_empty() {
                            self.save_profile(&name);
                        } else {
                            self.status = "Profile name cannot be empty".to_string();
                        }
                    }
                    KeyCode::Backspace => {
                        input.pop();
                    }
                    KeyCode::Char(c) => {
                        input.push(c);
                    }
                    _ => {}
                }
                return Ok(false);
            }
            ModeState::LoadProfile { names, cursor } => {
                match key.code {
                    KeyCode::Esc => {
                        self.mode = ModeState::Normal;
                        self.status = "Profile load cancelled".to_string();
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if *cursor > 0 {
                            *cursor -= 1;
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if *cursor + 1 < names.len() {
                            *cursor += 1;
                        }
                    }
                    KeyCode::Enter => {
                        let chosen = names.get(*cursor).cloned();
                        self.mode = ModeState::Normal;
                        if let Some(name) = chosen {
                            self.load_profile(&name);
                        }
                    }
                    _ => {}
                }
                return Ok(false);
            }
            ModeState::Audio {
                streams,
                targets,
                stream_cursor,
                target_cursor,
            } => {
                let total_rows = 1 + streams.len();
                match key.code {
                    KeyCode::Char('q') => return Ok(true),
                    KeyCode::Esc | KeyCode::Char('r') => {
                        self.mode = ModeState::Normal;
                        self.status = "Returned to layout view".to_string();
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if *stream_cursor > 0 {
                            *stream_cursor -= 1;
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if *stream_cursor + 1 < total_rows {
                            *stream_cursor += 1;
                        }
                    }
                    KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => {
                        if !targets.is_empty() {
                            *target_cursor = (*target_cursor + targets.len() - 1) % targets.len();
                        }
                    }
                    KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                        if !targets.is_empty() {
                            *target_cursor = (*target_cursor + 1) % targets.len();
                        }
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        if let Some(target) = targets.get(*target_cursor).cloned() {
                            let res = if *stream_cursor == 0 {
                                apply_audio_target(&target, self.dry_run)
                            } else if let Some(stream) = streams.get(*stream_cursor - 1) {
                                route_stream_to_target(stream.id, &target, self.dry_run)
                            } else {
                                Ok("No stream selected".to_string())
                            };
                            match res {
                                Ok(msg) => {
                                    self.status = msg;
                                    self.open_audio_select();
                                }
                                Err(err) => self.status = err,
                            }
                        }
                    }
                    KeyCode::Char('a') => {
                        if let Some(target) = targets.get(*target_cursor).cloned() {
                            match apply_audio_target(&target, self.dry_run) {
                                Ok(msg) => {
                                    self.status = msg;
                                    self.open_audio_select();
                                }
                                Err(err) => self.status = err,
                            }
                        }
                    }
                    KeyCode::Char('R') => {
                        self.open_audio_select();
                        self.status = "Refreshed audio streams and devices".to_string();
                    }
                    _ => {}
                }
                return Ok(false);
            }
            ModeState::SnapSelect => {
                let dir = match key.code {
                    KeyCode::Left | KeyCode::Char('h') => Some(SnapDirection::LeftOf),
                    KeyCode::Right | KeyCode::Char('l') => Some(SnapDirection::RightOf),
                    KeyCode::Up | KeyCode::Char('k') => Some(SnapDirection::Above),
                    KeyCode::Down | KeyCode::Char('j') => Some(SnapDirection::Below),
                    KeyCode::Esc => {
                        self.mode = ModeState::Normal;
                        self.status = "Snap cancelled".to_string();
                        None
                    }
                    _ => None,
                };
                if let Some(dir) = dir {
                    if self.outputs.len() >= 2 {
                        let anchor = if self.selected == 0 { 1 } else { 0 };
                        snap_output(&mut self.outputs, self.selected, anchor, dir);
                        self.status = format!(
                            "Snapped {} relative to {}",
                            self.outputs[self.selected].name, self.outputs[anchor].name
                        );
                    }
                    self.mode = ModeState::Normal;
                }
                return Ok(false);
            }
            ModeState::Windows => {
                match key.code {
                    KeyCode::Char('q') => return Ok(true),
                    KeyCode::Esc | KeyCode::Char('v') => {
                        self.mode = ModeState::Normal;
                        self.status = "Returned to layout view".to_string();
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if self.selected_window > 0 {
                            self.selected_window -= 1;
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if self.selected_window + 1 < self.windows.len() {
                            self.selected_window += 1;
                        }
                    }
                    KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => {
                        if !self.outputs.is_empty() {
                            self.target_output =
                                (self.target_output + self.outputs.len() - 1) % self.outputs.len();
                        }
                    }
                    KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                        if !self.outputs.is_empty() {
                            self.target_output = (self.target_output + 1) % self.outputs.len();
                        }
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => self.move_selected_window(),
                    KeyCode::Char('f') => self.run_window_action(WindowAction::Focus),
                    KeyCode::Char('F') => self.run_window_action(WindowAction::Fullscreen),
                    KeyCode::Char('x') => self.run_window_action(WindowAction::Close),
                    KeyCode::Char('r') => self.open_audio_select(),
                    KeyCode::Char('R') => {
                        self.refresh_outputs();
                        self.refresh_windows();
                    }
                    _ => {}
                }
                return Ok(false);
            }
            ModeState::Normal => {}
        }

        match key.code {
            KeyCode::Char('q') => return Ok(true),
            KeyCode::Tab | KeyCode::Char('n') => self.select_next(),
            KeyCode::BackTab | KeyCode::Char('p') => self.select_prev(),
            KeyCode::Left | KeyCode::Char('h') => self.nudge(-10, 0),
            KeyCode::Right | KeyCode::Char('l') => self.nudge(10, 0),
            KeyCode::Up | KeyCode::Char('k') => self.nudge(0, -10),
            KeyCode::Down | KeyCode::Char('j') => self.nudge(0, 10),
            KeyCode::Char('H') => self.nudge(-50, 0),
            KeyCode::Char('L') => self.nudge(50, 0),
            KeyCode::Char('K') => self.nudge(0, -50),
            KeyCode::Char('J') => self.nudge(0, 50),
            KeyCode::Char('0') => {
                normalize_origin(&mut self.outputs);
                self.status = "Normalized origin to (0, 0)".to_string();
            }
            KeyCode::Char('s') => {
                if self.outputs.len() < 2 {
                    self.status = "Need at least 2 outputs to snap".to_string();
                } else {
                    self.mode = ModeState::SnapSelect;
                    self.status =
                        "Snap mode: press Left/Right/Up/Down (or Esc to cancel)".to_string();
                }
            }
            KeyCode::Char('m') | KeyCode::Char(']') => self.cycle_mode(1),
            KeyCode::Char('M') | KeyCode::Char('[') => self.cycle_mode(-1),
            KeyCode::Char('+') | KeyCode::Char('=') => self.adjust_scale(0.25),
            KeyCode::Char('-') => self.adjust_scale(-0.25),
            KeyCode::Char('t') => self.cycle_transform(),
            KeyCode::Char('e') => self.toggle_enabled(),
            KeyCode::Char('a') => self.apply_changes(),
            KeyCode::Char('v') => {
                self.refresh_windows();
                self.mode = ModeState::Windows;
                self.status = format!("Apps view: {} window(s)", self.windows.len());
            }
            KeyCode::Char('R') => self.refresh_outputs(),
            KeyCode::Char('w') => {
                self.mode = ModeState::SaveProfile {
                    input: String::new(),
                };
            }
            KeyCode::Char('r') | KeyCode::Char('u') => self.open_audio_select(),
            KeyCode::Char('o') => self.open_load_profile(),
            _ => {}
        }

        Ok(false)
    }

    fn select_next(&mut self) {
        if !self.outputs.is_empty() {
            self.selected = (self.selected + 1) % self.outputs.len();
        }
    }

    fn select_prev(&mut self) {
        if !self.outputs.is_empty() {
            self.selected = (self.selected + self.outputs.len() - 1) % self.outputs.len();
        }
    }

    fn nudge(&mut self, dx: i32, dy: i32) {
        nudge_output(&mut self.outputs, self.selected, dx, dy);
        if let Some(out) = self.outputs.get(self.selected) {
            self.status = format!("Moved {} to ({}, {})", out.name, out.x, out.y);
        }
    }

    fn cycle_mode(&mut self, delta: isize) {
        if let Some(out) = self.outputs.get_mut(self.selected) {
            if out.modes.is_empty() {
                return;
            }
            let len = out.modes.len() as isize;
            let cur = out.current_mode.unwrap_or(0) as isize;
            let next = (cur + delta).rem_euclid(len) as usize;
            out.current_mode = Some(next);
            let label = out.modes[next].format_short();
            self.status = format!("{} mode: {}", out.name, label);
        }
    }

    fn adjust_scale(&mut self, delta: f64) {
        if let Some(out) = self.outputs.get_mut(self.selected) {
            let next = (out.scale + delta).clamp(0.5, 4.0);
            out.scale = (next * 100.0).round() / 100.0;
            self.status = format!("{} scale: {:.2}", out.name, out.scale);
        }
    }

    fn cycle_transform(&mut self) {
        if let Some(out) = self.outputs.get_mut(self.selected) {
            out.transform = out.transform.next();
            self.status = format!("{} transform: {}", out.name, out.transform);
        }
    }

    fn toggle_enabled(&mut self) {
        let enabled_count = self.outputs.iter().filter(|o| o.enabled).count();
        if let Some(out) = self.outputs.get_mut(self.selected) {
            if out.enabled && enabled_count <= 1 {
                self.status = "Cannot disable the last active output".to_string();
                return;
            }
            out.enabled = !out.enabled;
            self.status = format!(
                "{} {}",
                out.name,
                if out.enabled { "enabled" } else { "disabled" }
            );
        }
    }

    fn apply_changes(&mut self) {
        normalize_origin(&mut self.outputs);
        let overlaps = find_overlaps(&self.outputs);
        if !overlaps.is_empty() {
            self.status = "Warning: overlapping outputs detected; continuing apply".to_string();
        }

        let prev = match self.backend.list_outputs() {
            Ok(list) => Some(list),
            Err(_) => Some(self.outputs.clone()),
        };

        match self.backend.apply_outputs(&self.outputs, self.dry_run) {
            Ok(cmds) => {
                if self.dry_run {
                    self.status = format!("Dry-run: {} command(s) ready", cmds.len());
                } else {
                    self.snapshot_before_apply = prev;
                    self.mode = ModeState::ConfirmApply {
                        deadline: Instant::now() + Duration::from_secs(ROLLBACK_SECONDS),
                    };
                    self.status = format!("Applied {} command(s)", cmds.len());
                }
            }
            Err(err) => {
                self.status = format!("Apply error: {err}");
            }
        }
    }

    fn revert_apply(&mut self) {
        if let Some(prev) = self.snapshot_before_apply.take() {
            self.outputs = prev;
            match self.backend.apply_outputs(&self.outputs, self.dry_run) {
                Ok(_) => self.status = "Reverted to previous layout".to_string(),
                Err(err) => self.status = format!("Revert failed: {err}"),
            }
        }
        self.mode = ModeState::Normal;
    }

    fn refresh_outputs(&mut self) {
        match self.backend.list_outputs() {
            Ok(list) => {
                self.outputs = list;
                if self.selected >= self.outputs.len() {
                    self.selected = 0;
                }
                self.status = format!("Refreshed {} output(s)", self.outputs.len());
            }
            Err(err) => {
                self.status = format!("Refresh failed: {err}");
            }
        }
    }

    fn refresh_windows(&mut self) {
        match self.backend.list_windows() {
            Ok(list) => {
                self.windows = list;
                if self.selected_window >= self.windows.len() {
                    self.selected_window = 0;
                }
            }
            Err(err) => {
                self.status = format!("Window refresh failed: {err}");
            }
        }
    }

    fn move_selected_window(&mut self) {
        let Some(win) = self.windows.get(self.selected_window).cloned() else {
            self.status = "No window selected".to_string();
            return;
        };
        let Some(target) = self.outputs.get(self.target_output).cloned() else {
            self.status = "No target screen selected".to_string();
            return;
        };
        if !target.enabled {
            self.status = format!("Target screen {} is disabled", target.name);
            return;
        }
        match self
            .backend
            .move_window_to_output(win.id, &target.name, self.dry_run)
        {
            Ok(cmd) => {
                if self.dry_run {
                    self.status = format!("Dry-run: {cmd}");
                } else {
                    self.status = format!("Moved {} to {}", win.app_id, target.name);
                    self.refresh_windows();
                }
            }
            Err(err) => {
                self.status = format!("Move failed: {err}");
            }
        }
    }

    fn run_window_action(&mut self, action: WindowAction) {
        let Some(win) = self.windows.get(self.selected_window).cloned() else {
            self.status = "No window selected".to_string();
            return;
        };
        match self.backend.window_action(win.id, action, self.dry_run) {
            Ok(cmd) => {
                if self.dry_run {
                    self.status = format!("Dry-run: {cmd}");
                } else {
                    let label = match action {
                        WindowAction::Focus => "Focused",
                        WindowAction::Fullscreen => "Toggled fullscreen for",
                        WindowAction::Close => "Closed",
                    };
                    self.status = format!("{label} {}", win.app_id);
                    self.refresh_windows();
                }
            }
            Err(err) => {
                self.status = format!("Action failed: {err}");
            }
        }
    }

    fn save_profile(&mut self, name: &str) {
        let path = match default_profiles_path() {
            Ok(p) => p,
            Err(err) => {
                self.status = err;
                return;
            }
        };
        let mut store = load_profiles(&path).unwrap_or_else(|_| ProfileStore::default());
        store
            .profiles
            .insert(name.to_string(), snapshot_outputs(&self.outputs));
        match save_profiles(&path, &store) {
            Ok(()) => self.status = format!("Saved profile '{name}' to {}", path.display()),
            Err(err) => self.status = err,
        }
    }

    fn open_audio_select(&mut self) {
        let targets = match list_audio_targets() {
            Ok(t) => t,
            Err(err) => {
                self.status = err;
                return;
            }
        };
        if targets.is_empty() {
            self.status = "No audio outputs found".to_string();
            return;
        }
        let streams = list_audio_streams().unwrap_or_default();
        let target_cursor = targets.iter().position(|t| t.is_active).unwrap_or(0);
        let stream_cursor = if let ModeState::Audio { stream_cursor, .. } = self.mode {
            stream_cursor.min(streams.len())
        } else {
            0
        };
        self.status = format!(
            "Audio view: {} stream(s), {} device(s)",
            streams.len(),
            targets.len()
        );
        self.mode = ModeState::Audio {
            streams,
            targets,
            stream_cursor,
            target_cursor,
        };
    }

    fn open_load_profile(&mut self) {
        let path = match default_profiles_path() {
            Ok(p) => p,
            Err(err) => {
                self.status = err;
                return;
            }
        };
        match load_profiles(&path) {
            Ok(store) => {
                if store.profiles.is_empty() {
                    self.status = format!("No profiles found in {}", path.display());
                } else {
                    let names: Vec<String> = store.profiles.keys().cloned().collect();
                    self.mode = ModeState::LoadProfile { names, cursor: 0 };
                }
            }
            Err(err) => self.status = err,
        }
    }

    fn load_profile(&mut self, name: &str) {
        let path = match default_profiles_path() {
            Ok(p) => p,
            Err(err) => {
                self.status = err;
                return;
            }
        };
        match load_profiles(&path) {
            Ok(store) => {
                if let Some(saved) = store.profiles.get(name) {
                    apply_saved_profile(&mut self.outputs, saved);
                    self.status = format!("Loaded profile '{name}' (press 'a' to apply)");
                } else {
                    self.status = format!("Profile '{name}' not found");
                }
            }
            Err(err) => self.status = err,
        }
    }

    fn draw(&self, frame: &mut ratatui::Frame) {
        let outer = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(10),
                Constraint::Length(3),
                Constraint::Length(2),
            ])
            .split(frame.area());

        if self.mode == ModeState::Windows {
            let win_panes = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
                .split(outer[0]);
            self.render_windows_view(frame, win_panes[0], win_panes[1]);
        } else if let ModeState::Audio {
            streams,
            targets,
            stream_cursor,
            target_cursor,
        } = &self.mode
        {
            let audio_panes = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
                .split(outer[0]);
            self.render_audio_view(
                frame,
                audio_panes[0],
                audio_panes[1],
                streams,
                targets,
                *stream_cursor,
                *target_cursor,
            );
        } else {
            let main_panes = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
                .split(outer[0]);

            render_canvas(frame, main_panes[0], &self.outputs, self.selected);
            self.render_inspector(frame, main_panes[1]);
        }

        let status_block = Block::default().borders(Borders::ALL).title(" Status ");
        let status_p = Paragraph::new(self.status.as_str()).block(status_block);
        frame.render_widget(status_p, outer[1]);

        let help_text = if self.mode == ModeState::Windows {
            "Up/Down:app  Left/Right/Tab:screen  Enter:move  f:focus  F:fullscreen  x:close  r:audio  R:refresh  v/Esc:layout  q:quit"
        } else if matches!(self.mode, ModeState::Audio { .. }) {
            "Up/Down:stream  Left/Right/Tab:device  Enter:route  a:move-all  R:refresh  r/Esc:layout  q:quit"
        } else {
            "Tab:select  Arrows/hjkl:move  s:snap  m/M:mode  +/-:scale  t:rotate  e:toggle  a:apply  v:apps  r:audio  w:save  o:load  R:refresh  q:quit"
        };
        let help = Paragraph::new(help_text)
            .style(Style::default().fg(Color::DarkGray))
            .wrap(Wrap { trim: true });
        frame.render_widget(help, outer[2]);

        self.render_modal(frame);
    }

    fn render_windows_view(&self, frame: &mut ratatui::Frame, left: Rect, right: Rect) {
        let items: Vec<ListItem> = self
            .windows
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let marker = if i == self.selected_window { "*" } else { " " };
                let app = if w.app_id.is_empty() {
                    "app"
                } else {
                    w.app_id.as_str()
                };
                let line = format!("{marker} [{}] {} - {}", w.output, app, w.title);
                let style = if i == self.selected_window {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(line).style(style)
            })
            .collect();

        let win_list = List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Open Apps / Windows "),
        );
        frame.render_widget(win_list, left);

        let target_items: Vec<ListItem> = self
            .outputs
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let marker = if i == self.target_output { ">" } else { " " };
                let state = if o.enabled { "on" } else { "off" };
                let line = format!("{marker} {} [{state}]", o.display_label());
                let style = if i == self.target_output {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(line).style(style)
            })
            .collect();

        let target_list = List::new(target_items).block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Target Screen (Enter to move) "),
        );
        frame.render_widget(target_list, right);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_audio_view(
        &self,
        frame: &mut ratatui::Frame,
        left: Rect,
        right: Rect,
        streams: &[AudioStream],
        targets: &[AudioTarget],
        stream_cursor: usize,
        target_cursor: usize,
    ) {
        let mut stream_items = Vec::with_capacity(1 + streams.len());
        let def_marker = if stream_cursor == 0 { "*" } else { " " };
        let def_style = if stream_cursor == 0 {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        stream_items.push(
            ListItem::new(format!("{def_marker} [System Default / Move All Streams]"))
                .style(def_style),
        );

        for (i, s) in streams.iter().enumerate() {
            let idx = i + 1;
            let marker = if idx == stream_cursor { "*" } else { " " };
            let app = if s.app_name.is_empty() {
                "Audio"
            } else {
                s.app_name.as_str()
            };
            let media = if s.media_name.is_empty() {
                String::new()
            } else {
                format!(" - {}", s.media_name)
            };
            let line = format!("{marker} #{}: {}{} -> {}", s.id, app, media, s.sink_label);
            let style = if idx == stream_cursor {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            stream_items.push(ListItem::new(line).style(style));
        }

        let stream_list = List::new(stream_items).block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Playing Audio Streams "),
        );
        frame.render_widget(stream_list, left);

        let target_items: Vec<ListItem> = targets
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let marker = if i == target_cursor { ">" } else { " " };
                let active = if t.is_active { " [active]" } else { "" };
                let line = format!("{marker} {}{active}", t.label);
                let style = if i == target_cursor {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(line).style(style)
            })
            .collect();

        let target_list = List::new(target_items).block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Output Devices (Enter to route) "),
        );
        frame.render_widget(target_list, right);
    }

    fn render_inspector(&self, frame: &mut ratatui::Frame, area: Rect) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(6), Constraint::Min(6)])
            .split(area);

        let items: Vec<ListItem> = self
            .outputs
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let marker = if i == self.selected { "*" } else { " " };
                let state = if o.enabled { "on" } else { "off" };
                let line = format!("{marker} {} [{state}] ({}, {})", o.name, o.x, o.y);
                let style = if i == self.selected {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(line).style(style)
            })
            .collect();

        let list =
            List::new(items).block(Block::default().borders(Borders::ALL).title(" Outputs "));
        frame.render_widget(list, chunks[0]);

        let detail_text = if let Some(out) = self.outputs.get(self.selected) {
            let mode_str = out
                .selected_mode()
                .map(|m| m.format_short())
                .unwrap_or_else(|| "none".to_string());
            let (lw, lh) = out.effective_logical_size();
            format!(
                "Name: {}\nStatus: {}\nPosition: {}, {}\nLogical: {}x{}\nMode: {}\nScale: {:.2}\nTransform: {}",
                out.display_label(),
                if out.enabled { "enabled" } else { "disabled" },
                out.x,
                out.y,
                lw,
                lh,
                mode_str,
                out.scale,
                out.transform
            )
        } else {
            "No output selected".to_string()
        };

        let details = Paragraph::new(detail_text)
            .block(Block::default().borders(Borders::ALL).title(" Inspector "))
            .wrap(Wrap { trim: true });
        frame.render_widget(details, chunks[1]);
    }

    fn render_modal(&self, frame: &mut ratatui::Frame) {
        match &self.mode {
            ModeState::ConfirmApply { deadline } => {
                let remaining = deadline.saturating_duration_since(Instant::now()).as_secs();
                let area = centered_rect(54, 7, frame.area());
                frame.render_widget(Clear, area);
                let text = format!(
                    "Keep this display layout?\n\nPress y or Enter to confirm.\nPress n or Esc to revert.\n\nReverting automatically in {remaining}s."
                );
                let p = Paragraph::new(text)
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .border_style(Style::default().fg(Color::Yellow))
                            .title(" Confirm Layout "),
                    )
                    .wrap(Wrap { trim: true });
                frame.render_widget(p, area);
            }
            ModeState::SaveProfile { input } => {
                let area = centered_rect(50, 6, frame.area());
                frame.render_widget(Clear, area);
                let text = format!("Profile name: {input}_\n\nEnter: save   Esc: cancel");
                let p = Paragraph::new(text).block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::Cyan))
                        .title(" Save Profile "),
                );
                frame.render_widget(p, area);
            }
            ModeState::LoadProfile { names, cursor } => {
                let area = centered_rect(50, 10, frame.area());
                frame.render_widget(Clear, area);
                let items: Vec<ListItem> = names
                    .iter()
                    .enumerate()
                    .map(|(i, n)| {
                        let prefix = if i == *cursor { "> " } else { "  " };
                        ListItem::new(format!("{prefix}{n}"))
                    })
                    .collect();
                let list = List::new(items).block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::Cyan))
                        .title(" Load Profile (Enter / Esc) "),
                );
                frame.render_widget(list, area);
            }
            ModeState::Normal
            | ModeState::SnapSelect
            | ModeState::Windows
            | ModeState::Audio { .. } => {}
        }
    }
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}
