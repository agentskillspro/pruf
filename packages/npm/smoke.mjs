#!/usr/bin/env node
// Install packed npm tarballs (from `publish.mjs --pack`) into a scratch
// project and check that the installed CLI really works: version, exit-code
// forwarding, and MCP over stdio through the wrapper.
//
//   node packages/npm/smoke.mjs <pack-dir> <version> <fixtures-project>
//
// <fixtures-project> is crates/pruf-cli/tests/fixtures/project: code-review
// passes, no-frontmatter fails.

import { spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [packArg, version, fixturesArg] = process.argv.slice(2);
if (!packArg || !version || !fixturesArg) {
  console.error("usage: smoke.mjs <pack-dir> <version> <fixtures-project>");
  process.exit(2);
}
const packDir = resolve(packArg);
const fixtures = resolve(fixturesArg);
const shell = process.platform === "win32";

let failures = 0;
function check(what, ok, detail = "") {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) {
    failures++;
    if (detail) console.log(detail.replace(/^/gm, "     "));
  }
}

// A plain project that depends on the tarballs, like a user's would.
const project = mkdtempSync(join(tmpdir(), "pruf-npm-smoke-"));
writeFileSync(join(project, "package.json"), JSON.stringify({ name: "smoke", private: true }));
// The wrapper and this machine's platform package. A release packs all five
// platforms, and npm refuses to install another platform's package directly
// (EBADPLATFORM); through the wrapper's optionalDependencies it skips them.
const platform = `-${process.platform}-${process.arch}-`;
const all = readdirSync(packDir).filter((f) => f.endsWith(".tgz"));
const isPlatformPackage = (f) =>
  /-(linux|darwin|win32)-(x64|arm64)-/.test(f);
const tarballs = all
  .filter((f) => !isPlatformPackage(f) || f.includes(platform))
  .map((f) => join(packDir, f));
if (!all.some((f) => f.includes(platform))) {
  console.error(`no npm package for this platform (${platform}) in ${packDir}`);
  process.exit(1);
}
console.log(`installing ${tarballs.length} tarball(s) into ${project}`);
const install = spawnSync("npm", ["install", "--no-audit", "--no-fund", ...tarballs], {
  cwd: project,
  stdio: "inherit",
  shell,
});
if (install.status !== 0) {
  console.error("npm install failed");
  process.exit(1);
}

// 1. The bin shim npm created (pruf / pruf.cmd) runs and reports the version.
const shim = spawnSync("npx", ["--no-install", "pruf", "--version"], {
  cwd: project,
  encoding: "utf8",
  shell,
});
check(
  `npx pruf --version reports ${version}`,
  shim.status === 0 && shim.stdout.includes(version),
  `${shim.stdout}${shim.stderr}`,
);

// The wrapper entry point, run directly so stdin/stdout/exit codes are exact.
const wrapper = join(project, "node_modules", "@agentskillspro", "pruf", "dist", "index.js");
const pruf = (args, opts = {}) =>
  spawnSync(process.execPath, [wrapper, ...args], { cwd: fixtures, encoding: "utf8", ...opts });

// 2. Exit codes are forwarded: a passing skill exits 0, a broken one 1.
const pass = pruf(["check", ".claude/skills/code-review"]);
check("check on a valid skill exits 0", pass.status === 0, `${pass.status}\n${pass.stdout}${pass.stderr}`);
const fail = pruf(["check", ".claude/skills/no-frontmatter"]);
check("check on a broken skill exits 1", fail.status === 1, `${fail.status}\n${fail.stdout}${fail.stderr}`);

// 3. MCP over stdio: stdout carries only JSON-RPC.
const init = {
  jsonrpc: "2.0",
  id: 1,
  method: "initialize",
  params: { protocolVersion: "2024-11-05", capabilities: {}, clientInfo: { name: "smoke", version: "0" } },
};
const mcp = pruf(["mcp"], { input: JSON.stringify(init) + "\n", timeout: 30_000 });
let reply = null;
try {
  reply = JSON.parse(mcp.stdout.trim());
} catch {
  // reported below
}
check(
  "mcp answers initialize over stdio",
  mcp.status === 0 && reply?.id === 1 && reply?.result?.serverInfo?.name === "pruf-mcp",
  `${mcp.status}\n${mcp.stdout}${mcp.stderr}`,
);

if (failures) {
  console.error(`${failures} check(s) failed`);
  process.exit(1);
}
console.log("npm packages work");
