@AGENTS.md

# Meeting Copilot fork — rules for Claude Code

This repo is a **hard fork** of Meetily that is being turned into a personal meeting copilot. The build plan, fixed product decisions and phase list are in [MEETING_COPILOT_PLAN.md](MEETING_COPILOT_PLAN.md). Read it before you start any phase.

## 1. Which instruction wins

1. The user's latest message.
2. `MEETING_COPILOT_PLAN.md`: §1 product decisions and §2 decisions log.
3. `AGENTS.md` (the upstream guardrails).

Where the plan overrides `AGENTS.md`, follow the plan. Known overrides:

- **No audio files are saved.** Upstream AGENTS.md said to preserve the mixed recording output. This fork dropped it in Phase 0b (AGENTS.md is updated). The VAD → transcription path must still be preserved.
- **Hard fork.** Removing unused Meetily features is allowed, but only in the phase that calls for it.

If a fixed decision looks wrong or blocks you, **stop and ask**. Don't work around it. When the user approves a change, add it to the plan's decisions log in the same branch.

## 2. Scope discipline

- Work on **one phase at a time**, on its own branch `copilot/phase-<N>-<name>`, created from `main`.
- Stop at the phase's review stop. Don't start the next phase, and don't "also quickly fix" unrelated things. List them under *Follow-ups* in the report instead.
- If the same approach fails twice, or an external API, CLI flag or crate behaves differently from what the plan assumes, **stop and report**. Don't keep trying variations.
- Don't add a dependency (crate, npm package, Tauri plugin) unless you name it, its version, and why in the report. Pin exact versions.

## 3. Red–green–refactor (mandatory for behaviour changes)

For every behaviour change or bug fix:

1. **Red.** Write the test first. Run it and confirm it fails **for the expected reason**, not because of a compile error or typo. Quote the failing line in the report.
2. **Green.** Write the smallest code that makes it pass. Run the test again.
3. **Refactor.** Clean up with the whole relevant suite green. Re-run the suite.

Rules:

- **Bug fixes start with a regression test** that reproduces the bug.
- **Never delete, skip (`#[ignore]`, `test.skip`), loosen, or rewrite the expected value of an existing test to get green.** If a test is truly wrong, stop and explain why before changing it.
- **Separate logic from glue so it can be tested.** Put decisions in pure functions with unit tests. Keep the Tauri/Win32/audio/process glue thin. Examples that must be pure and tested:
  - energy-based Me/Others labelling and segment splitting
  - prompt building and context windowing
  - `claude` stream-JSON parsing and error classification (usage limit, auth, crash)
  - retention date maths
  - overlay position clamping when monitors change
  - hotkey parsing and conflict reporting
  - script heading extraction and scroll maths
  - calendar event → meeting mapping
- **Where tests go:**
  - Rust unit tests: `#[cfg(test)] mod tests` in the same file.
  - Rust integration tests: `frontend/src-tauri/tests/`.
  - Frontend tests: `frontend/tests/**`, using `bun:test` (the existing tests import from `bun:test` and mock `@tauri-apps/api/core`; follow that pattern).
- **No real external services in automated tests.**
  - Test `copilot/claude_cli` against a fake executable or recorded synthetic stream-JSON fixtures, never the real `claude` (it uses the user's subscription).
  - Google Calendar tests use canned JSON.
  - Audio tests use synthetic signals (sine, noise, silence), never real recordings.
- **Some things can't be unit-tested:** capture exclusion, global hotkeys, focus behaviour, real audio devices, GPU/CPU load. List them as *manual checks* in the report with exact steps. Never claim they pass unless they were actually run.

## 4. Verification gate — run before saying a step or phase is done

From `frontend/src-tauri/`:

```powershell
cargo fmt --check            # pre-existing drift; touched/new files must be clean (see Formatting below)
cargo clippy --all-targets   # no NEW warnings compared to the baseline
cargo test                   # .cargo/config.toml sets ORT_DYLIB_PATH to the bundled ONNX Runtime
```

- **Formatting:** don't run `cargo fmt` on the whole crate (107 untouched files drift upstream). Format only files you create or change. Check each one on stdin, from bash: `rustfmt --edition 2021 --check < <file>`. On stdin it exits 0 even when the file needs formatting, so judge by its output: any `Diff in <stdin>` line means it isn't clean. Passing the path instead also checks every `mod` it declares, so on `lib.rs` it checks the whole crate. Format it the same way: `rustfmt --edition 2021 < <file> > tmp && mv tmp <file>`.

From `frontend/`:

```powershell
bun test
pnpm run lint
pnpm exec tsc --noEmit
```

- Phase 0 records the **baseline** of these commands (which pass, and which failures or warnings already exist) in the plan's *Baseline* section.
- After that, the rule is: **no new failures, no new warnings**.
- If a command can't run (missing tool, broken upstream config), say so. Don't skip it silently.
- When application behaviour changes, also launch the app (`pnpm run tauri:dev`) and exercise the changed path, as `AGENTS.md` requires.
- **Use fresh output.** Report the commands you actually ran in this step and what they printed. Never infer results from an earlier run.

## 5. Don't-break-it rules

- **Keep the build compiling after every step.** Make small, reviewable steps; don't do one huge edit followed by a fix-up marathon.
- **Interfaces:** if you change a Tauri command, an event name or a payload, grep both sides, `invoke(` / `listen(` in `frontend/src` and `#[tauri::command]` / `emit` / `lib.rs` registration in Rust, and update every caller in the same step.
- **Removing features (hard fork):** before deleting a module, find every reference: `lib.rs` command registration, `mod` declarations, frontend imports, capabilities in `tauri.conf.json` / `capabilities/`, settings keys, and DB columns. Delete in its own step, then run the full verification gate.
- **Database:** never edit existing migrations. Add new timestamped migrations under `frontend/src-tauri/migrations/`. Data-dropping migrations need the user's OK first.
- **Audio pipeline:** read `pipeline.rs` / `vad.rs` before touching them. Keep sample-rate conversions and the shutdown drain/flush. Don't block audio callbacks or async tasks. Reuse `AudioBufferPool`. Keep diagnostics aggregated (`perf_debug!` / `perf_trace!`).
- **Paths:** use Tauri path APIs only. No hard-coded `C:\…` or `%APPDATA%` strings.
- **Don't touch** `backend/` (legacy). Don't run `clean_run*` scripts; they delete dependencies and build output.
- **No binaries or large files in git** (models, `.exe`, `.dll`, audio, build output). Check `git status` before any commit.

## 6. Privacy

- **Never log** transcript text, prompts, profile/context file contents or Claude replies in release builds. Use debug-only macros for anything content-bearing during development.
- **Scratch sessions write nothing:** no DB rows, no files, and no Claude session history.
- **Secrets** (OAuth refresh token) go in Windows Credential Manager only, never in SQLite, config files, logs or tests.
- **Never** read or use the user's real meetings, transcripts or `%APPDATA%\com.meetily.ai` data for testing.

## 7. Git

- **Commit only when the user says so.** Never use `--no-verify` or rewrite history.
- **At a phase's review stop**, once the user says to commit: push the phase branch to `origin` and open a PR against the fork's `main` with `gh pr create --repo aaditya-diwan/meetily-personalized --base main`. Always pass `--repo`: the repo is a GitHub fork, and the default target is upstream `Zackriya-Solutions/meetily`. Never push to upstream or open PRs there.
- **Merging needs the user's explicit OK.** The next phase branches from the updated `main`; if the previous PR isn't merged yet, stack the new branch on the previous phase branch and say so.
- End commit messages with the attribution line the harness provides.

## 8. Environment notes (Windows 11, RTX 4060 laptop, Ryzen 7 7840HS)

- The shell is PowerShell 5.1: no `&&`. Use `; if ($?) { … }`.
- `pnpm` must be **9.15.9** (AGENTS.md). The machine had 10.x when this was written. Use the pinned version, e.g. `corepack` or `npx pnpm@9.15.9`, and don't regenerate `pnpm-lock.yaml` with a different major.
- Transcription is **Parakeet on CPU** (ONNX Runtime). Build with `pnpm run tauri:dev`. There are no GPU feature flags: they were removed with Whisper in Phase 0b.

## 9. Phase report template

At each review stop, report:

1. **What changed:** files and modules, one line each.
2. **Tests added:** name → what it proves. Include the red failure you saw for each.
3. **Verification gate:** each command, pass or fail, with new warnings or failures compared to the baseline.
4. **Manual checks:** what you ran in the app and what you observed. List what the user still has to run, with steps.
5. **Decisions made:** anything not covered by the plan. These are also added to the decisions log.
6. **Untested and known limitations.**
7. **Follow-ups:** things noticed but deliberately not done.
