# Windows port — status & handoff

Working branch: **`adding-windows-support`** (off `main`). Resume here.

## TL;DR

noscrobble is being ported from a Linux-only COSMIC applet to also run on
Windows, keeping one universal codebase (`cfg` confined to wiring). Four of five
v1 features are built and committed. The dev machine is **Windows-only**, so the
Windows build is verified here; the **Linux applet build was re-verified on a
Pop!_OS x86_64 box (queenbee)** after the refactor — `cargo build` and
`cargo clippy --all-features` both green. A GitHub Actions Linux CI job to make
that check automatic is still to be written (see recommended next steps).

## Environment (already set up on this machine)

- rustup + `stable-x86_64-pc-windows-msvc` (rustc 1.97) — installed via winget.
- MSVC C++ Build Tools 2022 + Windows SDK — installed via winget.
- `cargo` is at `~/.cargo/bin`; prepend it to PATH in each shell:
  `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`.
- Build: `cargo build` (from repo root). Runs on windows-msvc.
- The libcosmic dep tree is large but cached; incremental app builds are ~10s.

## Architecture (see docs/CONCEPT.md)

- One crate. Platform-neutral core: `qr.rs`, `track.rs` (Track/Snapshot),
  `nostr.rs` (publish/session), and `AppCore` in `app.rs` (state + update logic
  + shared content views `view_ready`/`view_signed_out`/`content`).
- Seams (cfg confined to these):
  - `source.rs` — now-playing: `mpris.rs` (Linux) / `smtc.rs` (Windows).
  - `config.rs` `ConfigStore` — cosmic-config (Linux) / `%APPDATA%` JSON (Windows).
  - `app.rs` shell: Linux applet (`mod linux`) / Windows tray+window (`mod windows`).
  - `main.rs` entry: `applet::run` (Linux) / `app::run` (Windows).

## v1 feature status

| Feature | Status | Verified |
|---|---|---|
| Q-view-reducibility spike | ✅ done | libcosmic widgets + `app::run` compile AND run on windows-msvc (docs/SPIKE-view-reducibility.md) |
| Universal core + Windows shell | ✅ committed | Windows build+run; Linux applet re-verified on queenbee (`cargo build` + `cargo clippy` green) |
| SMTC now-playing source | ✅ committed | Real detection confirmed (synthetic producer + user's real "derpy.exe" track) |
| ConfigStore (settings persist) | ✅ committed | Round-trip test + real app (no more cosmic-config errors) |
| Tray shell | ✅ committed, ⚠️ interactive retest pending | Builds+runs+tray created. See below. |
| Autostart toggle | ✅ committed | Run-key round-trip verified; `--autostart` boots tray-only (0 windows) vs normal (1 window). Toggle click-path needs the user. |
| Sign-in E2E on Windows | ✅ verified | Live NIP-46 QR login with a real phone signer: approve → NIP-38 status published → confirmed by fetching `30315:<pubkey>:music` back off the relays. Session persists and restore-on-relaunch resumes signed-in (no re-scan) and re-publishes. |

## Tray shell — where it's at (commit e132625)

Model: tray icon (green/grey disc, state-reflecting) + right-click menu
(Show, Quit). Window is an **on-demand popup**: X destroys the surface on this
platform (confirmed via libcosmic source — `on_close_requested` fires on
`SurfaceClosed`, i.e. post-close, not a veto), so the shell opens a fresh window
via `window::open` and renders it through `view_window`, tracking close via a
`window::Event::Closed` subscription.

**User-tested the FIRST version** and found: left-click toggle ✅, right-click
menu ✅, close→stays-alive ✅, Quit ✅, but **menu "Show" did not reopen the
window after X-close** (set_mode can't revive a destroyed surface). The commit
above **reworks to the popup model to fix that** but the fix is **NOT yet
click-tested**. NEXT: relaunch and confirm Show / left-click reopen the popup
after an X-close.

Also fixed this session: a stray **console window** appeared alongside the app —
fixed with `#![cfg_attr(windows, windows_subsystem = "windows")]` in main.rs.

The tray icon is the original app artwork (`resources/icon.svg`) rasterised at
32×32 via resvg — full opacity when publishing, dimmed when idle.

Deferred tray items: Q-popup-anchor (position near tray + dismiss on focus-loss).

## Autostart — where it's at

Start-at-login is a `Start at login` toggle in the popup (shown only where
supported, via `autostart::current() -> Option<bool>`). Enabling registers
`"<exe>" --autostart` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
(no installer, no admin); disabling removes the value. The registry seam is
`src/autostart.rs` (Windows = `winreg`; other platforms = stub returning `None`).

An auto-started instance carries `--autostart` and starts **tray-only**: the boot
window is closed the instant its `Opened` event fires (closing it in `init`
races the runtime's window creation and is dropped). Session persistence already
handles "resume without re-signing-in".

Verified: winreg round-trip (set→present→unset, idempotent, path quoting); real
`--autostart` launch shows **0** windows while alive, vs **1** for a normal
launch. The toggle's own click-path is untested (needs the user, like the tray).

## How to run/verify on Windows

```
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build
# logging still reaches redirected files despite windows_subsystem:
$env:RUST_LOG = "noscrobble=debug"
Start-Process target\debug\noscrobble.exe -RedirectStandardOutput out.txt -RedirectStandardError err.txt
# SMTC readings log as: noscrobble::smtc: smtc state changed snapshot=...
```

Kill instances between tests (avoid multi-instance confusion):
`Get-Process noscrobble | Stop-Process -Force`.

## Key gotchas / decisions

- **a11y is broken on windows-msvc** at this libcosmic pin (stale `wash2/accesskit`
  fork, E0782). Do NOT add the `a11y` feature to the Windows libcosmic deps.
- **libcosmic has no Windows/macOS CI** — re-run the spike when bumping the pin.
- **SMTC threading**: WinRT calls block + need COM; `smtc.rs` polls on a dedicated
  MTA thread bridged to the subscription over a tokio channel.
- **Config on Windows**: cosmic-config does NOT work there; `ConfigStore` uses
  `%APPDATA%\noscrobble\config.json`. Session file: `%APPDATA%\noscrobble\session.json`
  (0600 compiled out off-Unix).
- **Message enum** has cfg-gated variants (TogglePopup/PopupClosed = Linux-only;
  Tray*/Window* = non-Linux). Unused-on-Linux warning for the former is expected.
- Throwaway probes in scratchpad: `cosmic-win-probe` (widget+runner spikes),
  `smtc-producer` (SMTC verification). Not in the repo.

## Recommended next steps (in order)

1. **Click-test the tray popup** (Show/left-click reopen after X-close) and the
   **Start-at-login toggle** (click on → confirm the Run-key value appears →
   log out/in → confirm it starts tray-only). Both need a human at the keyboard.
2. **Linux CI** — GitHub Actions job to make the Linux applet compile check
   automatic. The build itself is now proven green on queenbee (Pop!_OS x86_64,
   Rust 1.97); this step just codifies it. Working apt deps (no `libssl-dev` —
   rustls path; no GTK — tray-icon is `cfg(not(linux))`):
   `build-essential pkg-config libwayland-dev libxkbcommon-dev libdrm-dev libgbm-dev libudev-dev`.
   Then `cargo build` + `cargo clippy --all-features`.
3. Tray polish: Q-popup-anchor.
