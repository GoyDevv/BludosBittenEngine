# BludosBittenEngine (BBE) Progress Log

## Current Status: M0 (Workspace, Living Docs, CI) + M1 (Core, ECS, `.bb` Language)

### Completed
- [x] `TESTED` (GitHub API): Created private repository `GoyDevv/BludosBittenEngine` (`visibility: private`).
- [x] `TESTED` (Local Sandbox): Installed Rust `1.100.1` (`rustc`, `cargo`) and initialized local git repo on branch `feat/m0-workspace-docs-ci`.

### In Progress
- [ ] M0: Create Rust 12-crate workspace, Android Gradle/Compose M3 Expressive project (`com.bludosdev.bbe`), `LICENSES.md`, and `.github/workflows/ci.yml`.
- [ ] M1: Implement `bbe-core` (math, handles, arenas, `bbe-jobs`), `bbe-ecs` (archetype SoA + sparse-set, zero-alloc frame loop), `bbe-bb` (lexer, parser, type checker, bytecode compiler, register VM, incremental GC, formatter), and `bbe-bb-bench` (vs `mlua` Lua 5.4).

### Unverified / Blocked
- `UNVERIFIED`: GitHub MCP `ALLOWED_REPOS` currently rejects `/repos/GoyDevv/BludosBittenEngine/*` calls after repo creation; local git commits are being recorded cleanly on `feat/m0-workspace-docs-ci`.
- `UNVERIFIED`: Android NDK/Gradle APK builds (no Android SDK/NDK in local sandbox; will be verified in GitHub Actions CI).
- `UNVERIFIED`: Physical device runtime on MediaTek Helio G85 / Mali-G52.

### Exact Next Step
1. Scaffold root `Cargo.toml` and all 12 workspace crates + `LICENSES.md` + `android/` + `.github/workflows/ci.yml`, verify `cargo test --workspace` locally, and commit M0.
2. Implement M1 (`bbe-core`, `bbe-ecs`, `bbe-bb`, `bbe-bb-bench`), run all unit tests and Lua 5.4 benchmarks locally, and update `BENCHMARKS.md`.
