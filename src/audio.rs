use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSink {
    pub name: String,
    pub label: String,
    pub is_default: bool,
}

pub fn friendly_sink_label(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("hdmi") || lower.contains("displayport") {
        format!("HDMI / TV ({name})")
    } else if lower.contains("analog") {
        format!("Speakers / Analog ({name})")
    } else if lower.contains("bluez") {
        format!("Bluetooth ({name})")
    } else {
        name.to_string()
    }
}

pub fn parse_short_sinks(raw: &str, default_sink: &str) -> Vec<AudioSink> {
    raw.lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let _id = parts.next()?;
            let name = parts.next()?.trim();
            if name.is_empty() {
                return None;
            }
            Some(AudioSink {
                name: name.to_string(),
                label: friendly_sink_label(name),
                is_default: name == default_sink.trim(),
            })
        })
        .collect()
}

pub fn list_sinks() -> Result<Vec<AudioSink>, String> {
    let default_out = Command::new("pactl")
        .args(["get-default-sink"])
        .output()
        .map_err(|e| format!("failed to run pactl: {e}"))?;
    let default_sink = if default_out.status.success() {
        String::from_utf8_lossy(&default_out.stdout)
            .trim()
            .to_string()
    } else {
        String::new()
    };

    let list_out = Command::new("pactl")
        .args(["list", "short", "sinks"])
        .output()
        .map_err(|e| format!("failed to run pactl list short sinks: {e}"))?;
    if !list_out.status.success() {
        let stderr = String::from_utf8_lossy(&list_out.stderr);
        return Err(format!("pactl failed: {}", stderr.trim()));
    }

    let raw = String::from_utf8_lossy(&list_out.stdout);
    Ok(parse_short_sinks(&raw, &default_sink))
}

pub fn set_default_sink(name: &str, dry_run: bool) -> Result<String, String> {
    let rendered = format!("pactl set-default-sink {name}");
    if !dry_run {
        let out = Command::new("pactl")
            .args(["set-default-sink", name])
            .output()
            .map_err(|e| format!("failed to run `{rendered}`: {e}"))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(format!("`{rendered}` failed: {}", stderr.trim()));
        }
    }
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_short_sinks_and_marks_default() {
        let raw = "57\talsa_output.pci-0000_00_1b.0.analog-stereo\tPipeWire\ts32le 2ch 48000Hz\tSUSPENDED\n\
                   58\talsa_output.pci-0000_00_03.0.hdmi-stereo\tPipeWire\ts32le 2ch 48000Hz\tIDLE\n";
        let sinks = parse_short_sinks(raw, "alsa_output.pci-0000_00_03.0.hdmi-stereo");
        assert_eq!(sinks.len(), 2);
        assert!(!sinks[0].is_default);
        assert!(sinks[1].is_default);
        assert!(sinks[1].label.starts_with("HDMI / TV"));
    }
}
