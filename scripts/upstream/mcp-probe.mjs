#!/usr/bin/env node
// Minimal MCP stdio client used by the upstream scripts: starts a server,
// initialises, lists tools and prints them as JSON. No dependencies, so it works
// before any npm install.
import { spawn } from "node:child_process";

const [command, ...args] = process.argv.slice(2);
if (!command) {
  console.error("usage: mcp-probe.mjs <command> [args...]");
  process.exit(2);
}

const child = spawn(command, args, { stdio: ["pipe", "pipe", "inherit"] });
let buffer = "";
let settled = false;
const pending = new Map();

child.stdout.on("data", (chunk) => {
  buffer += chunk;
  let index;
  while ((index = buffer.indexOf("\n")) >= 0) {
    const line = buffer.slice(0, index).trim();
    buffer = buffer.slice(index + 1);
    if (!line) continue;
    let message;
    try {
      message = JSON.parse(line);
    } catch {
      continue; // not protocol traffic
    }
    const waiter = pending.get(message.id);
    if (waiter) {
      pending.delete(message.id);
      waiter(message);
    }
  }
});

function request(id, method, params) {
  return new Promise((resolve, reject) => {
    pending.set(id, resolve);
    child.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
    setTimeout(() => {
      if (pending.has(id)) {
        pending.delete(id);
        reject(new Error(`timeout waiting for ${method}`));
      }
    }, 120_000);
  });
}

try {
  const init = await request(1, "initialize", {
    protocolVersion: "2025-11-25",
    capabilities: {},
    clientInfo: { name: "ai-mcp-upstream-check", version: "0.1.0" },
  });
  if (init.error) throw new Error(`initialize failed: ${JSON.stringify(init.error)}`);
  child.stdin.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) + "\n");
  const listed = await request(2, "tools/list", {});
  if (listed.error) throw new Error(`tools/list failed: ${JSON.stringify(listed.error)}`);
  console.log(JSON.stringify(listed.result.tools, null, 2));
  settled = true;
} catch (error) {
  console.error(String(error));
  process.exitCode = 1;
} finally {
  child.stdin.end();
  setTimeout(() => child.kill(), settled ? 500 : 0).unref?.();
}
