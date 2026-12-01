mod cli;
mod mcp;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse_args(args.into_iter()) {
        Ok(cli::Cli::Help) => println!("{}", cli::USAGE),
        Ok(cli::Cli::Version) => println!("mcp-explorer {}", env!("CARGO_PKG_VERSION")),
        Ok(cli::Cli::Run { .. }) => {
            eprintln!("runner not yet implemented");
            std::process::exit(2);
        }
        Err(e) => {
            eprintln!("error: {e}\n\n{}", cli::USAGE);
            std::process::exit(2);
        }
    }
}
