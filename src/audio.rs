use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioAction {
    UseSink {
        sink_name: String,
        port: Option<String>,
    },
    SwitchCardProfile {
        card_name: String,
        profile_name: String,
        port: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioTarget {
    pub label: String,
    pub available: bool,
    pub is_active: bool,
    pub action: AudioAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedCard {
    name: String,
    active_profile: String,
    profiles: Vec<(String, bool)>,
    ports: Vec<(String, bool)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedSink {
    name: String,
    active_port: String,
    ports: Vec<(String, bool)>,
}

fn parse_availability(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    if lower.contains("not available") || lower.contains("available: no") {
        return false;
    }
    true
}

fn parse_cards(raw: &str) -> Vec<ParsedCard> {
    let mut cards = Vec::new();
    let mut cur: Option<ParsedCard> = None;
    let mut section = "";

    for line in raw.lines() {
        let trimmed = line.trim();
        if line.starts_with("Card #") {
            if let Some(c) = cur.take() {
                cards.push(c);
            }
            cur = Some(ParsedCard {
                name: String::new(),
                active_profile: String::new(),
                profiles: Vec::new(),
                ports: Vec::new(),
            });
            section = "";
            continue;
        }
        let Some(card) = cur.as_mut() else {
            continue;
        };

        if let Some(rest) = trimmed.strip_prefix("Name:") {
            card.name = rest.trim().to_string();
        } else if let Some(rest) = trimmed.strip_prefix("Active Profile:") {
            card.active_profile = rest.trim().to_string();
            section = "";
        } else if trimmed == "Profiles:" {
            section = "profiles";
        } else if trimmed == "Ports:" {
            section = "ports";
        } else if trimmed == "Properties:" {
            section = "";
        } else if section == "profiles" && line.starts_with("\t\t") && !line.starts_with("\t\t\t") {
            if let Some((pname, _)) = trimmed.split_once(": ") {
                let avail = parse_availability(trimmed);
                card.profiles.push((pname.trim().to_string(), avail));
            }
        } else if section == "ports"
            && line.starts_with("\t\t")
            && !line.starts_with("\t\t\t")
            && let Some((pname, _)) = trimmed.split_once(": ")
        {
            let avail = parse_availability(trimmed);
            card.ports.push((pname.trim().to_string(), avail));
        }
    }

    if let Some(c) = cur {
        cards.push(c);
    }
    cards
}

fn parse_sinks(raw: &str) -> Vec<ParsedSink> {
    let mut sinks = Vec::new();
    let mut cur: Option<ParsedSink> = None;
    let mut in_ports = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if line.starts_with("Sink #") {
            if let Some(s) = cur.take() {
                sinks.push(s);
            }
            cur = Some(ParsedSink {
                name: String::new(),
                active_port: String::new(),
                ports: Vec::new(),
            });
            in_ports = false;
            continue;
        }
        let Some(sink) = cur.as_mut() else {
            continue;
        };

        if let Some(rest) = trimmed.strip_prefix("Name:") {
            sink.name = rest.trim().to_string();
        } else if let Some(rest) = trimmed.strip_prefix("Active Port:") {
            sink.active_port = rest.trim().to_string();
            in_ports = false;
        } else if trimmed == "Ports:" {
            in_ports = true;
        } else if trimmed == "Properties:" || trimmed == "Formats:" {
            in_ports = false;
        } else if in_ports
            && line.starts_with("\t\t")
            && !line.starts_with("\t\t\t")
            && let Some((pname, _)) = trimmed.split_once(": ")
        {
            sink.ports
                .push((pname.trim().to_string(), parse_availability(trimmed)));
        }
    }

    if let Some(s) = cur {
        sinks.push(s);
    }
    sinks
}

pub fn build_audio_targets(
    cards_raw: &str,
    sinks_raw: &str,
    default_sink: &str,
) -> Vec<AudioTarget> {
    let cards = parse_cards(cards_raw);
    let sinks = parse_sinks(sinks_raw);
    let default_sink = default_sink.trim();
    let mut targets = Vec::new();

    for sink in &sinks {
        let is_default = sink.name == default_sink;
        let lower = sink.name.to_ascii_lowercase();

        if lower.contains("bluez") {
            targets.push(AudioTarget {
                label: format!("Bluetooth ({})", sink.name),
                available: true,
                is_active: is_default,
                action: AudioAction::UseSink {
                    sink_name: sink.name.clone(),
                    port: None,
                },
            });
            continue;
        }

        if lower.contains("hdmi") || lower.contains("displayport") {
            targets.push(AudioTarget {
                label: format!("TV / HDMI ({})", sink.name),
                available: true,
                is_active: is_default,
                action: AudioAction::UseSink {
                    sink_name: sink.name.clone(),
                    port: None,
                },
            });
            continue;
        }

        if lower.contains("analog") {
            let speaker_avail = sink
                .ports
                .iter()
                .find(|(p, _)| p.contains("speaker"))
                .map(|(_, a)| *a)
                .unwrap_or(true);
            targets.push(AudioTarget {
                label: "Laptop Speakers".to_string(),
                available: speaker_avail,
                is_active: is_default && sink.active_port.contains("speaker"),
                action: AudioAction::UseSink {
                    sink_name: sink.name.clone(),
                    port: Some("analog-output-speaker".to_string()),
                },
            });

            if let Some((hp_port, hp_avail)) =
                sink.ports.iter().find(|(p, _)| p.contains("headphone"))
            {
                targets.push(AudioTarget {
                    label: if *hp_avail {
                        "Headphones (Jack)".to_string()
                    } else {
                        "Headphones (Jack - unplugged)".to_string()
                    },
                    available: *hp_avail,
                    is_active: is_default && sink.active_port == *hp_port,
                    action: AudioAction::UseSink {
                        sink_name: sink.name.clone(),
                        port: Some(hp_port.clone()),
                    },
                });
            }
        }
    }

    for card in &cards {
        let has_hdmi_target = targets.iter().any(|t| t.label.starts_with("TV / HDMI"));
        if !has_hdmi_target {
            let hdmi_profile = card
                .profiles
                .iter()
                .find(|(p, a)| *a && p.contains("hdmi") && p.contains("input:"))
                .or_else(|| card.profiles.iter().find(|(p, a)| *a && p.contains("hdmi")));

            if let Some((prof, _)) = hdmi_profile {
                let hdmi_port_avail = card
                    .ports
                    .iter()
                    .find(|(p, _)| p.contains("hdmi"))
                    .map(|(_, a)| *a)
                    .unwrap_or(true);
                targets.push(AudioTarget {
                    label: if hdmi_port_avail {
                        "TV / HDMI".to_string()
                    } else {
                        "TV / HDMI (unplugged)".to_string()
                    },
                    available: hdmi_port_avail,
                    is_active: card.active_profile == *prof,
                    action: AudioAction::SwitchCardProfile {
                        card_name: card.name.clone(),
                        profile_name: prof.clone(),
                        port: None,
                    },
                });
            }
        }

        let has_speaker_target = targets.iter().any(|t| t.label == "Laptop Speakers");
        if !has_speaker_target {
            let analog_profile = card
                .profiles
                .iter()
                .find(|(p, a)| *a && p.contains("analog-stereo") && p.contains("input:"))
                .or_else(|| {
                    card.profiles
                        .iter()
                        .find(|(p, a)| *a && p == "output:analog-stereo")
                });
            if let Some((prof, _)) = analog_profile {
                targets.push(AudioTarget {
                    label: "Laptop Speakers".to_string(),
                    available: true,
                    is_active: false,
                    action: AudioAction::SwitchCardProfile {
                        card_name: card.name.clone(),
                        profile_name: prof.clone(),
                        port: Some("analog-output-speaker".to_string()),
                    },
                });
                let hp_avail = card
                    .ports
                    .iter()
                    .find(|(p, _)| p.contains("headphone"))
                    .map(|(_, a)| *a)
                    .unwrap_or(false);
                targets.push(AudioTarget {
                    label: if hp_avail {
                        "Headphones (Jack)".to_string()
                    } else {
                        "Headphones (Jack - unplugged)".to_string()
                    },
                    available: hp_avail,
                    is_active: false,
                    action: AudioAction::SwitchCardProfile {
                        card_name: card.name.clone(),
                        profile_name: prof.clone(),
                        port: Some("analog-output-headphones".to_string()),
                    },
                });
            }
        }
    }

    targets
}

pub fn list_audio_targets() -> Result<Vec<AudioTarget>, String> {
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

    let cards_out = Command::new("pactl")
        .args(["list", "cards"])
        .output()
        .map_err(|e| format!("failed to run pactl list cards: {e}"))?;
    let sinks_out = Command::new("pactl")
        .args(["list", "sinks"])
        .output()
        .map_err(|e| format!("failed to run pactl list sinks: {e}"))?;

    let cards_raw = String::from_utf8_lossy(&cards_out.stdout);
    let sinks_raw = String::from_utf8_lossy(&sinks_out.stdout);
    Ok(build_audio_targets(&cards_raw, &sinks_raw, &default_sink))
}

fn move_active_streams(sink_name: &str) {
    let Ok(out) = Command::new("pactl")
        .args(["list", "short", "sink-inputs"])
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    for line in raw.lines() {
        if let Some(id) = line.split('\t').next()
            && !id.trim().is_empty()
        {
            let _ = Command::new("pactl")
                .args(["move-sink-input", id.trim(), sink_name])
                .output();
        }
    }
}

fn find_matching_sink(is_hdmi: bool) -> Option<String> {
    let out = Command::new("pactl")
        .args(["list", "short", "sinks"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    for line in raw.lines() {
        if let Some(name) = line.split('\t').nth(1) {
            let lower = name.to_ascii_lowercase();
            if is_hdmi && (lower.contains("hdmi") || lower.contains("displayport")) {
                return Some(name.trim().to_string());
            }
            if !is_hdmi && lower.contains("analog") {
                return Some(name.trim().to_string());
            }
        }
    }
    None
}

pub fn apply_audio_target(target: &AudioTarget, dry_run: bool) -> Result<String, String> {
    match &target.action {
        AudioAction::UseSink { sink_name, port } => {
            if dry_run {
                return Ok(format!("pactl set-default-sink {sink_name}"));
            }
            if let Some(p) = port {
                let res = Command::new("pactl")
                    .args(["set-sink-port", sink_name, p])
                    .output()
                    .map_err(|e| format!("failed to set sink port: {e}"))?;
                if !res.status.success() {
                    let stderr = String::from_utf8_lossy(&res.stderr);
                    return Err(format!("set-sink-port failed: {}", stderr.trim()));
                }
            }
            let res = Command::new("pactl")
                .args(["set-default-sink", sink_name])
                .output()
                .map_err(|e| format!("failed to set default sink: {e}"))?;
            if !res.status.success() {
                let stderr = String::from_utf8_lossy(&res.stderr);
                return Err(format!("set-default-sink failed: {}", stderr.trim()));
            }
            move_active_streams(sink_name);
            Ok(format!("Audio switched to {}", target.label))
        }
        AudioAction::SwitchCardProfile {
            card_name,
            profile_name,
            port,
        } => {
            if dry_run {
                return Ok(format!("pactl set-card-profile {card_name} {profile_name}"));
            }
            let res = Command::new("pactl")
                .args(["set-card-profile", card_name, profile_name])
                .output()
                .map_err(|e| format!("failed to set card profile: {e}"))?;
            if !res.status.success() {
                let stderr = String::from_utf8_lossy(&res.stderr);
                return Err(format!("set-card-profile failed: {}", stderr.trim()));
            }
            let is_hdmi = profile_name.contains("hdmi");
            if let Some(sink_name) = find_matching_sink(is_hdmi) {
                if let Some(p) = port {
                    let _ = Command::new("pactl")
                        .args(["set-sink-port", &sink_name, p])
                        .output();
                }
                let _ = Command::new("pactl")
                    .args(["set-default-sink", &sink_name])
                    .output();
                move_active_streams(&sink_name);
            }
            Ok(format!("Audio switched to {}", target.label))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CARDS: &str = "\
Card #44
\tName: alsa_card.pci-0000_00_1b.0
\tProfiles:
\t\toutput:analog-stereo+input:analog-stereo: Analog Stereo Duplex (sinks: 1, sources: 1, priority: 6565, available: yes)
\t\toutput:hdmi-stereo+input:analog-stereo: Digital Stereo (HDMI) Output + Analog Stereo Input (sinks: 1, sources: 1, priority: 5965, available: yes)
\tActive Profile: output:analog-stereo+input:analog-stereo
\tPorts:
\t\tanalog-output-speaker: Speakers (type: Speaker, priority: 10000, availability unknown)
\t\tanalog-output-headphones: Headphones (type: Headphones, priority: 9900, not available)
\t\thdmi-output-0: HDMI / DisplayPort (type: HDMI, priority: 5900, available)
";

    const SAMPLE_SINKS: &str = "\
Sink #57
\tName: alsa_output.pci-0000_00_1b.0.analog-stereo
\tPorts:
\t\tanalog-output-speaker: Speakers (type: Speaker, priority: 10000, availability unknown)
\t\tanalog-output-headphones: Headphones (type: Headphones, priority: 9900, not available)
\tActive Port: analog-output-speaker
Sink #90
\tName: bluez_output.AA_BB_CC_DD_EE_FF.1
";

    #[test]
    fn builds_speakers_headphones_bluetooth_and_hdmi_targets() {
        let targets = build_audio_targets(
            SAMPLE_CARDS,
            SAMPLE_SINKS,
            "alsa_output.pci-0000_00_1b.0.analog-stereo",
        );
        assert!(
            targets
                .iter()
                .any(|t| t.label == "Laptop Speakers" && t.is_active)
        );
        assert!(
            targets
                .iter()
                .any(|t| t.label.starts_with("Headphones") && !t.available)
        );
        assert!(targets.iter().any(|t| t.label.starts_with("Bluetooth")));
        assert!(
            targets
                .iter()
                .any(|t| t.label == "TV / HDMI" && t.available)
        );
    }
}
