# Meeting Copilot — build plan for a Meetily fork

Hand this file to Claude Code in the root of your Meetily fork. `CLAUDE.md` holds the working rules (red–green TDD, verification gate, don't-break-it rules). Suggested first message:

> Read `CLAUDE.md`, `AGENTS.md` and `MEETING_COPILOT_PLAN.md`. Do Phase 0 only. Stop when its acceptance checks are done and report exactly what ran, what passed, and what you could not test.

Then ask for one phase at a time. Each phase ends with a review stop.

---

## 1. What we are building

A personal Windows app, built on Meetily, that sits invisibly over browser meetings (Meet, Teams web, Zoom web). It shows my script, shows a live transcript, and suggests what to say when I press a hotkey. It is for my use only, English only, and uses my own Claude subscription through the official `claude` CLI, with no API key.

**Target machine:** Windows 11 laptop, AMD Ryzen 7 7840HS (8 cores / 16 threads), 15 GB RAM, NVIDIA RTX 4060 Laptop GPU. The monitor count varies (one or two).

### Product decisions (fixed — do not change without asking)

| Area | Decision |
| --- | --- |
| Fork strategy | Hard fork: never merge upstream Meetily. Unused features are removed, not hidden |
| Meetings | Internal team meetings and presentations from a script |
| Overlay | One free-floating, draggable window (default 520 × 680 px since Phase 6b) that remembers its position; dark, semi-transparent with adjustable opacity; always clickable (no click-through) |
| Overlay focus | Never steals focus: clicking, dragging and scrolling leave keyboard focus in the browser. Only the ask box takes focus, and it returns focus on Enter/Esc |
| Overlay tabs | Suggestions, Script, Transcript; one shown at a time, switched by hotkey |
| Invisibility | Excluded from screen capture; hidden from the taskbar and Alt-Tab; must survive a full-screen share on any monitor |
| Safety | Status icon showing capture protection is active; panic-hide hotkey |
| Suggestions | Hotkey only (no auto-trigger). The suggest hotkey always proposes **my best next point to say** (it doesn't try to answer the last question; that's what the ask box is for). Sends the last 2–3 min of transcript plus the meeting's files and the selected profile. Answer = one ready-to-say sentence + supporting bullets; code questions instead get a one-line approach, one fenced code block, then up to 3 bullets (Phase 6b). Replies render as inert Markdown with syntax-coloured code. Suggestions scroll within the session and are never saved |
| Ask box | Small input box for typing a question during the meeting |
| Grounding | My files first, then Claude's general knowledge |
| Profiles | Several "about me" profiles (.md); pick one per meeting |
| Model | Haiku / Sonnet / Opus, selectable at any time. A switch restarts the Claude session on the new model, carrying over the profile, files, current transcript window and the last few questions/suggestions |
| Claude CLI isolation | Fully isolated: empty temp working dir, no tools, no MCP servers, no CLAUDE.md/hooks/plugins, custom system prompt, session persistence off. Nothing from the copilot lands in `~/.claude` |
| Hotkey while on Script tab | Suggestions tab shows a badge; the view stays on the script |
| Hotkey scope | Show/hide overlay and panic-hide are always registered. All other hotkeys are registered only while the overlay is visible |
| Usage limit hit | Clear notice; suggestions pause; script and transcript keep working |
| Script tab | .md files only; steady auto-scroll (speed + pause by hotkey) and manual hotkey scroll; heading jump list |
| Transcript tab | Live scrolling panel, labelled "Me" (microphone) and "Others" (system audio). Segments where the dominant source changes are split into separate turns |
| Recording | Starts and stops only by button or hotkey |
| After a meeting | Save the full transcript only: **no audio files**, no AI summary, action items or email. Transcripts can be viewed in the app and manually exported to .md |
| Main window | Cut down to: meeting list + transcript viewer (with export), calendar picker, library (scripts, context files, profiles), settings (hotkeys, audio, model, overlay). Meetily's summaries, notes editor, other LLM providers and licensing are removed |
| Calendar | One Google account, read-only. I pick the meeting in the app and attach .md files |
| Files | Scripts, context files and profiles are copied into a reusable in-app library (app-data). Each meeting picks from the library |
| Recurring meetings | Each occurrence starts clean (nothing attached; re-pick from the library) |
| Unplanned calls | Scratch session: transcribe and suggest, save nothing (including no Claude session history) |
| Storage | Local only. At 30 days the whole meeting record is deleted (transcript, title, time, attendees, file links). Library files are kept. Manually exported .md files are outside retention |
| Hotkeys | Sensible defaults that avoid browser and Meet/Teams/Zoom shortcuts; all remappable |
| App | Starts with Windows and lives in the system tray |
| Transcription | Local **Parakeet** (`parakeet-tdt-0.6b-v3-int8`) on **CPU**. GPU is added only if Phase 0 measurements show real lag or CPU pressure |

---

## 2. Decisions log

Every approved change to §1 is recorded here, newest first.

| Date | Decision | Reason |
| --- | --- | --- |
| 2026-12-03 | Phase 6b answer shape (approved, changes the fixed Suggestions decision): normal requests keep one ready-to-say sentence + 2–4 bullets; requests about code get one sentence on the approach, one fenced block tagged ```` ```<language> ```` (about 25 lines at most), then up to 3 bullets on complexity, edge cases or trade-offs. The system prompt also forbids headings and tables (the overlay renders CommonMark without GitHub extensions). | The user found code answers hard to read in the sentence + bullets shape. "Adaptive shape" chosen. |
| 2026-12-03 | Phase 6b rendering: replies render through `react-markdown` (already a dependency) with the Script tab's inert rules (raw HTML skipped, links as plain text, images as alt text), plus `rehype-highlight` =7.0.2 (brings `lowlight` 3 and `highlight.js` 11, common languages only) with `detect: false`, so only fences that name a language are coloured. The colour theme is our own CSS in `globals.css`, scoped to replies (no highlight.js stylesheet import). Each code block shows its language and a Wrap toggle; long lines scroll sideways by default, and the wrap choice applies to all blocks and is kept in the overlay's `localStorage` (`copilotWrapCode`). No copy button. | Syntax colours, a wrap toggle and no copy button were chosen by the user. `rehype-highlight` only adds `<span class>` elements, so replies stay inert. A copy button would have needed a clipboard plugin, because the overlay never takes focus. |
| 2026-12-03 | Phase 6b overlay size: default 520 × 680 logical px (was 420 × 560 from Phase 1). A saved position and size still win; **Reset position** in the overlay settings applies the new default. | The user asked for a slightly bigger overlay; 520 px fits about 60 code characters per line at 15 px text and fits a 1080p screen at 125% scaling. |
| 2026-12-03 | Phase 6 defaults (approved): the user's own OAuth client (ID in `calendar.json`, optional secret in Credential Manager); browser sign-in with a `127.0.0.1` loopback port, PKCE S256, scope `calendar.readonly`, 5-minute timeout; primary calendar only, today plus 7 days, fetched on opening the home screen or Refresh; picking an event creates or reuses its meeting record, and recording saves into it; attendees are stored but not sent to Claude. | User approved the proposal. |
| 2026-12-03 | Calendar dependencies: `keyring` =3.6.3 (`windows-native`), not 4.x; `windows` gains `Win32_UI_Shell` to open the browser (no plugin); `sha2` =0.10.9 becomes a normal dependency (already in the lockfile as a build dependency). No `base64` or `rand`: the PKCE verifier and `state` are hex from v4 UUIDs (OS random source), and base64url is a small tested function. | keyring 4.x split into `keyring-core` plus per-platform store crates; 3.6.3 is the plan's single crate. Fewest new packages: only `keyring` was added to the lockfile. |
| 2026-12-03 | Calendar error handling: a refused refresh token is recognised by the OAuth error code `invalid_grant` (Google doesn't document its HTTP status); it deletes the stored token, sets `needs_reconnect` and shows "Google Calendar access was removed. Reconnect". A 401 from the Calendar API refreshes the access token once, then counts as revoked. The client secret is sent only when one is saved. Saving a different client ID deletes the refresh token. | Google docs (checked 2026-12-03): desktop apps are public clients; revoked or expired tokens give `invalid_grant`. A token can't be refreshed with another client. |
| 2026-12-03 | Events shown: hidden are all-day events, cancelled events, events the user declined and non-meeting types (focus time, out of office, working location, birthdays); room resources are dropped from attendees. Each recurring occurrence has its own event id (`singleEvents=true`), so each becomes its own meeting. | Only things you'd record are offered. |
| 2026-12-03 | Picked meetings in the database: new migration `20261203120000_add_calendar_fields.sql` adds `calendar_event_id` (unique when set), `scheduled_start`, `scheduled_end`, `attendees` (JSON) and `planned` to `meetings`. Saving a recording into a picked meeting keeps its title, sets the folder and clears `planned`; if the picked meeting was deleted meanwhile, a new meeting is created. The "next meeting" (id, title, start) is kept in `calendar.json` and cleared after its recording is saved. `api_save_transcript` gains an optional `meeting_id`. | Approved "record into the picked meeting". Nothing is dropped; existing migrations untouched. |
| 2026-12-03 | Phase 5 defaults (approved): profiles are `.md` files in `library/profiles/`, written in the app (plain text editor, no new dependency); context files are picked from the script library; the profile and files are picked on the home screen and shown in the overlay; after each recording stops the selection goes back to the default profile with no files; changing them mid-meeting restarts the Claude session with the new context plus the last 3 Q&A pairs; profile plus files at most 200 KB (refused over the limit); nothing about the selection is stored with the meeting (no migration); until a default is set there is no profile | Approved by the user before Phase 5 |
| 2026-12-03 | Scratch session: the start command takes an optional `scratch` flag, consumed by that start only. The meeting folder is not created; `recording-started` carries `scratch`; the frontend skips the IndexedDB recovery copy and the database save, and clears the transcript when it stops; the copilot clears its transcript buffer. Content-free log lines are still written (approved). The selection is re-applied before every request and only a changed profile or file list restarts the process | Makes "writes nothing" hold on every save path while keeping the start paths unchanged |
| 2026-12-03 | Copilot session lifecycle: one request at a time (a Suggest/Ask while answering shows "Still answering" and is not sent); a recording start resets the session (new process, no earlier answers), runs the health check and starts the process early; a recording stop ends the process but keeps the transcript for questions after the meeting. The CLI runs in an empty `meetily-copilot-<uuid>` folder in the OS temp folder (removed on exit; empty leftovers from killed runs are removed at the next start). A process that died is restarted on the next request, with one silent retry if it died before answering | Keeps the subscription use predictable and the recovery automatic |
| 2026-12-03 | Debug builds read `MEETILY_COPILOT_CLAUDE` to run a fake CLI (used for the usage-limit check); release builds always run `claude`. Each request logs only timings and the transcript line count | Lets the usage-limit notice be checked without hitting a real limit; no content in logs |
| 2026-12-03 | Phase 4 isolation uses individual flags, not `--bare`: `-p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --model <m> --tools "" --strict-mcp-config --mcp-config {"mcpServers":{}} --setting-sources "" --disable-slash-commands --system-prompt <copilot prompt> --no-session-persistence`, run from an empty temp folder. Checked on 2.1.335 with real Haiku probes: no tools, MCP servers, skills or slash commands; only Claude Code's 4 built-in plugins (none of the user's); no CLAUDE.md or hook text (776 input tokens in total); no new folder under `~/.claude/projects` | `--bare` would also skip CLAUDE.md and plugins, but it only accepts an API key ("OAuth and keychain are never read"), which the fixed decisions rule out. Chosen by the user (option 1) |
| 2026-12-03 | Phase 4 defaults approved: Haiku by default (picker: Haiku / Sonnet / Opus); prompts carry the last 3 minutes of labelled transcript; a restart or model switch re-sends the context plus the last 3 question/answer pairs; suggestions newest first, last 20, session only; Ask box (Ctrl+Alt+A) makes the overlay focusable only while open and gives focus back on Enter/Esc; health check at app start (installed), at recording start and from a Check button (installed + logged in + ping) | Approved by the user before Phase 4 started |
| 2026-12-03 | Profiles and meeting files are optional inputs to the Phase 4 prompt builder (empty until Phase 5 adds them) | Phase 4's prompt names them, but they arrive in Phase 5 |
| 2026-12-03 | Phase 3 defaults approved: 100 ms energy slices; a slice is Me when mic RMS ≥ 2× system (~6 dB), Others when system ≥ 2× mic, otherwise it follows the surrounding turn; turns under 1.5 s are absorbed by their longer neighbour; a VAD segment is cut where the speaker changes and each turn is transcribed on its own. Labels show as "Me" / "Others"; older rows show none | Approved by the user before Phase 3 started |
| 2026-12-03 | The speaker is decided in the pipeline from the aligned mic/system windows the mixer already extracts, on the VAD's clock (`audio/speaker.rs`); VAD still sees only the mixed signal. The label travels in the transcription chunk's existing `device_type` (Microphone = Me, System = Others) and on as `speaker: "mic" \| "system"` in `transcript-update`, `transcripts.json` and the existing `transcripts.speaker` column. No migration | Keeps the VAD → Parakeet path and the event contract (one optional field added); reuses the column added upstream |
| 2026-12-03 | A segment with no decisive slice goes to the louder source overall; one with no energy history at all is Me. Only `mic` / `system` are stored or shown; any other value is treated as no label | Predictable fallbacks; guards the column against bad input |
| 2026-12-03 | Phase 2 defaults approved: script text 28 px (16–48, separate from the overlay text size); auto-scroll 40 px/s (10–200, steps of 10), off at start, Ctrl+Alt+P toggles; manual scroll one third of the visible height; heading jumps go to the next/previous heading of any level. Library: import, choose active, delete (no rename) | Approved by the user before Phase 2 started |
| 2026-12-03 | Markdown is rendered with `react-markdown` =10.1.0 only (no `remark-gfm`). Raw HTML is skipped, links render as plain text and images as their alt text, so a script can't run code, navigate the overlay or load remote content | Approved by the user; keeps the overlay webview inert |
| 2026-12-03 | Script library lives in `<app data>/library/` (Tauri path API); script settings in `script.json` (tauri-plugin-store). Imports accept `.md`/`.markdown` up to 2 MB of UTF-8, get Windows-safe names numbered on clash (`Talk (2).md`), and the first import becomes the active script. Delete uses a two-click confirm (no browser dialog) | Keeps the library a plain folder the user can inspect; size cap and UTF-8 check reject binaries; browser confirm dialogs block the webview |
| 2026-12-03 | Phase 1 defaults approved: show/hide Ctrl+Alt+O, panic-hide Ctrl+Alt+X, tabs Ctrl+Alt+1/2/3, next/previous tab Ctrl+Alt+→/←, transcript Ctrl+Alt+R, suggest Ctrl+Alt+S, ask Ctrl+Alt+A, script auto-scroll Ctrl+Alt+P, speed Ctrl+Alt+=/-, scroll Ctrl+Alt+↑/↓, headings Ctrl+Alt+PgDn/PgUp. Overlay 420 × 560 px, top-right of the primary monitor, 85% opacity, 15 px text | Approved by the user before Phase 1 started |
| 2026-12-03 | Global hotkeys use `tauri-plugin-global-shortcut` =2.3.1, registered from Rust only (no npm package) | 2.4.x requires Tauri 2.12; this fork is on 2.11.1 and a Tauri upgrade is out of Phase 1's scope. Registering in Rust keeps the overlay webview's permissions small |
| 2026-12-03 | Overlay behaviour uses Tauri 2.11.1's own window options: `focusable(false)` (sets `WS_EX_NOACTIVATE`), `content_protected(true)` (`WDA_EXCLUDEFROMCAPTURE`), `skip_taskbar`, `transparent`, `always_on_top` | Verified in the tauri 2.11.1 / tao 0.35.2 sources; no custom Win32 window code needed for these |
| 2026-12-03 | Overlay is shown and hidden through Win32 (`ShowWindow(SW_SHOWNOACTIVATE / SW_HIDE)`) and gets `WS_EX_TOOLWINDOW`, via a new direct dependency `windows` =0.61.3 (already in the lockfile through Tauri) | Checked in tao 0.35.2: `show()` uses `SW_SHOW`, which activates the window and would take focus from the browser, and `skip_taskbar` only removes the taskbar button (it doesn't hide the window from Alt-Tab) |
| 2026-12-03 | Overlay settings (position, size, opacity, text size) live in `overlay.json` and hotkeys in `hotkeys.json` (tauri-plugin-store, app data folder). The overlay is re-clamped to the current monitors every time it is shown | No DB migration needed for UI state; re-clamping on show covers monitors unplugged while it was hidden |
| 2026-12-03 | The start/stop-transcript hotkey reuses the tray's recording toggle, split so the hotkey path doesn't focus the main window. Suggest, ask and script hotkeys only switch the overlay tab for now (their features come in later phases) | Keeps one recording start/stop path; focus must stay in the meeting app |
| 2026-12-03 | Overlay webview gets its own capability: `core:event:default`, `core:window:allow-start-dragging`, `core:window:allow-start-resize-dragging` only. The root layout renders `/overlay` without the main app's providers | Least privilege for the overlay; avoids duplicate recording state and listeners in a second webview |
| 2026-12-03 | Export to .md: the frontend formats the Markdown (`lib/transcriptMarkdown.ts`) and a Rust command `save_markdown_export` opens the native save dialog (existing `tauri-plugin-dialog`, Rust side) and writes the file | No new npm package and no wider `fs` scope for the webview; only the path the user picks is written |
| 2026-12-03 | Phase 0b formatted the 18 Rust files it touched with rustfmt (formatting-only changes, kept apart from logic) and fixed CLAUDE.md's stdin check, which exits 0 even when a file needs formatting | Applies the approved "touched files must be rustfmt-clean" rule; Phase 0's exit-code check had wrongly passed dirty files |
| 2026-12-03 | Analytics removal: the 25 stub commands, the consent UI and `lib/analytics.ts` are deleted; Phase 0's PostHog guard test moved unchanged to `tests/no_telemetry.rs` | Completes the Phase 0 telemetry decision |
| 2026-12-03 | The legacy-backend localhost ports (5167, 8178) are dropped from the CSP `connect-src`, and the unused profile/licence and backend-connection commands are deleted | Nothing in the app talks to the legacy backend or the Whisper server any more |
| 2026-12-03 | Audio saving is removed at the source: the pipeline no longer sends mixed audio anywhere but VAD → transcription, `RecordingSaver` has no audio input, and the "Save Audio Recordings" setting, `auto_save` / `file_format` preferences, checkpoint recovery commands, FFmpeg sidecar and the encoder modules are gone. Older stored preferences with `auto_save: true` still load and save nothing | Plan §1: no audio files. Removing the channel (not just the default) means no setting can bring it back |
| 2026-12-03 | The per-meeting folder in the recordings directory stays for now, holding only `transcripts.json` and `metadata.json` (no audio) | Not in 0b's removal list and nothing reads it today; whether to keep it is a retention question for a later phase |
| 2026-12-03 | A stored `localWhisper` transcript provider runs on Parakeet (Rust `local_engine_for_provider`, frontend `getProviderCommands`); other unknown providers are still rejected | Installs set up before Whisper's removal would otherwise never record. Covered by tests on both sides |
| 2026-12-03 | Phase 0b removes audio import, re-transcription and the Beta settings tab before Whisper (step "5a") instead of in the audio-saving step | Both features call Whisper and depend on saved audio, which goes anyway; removing them first avoids porting them to Parakeet. Their only gate was the Beta tab |
| 2026-12-03 | Remove the transcript-language picker | It was only shown for Whisper; Parakeet auto-detects. The stored language preference and `set_language_preference` stay untouched for now |
| 2026-12-03 | Remove Whisper's GPU build plumbing too: Cargo features, `build.rs` GPU hints, `tauri-auto.js` / `auto-detect-gpu.js`, `*-gpu` scripts, CI `--features` and the ggml portability guard; `tauri:dev` / `tauri:build` now call `tauri dev` / `tauri build` | Every feature only forwarded to `whisper-rs`. With Whisper and `llama-helper` gone, nothing uses `bindgen` or `cmake`, so LLVM and CMake are no longer build requirements |
| 2026-12-03 | Onboarding's summary-model parts were removed together with the summary engine (Phase 0b step 3), not in the separate onboarding step | The onboarding UI called summary commands that step 3 deletes |
| 2026-12-03 | Remove Whisper entirely (`whisper-rs`, `whisper_engine/`, its GPU features) in Phase 0b | Answers open question 3. Parakeet measured ~360 ms/segment and ~9% CPU in Phase 0, and English-only suits Parakeet. Whisper is a large native build and the cause of the LLVM 19 constraint |
| 2026-12-03 | Remove the `llama-helper` sidecar in Phase 0b | It only runs the built-in summary model, which goes with summaries. Also removes the first-run sidecar setup |
| 2026-12-03 | At each phase's review stop: commit, push the phase branch and open a PR against the fork's `main` (`aaditya-diwan/meetily-personalized`, never upstream) | User instruction after Phase 0; overrides CLAUDE.md's earlier "never push". Merging still needs explicit OK |
| 2026-12-03 | Rust formatting rule: new or touched `.rs` files must be rustfmt-clean; don't reformat untouched files | `cargo fmt --check` can't go green without reformatting 107 untouched files (see §7) |
| 2026-12-03 | Set `ORT_DYLIB_PATH` for cargo in a repo `.cargo/config.toml` | Lets `cargo test` load the bundled ONNX Runtime 1.22 instead of Windows' `System32` 1.17 copy |
| 2026-12-03 | Add an ESLint config so `pnpm run lint` runs | Upstream had none, so the lint gate couldn't run |
| 2026-12-03 | Phase 0b branches from `copilot/phase-0-baseline` (stacked) because PR #1 wasn't merged yet | Keeps work moving; the 0b PR shows only 0b commits once PR #1 merges |
| 2026-12-03 | Telemetry: delete the PostHog client and the `posthog-rs` crate, but keep the 25 `analytics::commands` Tauri commands as inert no-ops until 0b | Removes every analytics network path without touching the ~30 frontend callers, the consent UI or `recording_commands.rs` in Phase 0. Phase 0b deletes the stubs together with their callers |
| 2026-12-03 | Use LLVM 19.1.7 (not the latest, 23.x) for libclang | `whisper-rs-sys` 0.11.1 uses bindgen 0.69.5, which generates opaque structs (`whisper_full_params { _address: u8 }`) with libclang 23, even though clang 23 parses the headers without errors. LLVM 19.1.7 generates full bindings |
| 2026-12-03 | Pin Rust to 1.99.1 via a root `rust-toolchain.toml` (with clippy, rustfmt) | Matches upstream CI (`dtolnay/rust-toolchain@1.99.1`). On Rust 1.100.1, Cargo's new build-dir layout makes `ort-sys` 2.0.0-rc.10's `copy-dylibs` build step panic (`build.rs:126`, path not found) |
| 2026-12-03 | Stage ONNX Runtime 1.22.0 manually from the NuGet package `Microsoft.ML.OnnxRuntime` 1.22.0 into git-ignored `src-tauri/binaries/onnxruntime/` | `github.com/microsoft/onnxruntime` (repo, API and releases) returns 404, so `build/onnxruntime.rs` can't download. The three NuGet files match the build script's pinned sizes and SHA-256 exactly, and the build script re-verifies them; no code change |
| 2026-12-03 | Transcription: Parakeet on CPU instead of Whisper `large-v3-turbo` on CUDA | Parakeet is already Meetily's default and English-only fits the scope. The CUDA Toolkit isn't installed. On a 7840HS, latency is dominated by VAD end-of-speech and Claude, not STT. GPU would keep the dGPU awake (heat, battery). Revisit if the Phase 0 measurements are bad |
| 2026-12-03 | No audio files; transcripts only | "Save transcript only" is the product intent. Overrides AGENTS.md's "preserve mixed recording output" for this fork. The VAD → transcription path is still preserved |
| 2026-12-03 | Hard fork; strip unused Meetily features | No upstream merges planned, so removal beats hiding |
| 2026-12-03 | Claude CLI fully isolated, no session persistence | Avoids loading personal plugins/MCP/hooks (slow, and could act on accounts), and keeps prompts/transcripts out of `~/.claude` (retention + scratch rules) |
| 2026-12-03 | Suggest hotkey = "next point" always | Typed questions go through the ask box |
| 2026-12-03 | Non-hotkey global shortcuts are active only while the overlay is visible | Avoid hijacking key combos in other apps all day |
| 2026-12-03 | Overlay is non-activating | Clicking it must not take focus from Meet/Teams/Zoom (their mute shortcuts depend on focus) |
| 2026-12-03 | Me/Others: split segments at source switch points | Short interjections would be mislabelled by whole-segment dominance |
| 2026-12-03 | Retention deletes the whole meeting record | Nothing about a meeting outlives 30 days except library files and manual exports |
| 2026-12-03 | Files copied into a reusable library | One-click re-pick for recurring meetings while occurrences still start clean |
| 2026-12-03 | Model switch restarts the session and carries recent Q&A | Continuity without a per-model session zoo |
| 2026-12-03 | Phase branches merge into `main` after approval; the next phase branches from `main` | Simple linear history; merge only with an explicit OK |
| 2026-12-03 | Transcripts in-app + manual .md export | Exports are a deliberate user action, outside retention |
| 2026-12-03 | Added Phase 0b (strip to copilot core) | Removing summaries/providers/audio-file saving early shrinks the surface every later phase touches |

---

## 3. Facts about Meetily that shape the work

These were checked against the repo on 2026-12-03. Re-verify them before relying on them.

- **App layout:** the app lives in `frontend/`. The UI is Next.js and the native core is Rust/Tauri (`tauri` 2.6.x) in `frontend/src-tauri/`. `backend/` is a legacy archive, so don't touch it.
- **Repo rules:** `CLAUDE.md` (fork rules) imports `AGENTS.md` (upstream guardrails). Follow both; `CLAUDE.md` lists where this plan overrides `AGENTS.md`.
- **Transcription runs on mixed audio.** `audio/pipeline.rs` mixes mic and system audio, and the mixed stream goes to VAD and the STT engine (`emit_mixed_window`). The "Me" / "Others" labels therefore need new work (Phase 3).
- **Default STT is Parakeet.** With no transcript config, `audio/transcription/engine.rs` falls back to Parakeet with `DEFAULT_PARAKEET_MODEL = "parakeet-tdt-0.6b-v3-int8"` (`config.rs`). Parakeet uses ONNX Runtime (`ort` 2.0.0-rc.10) with **only `CPUExecutionProvider`** (`parakeet_engine/model.rs`).
- **Whisper was compiled in upstream** (`whisper-rs` 0.13.2, with GPU features picked by `scripts/auto-detect-gpu.js`). Phase 0b removed it, its GPU features and the detection scripts.
- **A `speaker` column already exists** on `transcripts` (`migrations/20251110000001_add_speaker_field.sql`, intended values `mic` / `system`). The Rust code doesn't populate it. Phase 3 uses it rather than adding a new column.
- **Claude provider:** there's an existing Anthropic provider (`src/anthropic/`, used by `summary/`) that uses an API key. We add a separate CLI-based client and remove the old one with the other summary providers (Phase 0b).
- **Telemetry:** analytics use PostHog (`src/analytics/`). `AnalyticsConfig` already defaults to `enabled: false`; Phase 0 must still confirm no PostHog traffic and remove the code path.
- **Already present:** a tray icon (`tray.rs`), a SQLite database with migrations (`src-tauri/migrations/`), device monitoring (`audio/device_monitor.rs`), and an incremental audio saver (`audio/incremental_saver.rs`, removed or disabled in Phase 0b).
- **Committed binary:** `frontend/vs_buildtools.exe` is tracked in git. Remove it from the tree (no history rewrite).
- **Tests:** frontend tests live in `frontend/tests/**` and use `bun:test`. Rust has unit tests across many modules, plus `src-tauri/tests/fixtures`. CI doesn't run tests, so the local verification gate in `CLAUDE.md` is the only check.
- **Sidecar:** upstream required a first-run `llama-helper` sidecar build. Phase 0b removed it with the summary engine; only the ONNX Runtime staging remains (see `docs/BUILDING.md`).
- **Toolchain on this machine (re-checked in Phase 0, 2026-12-03):** Node 24.22.1, `claude` 2.1.335, rustup with Rust pinned to 1.99.1 (`rust-toolchain.toml`; 1.100.1 is also installed), VS Build Tools 2022 with VC tools, CMake 3.29.2, Bun 1.4.5, and LLVM **19.1.7** (installed in Phase 0 via winget for whisper's and `llama-helper`'s bindgen; no longer needed after Phase 0b removed both, see the decisions log). pnpm resolves to **9.15.9** inside `frontend/` through the `packageManager` field (global pnpm is 10.34.5).
- **ONNX Runtime download is broken upstream:** `build/onnxruntime.rs` fetches from `github.com/microsoft/onnxruntime`, which returns 404. Stage the files by hand (see the decisions log).
- **Analytics opt-in really sends data:** `AnalyticsConfig::default()` is disabled, but the `init_analytics` command builds its own config with `enabled: true` and a hard-coded PostHog key. It runs only when the user opts in (the default is off).

---

## 4. Ground rules for Claude Code

The full rules are in `CLAUDE.md`. In short:

1. One phase per git branch (`copilot/phase-N-name`), created from `main` (or stacked on the previous phase branch if its PR isn't merged yet). Commit only when I say so; then push the branch and open a PR against the fork's `main`, never upstream. Merge only with my explicit OK.
2. Red–green–refactor for every behaviour change. Keep logic in pure, tested functions and glue thin.
3. Run the verification gate before reporting. No new failures or warnings against the baseline.
4. New features go in new modules where possible: `src-tauri/src/copilot/…` (Rust) and `frontend/src/copilot/…` (UI).
5. Verify external APIs before using them: the installed Tauri v2 window API, `claude --help` on the installed version, the Google OAuth flow. Check current docs or the installed version, not memory.
6. Never log transcript text, prompts or Claude replies in release builds.
7. At the end of each phase, report using the template in `CLAUDE.md`.

---

## 5. Phases

### Phase 0 — Fork baseline

- **Toolchain:** install what's missing: Rust (stable, MSVC target), Visual Studio Build Tools with "Desktop development with C++", CMake, Bun, and pnpm 9.15.9. Ask me before running any installer, and list exactly what was installed.
- Run `pnpm install --frozen-lockfile`, complete the first-run sidecar setup, and build CPU-only (no `cuda` feature).
- Make sure Parakeet `parakeet-tdt-0.6b-v3-int8` is downloaded and is the default transcription provider.
- **Disable telemetry:** remove the PostHog client path so no analytics call can be made, and confirm there is no PostHog traffic.
- Remove `frontend/vs_buildtools.exe` from the tree (`git rm`, no history rewrite), and make sure no binaries are added (`.gitignore` covers models, sidecar binaries and build output).
- **Baseline:** run every command in the `CLAUDE.md` verification gate on the untouched code first, and record the results in §7 *Baseline*.

**Acceptance**
- The app runs from `pnpm run tauri:dev`.
- A 2-minute test call in Chrome produces a live transcript.
- **Measured, not assumed:** transcript lag (end of speech → text shown) and CPU % of the app during a Meet call with video. These numbers decide whether GPU work is ever needed.
- No outbound analytics traffic.
- The baseline is recorded.

### Phase 0b — Strip to copilot core

- Remove, following the removal rules in `CLAUDE.md`:
  - summaries and every summary/LLM provider (`summary/`, `anthropic/`, `openai/`, `groq/`, `ollama/`, `openrouter/`, Gemini/custom OpenAI settings)
  - the notes editor
  - licensing / pro features
  - `doodle`
  - onboarding steps unrelated to the Parakeet model download
- **Stop saving audio files.** The mixed recording, the incremental saver and the recording post-processing go. Mic and system audio stay in memory only, for VAD → transcription and (later) labelling. **The VAD → transcription path must be unchanged.**
- Main window skeleton: meeting list and transcript viewer, with **Export to .md** (save dialog).
- New migrations only. Ask me before any migration that drops existing data.
- **Open question for this phase:** remove Whisper (`whisper-rs`, `whisper_engine/`) entirely to cut build time and size? Propose an answer and wait for my approval.

**Acceptance**
- The verification gate is green against the baseline (tests for removed features are removed together with the feature, and listed in the report).
- A test recording produces a transcript; **no audio file** appears in app-data.
- A transcript exports to a readable .md file.
- No network calls to any LLM provider endpoint.

### Phase 1 — Invisible overlay window

- Add a second Tauri window, `overlay`, with these properties:
  - transparent, frameless, always on top, resizable, draggable;
  - content-protected (Windows capture exclusion, i.e. `WDA_EXCLUDEFROMCAPTURE` via Tauri's content-protection option);
  - skips the taskbar and Alt-Tab;
  - **non-activating:** clicks and drags don't take focus from the browser. Verify how the installed Tauri version supports this (window option or `WS_EX_NOACTIVATE`). Only the ask box (Phase 4) may take focus.
- Save and restore the overlay's position, size and opacity across restarts and monitor changes. If the saved monitor is gone, move it onto a visible screen. The clamping logic is a pure, tested function.
- Build a dark glass UI with three tabs (Suggestions / Script / Transcript) and a protection status icon. The icon reads the real state from Rust rather than assuming it.
- Global hotkeys (Tauri global-shortcut plugin), stored in settings and remappable from the main window:
  - **always registered:** show/hide overlay, panic-hide
  - **registered only while the overlay is visible:**
    - next tab / previous tab, or one key per tab
    - start/stop transcript
    - suggest
    - open ask box
    - script: auto-scroll toggle, speed up, speed down, scroll up, scroll down, next heading, previous heading
- When a hotkey can't be registered (taken by another app), show which one failed and why in settings.
- Propose a default hotkey set and default overlay size and font size for my approval.

**Acceptance (manual, I will run these)**
- Overlay is invisible in a Chrome full-screen share in Google Meet, Teams web and Zoom web, on each monitor.
- Overlay is invisible in a Windows screenshot (Win+Shift+S) and in an OBS display capture.
- Not shown in the taskbar or Alt-Tab.
- Panic-hide works while the browser has focus.
- Clicking or dragging the overlay leaves focus in the browser (Meet's mute shortcut still works).
- With the overlay hidden, the non-global hotkeys work normally in other apps.

### Phase 2 — Script tab

- Import .md files (drag-drop or file picker) by copying them into the app-data **library**. Use Tauri path APIs, not hard-coded paths.
- Render the Markdown at large, readable sizes with an adjustable font size.
- Auto-scroll at a configurable speed, with pause/resume. Manual scroll by hotkey.
- Build a heading jump list from Markdown headings; next/previous heading hotkeys.

**Acceptance**
- A 10-page .md script scrolls smoothly at a steady speed and responds to every script hotkey while the browser has focus.

### Phase 3 — "Me" / "Others" transcript labels

The goal is to label each transcript turn by speaker role without changing the VAD → transcription path.

- **Approach:** keep the existing mixed VAD → Parakeet path. For each VAD speech segment, compare the mic and system energy over the same time window, which the ring buffer already aligns.
  - Split the segment at points where the dominant source changes, using a minimum turn length so noise doesn't cause flicker.
  - Label each piece Me (mic) or Others (system).
  - The labelling and splitting logic is a pure function, tested with synthetic signals.
- Store the label in the **existing `transcripts.speaker` column** (`mic` / `system`). If the schema needs more (e.g. a turn index), add a new migration. Don't edit old migrations.
- Show the labels in the Transcript tab, the transcript viewer and the .md export.
- Add a settings note saying headphones give the most accurate labels. With laptop speakers, the mic picks up other people.
- If energy labelling proves unreliable in testing, stop and report back before trying per-source transcription.

**Acceptance**
- In a test call with headphones, at least 9 of 10 turns are labelled correctly.
- Transcription quality and latency are unchanged compared with the Phase 0 measurement, and still no audio file is written.

### Phase 4 — Claude via the CLI (live help)

- Add a new Rust module `copilot/claude_cli`. It starts the user's installed `claude` CLI in non-interactive, streaming JSON mode as one long-lived session per meeting, so each hotkey doesn't pay startup time.
  - **Isolation (fixed decision):** run it from an empty temporary working directory, with:
    - no tools
    - no MCP servers (strict/empty MCP config)
    - no CLAUDE.md, settings, hooks or plugins from the user's profile
    - a custom system prompt
    - session persistence off

    Confirm each flag against `claude --help` on the installed version (2.1.335 at time of writing). If one doesn't exist, stop and report.
  - Pass the selected model. A model switch restarts the session and re-sends the profile, files, current transcript window and the last few Q&A pairs.
  - Never ask for or store an API key.
- **Health check:** before a meeting starts, check that `claude` is on PATH, logged in, and responds to a short ping. Show the result in the overlay. Restart the session automatically if it dies.
- **Prompt builder:** selected profile + this meeting's attached files + the last 2–3 minutes of labelled transcript. On the first message of a session, send the profile and files once; later messages send only the new transcript window and the question.
- **Suggest hotkey:** always asks for my best **next point** to say.
- **Output contract:** one ready-to-say sentence, then 2–4 supporting bullets. Use files first and general knowledge after. Stream the reply into the Suggestions tab. Suggestions are kept for the session only, never saved.
- **Ask box:** hotkey opens the input and focuses it. On Enter, send the question with the same context. On Esc, close it and give focus back to the previous window.
- **Badge:** if a suggestion arrives while the Script or Transcript tab is showing, badge the Suggestions tab and don't switch tabs.
- **Usage limit:** detect the CLI's rate-limit or usage-limit errors and show a clear notice. Script and transcript keep working.
- Add a model picker (Haiku / Sonnet / Opus) in the overlay. It takes effect on the next request.
- **Tests:** use a fake `claude` executable and synthetic stream-JSON fixtures. Automated tests never call the real CLI.

**Acceptance**
- First suggestion appears within a few seconds on Haiku.
- Killing the `claude` process mid-meeting recovers on the next hotkey.
- The usage-limit notice can be triggered with a simulated error.
- After a meeting, nothing new from the copilot exists under `~/.claude/projects`.

### Phase 5 — Profiles and meeting context

- Profiles are named .md files in the library, managed in settings: create, edit, delete, and set a default.
- Each meeting has a selected profile plus context .md files picked from the library.
- Scratch session: a one-click mode that transcribes and suggests, then writes nothing to the database, app-data or `~/.claude` when it ends.

**Acceptance**
- Switching the profile changes the suggestions.
- After a scratch session, nothing new exists in the DB, the app-data folders or `~/.claude/projects`.

### Phase 6 — Google Calendar (read-only)

- Use OAuth 2.0 for desktop apps with a loopback redirect, scope `calendar.readonly`, and one account. Store the refresh token in Windows Credential Manager (e.g. the `keyring` crate), never in SQLite or plain files.
- Show upcoming events (today plus the next 7 days) in the main window. Picking one creates a meeting record with the event's title, time and attendees.
- Recurring events: each occurrence is its own meeting, and nothing carries over.
- I'll create the Google Cloud OAuth client myself. Document the steps and read the client ID from config.

**Acceptance**
- After a one-time sign-in, events appear.
- Revoking access in my Google account shows a clean "reconnect" message.

### Phase 6b — Readable answers (added at the user's request)

- Code questions get their own answer shape (see the decisions log), and replies render as inert Markdown with syntax-coloured code blocks, a language label and a Wrap toggle.
- The default overlay size grows to 520 × 680.

**Acceptance**
- A code question on any model returns one sentence, one coloured code block and up to 3 bullets; other requests keep the sentence + bullets shape.
- Long code lines scroll sideways and wrap after the toggle; the choice survives an app restart.

### Phase 7 — Retention and startup

- 30-day auto-delete of the **whole meeting record** (transcript, title, time, attendees, file links), run at startup and once a day. Library files (scripts, context files, profiles) are never auto-deleted. Manually exported .md files are outside the app's control.
- Start with Windows (Tauri autostart plugin), into the tray, with the overlay hidden. Parakeet loads at startup so the pre-meeting checklist shows it ready.
- Confirm nothing from the removed summary features remains reachable (it should already be gone after Phase 0b).

**Acceptance**
- With the clock set forward 31 days, old meetings are removed and library files remain. Retention date maths is unit-tested; the clock test is the manual confirmation.
- The app launches to the tray after a reboot.

### Phase 8 — Reliability hardening

- Audio device changes (headset plugged in or out, Bluetooth switch): reconnect automatically using the existing device monitor.
- A "Not hearing anything" warning in the overlay after N seconds of silence on both sources while recording.
- A pre-meeting checklist in the overlay covering: protection active, mic OK, system audio OK, `claude` healthy, Parakeet model loaded.
- Pin the tested `claude` CLI version in docs, and warn if the installed version differs.

**Acceptance**
- Unplugging and replugging a headset during a call doesn't stop the transcript for more than a few seconds.

---

## 6. Out of scope

- AI summaries, action items, follow-up emails
- Languages other than English
- Automatic suggestions without a hotkey
- Saving meeting audio
- Cloud speech-to-text, cloud storage or sync
- Multi-user support, sharing, any API-key billing
- Merging upstream Meetily releases
- macOS or Linux

## 7. Baseline (filled in by Phase 0)

| Command | Result on untouched code | Pre-existing failures / warnings |
| --- | --- | --- |
| `cargo fmt --check` | **Fails** (exit 1) | Pre-existing drift: 1,343 hunks in 109 of 210 `.rs` files. Don't reformat untouched code |
| `cargo clippy --all-targets` | **Fails** (exit 101): `lib` (1 error) and `lib test` (4 errors) | 4 pre-existing deny-level errors: `inherent_to_string_shadow_display` (`audio/capture/backend_config.rs:55`, the one `lib` error), `absurd_extreme_comparisons` (`audio/system_audio_commands.rs:125`), `unused_io_amount` ×2 (`whisper_engine/whisper_engine.rs:1470`, `:1670`). Warnings: build script 3, lib 150, lib test 168 (147 shared with lib). Top lints: `useless_borrows_in_formatting` 18, `incompatible_msrv` 15, `field_reassign_with_default` 11, `module_inception` 10 |
| `cargo test` | From Phase 0b, `frontend/src-tauri/.cargo/config.toml` sets `ORT_DYLIB_PATH`, so the plain command matches the ORT_DYLIB_PATH run below. Untouched code: **fails** as-is: lib 294 passed, 7 failed, 2 ignored; later targets don't run | The 7 `audio::vad::tests::*` failures are environmental: Windows 11's `System32\onnxruntime.dll` (1.17) shadows the bundled 1.22. With `ORT_DYLIB_PATH=<src-tauri>\binaries\onnxruntime\onnxruntime.dll` and `--no-fail-fast`: lib **301 passed, 0 failed, 2 ignored**; `main.rs` 0 tests; doc-tests 1 passed. Later phases compare against this ORT_DYLIB_PATH run |
| `bun test` | Pass: 65 pass, 0 fail, 222 `expect()`s, 15 files | None |
| `pnpm run lint` | **Can't run** on untouched code. **From Phase 0b** (after adding `.eslintrc.json` with `next/core-web-vitals`, `eslint` 8.57.1 and `eslint-config-next` 14.2.35): **fails**, exit 1 | Untouched code had no ESLint config and no `eslint` dependency, so `next lint` opened its interactive setup prompt. 0b baseline: 60 errors `react/no-unescaped-entities` and 40 warnings `react-hooks/exhaustive-deps`, in 30 files. Exact per-rule counts: `pnpm exec next lint --format json` |
| `pnpm exec tsc --noEmit` | Pass (exit 0, no output) | None |
| Transcript lag (Meet call) | Parakeet CPU inference: **~360 ms per segment** (5,039 ms / 14 segments; mean segment 3.1 s, max 9.25 s, about 0.11× real time). Queue depth never above 1; 0 failures; 0 dropped mic/system samples. End-to-end (end of speech → text shown): *stopwatch median pending* | 2026-12-03, a 2 min 10 s Chrome test call, debug build (`tauri:dev`, CPU-only). Taken from the worker's `processing_ms` / `completed`. End-to-end also includes VAD's end-of-speech wait |
| App CPU % (Meet call with video) | Whole app (`meetily.exe` + WebView2 children), as % of all 16 threads: **avg 9.1%, peak 31%**. `meetily.exe` alone: avg 6.0%, peak 28%. Idle after stopping: 0–3% | 31 samples at 2 s intervals while recording; the script started about 1 min after recording began. Spikes line up with Parakeet inference bursts. Debug build, so release numbers should be lower. Script: `target/phase0-logs/measure-cpu.ps1` (git-ignored) |

Toolchain for this baseline: Rust 1.99.1 (`rust-toolchain.toml`), LLVM 19.1.7, pnpm 9.15.9, Bun 1.4.5, Node 24.22.1, MSVC 14.44 (VS Build Tools 2022), CMake 3.31 (`C:\Program Files\CMake`, used by the whisper build; `cmake` on PATH is Strawberry Perl's 3.29.2). All commands were run on 2026-12-03 on the untouched upstream code (`2166bc6`) plus only the toolchain pin and the staged ONNX Runtime.

## 8. Open questions to confirm with me when reached

1. Default hotkey set: propose one in Phase 1 for me to approve.
2. Overlay default size and font size: propose them in Phase 1.
3. Remove Whisper entirely? Propose an answer in Phase 0b.
4. GPU acceleration for Parakeet: decide only if the Phase 0 measurements are bad.
