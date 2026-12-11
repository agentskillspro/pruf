#!/usr/bin/env node
// Publish @agentskillspro/pruf and its per-platform binary packages.
//
//   node packages/npm/publish.mjs <artifacts-dir> <version> [--dry-run]
//   node packages/npm/publish.mjs <artifacts-dir> <version> --pack <out-dir>
//
// <artifacts-dir> holds the release archives (pruf-linux-x86_64.tar.gz, ...).
// Versions already on npm are skipped, so re-running is safe.
//
// --pack builds the exact same packages but writes `npm pack` tarballs to
// <out-dir> instead of publishing, for whichever archives are present. CI
// installs those tarballs and runs them (smoke.mjs) before anything is
// published.

import { execFileSync } from "node:child_process";
import {
  chmodSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [artifacts, version, ...flags] = process.argv.slice(2);
if (!artifacts || !version) {
  console.error("usage: publish.mjs <artifacts-dir> <version> [--dry-run | --pack <out-dir>]");
  process.exit(2);
}
const dryRun = flags.includes("--dry-run");
const packIdx = flags.indexOf("--pack");
const packDir = packIdx >= 0 ? resolve(flags[packIdx + 1] ?? "") : null;
if (packIdx >= 0 && !flags[packIdx + 1]) {
  console.error("--pack needs an output directory");
  process.exit(2);
}
const here = dirname(fileURLToPath(import.meta.url));

// release archive name -> npm os/cpu
const PLATFORMS = [
  { archive: "linux-x86_64", os: "linux", cpu: "x64", ext: "tar.gz" },
  { archive: "linux-arm64", os: "linux", cpu: "arm64", ext: "tar.gz" },
  { archive: "darwin-x86_64", os: "darwin", cpu: "x64", ext: "tar.gz" },
  { archive: "darwin-arm64", os: "darwin", cpu: "arm64", ext: "tar.gz" },
  { archive: "windows-x86_64", os: "win32", cpu: "x64", ext: "zip" },
];

// npm is npm.cmd on Windows, which execFileSync only runs through a shell.
const shell = process.platform === "win32";
const run = (cmd, args, opts = {}) => execFileSync(cmd, args, { stdio: "inherit", shell, ...opts });

function published(name) {
  try {
    execFileSync("npm", ["view", `${name}@${version}`, "version"], { stdio: "pipe", shell });
    return true;
  } catch {
    return false;
  }
}

function release(dir, name) {
  if (packDir) {
    run("npm", ["pack", "--pack-destination", packDir], { cwd: dir });
    return;
  }
  if (published(name)) {
    console.log(`${name}@${version} already published, skipping`);
    return;
  }
  run("npm", ["publish", "--access", "public", ...(dryRun ? ["--dry-run"] : [])], { cwd: dir });
}

function unpack(archive, ext, dest) {
  if (ext === "zip") {
    if (process.platform === "win32") {
      run(
        "powershell",
        ["-NoProfile", "-Command", `Expand-Archive -Path '${archive}' -DestinationPath '${dest}'`],
        { shell: false },
      );
    } else {
      run("unzip", ["-q", archive, "-d", dest]);
    }
  } else if (process.platform === "win32") {
    // Windows' own bsdtar: Git Bash's GNU tar, first on PATH in CI, reads
    // "D:\\..." as a remote host.
    const tar = join(process.env.SystemRoot || "C:\\Windows", "System32", "tar.exe");
    run(tar, ["-xzf", archive, "-C", dest], { shell: false });
  } else {
    run("tar", ["-xzf", archive, "-C", dest]);
  }
}

if (packDir) mkdirSync(packDir, { recursive: true });

const optionalDependencies = {};
let built = 0;
for (const p of PLATFORMS) {
  const name = `@agentskillspro/pruf-${p.os}-${p.cpu}`;
  // The wrapper always lists every platform, so a packed wrapper is
  // byte-for-byte what gets published.
  optionalDependencies[name] = version;

  const archive = resolve(artifacts, `pruf-${p.archive}.${p.ext}`);
  if (packDir && !existsSync(archive)) {
    console.log(`no ${archive}, not packing ${name}`);
    continue;
  }

  const dir = mkdtempSync(join(tmpdir(), `pruf-npm-${p.os}-${p.cpu}-`));
  const bin = join(dir, "bin");
  mkdirSync(bin);
  unpack(archive, p.ext, bin);
  const exe = join(bin, p.os === "win32" ? "pruf.exe" : "pruf");
  chmodSync(exe, 0o755);

  writeFileSync(
    join(dir, "package.json"),
    JSON.stringify(
      {
        name,
        version,
        description: `pruf binary for ${p.os}-${p.cpu}. Install @agentskillspro/pruf instead.`,
        homepage: "https://pruf.agentskillspro.com",
        repository: { type: "git", url: "git+https://github.com/agentskillspro/pruf.git" },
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
  release(dir, name);
  built++;
}
if (built === 0) {
  console.error(`no release archives found in ${artifacts}`);
  process.exit(1);
}

// Wrapper: stamp the version, pin the platform packages, build, publish.
const wrapperSrc = join(here, "pruf");
const wrapper = mkdtempSync(join(tmpdir(), "pruf-npm-wrapper-"));
cpSync(wrapperSrc, wrapper, {
  recursive: true,
  filter: (src) => !src.includes("node_modules") && !/[\\/]dist$/.test(src),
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
release(wrapper, pkg.name);
