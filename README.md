<div align="center">

# LARP Vice Patcher

**Build the latest stable [larp](https://github.com/larpcity/larp) with the add-ons you own on Xbox — in one click.**

[![CI](https://github.com/Aarplexan/larp-vice-patcher/actions/workflows/ci.yml/badge.svg)](https://github.com/Aarplexan/larp-vice-patcher/actions/workflows/ci.yml)
[![Release](https://github.com/Aarplexan/larp-vice-patcher/actions/workflows/release.yml/badge.svg)](https://github.com/Aarplexan/larp-vice-patcher/releases/latest)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-0078D4)
![Languages](https://img.shields.io/badge/languages-13-ff3cac)
[![License](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

<img src="docs/screenshots/build.png" alt="LARP Vice Patcher — Build page after a successful build" width="900">

</div>

> [!IMPORTANT]
> **For add-ons you own only.** larp runs offline and cannot check purchases, so the fix trusts what you tick.
> Only enable the **Ultimate Edition Upgrade** and/or the **Vice City Pack** if you bought them on your own Xbox account.
> This repository is private and meant for personal use. It contains no game files and is not affiliated with the
> game's developer or publisher, nor with the larp project.

## Contents

- [What it does](#what-it-does)
- [Features](#features)
- [Screenshots](#screenshots)
- [Requirements](#requirements)
- [Installation](#installation)
- [Quick start](#quick-start)
- [Using the app](#using-the-app)
- [Updating to a new larp release](#updating-to-a-new-larp-release)
- [Command line](#command-line)
- [Configuration file](#configuration-file)
- [Where files go](#where-files-go)
- [How the fix works](#how-the-fix-works)
- [Troubleshooting](#troubleshooting)
- [Building from source](#building-from-source)
- [Publishing a new version](#publishing-a-new-version)
- [Adding a language](#adding-a-language)
- [Project structure](#project-structure)
- [FAQ](#faq)
- [License](#license)

## What it does

larp's official builds answer *"not owned"* for every add-on, so the Ultimate Edition Upgrade and the Vice City Pack you
bought on Xbox are missing on PC. LARP Vice Patcher automates the whole workaround:

1. finds the **latest stable larp release** on GitHub (or the one you pick);
2. downloads its **source code** into a fresh folder;
3. applies the **add-on fix** to `xstore.rs`, with the add-ons you ticked enabled by default;
4. **compiles** `larp.exe` with your Rust toolchain;
5. creates the **FULL** and **UPDATE** ZIPs, **backs up** your current `larp.exe`, **installs** the new one and
   **verifies** it.

## Features

| | |
|---|---|
| 🔨 **One-click build** | Release lookup, download, fix, `cargo build`, ZIPs and install in a single run. |
| 📈 **Real progress** | Reads cargo's own `93/94` counter, shows an overall percentage, elapsed time and a **Cancel** button. |
| 🆕 **Update awareness** | Compares your installed version (and whether it contains the fix) with the latest stable; release notes included. |
| 🔍 **Diagnostics** | Checks Rust, the MSVC toolchain, C++ Build Tools, the Windows SDK (`dxc.exe`), your Larp folder, the game, GitHub and disk space — with install links. |
| 🩹 **Helpful errors** | Recognises common failures (missing tools, game running, disk full, network, leftover files…) and tells you what to do. |
| 💾 **Backups** | Every install keeps the previous `larp.exe`; restore any of them in one click. |
| ⚡ **Shared build cache** | Later releases only rebuild what changed. |
| 📜 **Logs** | Filterable, searchable log; every build is also saved to `builds\logs\`. |
| 🌐 **13 languages** | English, Français, Español, Deutsch, Português (BR), Italiano, Polski, Türkçe, Русский, Українська, 简体中文, 日本語, 한국어 — with local date and number formats. |
| 🖥️ **Headless mode** | `--no-gui` for scheduled tasks and scripts. |

## Screenshots

| Building | Backups |
|---|---|
| <img src="docs/screenshots/building.png" alt="Build in progress" width="440"> | <img src="docs/screenshots/backups.png" alt="Backups page" width="440"> |
| **Settings** | **13 languages** (Russian, Chinese, Japanese, Korean) |
| <img src="docs/screenshots/settings.png" alt="Settings page" width="440"> | <img src="docs/screenshots/languages.png" alt="The app in four languages" width="440"> |

## Requirements

- **Windows 10 or 11, 64-bit.**
- **An existing Larp folder** (the one with `bin\larp.exe`), e.g. extracted from an official larp FULL ZIP.
- **Rust** — install with [rustup](https://rustup.rs) (default options).
- **Visual Studio 2022 Build Tools** — [download](https://visualstudio.microsoft.com/visual-cpp-build-tools/) and
  select the **Desktop development with C++** workload. It includes MSVC and the **Windows SDK**, which provides `dxc.exe`
  (larp compiles shaders with it).
- About **10 GB** of free disk space for the build cache.

The **Diagnostics** page checks all of this for you.

## Installation

1. Open the **[Releases](https://github.com/Aarplexan/larp-vice-patcher/releases/latest)** page.
2. Download `LarpVicePatcher-<version>-windows-x64.zip` (or the standalone `larp-vice-patcher-<version>.exe`).
3. Extract it anywhere you like, e.g. `C:\Tools\LarpVicePatcher\`, and run `larp-vice-patcher.exe`.

> [!NOTE]
> The executable is not code-signed, so Windows SmartScreen may show *"Windows protected your PC"* the first time.
> Click **More info → Run anyway**. Each release lists SHA-256 checksums if you want to verify the download:
> `Get-FileHash .\larp-vice-patcher-2.1.0.exe -Algorithm SHA256`.

## Quick start

1. **Pick your Larp folder.** On first launch, the *First step* card lists the Larp folders found on your PC
   (drive roots, game folders, Desktop, Downloads, Documents). Click **Use**, or **Browse** to choose another one.
2. **Tick the add-ons you own** — *Ultimate Edition* and/or *Vice City Pack*.
3. Click **RUN THE PATCH**. The first build takes several minutes; later ones are much faster thanks to the shared cache.
4. When the card turns green (*"larp vX is ready"*), start the game as usual with `series-x.cmd` or `series-s.cmd`.

To check it worked, open `logs\play.log` in your Larp folder after a launch: it should contain
`store: add-ons the user owns (LARP_OWNED)` with your add-on IDs, then `store: durable licence asked … owned=true`.

## Using the app

### Build

- **Versions** — your installed version and whether it contains the fix, next to the latest stable release.
  A badge tells you when an update is available. **⟳** checks again, **Release notes** shows the changelog,
  **View on GitHub** opens the release page.
- **Add-ons** — tick what you own. **Version to build** defaults to the latest stable; you can pin any release
  (including pre-releases) from the list.
- **Progress** — the six steps, the current one with a spinner, an overall percentage and the elapsed time.
  The big button turns into **CANCEL** while running; cancelling stops the download, the extraction or cargo cleanly.
- **Result** — on success: the SHA-256 of the new `larp.exe`, plus buttons to open the ZIPs and the Larp folder.
  On failure: the error and, when recognised, **How to fix it**.
- **Ctrl + Enter** starts a build from this page.

### Diagnostics

Eight checks, each with a green ✔, a yellow ⚠ or a red ✖ and, when something is missing, an **Install** or **Open** button.
The sidebar shows a red counter if a check fails.

### Backups

Before every install, the current `bin\larp.exe` is copied to `bin\larp.exe.bak-before-<version>`.
This page lists the current file and every backup; **Restore** puts one back (after a confirmation, and after backing
up the current file again). The ZIPs you created are listed below with an **Open** button.

### Log

Filter by **All / Warnings / Errors / Steps**, search, **Copy** to the clipboard or **Save** to a file.
Every build is also written to `builds\logs\build-<version>-<date>.log`.

### Settings

| Setting | Default | Description |
|---|---|---|
| Language | Automatic | Follows Windows; pick any of the 13 languages. Also available in the header. |
| GitHub repository | `larpcity/larp` | Where releases are looked up. |
| Rust toolchain | `stable` | Passed to cargo as `RUSTUP_TOOLCHAIN`. Empty = the toolchain pinned by the larp source. |
| Working folder | `builds\` next to the app | Downloads, sources, build cache, ZIPs and logs. |
| Larp folder | *(none)* | Your installed Larp folder. |
| Install into the Larp folder | on | Replace `bin\larp.exe` (after a backup). |
| Create the FULL and UPDATE ZIPs | on | FULL = your Larp folder without saves, cache, logs, `game-dir.txt` or backups; UPDATE = `bin\larp.exe` + `BUILD.txt`. |
| Shared build cache | on | One `target\` folder for every release. |
| Download again | off | Re-download and re-extract even if the release is already there. |
| Check for a new version at startup | on | Looks up the releases when the app starts. |
| Flash the window when done | on | Taskbar notification when a build ends while the window is in the background. |

Settings are saved automatically.

## Updating to a new larp release

Just open the app: the **Update available** badge appears when a newer stable release is out. Click **RUN THE PATCH**.
The new release is downloaded into its own folder, patched, built (only what changed is recompiled), and installed;
your previous `larp.exe` is kept in **Backups**.

## Command line

| Option | Effect |
|---|---|
| `--no-gui` | Run a full build with the saved settings, without a window. Exit code `0` = success, `1` = failure, `2` = cancelled. |
| `--lang <code>` | Force the language: `en`, `fr`, `es`, `de`, `pt`, `it`, `pl`, `tr`, `ru`, `uk`, `zh`, `ja`, `ko`. |
| `--page <name>` | Open a page directly: `build`, `diag`, `backups`, `log`, `settings`, `about`. |

Example — rebuild every Saturday at 10:00 with Task Scheduler:

```powershell
schtasks /Create /TN "LARP Vice Patcher" /SC WEEKLY /D SAT /ST 10:00 `
  /TR "\"C:\Tools\LarpVicePatcher\larp-vice-patcher.exe\" --no-gui"
```

The environment variable `LVP_GITHUB_API` replaces `https://api.github.com` (for a mirror with a compatible API).

## Configuration file

Settings live in `vice-patcher.json`, next to `larp-vice-patcher.exe`:

```json
{
  "repo": "larpcity/larp",
  "work_dir": "C:\\Tools\\LarpVicePatcher\\builds",
  "larp_dir": "C:\\Games\\Larp",
  "ultimate": true,
  "vice_city": true,
  "install": true,
  "zips": true,
  "fresh": false,
  "shared_cache": true,
  "toolchain": "stable",
  "notify": true,
  "check_on_start": true,
  "lang": null,
  "pinned": null
}
```

`lang`: `null` (follow Windows) or a language code. `pinned`: `null` (latest stable) or a release tag such as `"v1.3.0"`.
Missing keys take their default value, so older files keep working.

## Where files go

```text
<working folder>\
├─ downloads\     larp-v1.3.0-source.zip — source archives from GitHub
├─ larp-v1.3.0\   extracted and patched source of each release
├─ target\        shared build cache (several GB; safe to delete, the next build is just slower)
├─ release\       larp-v1.3.0-windows-FULL.zip and -UPDATE.zip
└─ logs\          one log per build

<Larp folder>\
├─ bin\larp.exe                        the installed build
├─ bin\larp.exe.bak-before-v1.3.0      backups made before each install
└─ BUILD.txt                           version, enabled add-ons and SHA-256 of larp.exe
```

## How the fix works

larp emulates the Xbox store offline in `crates/larp-hle/src/modules/xstore.rs`. When the game asks whether a
**durable** (an add-on) is licensed, upstream larp always answers *not owned*.

The fix (the same approach as the CNF larp source) changes that answer:

- `owned_ids()` reads the add-ons you own from the `LARP_OWNED` environment variable (store IDs separated by commas);
- if `LARP_OWNED` is not set, it uses `DEFAULT_OWNED`, written at build time from the add-ons you ticked;
- `license_for_durables_async` answers *valid* only for those IDs — never by pattern, never for every ID asked;
- each ID the game asks about is logged once with the answer, so you can read them in `logs\play.log`.

| Add-on | Microsoft Store ID |
|---|---|
| Ultimate Edition Upgrade | `9PN4LLBR8RCH` |
| Vice City Pack | `9PLVSSH8849X` |

The patch locates the code by meaning rather than by line numbers, keeps Windows line endings, recognises a file that is
already patched (it then only updates the add-on list) and refuses to touch code it does not recognise — in that case
nothing is built and the app says the fix needs updating for that larp release.

After installing, the app reads `bin\larp.exe` back, compares its SHA-256 with the build and checks that it contains the fix.

To start without the add-ons without rebuilding, set `LARP_OWNED` to an empty value in larp's `bin\launch.ps1`,
after the line that clears the `LARP_*` variables.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `linker 'link.exe' not found` | Install **Visual Studio 2022 Build Tools** with **Desktop development with C++**. |
| `dxc … did not start` | Install the **Windows 10/11 SDK** from the Visual Studio Installer (it is part of the C++ workload). |
| `toolchain '…' is not installed` | Run `rustup toolchain install stable`, or clear *Rust toolchain* in Settings. |
| Install fails with *access denied* / *os error 32* | The game is running: close it and run again. |
| `file for module … found at both …` | Files from another version are left over: tick **Download again** and run again. |
| *GitHub unreachable* / HTTP 403 | Check your connection. GitHub allows 60 anonymous requests per hour; wait a bit. |
| *larp's code changed at this spot* | That larp release changed `xstore.rs`; the fix needs an update in `src/fix.rs`. |
| The add-ons still don't show in game | Check `logs\play.log` for `owned=true`. Make sure you start the game from the patched Larp folder. |

Still stuck? Copy the **Log** and the **Diagnostics** page into an issue.

## Building from source

```powershell
git clone https://github.com/Aarplexan/larp-vice-patcher.git
cd larp-vice-patcher
cargo build --release          # target\release\larp-vice-patcher.exe
cargo test                     # 22 tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Requirements are the same as for using the app (Rust + Visual Studio Build Tools). The minimum Rust version is 1.96
(set by egui and the other dependencies); `rustup update` gets you there.

## Publishing a new version

Releases are built by GitHub Actions (`.github/workflows/release.yml`) on a Windows runner:

1. Update `version` in `Cargo.toml` and run `cargo build` once so `Cargo.lock` follows.
2. Move the *Unreleased* notes in `CHANGELOG.md` under a new `## [x.y.z] - YYYY-MM-DD` heading.
3. Commit, then tag and push:
   ```powershell
   git commit -am "Release v2.2.0"
   git tag v2.2.0
   git push origin main --tags
   ```
4. The workflow checks that the tag matches `Cargo.toml`, runs the tests, builds the release and publishes
   `LarpVicePatcher-<version>-windows-x64.zip`, the standalone `.exe` and `SHA256SUMS.txt` on the Releases page,
   with the notes taken from `CHANGELOG.md`. Tags with a suffix (e.g. `v2.2.0-rc1`) are published as pre-releases.

To rebuild an existing tag, run the **Release** workflow manually from the Actions tab and enter the tag.

Every push to `main` also runs **CI** (format, Clippy, tests, build) and keeps the built `.exe` as an artifact for 14 days.

> [!TIP]
> In a private repository, Windows runners use GitHub Actions minutes at twice the normal rate.
> A release run takes a few minutes thanks to the Rust cache.

## Adding a language

1. Copy `src/i18n/en.rs` to `src/i18n/<code>.rs` and translate every string. Keep the `{0}`, `{1}` placeholders —
   a test checks that each translation has the same ones as French.
2. In `src/i18n/mod.rs`: add `mod <code>;`, a variant to `Lang`, and its entries in `ALL`, `native`, `code`,
   `from_code` and `t`.
3. Set `date_fmt`, `datetime_fmt`, `decimal`, `unit_mb` and `unit_gb` for the language.
4. If the script needs a font Windows does not use by default, add it in `cjk_fonts()` in `src/theme.rs`.
5. Run `cargo test`.

## Project structure

| Path | Role |
|---|---|
| `src/main.rs` | Entry point and command line |
| `src/app.rs` | Interface: pages, sidebar, notifications, dialogs |
| `src/theme.rs` | Vice City look: colours, fonts (including CJK), background, buttons, icon |
| `src/i18n/` | The 13 languages, one file each |
| `src/work.rs` | The build pipeline: release, download, extract, fix, cargo, ZIPs, install, verification |
| `src/fix.rs` | The `xstore.rs` add-on fix |
| `src/github.rs` | Releases, rate limit, downloads |
| `src/larp.rs` | Installed Larp folder: version, fix detection, backups, restore, auto-detection |
| `src/checks.rs` | Diagnostics |
| `src/hints.rs` | Error recognition and fixes |
| `src/config.rs` | Settings |
| `build.rs`, `assets/icon.ico` | Windows icon and file properties |
| `tests/fixtures/` | The real `xstore.rs` from larp, used by the tests |
| `.github/workflows/` | CI and release automation |

## FAQ

**Does it include game files?** No. You need your own game and your own Larp folder.

**Does it change my saves?** No. Only `bin\larp.exe` and `BUILD.txt` are replaced, after a backup.
The FULL ZIP never includes `data\`, `cache\`, `logs\` or `game-dir.txt`.

**Can I go back to the official build?** Yes: **Backups → Restore**, or extract an official UPDATE ZIP over your Larp folder.

**Why does it need Rust and Visual Studio?** larp is distributed as source code for this purpose; the fix has to be
compiled into `larp.exe`.

**AMD or Linux builds?** The default source is larp's Windows/NVIDIA `main` line. You can point *GitHub repository*
to another fork, as long as it keeps the same `xstore.rs` structure.

## License

[GPL-3.0-or-later](LICENSE), like larp. The fix inserts code derived from larp (CNF), which is GPL-3.0-or-later.

This project is not affiliated with Microsoft, Xbox, the game's developer or publisher, or the larp project.
Only enable add-ons that you have purchased.
