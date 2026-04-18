# Pruf -- Swimlane Implementation Plan

## Repo Strategy

| Repo | Path | Contents | License |
|------|------|----------|---------|
| **pruf** (public) | `/Volumes/Github/pruf` | Rust crates + skill/ | MIT |
| **pruf-web** (private) | `/Volumes/Github/pruf-web` | Astro + Vue.js + Rust API + enterprise | Proprietary |

## Product Model

### How Skills Work

Skills are `SKILL.md` files that live in **users' git repos** (like Claude Code skills today). Pruf never hosts skill content -- it's a validation, testing, and discovery layer on top of git.

```
developer's repo/
├── src/
├── skills/
│   ├── review/SKILL.md      ← skill lives here
│   └── commit/SKILL.md      ← and here
└── ...
```

### Skill Ingestion (two paths)

1. **Git repo sync (primary):** User registers their GitHub repo URL on pruf.dev. Pruf watches for SKILL.md files, auto-discovers and tests them against the full matrix. Source of truth always stays in the user's repo.

2. **CLI push (convenience):** User runs `pruf publish` to push a SKILL.md for quick one-off matrix testing before committing. Good for iteration.

### Skill Distribution

- **pruf.dev is the index**, git repos are the store
- `pruf install <skill-name>` copies SKILL.md from the source git repo into the user's project
- Pruf tracks **versions** (semver from SKILL.md metadata) and **updates**
- Users can see when a skill they installed has a newer version

### Leaderboard

- Ranks **individual skills** by trigger rate, quality score, latency across the matrix
- Ranks **authors** with aggregate scores across all their skills
- Think npm packages + author profiles
- Pruf curates a large set of public skills that appear for free
- Paid users' public skills also appear on the leaderboard

### Monetization

| Tier | What you get | Price |
|------|-------------|-------|
| **Free (CLI)** | All local commands: check, trace, why-not, compare, bench, improve, ci. Single harness, offline. | $0 |
| **Free (cloud)** | View leaderboard, browse skills, `pruf install`. Curated public skills tested for free. | $0 |
| **Pro (cloud)** | Register your repos for git sync, matrix testing (6x9), your public skills on leaderboard, author profile | Paid |
| **Enterprise** | Self-hosted, private skills, SSO, custom models, internal leaderboards | Paid |

### Local vs Cloud Feature Matrix

| Capability | Local (free CLI) | Cloud (pruf.dev) |
|-----------|-----------------|-------------------|
| Static lint (`pruf check`) | Single skill | All synced skills |
| Trace execution | Single harness, single model | -- |
| Why-not diagnosis | Single harness | -- |
| Compare versions | Single harness | Full matrix comparison |
| Benchmark | Single harness | -- |
| Auto-improve | Single harness | -- |
| **Matrix testing** | **No** | **6 harnesses x 9 models** |
| CI/CD integration | Local tests only | `--cloud` triggers full matrix |
| Leaderboard | View + install via CLI | Full web dashboard |
| Compatibility matrix | **No** | Interactive 3D view |
| Skill install | `pruf install <name>` | Browse + one-click |
| Git repo sync | **No** | Auto-discover + test |
| Version tracking | **No** | Track updates across installs |
| Private skills | **No** | Enterprise only |

### CLI Command Overview

```
# Free, local, offline
pruf check [skill]           # Static lint
pruf trace <skill> "<prompt>" # Trace execution (single harness)
pruf why-not <skill> "<prompt>" # Diagnose failure
pruf compare <v1> <v2>       # Benchmark two versions
pruf bench <skill>            # Performance profiling
pruf improve <skill>          # Auto-improve with LLM
pruf ci                       # Local CI (single harness)

# Free, requires login
pruf login                    # Auth with pruf.dev
pruf install <skill>          # Install skill from registry (git-based)
pruf update [skill]           # Update installed skills to latest version
pruf leaderboard              # View rankings
pruf search <query>           # Search skills

# Paid, requires login
pruf publish                  # Push skill for matrix testing
pruf ci --cloud               # Trigger full matrix on pruf.dev
pruf results <skill>          # Fetch matrix results
```

---

## Wave 0 -- Repo Split + Web Scaffold

| Status | ID | Lane | Task | Effort |
|--------|----|------|------|--------|
| [x] | R1 | repo | Clean up public repo: remove `web/`, `enterprise/`, `docs/`. Add `.gitignore`, `LICENSE` (MIT), minimal `README.md` | M |
| [x] | R2 | repo | Init private repo at `pruf-web`: Astro + Vue.js islands + TailwindCSS, Rust API (Axum), move `enterprise/` + `docs/`, wire git dep to public crates | M |
| [x] | R3 | repo | CI for public repo: `cargo build`, `cargo test`, `cargo clippy`, `cargo fmt --check` | S |
| [x] | R4 | repo | CI for private repo: `cargo build` (API), Astro build, Docker compose validation | S |

**Deps:** R1 → R2 → {R3, R4}

---

## Wave 1 -- Foundation Unblock

> All tasks parallel after R1. Critical path: **H1**, **K2**.

| Status | ID | Lane | Task | Deps | Effort | Crit? |
|--------|----|------|------|------|--------|-------|
| [x] | H1 | harness | Implement `execute_skill()` for `ClaudeCodeHarness` | R1 | M | **YES** |
| [x] | H2 | harness | Implement `execute_skill()` for `CodexHarness` | R1 | M | |
| [x] | K1 | core | Re-export `DiagnoseResult`, `CompareResult` in `lib.rs` | R1 | S | |
| [x] | K2 | core | Add semantic overlap scoring (TF-IDF similarity) | R1 | M | **YES** |
| [x] | CO1 | corpus | Implement LLM corpus generation via Ollama Cloud | R1 | M | |
| [x] | T1 | tests | Add 5+ diverse skill fixtures | R1 | S | |
| [x] | T2 | tests | Unit tests for pruf-core: parser, lint rules, token counter | R1 | S | |

---

## Wave 2 -- Core Differentiators + CLI Auth + Web API

### Public repo

| Status | ID | Lane | Task | Deps | Effort |
|--------|----|------|------|------|--------|
| [x] | H3 | harness | Implement `execute_with_trace()` for ClaudeCode | H1 | M |
| [x] | C1 | cli | Implement `trace` command (single-harness) | H1 | M |
| [x] | M1 | mcp | Implement `skill/trace` tool | H1 | M |
| [x] | C2 | cli | Implement `why-not` command | H1, K2 | M |
| [x] | M2 | mcp | Implement `skill/diagnose` tool | H1, K2 | M |
| [x] | C8 | cli | Implement `login`/`logout` commands (OAuth device flow or API key against pruf.dev, store in `~/.pruf/credentials.json`). Note: can be coded in Wave 2 but only testable after W1+W2 are done. | R2 | M |
| [x] | CO2 | corpus | Corpus serialization to disk (JSONL) | CO1 | S |
| [x] | T3 | tests | Integration tests for MCP `skill/audit` | T1 | S |

### Private repo

| Status | ID | Lane | Task | Deps | Effort |
|--------|----|------|------|------|--------|
| [x] | W1 | web | Rust API (Axum): skills CRUD, auth token, CI trigger, search, install endpoints + PostgreSQL. Skills table stores metadata + git repo URL (not content). | R2 | L |
| [x] | W2 | web | Authentication: GitHub + Google OAuth + API key auth for CLI | W1 | M |
| [x] | W4 | web | Leaderboard: Astro page + Vue island + `GET /api/leaderboard` (skills + author rankings) | W1 | M |

---

## Wave 3 -- Compare, Bench, Cloud CI & Cross-Platform

### Public repo

| Status | ID | Lane | Task | Deps | Effort |
|--------|----|------|------|------|--------|
| [x] | C3 | cli | Implement `compare` command (single harness, local) | C1, CO1 | M |
| [x] | M3 | mcp | Implement `skill/compare` tool | M1, CO1 | M |
| [x] | C4 | cli | Implement `bench` command (single harness) | C1 | M |
| [x] | C6 | cli | Implement `mcp` command -- delegate to pruf-mcp server | M1 | S |
| [x] | C7 | cli | Enhance `ci` (local mode): smoke tests, `--harness` flag, GH Actions output | C1 | M |
| [x] | C9 | cli | Implement `publish` command | C8, W1 | M |
| [x] | C10 | cli | Implement `leaderboard` command | C8, W4 | S |
| [x] | C11 | cli | Implement `results` command | C8, W1 | S |
| [x] | H4 | harness | Implement `execute_skill()` for `OpencodeHarness` | -- | M |
| [x] | H5 | harness | Implement `execute_skill()` for `CursorHarness` | H1 | L |
| [x] | H6 | harness | Implement `execute_skill()` for `AiderHarness` | -- | M |
| [x] | H7 | harness | Implement `execute_skill()` for `DroidHarness` | -- | M |
| [x] | T5 | tests | Harness adapter tests | H1, H2 | S |

### Private repo

| Status | ID | Lane | Task | Deps | Effort |
|--------|----|------|------|------|--------|
| [x] | W3 | web | Skill submission page (Astro + Vue island): register git repo URL, auto-discover SKILL.md files | W1, W2 | M |
| [x] | W7 | web | API rate limiting + validation middleware (Axum layers) | W1 | S |
| [x] | W8 | web | CI trigger API: `POST /api/ci/trigger` + `GET /api/ci/:id/status` | W1 | M |
| [x] | W11 | web | Skill registry API: `GET /api/skills/search`, `GET /api/skills/:id/install` (returns git clone URL + path), version tracking across git tags/commits | W1 | M |
| [x] | W12 | web | Author profiles: aggregate scores, skill count, Astro page + `GET /api/authors/:id` | W1, W4 | M |

---

## Wave 4 -- Matrix Worker, Auto-Improvement, Cloud CLI & CI/CD

### Public repo

| Status | ID | Lane | Task | Deps | Effort |
|--------|----|------|------|------|--------|
| [x] | K3 | core | Add rewrite generator (LLM-based skill rewriting) | K2, CO1 | L |
| [x] | C5 | cli | Implement `improve` command (local, single harness) | C1, C2, C3, CO1 | L |
| [x] | C12 | cli | Enhance `ci` with `--cloud` flag for matrix testing | C8, W8 | M |
| [x] | C13 | cli | Implement `install <skill>` command -- fetch SKILL.md from source git repo via pruf.dev registry, copy into project, track installed version in `~/.pruf/installed.json` | C8, W11 | M |
| [x] | C14 | cli | Implement `search <query>` command -- search skills on pruf.dev, display results in terminal | C8, W11 | S |
| [x] | C15 | cli | Implement `update [skill]` command -- check for newer versions of installed skills, update SKILL.md from source git repo | C13 | S |
| [x] | T4 | tests | Integration tests for CLI: trace, why-not, compare | C1, C2, C3 | M |
| [x] | CO3 | corpus | Corpus diversity scoring | CO1, CO2 | M |

### Private repo

| Status | ID | Lane | Task | Deps | Effort |
|--------|----|------|------|------|--------|
| [x] | W5 | web | Matrix test worker: Rust service, 6 harnesses x 9 models, job queue, results storage | W1, W8, H1 | L |

---

## Wave 5 -- Tests, Website Completion & Enterprise

### Public repo

| Status | ID | Lane | Task | Deps | Effort |
|--------|----|------|------|------|--------|
| [x] | T6 | tests | E2E: `pruf ci` local + cloud mock | C7, C12, T4 | M |
| [x] | T7 | tests | Auto-improvement loop tests | C5 | M |

### Private repo

| Status | ID | Lane | Task | Deps | Effort |
|--------|----|------|------|------|--------|
| [x] | W6 | web | Compatibility matrix page (Astro + Vue island, 3D view) | W4, W5 | L |
| [x] | W9 | web | Skill detail page: results, traces, improvement history | W5 | M |
| [x] | W10 | web | Git sync worker: watch registered repos (GitHub webhook or polling), detect SKILL.md changes, queue matrix tests on update | W3, W5 | L |
| [x] | E1 | enterprise | Validate Docker Compose stack (all services) | W5 | M |
| [x] | E2 | enterprise | SSO integration (Okta, Azure AD, Google Workspace) | W2 | M |
| [x] | E4 | enterprise | Private skills: tenant isolation, enterprise visibility | W1, W2 | M |

---

## Wave 6 -- Enterprise Deployment

### Private repo

| Status | ID | Lane | Task | Deps | Effort |
|--------|----|------|------|------|--------|
| [x] | E3 | enterprise | Complete Helm chart templates | E1 | L |
| [x] | E5 | enterprise | Monitoring: Prometheus + Grafana | E1 | M |
| [x] | T8 | tests | Enterprise deployment smoke tests | E1 | M |

---

## Critical Path

```
R1 → H1 → C1 → C2 → C3 → C5
       \              ^
        → M1 → M2 → M3
         \
   K2 → C2, M2

Cloud path:
R2 → W1 → W8 → W5 → W10 (git sync worker)
                 ^      \→ W6 (matrix page)
         H1 ----/

Skill distribution path:
W1 → W11 (registry API) → C13 (pruf install)
W1 → W12 (author profiles) → W4 (leaderboard)
```

---

## Tech Stack

### Public Repo (Rust)
tokio, serde, clap, regex, yaml-rust2, pulldown-cmark, tiktoken-rs, reqwest, async-trait, thiserror

### Private Repo
- **Frontend:** Astro + Vue.js islands + TailwindCSS
- **API:** Rust (Axum) + SQLx + PostgreSQL
- **Worker:** Rust service using pruf-harness crate (git dep)
- **Queue:** Redis
- **Auth:** OAuth (GitHub, Google) + API keys
- **Infra:** Docker Compose, Kubernetes (Helm), Ollama

---

## Task Summary

| Wave | Public | Private | Total | Notes |
|------|--------|---------|-------|-------|
| 0 | 2 | 2 | 4 | Repo split, sequential |
| 1 | 7 | 0 | 7 | All parallel |
| 2 | 8 | 3 | 11 | Core differentiators + web API |
| 3 | 13 | 5 | 18 | Compare, bench, cloud CLI, harnesses |
| 4 | 8 | 1 | 9 | Install/search/update, auto-improve, matrix worker |
| 5 | 2 | 6 | 8 | E2E tests, website pages, enterprise |
| 6 | 0 | 3 | 3 | Enterprise deployment |
| **Total** | **40** | **20** | **60** | |
