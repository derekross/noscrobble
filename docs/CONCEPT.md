# noscrobble on Windows — Concept Brief

Confirmed output of the brainstorm phase. Scope for a first Windows version of
noscrobble. No production code was written during brainstorm; this and the
`features/*.feature` files are the handoff to the build phase.

## Problem

noscrobble publishes your now-playing music to Nostr as a NIP-38 status, but it
only exists as a COSMIC/Linux **panel applet**. Windows users who listen to
music (browser, Spotify, etc.) and use Nostr have no way to run it.

## Primary persona

A Windows desktop Nostr user who listens to music in Chrome/Spotify/etc. and
wants their Nostr profile to show what they are playing — with their identity
key staying on their phone.

## One-sentence pitch

*Your now-playing on Nostr — on Windows, from the system tray, keys never on the
machine.*

## Governing principle

Keep the codebase **universal**. `cfg` gates are confined to *wiring* (which
now-playing source, which shell, which config/secret store) — never sprinkled
through app logic. The platform-neutral core (`qr.rs`, the `Track`/`Snapshot`
types, and the publish/expiration/clear logic in `nostr.rs`) stays shared and
unchanged.

## Architecture summary

- **One crate.** Platform-neutral core shared across Linux and Windows.
- **A `Source` abstraction** emitting the existing now-playing snapshot. Two
  implementations behind it: MPRIS (Linux, unchanged) and SMTC (Windows, new).
- **A shell abstraction.** Linux = libcosmic panel applet (unchanged). Windows =
  a tray icon plus an `iced` **popup that holds every control**, mirroring the
  Linux popup, reusing its view.
- **A `ConfigStore` seam.** Linux keeps cosmic-config (no regression, keeps live
  reload). Windows gets a per-user file store in `%APPDATA%`.
- **Session secret.** Stored per-user in `%APPDATA%`; the Unix `0600` permission
  call is compiled out on Windows. Stronger at-rest hardening (DPAPI) is
  deferred.

## Key behaviour carried over for free

SMTC often cannot report a track's length. The existing publish logic already
handles a missing length: `track.length.unwrap_or(FALLBACK_EXPIRY)` (10 minutes).
So the SMTC source only needs to populate `length` when the timeline is
trustworthy and leave it unknown otherwise — **no Windows-specific expiry logic**.

## Scope

### In v1 (build first)

1. **SMTC now-playing source** behind the `Source` trait — current session(s),
   title/artist/album, play/pause, best-effort length, friendly player label,
   emit-on-change. (`features/smtc-source.feature`)
2. **Universal config + session persistence** on Windows via the `ConfigStore`
   seam and a per-user session file. (`features/config-session-persistence.feature`)
3. **Tray shell** — state-reflecting icon, minimal right-click menu, and a rich
   popup holding all controls. (`features/tray-shell.feature`)
4. **Sign-in in the popup** — `nostrconnect://` QR and `bunker://` paste, reusing
   the existing remote-signer flow. (`features/signin-window.feature`)
5. **Start at login** — an in-app opt-in toggle. (`features/autostart.feature`)

### Deferred (later)

- MSI/installer, code-signing, auto-update (v1 = a runnable `.exe` + the in-app
  start-at-login toggle).
- DPAPI encryption of the session secret at rest.
- Normalising the player-filter vocabulary across platforms (v1 accepts that
  filter values differ: MPRIS bus-name vs SMTC friendly-mapped app id).
- macOS (`MediaRemote`) via the same `Source` trait.

## Decisions made during brainstorm

| Decision | Choice |
|---|---|
| Windows shell form | System tray app |
| UI toolkit strategy | Reuse `iced` in one cfg-gated crate |
| NIP-38 expiration when length unknown | Already handled by existing 10-min fallback |
| Player label from SMTC AUMID | Friendly map with raw-AUMID fallback |
| Config backend | `ConfigStore` trait: cosmic-config on Linux, file on Windows |
| Session secret on Windows (v1) | Per-user `%APPDATA%`; DPAPI deferred |
| Control layout | Rich popup holds everything; minimal tray menu |
| Autostart | In-app toggle writing the `HKCU\...\Run` key |

Unresolved decisions live in `docs/OPEN-QUESTIONS.md`.
