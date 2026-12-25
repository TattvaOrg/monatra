use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Transform {
    #[default]
    Normal,
    Rotate90,
    Rotate180,
    Rotate270,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

impl Transform {
    pub fn as_niri_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Rotate90 => "90",
            Self::Rotate180 => "180",
            Self::Rotate270 => "270",
            Self::Flipped => "flipped",
            Self::Flipped90 => "flipped-90",
            Self::Flipped180 => "flipped-180",
            Self::Flipped270 => "flipped-270",
        }
    }

    pub fn from_niri_str(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "90" | "rotate90" => Self::Rotate90,
            "180" | "rotate180" => Self::Rotate180,
            "270" | "rotate270" => Self::Rotate270,
            "flipped" => Self::Flipped,
            "flipped-90" | "flipped90" => Self::Flipped90,
            "flipped-180" | "flipped180" => Self::Flipped180,
            "flipped-270" | "flipped270" => Self::Flipped270,
            _ => Self::Normal,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Normal => Self::Rotate90,
            Self::Rotate90 => Self::Rotate180,
            Self::Rotate180 => Self::Rotate270,
            Self::Rotate270 => Self::Flipped,
            Self::Flipped => Self::Flipped90,
            Self::Flipped90 => Self::Flipped180,
            Self::Flipped180 => Self::Flipped270,
            Self::Flipped270 => Self::Normal,
        }
    }

    pub fn is_portrait(self) -> bool {
        matches!(
            self,
            Self::Rotate90 | Self::Rotate270 | Self::Flipped90 | Self::Flipped270
        )
    }
}

impl fmt::Display for Transform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_niri_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
    pub is_preferred: bool,
}

impl Mode {
    pub fn format_niri(&self) -> String {
        let hz = self.refresh_mhz as f64 / 1000.0;
        format!("{}x{}@{:.3}", self.width, self.height, hz)
    }

    pub fn format_short(&self) -> String {
        let hz = self.refresh_mhz as f64 / 1000.0;
        format!("{}x{} @ {:.2} Hz", self.width, self.height, hz)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Focus,
    Fullscreen,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub app_id: String,
    pub output: String,
    pub is_focused: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Output {
    pub name: String,
    pub make: String,
    pub model: String,
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
    pub logical_width: u32,
    pub logical_height: u32,
    pub scale: f64,
    pub transform: Transform,
    pub current_mode: Option<usize>,
    pub modes: Vec<Mode>,
}

impl Output {
    pub fn selected_mode(&self) -> Option<&Mode> {
        self.current_mode.and_then(|idx| self.modes.get(idx))
    }

    pub fn effective_logical_size(&self) -> (u32, u32) {
        if let Some(mode) = self.selected_mode() {
            let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
            let (raw_w, raw_h) = if self.transform.is_portrait() {
                (mode.height, mode.width)
            } else {
                (mode.width, mode.height)
            };
            let w = ((raw_w as f64) / scale).round().max(1.0) as u32;
            let h = ((raw_h as f64) / scale).round().max(1.0) as u32;
            (w, h)
        } else {
            (self.logical_width.max(1), self.logical_height.max(1))
        }
    }

    pub fn display_label(&self) -> String {
        if self.model.is_empty() || self.model == "Unknown" {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.model)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_output() -> Output {
        Output {
            name: "HDMI-A-1".to_string(),
            make: "Sharp".to_string(),
            model: "Sharp TV".to_string(),
            enabled: true,
            x: 1366,
            y: 0,
            logical_width: 1920,
            logical_height: 1080,
            scale: 1.0,
            transform: Transform::Normal,
            current_mode: Some(0),
            modes: vec![Mode {
                width: 1920,
                height: 1080,
                refresh_mhz: 60000,
                is_preferred: true,
            }],
        }
    }

    #[test]
    fn logical_size_respects_scale_and_rotation() {
        let mut out = sample_output();
        out.scale = 1.5;
        assert_eq!(out.effective_logical_size(), (1280, 720));

        out.transform = Transform::Rotate90;
        assert_eq!(out.effective_logical_size(), (720, 1280));
    }

    #[test]
    fn transform_round_trip() {
        let t = Transform::from_niri_str("flipped-270");
        assert_eq!(t, Transform::Flipped270);
        assert_eq!(t.as_niri_str(), "flipped-270");
    }
}
