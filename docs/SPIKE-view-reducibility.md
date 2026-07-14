# Spike result — Q-view-reducibility

**Question:** Can the Linux popup view be shared on Windows, or does Windows need
parallel view functions? (Governs whether the effort is "shared core + two thin
views" or "shared core + reimplemented view.")

**Status:** RESOLVED — empirically, by compiling against the exact pinned
`libcosmic` on `x86_64-pc-windows-msvc`.

## Answer

**Shared core + one shared content view + two thin platform shells.**

- The **content views** (`view_ready`, `view_signed_out` and their helpers in
  `src/app.rs`) use only `cosmic::widget::*` and return `cosmic::Element`. They
  compile **verbatim** on Windows. No parallel view functions.
- The **shell wrappers** (`view` → `core.applet.icon_button`; `view_window` →
  `core.applet.popup_container`) depend on the `applet` feature, which is
  Wayland-only (`src/core.rs:101`: `#[cfg(feature = "applet")] pub applet: …`).
  That field does not exist on Windows. These two functions (~15 lines total)
  are reimplemented as the Windows shell: a tray icon plus a libcosmic
  `winit` popup window that renders the shared content views.

## Correction to the original framing

The open-question asked whether the view compiles under **plain `iced`**. That's
the wrong frame. The views are written in `cosmic::widget` and return
`cosmic::Element` (libcosmic's `Theme`/`Renderer`), which a plain-`iced` runtime
cannot consume. The Windows shell therefore runs **libcosmic-on-winit**, not
plain iced — and that is what makes the content views shareable. Route "plain
iced + rewrite the views in `iced::widget`" is available but unnecessary and is
dropped.

## How it was proven

A throwaway probe crate (`scratchpad/cosmic-win-probe`) pinned to the exact
libcosmic rev this app uses (`c44dbe7`), with a Windows feature set, containing
two functions that replicate every widget the two content views use
(`title4/body/caption`, `text_input`, `button::{standard,suggested,destructive}`,
`toggler`, `dropdown`, `list_column`, `settings::item`, `divider`, `icon`,
`Column`, `Row`) and returning `cosmic::Element`.

Result: `cargo build` succeeds on `x86_64-pc-windows-msvc` (rustc 1.97, MSVC
toolchain). `libcosmic`, `iced`, `iced_widget`, and the full Windows render stack
(`winit-win32`, `wgpu`/`wgpu-hal`/`wgpu-core`, `naga`, `glow`, `softbuffer`,
`tiny-skia`, `cosmic-text`, `swash`, `rustybuzz`) all compile. libcosmic's Linux
system deps (`cosmic-config`/dbus, `zbus`, `freedesktop-icons`,
`cosmic-settings-daemon`) are `cfg(target_os = "linux")`-gated and correctly drop
out on Windows.

## Findings that constrain the build

1. **Windows libcosmic feature set:** `default-features = false`, features
   `["winit", "wgpu", "multi-window"]` (plus `tokio` etc. as needed). Do **not**
   enable `applet`, `wayland`, `dbus-config`, `x11`, or `iced-wayland` on Windows.

2. **`a11y` is currently broken on Windows at this libcosmic pin.** Enabling it
   pulls the pinned `wash2/accesskit` fork, whose `accesskit_winit` Windows
   `platform_impl` fails to compile under rustc 1.97 (`E0782`, a bare
   `&Window` trait-object that edition-2024 rejects). noscrobble's app does not
   use `a11y`, so this does not block v1 — but the Windows build gets **no
   accessibility tree** until that fork is updated. Track separately if a11y is
   wanted later.

3. **libcosmic has no Windows/macOS CI** (CI is `ubuntu-latest` only), so
   off-Linux breakage can reappear on a libcosmic bump. Pin libcosmic and
   re-run this probe when bumping it.

## Shell runtime also proven (part 2)

The widget probe proves `cosmic::widget` *compiles*; a second probe binary
(`winapp.rs`) proves the non-applet **winit runner works at runtime** on Windows.
It is a real `cosmic::Application` run via `cosmic::app::run(Settings, ())` that
renders the two shared views in a normal window. It **compiles, links, and runs**
on `x86_64-pc-windows-msvc`: launched, it created the winit event loop + window +
wgpu device and rendered for 7s with no stderr and no crash. So the Windows shell
(a libcosmic winit window hosting the shared views) is viable end-to-end; only
the tray integration is a separate, non-libcosmic concern.

## Reproduce

```
scratchpad/cosmic-win-probe/   # pinned rev; features winit,wgpu,multi-window,tokio
cargo build --bin probe        # widget toolkit compiles  → probe.exe, exit 0
cargo build --bin winapp       # cosmic::app::run runtime  → winapp.exe, exit 0
```
