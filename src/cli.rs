#[derive(Debug, PartialEq, Eq)]
pub enum Cli {
    Help,
    Version,
    Run { url: String },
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

pub const USAGE: &str = "mcp-explorer - browse and call MCP server methods\n\nUSAGE:\n    mcp-explorer <URL>\n\nOPTIONS:\n    -h, --help     Print help\n    -V, --version  Print version\n\nDESCRIPTION:\n    Connects to the given MCP server and opens an interactive ratatui TUI to\n    browse its available tools (methods), inspect their parameters and call them.";

pub fn parse_args<I: Iterator<Item = String>>(args: I) -> Result<Cli, CliError> {
    let args: Vec<String> = args.collect();
    match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => Ok(Cli::Help),
        [flag] if flag == "--version" || flag == "-V" => Ok(Cli::Version),
        [url] if is_valid_url(url) => Ok(Cli::Run { url: url.clone() }),
        [url] => Err(CliError::Usage { msg: format!("invalid URL: {url}") }),
        [] => Err(CliError::Usage { msg: "missing URL".into() }),
        _ => Err(CliError::Usage { msg: "expected exactly one argument".into() }),
    }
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
    fn version_flag_returns_version() {
        assert_eq!(parse(&["--version"]), Ok(Cli::Version));
        assert_eq!(parse(&["-V"]), Ok(Cli::Version));
    }

    #[test]
    fn url_is_valid() {
        assert_eq!(
            parse(&["http://localhost:8080"]),
            Ok(Cli::Run { url: "http://localhost:8080".into() })
        );
        assert_eq!(
            parse(&["https://mcp.example.com/mcp"]),
            Ok(Cli::Run { url: "https://mcp.example.com/mcp".into() })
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
        assert_eq!(
            parse(&[]),
            Err(CliError::Usage { msg: "missing URL".into() })
        );
    }

    #[test]
    fn extra_args_are_rejected() {
        assert!(matches!(
            parse(&["http://a.com", "extra"]),
            Err(CliError::Usage { .. })
        ));
    }
}
