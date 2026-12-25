use std::collections::{BTreeMap, HashMap};
use std::process::Command;

use serde::Deserialize;

use crate::backend::DisplayBackend;
use crate::model::{Mode, Output, Transform, WindowAction, WindowInfo};

#[derive(Debug, Deserialize)]
struct NiriMode {
    width: u32,
    height: u32,
    refresh_rate: u32,
    is_preferred: bool,
}

#[derive(Debug, Deserialize)]
struct NiriLogical {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f64,
    transform: String,
}

#[derive(Debug, Deserialize)]
struct NiriWorkspace {
    id: u64,
    output: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NiriWindow {
    id: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    app_id: String,
    workspace_id: Option<u64>,
    #[serde(default)]
    is_focused: bool,
}

#[derive(Debug, Deserialize)]
struct NiriOutput {
    name: String,
    #[serde(default)]
    make: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    modes: Vec<NiriMode>,
    current_mode: Option<usize>,
    logical: Option<NiriLogical>,
}

pub struct NiriBackend {
    bin: String,
}

impl Default for NiriBackend {
    fn default() -> Self {
        Self {
            bin: "niri".to_string(),
        }
    }
}

impl NiriBackend {
    pub fn parse_outputs_json(raw: &str) -> Result<Vec<Output>, String> {
        let map: BTreeMap<String, NiriOutput> =
            serde_json::from_str(raw).map_err(|e| format!("failed to parse niri json: {e}"))?;

        let mut outputs = Vec::with_capacity(map.len());
        for (_key, item) in map {
            let enabled = item.logical.is_some();
            let (x, y, logical_width, logical_height, scale, transform) =
                if let Some(logical) = item.logical {
                    (
                        logical.x,
                        logical.y,
                        logical.width,
                        logical.height,
                        logical.scale,
                        Transform::from_niri_str(&logical.transform),
                    )
                } else {
                    (0, 0, 0, 0, 1.0, Transform::Normal)
                };

            let modes = item
                .modes
                .into_iter()
                .map(|m| Mode {
                    width: m.width,
                    height: m.height,
                    refresh_mhz: m.refresh_rate,
                    is_preferred: m.is_preferred,
                })
                .collect();

            outputs.push(Output {
                name: item.name,
                make: item.make,
                model: item.model,
                enabled,
                x,
                y,
                logical_width,
                logical_height,
                scale,
                transform,
                current_mode: item.current_mode,
                modes,
            });
        }

        outputs.sort_by(|a, b| a.x.cmp(&b.x).then_with(|| a.name.cmp(&b.name)));
        Ok(outputs)
    }

    pub fn build_commands(outputs: &[Output]) -> Vec<Vec<String>> {
        let mut cmds = Vec::new();
        for out in outputs {
            if !out.enabled {
                cmds.push(vec![
                    "msg".to_string(),
                    "output".to_string(),
                    out.name.clone(),
                    "off".to_string(),
                ]);
                continue;
            }

            cmds.push(vec![
                "msg".to_string(),
                "output".to_string(),
                out.name.clone(),
                "on".to_string(),
            ]);

            if let Some(mode) = out.selected_mode() {
                cmds.push(vec![
                    "msg".to_string(),
                    "output".to_string(),
                    out.name.clone(),
                    "mode".to_string(),
                    mode.format_niri(),
                ]);
            }

            cmds.push(vec![
                "msg".to_string(),
                "output".to_string(),
                out.name.clone(),
                "scale".to_string(),
                format!("{:.2}", out.scale),
            ]);

            cmds.push(vec![
                "msg".to_string(),
                "output".to_string(),
                out.name.clone(),
                "transform".to_string(),
                out.transform.as_niri_str().to_string(),
            ]);

            cmds.push(vec![
                "msg".to_string(),
                "output".to_string(),
                out.name.clone(),
                "position".to_string(),
                "set".to_string(),
                "--".to_string(),
                out.x.to_string(),
                out.y.to_string(),
            ]);
        }
        cmds
    }
}

impl DisplayBackend for NiriBackend {
    fn name(&self) -> &'static str {
        "niri/lniri"
    }

    fn list_outputs(&self) -> Result<Vec<Output>, String> {
        let output = Command::new(&self.bin)
            .args(["msg", "--json", "outputs"])
            .output()
            .map_err(|e| format!("failed to run `{} msg --json outputs`: {e}", self.bin))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("niri msg failed: {}", stderr.trim()));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Self::parse_outputs_json(&stdout)
    }

    fn apply_outputs(&self, outputs: &[Output], dry_run: bool) -> Result<Vec<String>, String> {
        let commands = Self::build_commands(outputs);
        let mut rendered = Vec::with_capacity(commands.len());

        for args in commands {
            rendered.push(format!("{} {}", self.bin, args.join(" ")));
            if !dry_run {
                let status = Command::new(&self.bin)
                    .args(&args)
                    .output()
                    .map_err(|e| format!("failed to run `{} {}`: {e}", self.bin, args.join(" ")))?;
                if !status.status.success() {
                    let stderr = String::from_utf8_lossy(&status.stderr);
                    return Err(format!(
                        "`{} {}` failed: {}",
                        self.bin,
                        args.join(" "),
                        stderr.trim()
                    ));
                }
            }
        }

        Ok(rendered)
    }

    fn list_windows(&self) -> Result<Vec<WindowInfo>, String> {
        let ws_out = Command::new(&self.bin)
            .args(["msg", "--json", "workspaces"])
            .output()
            .map_err(|e| format!("failed to run `{} msg --json workspaces`: {e}", self.bin))?;
        if !ws_out.status.success() {
            let stderr = String::from_utf8_lossy(&ws_out.stderr);
            return Err(format!("niri workspaces failed: {}", stderr.trim()));
        }

        let win_out = Command::new(&self.bin)
            .args(["msg", "--json", "windows"])
            .output()
            .map_err(|e| format!("failed to run `{} msg --json windows`: {e}", self.bin))?;
        if !win_out.status.success() {
            let stderr = String::from_utf8_lossy(&win_out.stderr);
            return Err(format!("niri windows failed: {}", stderr.trim()));
        }

        let ws_json = String::from_utf8_lossy(&ws_out.stdout);
        let win_json = String::from_utf8_lossy(&win_out.stdout);
        Self::parse_windows_json(&ws_json, &win_json)
    }

    fn move_window_to_output(
        &self,
        window_id: u64,
        output_name: &str,
        dry_run: bool,
    ) -> Result<String, String> {
        let args = vec![
            "msg".to_string(),
            "action".to_string(),
            "move-window-to-monitor".to_string(),
            "--id".to_string(),
            window_id.to_string(),
            output_name.to_string(),
        ];
        let rendered = format!("{} {}", self.bin, args.join(" "));
        if !dry_run {
            let status = Command::new(&self.bin)
                .args(&args)
                .output()
                .map_err(|e| format!("failed to run `{rendered}`: {e}"))?;
            if !status.status.success() {
                let stderr = String::from_utf8_lossy(&status.stderr);
                return Err(format!("`{rendered}` failed: {}", stderr.trim()));
            }
        }
        Ok(rendered)
    }

    fn window_action(
        &self,
        window_id: u64,
        action: WindowAction,
        dry_run: bool,
    ) -> Result<String, String> {
        let subcmd = match action {
            WindowAction::Focus => "focus-window",
            WindowAction::Fullscreen => "fullscreen-window",
            WindowAction::Close => "close-window",
        };
        let args = vec![
            "msg".to_string(),
            "action".to_string(),
            subcmd.to_string(),
            "--id".to_string(),
            window_id.to_string(),
        ];
        let rendered = format!("{} {}", self.bin, args.join(" "));
        if !dry_run {
            let status = Command::new(&self.bin)
                .args(&args)
                .output()
                .map_err(|e| format!("failed to run `{rendered}`: {e}"))?;
            if !status.status.success() {
                let stderr = String::from_utf8_lossy(&status.stderr);
                return Err(format!("`{rendered}` failed: {}", stderr.trim()));
            }
        }
        Ok(rendered)
    }
}

impl NiriBackend {
    pub fn parse_windows_json(ws_raw: &str, win_raw: &str) -> Result<Vec<WindowInfo>, String> {
        let workspaces: Vec<NiriWorkspace> = serde_json::from_str(ws_raw)
            .map_err(|e| format!("failed to parse workspaces json: {e}"))?;
        let windows: Vec<NiriWindow> = serde_json::from_str(win_raw)
            .map_err(|e| format!("failed to parse windows json: {e}"))?;

        let ws_map: HashMap<u64, String> = workspaces
            .into_iter()
            .filter_map(|w| w.output.map(|out| (w.id, out)))
            .collect();

        let mut list: Vec<WindowInfo> = windows
            .into_iter()
            .map(|w| {
                let output = w
                    .workspace_id
                    .and_then(|id| ws_map.get(&id).cloned())
                    .unwrap_or_else(|| "unknown".to_string());
                WindowInfo {
                    id: w.id,
                    title: w.title,
                    app_id: w.app_id,
                    output,
                    is_focused: w.is_focused,
                }
            })
            .collect();

        list.sort_by(|a, b| a.output.cmp(&b.output).then_with(|| a.id.cmp(&b.id)));
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_JSON: &str = r#"{
        "LVDS-1": {
            "name": "LVDS-1",
            "make": "Seiko Epson",
            "model": "0x3250",
            "modes": [{"width": 1366, "height": 768, "refresh_rate": 59998, "is_preferred": true}],
            "current_mode": 0,
            "logical": {"x": 0, "y": 0, "width": 1366, "height": 768, "scale": 1.0, "transform": "Normal"}
        },
        "HDMI-A-1": {
            "name": "HDMI-A-1",
            "make": "Sharp",
            "model": "Sharp TV",
            "modes": [{"width": 1920, "height": 1080, "refresh_rate": 60000, "is_preferred": true}],
            "current_mode": 0,
            "logical": {"x": 1366, "y": 0, "width": 1920, "height": 1080, "scale": 1.0, "transform": "Normal"}
        }
    }"#;

    #[test]
    fn parses_real_niri_json_and_builds_commands() {
        let outputs = NiriBackend::parse_outputs_json(SAMPLE_JSON).expect("valid json");
        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].name, "LVDS-1");
        assert_eq!(outputs[1].name, "HDMI-A-1");
        assert_eq!(outputs[1].x, 1366);

        let cmds = NiriBackend::build_commands(&outputs);
        assert!(cmds.iter().any(|c| c.ends_with(&[
            "HDMI-A-1".to_string(),
            "position".to_string(),
            "set".to_string(),
            "--".to_string(),
            "1366".to_string(),
            "0".to_string(),
        ])));
    }

    #[test]
    fn parses_windows_with_workspace_output() {
        let ws = r#"[{"id":5,"output":"HDMI-A-1"},{"id":7,"output":"LVDS-1"}]"#;
        let win = r#"[
            {"id":5,"title":"term","app_id":"Alacritty","workspace_id":5,"is_focused":true},
            {"id":8,"title":"Brave","app_id":"brave-browser","workspace_id":7,"is_focused":false}
        ]"#;
        let list = NiriBackend::parse_windows_json(ws, win).expect("valid windows json");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].output, "HDMI-A-1");
        assert_eq!(list[1].output, "LVDS-1");
        assert_eq!(list[1].app_id, "brave-browser");
    }
}
