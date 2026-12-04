//! Entry point: a local MCP server over `stdio` (§10).
//!
//! The workspace root defaults to the current directory and can be set with
//! `--workspace <path>` or `AI_MCP_WORKSPACE`. All investigation data lives under
//! `<workspace>/projects/<slug>/`.

use std::path::PathBuf;

use application_intelligence_mcp::mcp::ApplicationIntelligence;
use rmcp::ServiceExt;
use rmcp::transport::stdio;

/// Owner-facing approval commands (AUD-021, REV-001).
///
/// These exist so that the authority to approve something is held by whoever can read the
/// key file. They are deliberately not exposed as MCP tools: an MCP call arrives from the
/// investigating agent, and an agent that could call this could authorize itself.
///
/// `init` creates the key. `token` prints a token bound to one project, action, subject and
/// reference build. `rotate` replaces the key, invalidating every outstanding token.
fn approval_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    use application_intelligence_mcp::approval;
    let usage = "usage: application-intelligence-mcp approval <init|token|rotate> \
                 --project <slug> [--action scope_exclusion|artifact_disclosure|package_acceptance] \
                 [--subject <id-or-sha256>] [--reference-build <build>]";
    let subcommand = match args.first().map(String::as_str) {
        Some(value) => value,
        None => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    let mut project = None;
    let mut action = "scope_exclusion".to_string();
    let mut subject: Option<String> = None;
    let mut reference_build: Option<String> = None;
    let mut index = 1;
    while index < args.len() {
        let value = args.get(index + 1).cloned().unwrap_or_default();
        match args[index].as_str() {
            "--project" => project = Some(value),
            "--action" => action = value,
            "--subject" => subject = Some(value),
            "--reference-build" => reference_build = Some(value),
            other => {
                eprintln!("unknown option '{other}'\n{usage}");
                std::process::exit(2);
            }
        }
        index += 2;
    }
    let project = match project {
        Some(value) if !value.trim().is_empty() => value,
        _ => {
            eprintln!("--project is required\n{usage}");
            std::process::exit(2);
        }
    };

    match subcommand {
        "init" => {
            let (secret, created) = approval::ensure_secret(&project)?;
            let path = approval::key_path(&project)?;
            println!(
                "{} approval key for project {project} at {}",
                if created { "created" } else { "existing" },
                path.display()
            );
            // The key itself is never printed: it is already on disk where the owner can
            // read it, and printing it puts it in shell history and terminal scrollback.
            // A short fingerprint lets the owner confirm which key is in use.
            let fingerprint = &approval::token(
                &secret,
                &approval::ApprovalBinding {
                    project: project.clone(),
                    action: approval::ApprovalAction::ScopeExclusion,
                    subject: String::new(),
                    reference_build: None,
                },
            )[..16];
            println!("fingerprint {fingerprint}");
        }
        "rotate" => {
            approval::rotate(&project)?;
            println!(
                "rotated the approval key for project {project}; every outstanding token is \
                 now invalid"
            );
        }
        "token" => {
            let action = approval::ApprovalAction::parse(&action)?;
            let subject = match subject {
                Some(value) if !value.trim().is_empty() => value,
                _ => {
                    eprintln!(
                        "--subject is required: a token authorizes one subject, and an \
                         unbound token would be the workspace-wide capability this replaces"
                    );
                    std::process::exit(2);
                }
            };
            let secret = approval::read_secret(&project)?;
            let binding = approval::ApprovalBinding {
                project,
                action,
                subject,
                reference_build,
            };
            println!("{}", approval::token(&secret, &binding));
        }
        other => {
            eprintln!("unknown approval subcommand '{other}'\n{usage}");
            std::process::exit(2);
        }
    }
    Ok(())
}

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
                    "application-intelligence-mcp {}\n\nUSAGE:\n    application-intelligence-mcp [--workspace <path>]\n    application-intelligence-mcp approval <init|token|rotate> --project <slug> [--action <a>] [--subject <s>]\n\n\
                     Speaks the Model Context Protocol over stdio. Investigation data is stored under\n\
                     <workspace>/projects/<slug>/. The workspace defaults to $AI_MCP_WORKSPACE or the\n\
                     current directory.",
                    env!("CARGO_PKG_VERSION")
                );
                return Ok(());
            }
            // AUD-021 / REV-001: the owner issues approvals from a terminal, against a key
            // that lives in their own per-user configuration directory. The investigation
            // workspace does not contain it, so an agent with filesystem or shell access to
            // that workspace still cannot mint an approval — which is the difference
            // between this and the previous design.
            "approval" => {
                let rest: Vec<String> = args.collect();
                return approval_command(&rest);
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
