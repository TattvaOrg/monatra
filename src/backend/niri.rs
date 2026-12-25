use std::collections::BTreeMap;
use std::process::Command;

use serde::Deserialize;

use crate::backend::DisplayBackend;
use crate::model::{Mode, Output, Transform};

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
}
