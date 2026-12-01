mod cli;
mod mcp;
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
        Ok(cli::Cli::Run { url }) => run(url).await,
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

async fn run(url: String) -> Result<()> {
    let mut client = mcp::McpClient::new(&url);
    let _info = client.initialize().await?;
    let tools = client.list_tools().await?;
    session::run_session(&mut client, tools).await
}
