//! Entry point: a local MCP server over `stdio` (§10).
//!
//! The workspace root defaults to the current directory and can be set with
//! `--workspace <path>` or `AI_MCP_WORKSPACE`. All investigation data lives under
//! `<workspace>/projects/<slug>/`.

use std::path::PathBuf;

use application_intelligence_mcp::mcp::ApplicationIntelligence;
use rmcp::ServiceExt;
use rmcp::transport::stdio;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Diagnostics must never pollute stdout: it carries the MCP protocol.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "application_intelligence_mcp=info".into()),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let mut args = std::env::args().skip(1);
    let mut workspace: Option<PathBuf> = None;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--workspace" => {
                workspace = args.next().map(PathBuf::from);
            }
            "--version" => {
                println!("{}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                eprintln!(
                    "application-intelligence-mcp {}\n\nUSAGE:\n    application-intelligence-mcp [--workspace <path>]\n\n\
                     Speaks the Model Context Protocol over stdio. Investigation data is stored under\n\
                     <workspace>/projects/<slug>/. The workspace defaults to $AI_MCP_WORKSPACE or the\n\
                     current directory.",
                    env!("CARGO_PKG_VERSION")
                );
                return Ok(());
            }
            other => {
                eprintln!("unknown argument '{other}'; see --help");
                std::process::exit(2);
            }
        }
    }
    let workspace = workspace
        .or_else(|| std::env::var_os("AI_MCP_WORKSPACE").map(PathBuf::from))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let workspace = workspace.canonicalize().unwrap_or(workspace);
    std::fs::create_dir_all(&workspace)?;
    tracing::info!(workspace = %workspace.display(), "starting Application Intelligence MCP");

    let service = ApplicationIntelligence::new(workspace)
        .serve(stdio())
        .await
        .inspect_err(|e| tracing::error!("serving error: {e:?}"))?;
    service.waiting().await?;
    Ok(())
}
