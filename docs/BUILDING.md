# Building Meetily from Source

This guide explains source builds on each supported platform. Start with the build notes below, then use the platform instructions that match your machine.

## Build Notes

Install the committed frontend dependencies before building:

```bash
npm install -g pnpm@9.15.9
cd frontend
pnpm install --frozen-lockfile
```

Frozen installation keeps the lockfile and installed dependency set aligned. When intentionally changing dependencies, update and commit `pnpm-lock.yaml`.

- **Transcription:** this fork transcribes with Parakeet on the CPU through ONNX Runtime. Whisper and its GPU build features (`cuda`, `vulkan`, `metal`, `coreml`, `hipblas`, `openblas`, `openmp`) were removed in Meeting Copilot Phase 0b, so there are no acceleration flags to choose.

## Development Commands and Debugging

### First-run sidecar setup

This fork has no `llama-helper` or FFmpeg sidecar: they were removed with the summary engine and audio-file saving (Meeting Copilot Phase 0b).

On Windows, the bundled ONNX Runtime (for Parakeet) must be staged by hand in `frontend/src-tauri/binaries/onnxruntime/`, because its upstream download URL returns 404. See the decisions log in `MEETING_COPILOT_PLAN.md`.

Run application commands from `frontend/` with dependencies installed:

| Command | Purpose |
| --- | --- |
| `pnpm run dev` | Next.js UI development server at `http://localhost:3118`; native Tauri behavior requires the desktop app |
| `pnpm run tauri:dev` | Full Tauri development app |
| `pnpm run tauri:build` | Desktop production build |

The maintained command definitions are in [package.json](../frontend/package.json).

Development builds already log `app_lib` at Debug level, normally to both the terminal and `logs-dev/` below the app data directory. No environment variable is needed for `pnpm run tauri:dev`.

Release builds normally log `app_lib` at Info level under `logs/`. To enable Debug logging, launch the installed executable with `MEETILY_DEBUG_LOG=1` on macOS/Linux. In Windows PowerShell, set `$env:MEETILY_DEBUG_LOG="1"` before launching the installed executable. This does not restore Trace messages compiled out of release builds.

| Platform | App data directory |
| --- | --- |
| Linux | `${XDG_DATA_HOME:-$HOME/.local/share}/com.meetily.ai` |
| macOS | `~/Library/Application Support/com.meetily.ai` |
| Windows | `%APPDATA%\com.meetily.ai` |

Append `logs-dev/` for development builds or `logs/` for release builds. If the persistent log path is unavailable or unwritable, logging may fall back to a stream, so log files are not guaranteed.

`RUST_LOG` does not control Meetily's configured application logger; build tools or dependencies may handle it separately.

Inspect the terminal's Rust logs and the desktop app's developer tools when diagnosing frontend/native interaction. For audio problems, inspect the pipeline and transcription-worker summaries for dropped samples, speech-segment statistics, queue depth, and failures. Use synthetic audio and redact sensitive data before sharing diagnostics.

The `clean_run.sh` and Windows wrapper scripts are alternative launch paths, but inspect them before use: clean-run scripts can remove frontend dependencies and generated output. After sidecar preparation, prefer the commands above when you do not need a clean rebuild.


<details>
<summary>Linux</summary>

## 🐧 Building on Linux

This guide helps you build Meetily on Linux. Transcription runs on the CPU (Parakeet via ONNX Runtime); this fork is developed and checked on Windows only.

---

### 🚀 Quick Start (Recommended for Beginners)

If you're new to building on Linux, start here. These simple commands work for most users:

#### 1. Install Basic Dependencies

```bash
# Ubuntu/Debian
sudo apt update
sudo apt install build-essential cmake git

# Fedora/RHEL
sudo dnf install gcc-c++ cmake git

# Arch Linux
sudo pacman -S base-devel cmake git
```

#### 2. Build and Run

```bash
cd frontend
pnpm install --frozen-lockfile

# Development mode (with hot reload)
pnpm run tauri:dev

# Production build
pnpm run tauri:build
```

</details>

<details>
<summary>macOS</summary>

## 🍎 Building on macOS

On macOS, transcription also runs on the CPU (Parakeet via ONNX Runtime). This fork is developed and checked on Windows only.

### 1. Install Dependencies

```bash
# Install Homebrew (if not already installed)
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"

# Install required tools
brew install cmake node pnpm
```

### 2. Build and Run

```bash
# Development mode (with hot reload)
pnpm tauri:dev

# Production build
pnpm tauri:build
```


</details>

<details>
<summary>Windows</summary>

## 🪟 Building on Windows

### 1. Install Dependencies

- **Node.js:** Download and install from [nodejs.org](https://nodejs.org/).
- **Rust:** Install from [rust-lang.org](https://www.rust-lang.org/tools/install).
- **pnpm:** Install version 9.15.9 with `npm install -g pnpm@9.15.9`.
- **Visual Studio Build Tools:** Install the "Desktop development with C++" workload from the Visual Studio Installer.

### 2. Build and Run

```powershell
pnpm install --frozen-lockfile
```

```powershell
# Development mode (with hot reload)
pnpm tauri:dev

# Production build
pnpm tauri:build
```

Transcription runs on the CPU (Parakeet via ONNX Runtime); there are no GPU build flags.

### Windows Distribution Builds

The commands above create a local source build. The upstream distribution workflows (`build.yml`, `build-windows.yml`, `build-devtest.yml`) still exist, but this fork has not run them since removing Whisper, its GPU features and the `force-portable-ggml` CMake hook.

</details>
