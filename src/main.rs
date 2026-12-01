mod cli;
mod mcp;
mod json_view;
mod render;
mod session;
mod tui;

use anyhow::Result;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match cli::parse_args(args.into_iter()) {
        Ok(cli::Cli::Help) => {
            println!("{}", cli::USAGE);
            Ok(())
        }
        Ok(cli::Cli::Version) => {
            println!("mcp-explorer {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Ok(cli::Cli::Run { url, bearer_token }) => run(url, bearer_token).await,
        Err(e) => {
            eprintln!("error: {e}\n\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    if let Err(e) = outcome {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

async fn run(url: String, flag_token: Option<String>) -> Result<()> {
    let env_token = std::env::var(cli::BEARER_TOKEN_ENV).ok();
    let bearer_token = cli::effective_bearer_token(flag_token, env_token);
    let mut client = mcp::McpClient::new(&url);
    if let Some(token) = bearer_token {
        client = client.with_bearer_token(token);
    }
    let info = client.initialize().await?;
    let tools = client.list_tools().await?;
    session::run_session(&mut client, tools, Some(info)).await
}
