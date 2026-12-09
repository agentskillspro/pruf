#!/usr/bin/env node
// Publish @claudeskillspro/pruf and its per-platform binary packages.
//
//   node packages/npm/publish.mjs <artifacts-dir> <version> [--dry-run]
//
// <artifacts-dir> holds the release archives (pruf-linux-x86_64.tar.gz, ...).
// Versions already on npm are skipped, so re-running is safe.

import { execFileSync } from "node:child_process";
import { chmodSync, cpSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [artifacts, version, ...flags] = process.argv.slice(2);
if (!artifacts || !version) {
  console.error("usage: publish.mjs <artifacts-dir> <version> [--dry-run]");
  process.exit(2);
}
const dryRun = flags.includes("--dry-run");
const here = dirname(fileURLToPath(import.meta.url));

// release archive name -> npm os/cpu
const PLATFORMS = [
  { archive: "linux-x86_64", os: "linux", cpu: "x64", ext: "tar.gz" },
  { archive: "linux-arm64", os: "linux", cpu: "arm64", ext: "tar.gz" },
  { archive: "darwin-x86_64", os: "darwin", cpu: "x64", ext: "tar.gz" },
  { archive: "darwin-arm64", os: "darwin", cpu: "arm64", ext: "tar.gz" },
  { archive: "windows-x86_64", os: "win32", cpu: "x64", ext: "zip" },
];

const run = (cmd, args, opts = {}) => execFileSync(cmd, args, { stdio: "inherit", ...opts });

function published(name) {
  try {
    execFileSync("npm", ["view", `${name}@${version}`, "version"], { stdio: "pipe" });
    return true;
  } catch {
    return false;
  }
}

function publish(dir, name) {
  if (published(name)) {
    console.log(`${name}@${version} already published, skipping`);
    return;
  }
  run("npm", ["publish", "--access", "public", ...(dryRun ? ["--dry-run"] : [])], { cwd: dir });
}

const optionalDependencies = {};
for (const p of PLATFORMS) {
  const name = `@claudeskillspro/pruf-${p.os}-${p.cpu}`;
  optionalDependencies[name] = version;

  const dir = mkdtempSync(join(tmpdir(), `pruf-npm-${p.os}-${p.cpu}-`));
  const bin = join(dir, "bin");
  mkdirSync(bin);
  const archive = resolve(artifacts, `pruf-${p.archive}.${p.ext}`);
  if (p.ext === "zip") run("unzip", ["-q", archive, "-d", bin]);
  else run("tar", ["-xzf", archive, "-C", bin]);
  const exe = join(bin, p.os === "win32" ? "pruf.exe" : "pruf");
  chmodSync(exe, 0o755);

  writeFileSync(
    join(dir, "package.json"),
    JSON.stringify(
      {
        name,
        version,
        description: `pruf binary for ${p.os}-${p.cpu}. Install @claudeskillspro/pruf instead.`,
        homepage: "https://pruf.claudeskillspro.com",
        repository: { type: "git", url: "git+https://github.com/claudeskillspro/pruf.git" },
        license: "MIT",
        os: [p.os],
        cpu: [p.cpu],
        files: ["bin"],
        preferUnplugged: true,
      },
      null,
      2,
    ),
  );
  publish(dir, name);
}

// Wrapper: stamp the version, pin the platform packages, build, publish.
const wrapperSrc = join(here, "pruf");
const wrapper = mkdtempSync(join(tmpdir(), "pruf-npm-wrapper-"));
cpSync(wrapperSrc, wrapper, {
  recursive: true,
  filter: (src) => !src.includes("node_modules") && !src.endsWith("/dist"),
});
const pkgPath = join(wrapper, "package.json");
const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
pkg.version = version;
pkg.optionalDependencies = optionalDependencies;
writeFileSync(pkgPath, JSON.stringify(pkg, null, 2) + "\n");
run("npm", ["install", "--no-save", "--ignore-scripts", "--omit=optional", "typescript@5", "@types/node@22"], {
  cwd: wrapper,
});
run("npx", ["tsc"], { cwd: wrapper });
publish(wrapper, pkg.name);
