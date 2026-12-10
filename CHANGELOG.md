# Changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed
- CI: two Clippy lints added in Rust 1.100 (`large_enum_variant`, `needless_range_loop`).

## [2.1.0] - 2026-12-10

### Added
- 8 new languages: Italian, Polish, Turkish, Russian, Ukrainian, Simplified Chinese, Japanese and Korean (13 in total).
  Chinese, Japanese and Korean use the Windows system fonts (Microsoft YaHei, Yu Gothic, Malgun Gothic).
- First-run step on the Build page: finds Larp folders on the PC (drive roots, game folders, Desktop, Downloads,
  Documents) and lets you pick one in one click.
- GitHub repository setup: CI (format, Clippy, tests, build) and automatic releases from version tags.
- Windows file properties (product name, description, licence) next to the icon.

### Changed
- Neutral defaults: no Larp folder and no add-on are preselected; each user picks their own.
- Long sidebar labels shrink to fit next to their counters.

### Fixed
- A relative working folder broke the build (cargo resolved it from the source folder). Paths are now made absolute.

## [2.0.0] - 2026-12-10

### Added
- New interface with a sidebar: Build, Diagnostics, Backups, Log, Settings and About pages.
- 5 languages (French, English, Spanish, German, Brazilian Portuguese) with local date and number formats.
- Installed vs latest stable version, update badge, release notes, choice of any release.
- Real cargo progress, overall percentage, elapsed time and a Cancel button.
- Shared build cache across releases.
- Hints for common failures (missing C++ Build Tools, Windows SDK, Rust toolchain, game running, disk full, network).
- Diagnostics page, backups with one-click restore, verification of the installed larp.exe.
- Filterable log, saved for every build in `builds\logs\`.
- `--no-gui`, `--lang` and `--page` command-line options; application icon.

## [1.0.0] - 2026-12-09

### Added
- First version: download the latest stable larp, apply the add-on fix, build, create the FULL and UPDATE ZIPs and
  install into the Larp folder.
