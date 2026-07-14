# Open Questions — noscrobble on Windows

Red cards from the brainstorm that were **not** resolved. Nothing here was
silently assumed. Each has a current lean where one exists; the lean is a
starting point for the build phase, not a decision.

## Q-view-reducibility — does the Linux popup view compile under plain `iced` on Windows?

The Windows shell reuses the Linux popup view. That is only "one view code" if
`libcosmic` reduces cleanly on Windows (its `applet` / `dbus-config` / `wayland`
features are Linux-only).

- **Impact:** governs the true size of the effort — shared view vs reimplemented view.
- **RESOLVED (spike):** the content views (`view_ready`, `view_signed_out`)
  compile **verbatim** on `x86_64-pc-windows-msvc` — Windows runs
  libcosmic-on-winit, not plain `iced`. Only the two applet shell wrappers
  (`view`, `view_window`) are Wayland-only and get reimplemented as the Windows
  tray + popup. Net: shared core + one shared content view + two thin shells.
  Full result, feature set, and the `a11y`-on-Windows caveat in
  `docs/SPIKE-view-reducibility.md`.
- Affects: `features/tray-shell.feature`, `features/signin-window.feature`.

## Q-length-threshold — what counts as a "trustworthy" SMTC timeline length?

SMTC's `TimelineProperties.EndTime` is often zero or nonsense for browser
sources. We need a rule for when to treat the reported length as real.

- **Lean:** treat a non-zero end time greater than a small floor (e.g. a few
  seconds) as trustworthy; otherwise unknown. Confirm against real values.
- Affects: `features/smtc-source.feature` (`@question`).

## Q-metadata-trickle — accept a transient partial reading, or debounce?

SMTC can deliver a title before its artist within one reading window.

- **Lean:** accept the transient partial reading; it self-corrects on the next
  reading, matching the existing polling model. Only debounce if it flaps
  visibly in practice.
- Affects: `features/smtc-source.feature` (`@question`).

## Q-winrt-threading — WinRT apartment/runtime integration with tokio

SMTC's async WinRT calls need an apartment/runtime. Purely implementation-level;
no user-facing behaviour depends on the answer.

- **Lean:** none needed for spec; resolve in code.

## Q-session-secret — Windows secret-at-rest hardening

The session file holds the *local client* NIP-46 secret (not the user's identity
key, which stays on the phone).

- **v1 decision:** rely on the per-user `%APPDATA%` location; compile out the
  Unix `0600` call.
- **Deferred option:** DPAPI-encrypt the secret at rest.
- Affects: `features/config-session-persistence.feature` (`@question`).

## Q-config-watch — does the Windows file store need live external-edit reactivity?

Linux cosmic-config reacts to external edits (a `watch`). On Windows, if the app
is the only writer, a `watch` is unnecessary.

- **Lean:** no `watch` on Windows for v1 — in-app changes only. Add later if a
  need appears.
- Affects: `features/config-session-persistence.feature`.

## Q-popup-anchor — tray popup positioning and dismissal

To feel like the Linux panel popup, the Windows popup should anchor near the
notification area and dismiss on focus loss, rather than float like a window.

- **Lean:** anchor near the tray; dismiss on focus-loss. Confirm feel in practice.
- Affects: `features/tray-shell.feature` (`@question`).

## Q-player-name-table — initial contents of the AUMID → friendly-name map

The friendly player label needs a starting table (e.g. Spotify desktop, packaged
Spotify, Chrome, Edge, Firefox).

- **Lean:** seed from real AUMIDs observed on the target machine; unknowns fall
  back to the raw AUMID.
- Affects: `features/smtc-source.feature`.
