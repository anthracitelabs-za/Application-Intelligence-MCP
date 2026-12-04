//! Test client that speaks MCP to the real binary over stdio.
//!
//! Exercising the binary (rather than calling handlers directly) is what proves
//! P01-08: a client can discover and invoke the tools without building terminal
//! commands itself.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Duration;

use application_intelligence_mcp::limits::Limits;
use serde_json::{Value, json};

pub struct McpClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl McpClient {
    pub fn start(workspace: &PathBuf) -> Self {
        Self::start_with_optional_limits(workspace, None)
    }

    /// P11-05: start a server with an explicit resource budget, so a test can prove
    /// a limit is enforced at the boundary it claims rather than at some default.
    pub fn start_with_limits(workspace: &PathBuf, limits: Limits) -> Self {
        Self::start_with_optional_limits(workspace, Some(limits))
    }

    fn start_with_optional_limits(workspace: &PathBuf, limits: Option<Limits>) -> Self {
        let binary = env!("CARGO_BIN_EXE_application-intelligence-mcp");
        let mut command = Command::new(binary);
        command
            .arg("--workspace")
            .arg(workspace)
            .env("RUST_LOG", "warn");
        // The approval key lives in the owner's per-user directory, which is exactly what
        // makes it unreadable from the workspace (REV-001). Tests play the owner, so they
        // need a directory of their own — but the server is a child process, and a
        // process-wide `set_var` in the test binary is racy across parallel tests: the
        // last writer wins and every server started afterwards reads that one.
        //
        // The directory is derived from the workspace path, which is unique per test, so
        // concurrent tests cannot collide. `approval::project_from_workspace` applies the
        // same derivation inside the server, and an explicit `AI_MCP_APPROVAL_HOME`
        // still takes precedence, so the production behaviour is unchanged.
        command.env(
            "AI_MCP_APPROVAL_HOME",
            application_intelligence_mcp::approval::test_home_for(workspace),
        );
        if let Some(limits) = limits {
            command.env("AI_MCP_LIMITS", limits.to_json().to_string());
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("server binary starts");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        let mut client = Self {
            child,
            stdin,
            stdout,
            next_id: 0,
        };
        let response = client.request(
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "integration-test", "version": "0.1.0"}
            }),
        );
        assert_eq!(
            response["result"]["serverInfo"]["name"], "rmcp",
            "{response}"
        );
        client.notify("notifications/initialized", json!({}));
        client
    }

    fn write(&mut self, message: &Value) {
        writeln!(self.stdin, "{message}").expect("write request");
        self.stdin.flush().expect("flush request");
    }

    pub fn notify(&mut self, method: &str, params: Value) {
        self.write(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    pub fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            let read = self.stdout.read_line(&mut line).expect("read response");
            assert!(read > 0, "server closed stdout while waiting for id {id}");
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let value: Value = serde_json::from_str(trimmed)
                .unwrap_or_else(|e| panic!("response is not JSON: {e}: {trimmed}"));
            if value.get("id").and_then(Value::as_u64) == Some(id) {
                return value;
            }
        }
    }

    /// Calls a tool and returns the structured payload, failing on tool errors.
    pub fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let response = self.request("tools/call", json!({"name": tool, "arguments": arguments}));
        if let Some(error) = response.get("error") {
            panic!("tool {tool} with arguments {arguments} returned an MCP error: {error}");
        }
        let result = &response["result"];
        assert_ne!(
            result["isError"],
            json!(true),
            "tool {tool} failed: {result}"
        );
        result
            .get("structuredContent")
            .cloned()
            .unwrap_or_else(|| panic!("tool {tool} returned no structured content: {result}"))
    }

    /// Calls a tool expecting a protocol-level error, returning its data payload.
    pub fn call_error(&mut self, tool: &str, arguments: Value) -> Value {
        let response = self.request("tools/call", json!({"name": tool, "arguments": arguments}));
        response
            .get("error")
            .cloned()
            .unwrap_or_else(|| panic!("tool {tool} was expected to fail but returned {response}"))
    }

    pub fn list_tools(&mut self) -> Vec<Value> {
        let response = self.request("tools/list", json!({}));
        response["result"]["tools"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        // Closing stdin is the protocol's shutdown signal.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A digest standing in for the reference artifact a fixture observed.
///
/// AUD-027 requires binary and package evidence to name the artifact behind it, so
/// fixtures that mean "this was observed in the binary" carry this rather than
/// nothing. It is a constant because the fixture has no real binary; a real
/// investigation records the digest of the artifact it actually analysed.
pub const FIXTURE_ARTIFACT_HASH: &str =
    "7c0e2f5a9d1b3c4e8f6a2d0b9c7e5f3a1b8d6c4e2f0a9b7c5d3e1f8a6b4c2d0e";

/// The provenance a `passed` result must carry (AUD-018).
///
/// A verdict that does not say what ran it, where, or against which revision of
/// the procedure is an assertion. Fixtures that mean "this test genuinely ran
/// and passed" use these values rather than repeating them, so the meaning of a
/// pass is defined once.
pub fn provenance() -> serde_json::Value {
    serde_json::json!({
        "runner_id": "scripts/parity/run.py@3f9a1c2",
        "environment": "linux-x86_64, container parity-2026-12-02",
        "test_revision": "1"
    })
}

/// A workspace directory that lives for the duration of one test.
pub fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ai-mcp-test-{}-{}-{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Waits briefly for WAL checkpoints to settle before a restart assertion.
pub fn settle() {
    std::thread::sleep(Duration::from_millis(50));
}
