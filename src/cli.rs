use std::fmt;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliOptions {
    pub show_help: bool,
    pub show_version: bool,
    pub list_outputs: bool,
    pub watch: bool,
    pub dry_run: bool,
    pub profile: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    MissingValue(String),
    UnknownFlag(String),
    UnexpectedArg(String),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingValue(flag) => write!(f, "missing value for {flag}"),
            Self::UnknownFlag(flag) => write!(f, "unknown flag: {flag}"),
            Self::UnexpectedArg(arg) => write!(f, "unexpected argument: {arg}"),
        }
    }
}

pub fn parse_args<I>(args: I) -> Result<CliOptions, CliError>
where
    I: IntoIterator<Item = String>,
{
    let mut opts = CliOptions::default();
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => opts.show_help = true,
            "-V" | "--version" => opts.show_version = true,
            "-l" | "--list" => opts.list_outputs = true,
            "-w" | "--watch" => opts.watch = true,
            "-n" | "--dry-run" => opts.dry_run = true,
            "-p" | "--profile" => {
                let value = iter
                    .next()
                    .ok_or_else(|| CliError::MissingValue(arg.clone()))?;
                opts.profile = Some(value);
            }
            _ if arg.starts_with('-') => return Err(CliError::UnknownFlag(arg)),
            _ => return Err(CliError::UnexpectedArg(arg)),
        }
    }

    Ok(opts)
}

pub fn help_text() -> &'static str {
    "monatra: terminal multi-monitor manager for Niri and Lniri\n\n\
Usage:\n  \
  monatra [options]\n\n\
Options:\n  \
  -h, --help             Print help\n  \
  -V, --version          Print version\n  \
  -l, --list             List connected outputs\n  \
  -w, --watch            Auto-apply matching profile on hotplug\n  \
  -p, --profile <name>   Apply a saved profile\n  \
  -n, --dry-run          Print commands without applying changes"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_vec(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_default_empty_args() {
        let opts = parse_args(Vec::<String>::new()).expect("empty args should parse");
        assert_eq!(opts, CliOptions::default());
    }

    #[test]
    fn parses_profile_and_dry_run() {
        let opts = parse_args(to_vec(&["--profile", "tv-right", "--dry-run"]))
            .expect("valid flags should parse");
        assert_eq!(opts.profile.as_deref(), Some("tv-right"));
        assert!(opts.dry_run);
    }

    #[test]
    fn rejects_missing_profile_value() {
        let err = parse_args(to_vec(&["--profile"])).expect_err("missing value must fail");
        assert_eq!(err, CliError::MissingValue("--profile".to_string()));
    }

    #[test]
    fn rejects_unknown_flag() {
        let err = parse_args(to_vec(&["--bogus"])).expect_err("unknown flag must fail");
        assert_eq!(err, CliError::UnknownFlag("--bogus".to_string()));
    }
}
