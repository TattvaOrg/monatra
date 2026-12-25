mod audio;
mod backend;
mod cli;
mod layout;
mod model;
mod persist;
mod tui;
mod watch;

use std::process;

use backend::DisplayBackend;
use backend::niri::NiriBackend;
use layout::normalize_origin;
use persist::{apply_saved_profile, default_profiles_path, load_profiles};
use tui::app::App;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match cli::parse_args(args) {
        Ok(opts) => opts,
        Err(err) => {
            eprintln!("error: {err}");
            process::exit(2);
        }
    };

    if opts.show_help {
        println!("{}", cli::help_text());
        return;
    }

    if opts.show_version {
        println!("monatra {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let backend = NiriBackend::default();
    if opts.watch {
        if let Err(err) = watch::run_watch(&backend, opts.profile.as_deref(), opts.dry_run) {
            eprintln!("error: {err}");
            process::exit(1);
        }
        return;
    }

    let mut outputs = match backend.list_outputs() {
        Ok(list) => list,
        Err(err) => {
            eprintln!("error: {err}");
            process::exit(1);
        }
    };

    if opts.list_outputs {
        for out in &outputs {
            let state = if out.enabled { "enabled" } else { "disabled" };
            let (lw, lh) = out.effective_logical_size();
            println!(
                "{} [{}] {}x{} at {},{} (scale {:.2}, transform {})",
                out.name, state, lw, lh, out.x, out.y, out.scale, out.transform
            );
        }
        return;
    }

    if let Some(profile_name) = opts.profile {
        let path = match default_profiles_path() {
            Ok(p) => p,
            Err(err) => {
                eprintln!("error: {err}");
                process::exit(1);
            }
        };
        let store = match load_profiles(&path) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("error: {err}");
                process::exit(1);
            }
        };
        let Some(saved) = store.profiles.get(&profile_name) else {
            eprintln!(
                "error: profile '{profile_name}' not found in {}",
                path.display()
            );
            process::exit(1);
        };
        apply_saved_profile(&mut outputs, saved);
        normalize_origin(&mut outputs);
        match backend.apply_outputs(&outputs, opts.dry_run) {
            Ok(cmds) => {
                for cmd in cmds {
                    println!("{cmd}");
                }
            }
            Err(err) => {
                eprintln!("error: {err}");
                process::exit(1);
            }
        }
        return;
    }

    let mut app = App::new(&backend, outputs, opts.dry_run);
    if let Err(err) = app.run() {
        eprintln!("error: {err}");
        process::exit(1);
    }
}
