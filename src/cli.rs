#[derive(Debug, PartialEq, Eq)]
pub enum Cli {
    Help,
    Version,
    Run { url: String, bearer_token: Option<String> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum CliError {
    Usage { msg: String },
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CliError::Usage { msg } => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for CliError {}

pub const USAGE: &str = "mcp-explorer - browse and call MCP server methods\n\nUSAGE:\n    mcp-explorer [--bearer-token <TOKEN>] <URL>\n\nOPTIONS:\n    -h, --help      Print help\n    -V, --version   Print version\n    --bearer-token <TOKEN>  Send Authorization: Bearer <TOKEN> (env: MCP_EXPLORER_BEARER_TOKEN)\n\nDESCRIPTION:\n    Connects to the given MCP server and opens an interactive ratatui TUI to\n    browse its available tools (methods), inspect their parameters and call them.";

pub const BEARER_TOKEN_ENV: &str = "MCP_EXPLORER_BEARER_TOKEN";

pub fn parse_args<I: Iterator<Item = String>>(args: I) -> Result<Cli, CliError> {
    let args: Vec<String> = args.collect();
    if let Some(flag) = args.first() {
        if flag == "--help" || flag == "-h" {
            if args.len() == 1 {
                return Ok(Cli::Help);
            }
            return Err(CliError::Usage { msg: "unexpected extra argument".into() });
        }
        if flag == "--version" || flag == "-V" {
            if args.len() == 1 {
                return Ok(Cli::Version);
            }
            return Err(CliError::Usage { msg: "unexpected extra argument".into() });
        }
    }
    let mut bearer_token: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        if arg == "--bearer-token" {
            let value = it.next().unwrap_or_default();
            if value.is_empty() || value.starts_with('-') {
                return Err(CliError::Usage { msg: "--bearer-token requires a value".into() });
            }
            bearer_token = Some(value);
        } else if let Some(value) = arg.strip_prefix("--bearer-token=") {
            if value.is_empty() {
                return Err(CliError::Usage { msg: "--bearer-token requires a value".into() });
            }
            bearer_token = Some(value.to_string());
        } else if arg.starts_with('-') && arg != "-" {
            return Err(CliError::Usage { msg: format!("unknown option: {arg}") });
        } else {
            positional.push(arg);
        }
    }
    match positional.as_slice() {
        [url] if is_valid_url(url) => Ok(Cli::Run { url: url.clone(), bearer_token }),
        [url] => Err(CliError::Usage { msg: format!("invalid URL: {url}") }),
        [] => Err(CliError::Usage { msg: "missing URL".into() }),
        _ => Err(CliError::Usage { msg: "expected exactly one argument".into() }),
    }
}

pub fn effective_bearer_token(cli_token: Option<String>, env_token: Option<String>) -> Option<String> {
    let cli_token = cli_token.filter(|t| !t.is_empty());
    let env_token = env_token.filter(|t| !t.is_empty());
    cli_token.or(env_token)
}

fn is_valid_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, CliError> {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn help_flag_returns_help() {
        assert_eq!(parse(&["--help"]), Ok(Cli::Help));
        assert_eq!(parse(&["-h"]), Ok(Cli::Help));
    }

    #[test]
    fn help_with_extra_args_is_rejected() {
        assert!(matches!(parse(&["--help", "extra"]), Err(CliError::Usage { .. })));
    }

    #[test]
    fn version_flag_returns_version() {
        assert_eq!(parse(&["--version"]), Ok(Cli::Version));
        assert_eq!(parse(&["-V"]), Ok(Cli::Version));
    }

    #[test]
    fn url_is_valid() {
        assert_eq!(
            parse(&["http://localhost:8080"]),
            Ok(Cli::Run { url: "http://localhost:8080".into(), bearer_token: None })
        );
        assert_eq!(
            parse(&["https://mcp.example.com/mcp"]),
            Ok(Cli::Run { url: "https://mcp.example.com/mcp".into(), bearer_token: None })
        );
    }

    #[test]
    fn invalid_url_is_rejected() {
        assert_eq!(
            parse(&["not-a-url"]),
            Err(CliError::Usage { msg: "invalid URL: not-a-url".into() })
        );
        assert_eq!(
            parse(&["ftp://example.com"]),
            Err(CliError::Usage { msg: "invalid URL: ftp://example.com".into() })
        );
    }

    #[test]
    fn display_renders_message() {
        let err = CliError::Usage { msg: "missing URL".into() };
        assert_eq!(err.to_string(), "missing URL");
    }

    #[test]
    fn missing_url_is_rejected() {
        assert_eq!(parse(&[]), Err(CliError::Usage { msg: "missing URL".into() }));
    }

    #[test]
    fn extra_args_are_rejected() {
        assert!(matches!(
            parse(&["http://a.com", "extra"]),
            Err(CliError::Usage { .. })
        ));
    }

    #[test]
    fn bearer_token_flag_parses_separate_value() {
        assert_eq!(
            parse(&["--bearer-token", "secret", "http://localhost:8080"]),
            Ok(Cli::Run { url: "http://localhost:8080".into(), bearer_token: Some("secret".into()) })
        );
    }

    #[test]
    fn bearer_token_flag_parses_equals_form() {
        assert_eq!(
            parse(&["--bearer-token=secret", "http://localhost:8080"]),
            Ok(Cli::Run { url: "http://localhost:8080".into(), bearer_token: Some("secret".into()) })
        );
    }

    #[test]
    fn bearer_token_flag_after_url() {
        assert_eq!(
            parse(&["http://localhost:8080", "--bearer-token=secret"]),
            Ok(Cli::Run { url: "http://localhost:8080".into(), bearer_token: Some("secret".into()) })
        );
    }

    #[test]
    fn bearer_token_at_end_is_rejected_with_exact_message() {
        assert_eq!(
            parse(&["--bearer-token"]),
            Err(CliError::Usage { msg: "--bearer-token requires a value".into() })
        );
    }

    #[test]
    fn dash_is_treated_as_positional_and_rejected_as_url() {
        assert_eq!(
            parse(&["-"]),
            Err(CliError::Usage { msg: "invalid URL: -".into() })
        );
    }

    #[test]
    fn bearer_token_swallowing_a_flag_is_rejected() {
        assert!(matches!(
            parse(&["--bearer-token", "--help"]),
            Err(CliError::Usage { .. })
        ));
    }

    #[test]
    fn bearer_token_without_value_is_rejected() {
        assert!(matches!(
            parse(&["--bearer-token"]),
            Err(CliError::Usage { .. })
        ));
        assert!(matches!(
            parse(&["--bearer-token=", "http://localhost:8080"]),
            Err(CliError::Usage { .. })
        ));
    }

    #[test]
    fn bearer_token_with_invalid_url_is_rejected() {
        assert!(matches!(
            parse(&["--bearer-token", "secret", "not-a-url"]),
            Err(CliError::Usage { .. })
        ));
    }

    #[test]
    fn unknown_option_is_rejected() {
        assert!(matches!(
            parse(&["--bogus", "http://localhost:8080"]),
            Err(CliError::Usage { .. })
        ));
    }

    #[test]
    fn flag_token_wins_over_env() {
        assert_eq!(
            effective_bearer_token(Some("flag-secret".into()), Some("env-secret".into())),
            Some("flag-secret".into())
        );
    }

    #[test]
    fn env_token_is_fallback() {
        assert_eq!(
            effective_bearer_token(None, Some("env-secret".into())),
            Some("env-secret".into())
        );
    }

    #[test]
    fn empty_flag_token_falls_back_to_env() {
        assert_eq!(
            effective_bearer_token(Some("".into()), Some("env-secret".into())),
            Some("env-secret".into())
        );
    }

    #[test]
    fn empty_env_token_is_ignored() {
        assert_eq!(
            effective_bearer_token(None, Some("".into())),
            None
        );
    }

    #[test]
    fn missing_both_is_none() {
        assert_eq!(effective_bearer_token(None, None), None);
    }
}
