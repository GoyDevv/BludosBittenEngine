# BludosBittenEngine (BBE) Agent & Engineering Rules

## 0. Repository & Setup
- **Repository**: `GoyDevv/BludosBittenEngine`
- **Android Package**: `com.bludosdev.bbe`
- **Orientation**: Landscape-only (`android:appCategory="game"` for exported games; adaptive responsive layout for Editor on Android 17 `>= sw600dp` tablets).
- **Git Discipline**: Work on feature branches with small, atomic commits. Never force-push or rewrite history.
- **Secrets**: Never commit secrets, keystores, `.jks`, `.p12`, or API tokens.

## 1. Quality & Coding Standards
- **Comment Discipline**: Every `unsafe` block must carry a `// SAFETY:` proof, every `pub unsafe fn` must carry `# Safety` documentation, and non-obvious math/physics/graphics formulas must carry concise citations. Noise/narration comments and CI-evasion tricks (such as `concat!("/", "/")`) remain prohibited.
- **Zero Stubs or Fake Features**: No placeholders, mocked backends, or hardcoded demos.
- **Honest Verification**: Mark every item `VERIFIED_HOST`, `VERIFIED_LAVAPIPE`, `VERIFIED_DEVICE(<SoC>)`, or `UNVERIFIED(<exact blocker>)`. Never claim a test or benchmark not actually run. CI-compiled Android artifacts are `UNVERIFIED (CI-built only)` until verified on physical hardware (MediaTek Helio G85 / Mali-G52).
- **Testing & CI**: Unit tests, integration tests, license checks, and CI from day one.
- **License Hygiene**: Zero GPL/AGPL/LGPL contamination. Every dependency's license must be verified and logged in `LICENSES.md`.

## 2. Operating Loop
1. Reread `AGENT_RULES.md`, `PROGRESS.md`, `ROADMAP.md`, `DECISIONS.md`, `BUGS.md`, `BENCHMARKS.md`, and `SOURCES.md` at session start.
2. Loop: `research -> design -> implement -> build -> test -> benchmark -> review -> log -> next`.
3. Look up current official docs before relying on any API, version, or device behavior.
4. Before ending any session, update `PROGRESS.md` with the exact next step, what works, what is missing, what is unverified, and what to test on device.
