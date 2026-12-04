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
                    "application-intelligence-mcp {}\n\nUSAGE:\n    application-intelligence-mcp [--workspace <path>]\n    application-intelligence-mcp [--workspace <path>] approval-token\n\n\
                     Speaks the Model Context Protocol over stdio. Investigation data is stored under\n\
                     <workspace>/projects/<slug>/. The workspace defaults to $AI_MCP_WORKSPACE or the\n\
                     current directory.",
                    env!("CARGO_PKG_VERSION")
                );
                return Ok(());
            }
            // AUD-021: the owner issues approvals from a terminal. The agent under
            // investigation speaks MCP and cannot run this, which is what makes the
            // separation real rather than nominal.
            "approval-token" => {
                let workspace = workspace
                    .clone()
                    .or_else(|| std::env::var_os("AI_MCP_WORKSPACE").map(PathBuf::from))
                    .unwrap_or_else(|| {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    });
                let key = workspace.join(".approval-key");
                let secret = match std::fs::read_to_string(&key) {
                    Ok(existing) if !existing.trim().is_empty() => existing.trim().to_string(),
                    _ => {
                        eprintln!(
                            "no approval key at {}. Create the project first, or write 64 hex \
                             characters there yourself; that key is what separates your \
                             approvals from the investigating agent's",
                            key.display()
                        );
                        std::process::exit(1);
                    }
                };
                let token = application_intelligence_mcp::store::approval_token_for_secret(&secret);
                println!("{token}");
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

    // P11-05: the resource budget comes from AI_MCP_LIMITS. A malformed value is a
    // startup error, not a silent fall back to defaults — a budget that failed to
    // parse is no budget at all.
    let server = ApplicationIntelligence::from_environment(workspace)?;
    tracing::info!(
        max_payload_bytes = server.limits().max_payload_bytes,
        max_query_results = server.limits().max_query_results,
        "resource limits"
    );
    let service = server
        .serve(stdio())
        .await
        .inspect_err(|e| tracing::error!("serving error: {e:?}"))?;
    service.waiting().await?;
    Ok(())
}
