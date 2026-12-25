mod cli;

use std::process;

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

    if opts.list_outputs {
        println!("output listing is not yet wired");
        return;
    }

    if let Some(profile) = opts.profile {
        println!("profile apply is not yet wired: {profile}");
        return;
    }

    println!("monatra TUI is not yet wired (dry_run={})", opts.dry_run);
}
