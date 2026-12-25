use std::collections::BTreeSet;
use std::thread;
use std::time::Duration;

use crate::backend::DisplayBackend;
use crate::layout::normalize_origin;
use crate::model::Output;
use crate::persist::{ProfileStore, apply_saved_profile, default_profiles_path, load_profiles};

pub fn output_signature(outputs: &[Output]) -> String {
    let mut names: Vec<&str> = outputs.iter().map(|o| o.name.as_str()).collect();
    names.sort_unstable();
    names.join("+")
}

pub fn select_matching_profile<'a>(
    store: &'a ProfileStore,
    outputs: &[Output],
    preferred: Option<&str>,
) -> Option<(&'a str, &'a Vec<crate::persist::SavedOutput>)> {
    let connected: BTreeSet<&str> = outputs.iter().map(|o| o.name.as_str()).collect();

    if let Some(name) = preferred
        && let Some((key, saved)) = store.profiles.get_key_value(name)
    {
        let all_present = saved
            .iter()
            .filter(|s| s.enabled)
            .all(|s| connected.contains(s.name.as_str()));
        if all_present {
            return Some((key.as_str(), saved));
        }
    }

    for (name, saved) in &store.profiles {
        let profile_set: BTreeSet<&str> = saved.iter().map(|s| s.name.as_str()).collect();
        if profile_set == connected {
            return Some((name.as_str(), saved));
        }
    }

    None
}

pub fn run_watch(
    backend: &dyn DisplayBackend,
    preferred_profile: Option<&str>,
    dry_run: bool,
) -> Result<(), String> {
    let mut last_sig = String::new();
    println!("watching display hotplug via {}", backend.name());

    loop {
        if let Ok(mut outputs) = backend.list_outputs() {
            let sig = output_signature(&outputs);
            if sig != last_sig {
                last_sig = sig.clone();
                println!("outputs changed: {sig}");
                if let Ok(path) = default_profiles_path()
                    && let Ok(store) = load_profiles(&path)
                    && let Some((name, saved)) =
                        select_matching_profile(&store, &outputs, preferred_profile)
                {
                    apply_saved_profile(&mut outputs, saved);
                    normalize_origin(&mut outputs);
                    match backend.apply_outputs(&outputs, dry_run) {
                        Ok(_) => println!("applied profile: {name}"),
                        Err(err) => eprintln!("error applying profile {name}: {err}"),
                    }
                }
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Transform;
    use crate::persist::SavedOutput;

    fn dummy_output(name: &str) -> Output {
        Output {
            name: name.to_string(),
            make: String::new(),
            model: String::new(),
            enabled: true,
            x: 0,
            y: 0,
            logical_width: 1920,
            logical_height: 1080,
            scale: 1.0,
            transform: Transform::Normal,
            current_mode: None,
            modes: Vec::new(),
        }
    }

    fn dummy_saved(name: &str) -> SavedOutput {
        SavedOutput {
            name: name.to_string(),
            enabled: true,
            x: 0,
            y: 0,
            width: None,
            height: None,
            refresh_mhz: None,
            scale: 1.0,
            transform: Transform::Normal,
        }
    }

    #[test]
    fn matches_exact_connected_output_set() {
        let mut store = ProfileStore::default();
        store
            .profiles
            .insert("laptop".to_string(), vec![dummy_saved("LVDS-1")]);
        store.profiles.insert(
            "tv".to_string(),
            vec![dummy_saved("LVDS-1"), dummy_saved("HDMI-A-1")],
        );

        let two = vec![dummy_output("HDMI-A-1"), dummy_output("LVDS-1")];
        let matched = select_matching_profile(&store, &two, None).expect("should match tv");
        assert_eq!(matched.0, "tv");
        assert_eq!(output_signature(&two), "HDMI-A-1+LVDS-1");
    }
}
