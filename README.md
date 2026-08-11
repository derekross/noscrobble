# noscrobble

A COSMIC panel applet that publishes your now-playing music to Nostr as a
[NIP-38](https://github.com/nostr-protocol/nips/blob/master/38.md) user status
(kind `30315`, `d=music`), signed with a
[NIP-46](https://github.com/nostr-protocol/nips/blob/master/46.md) remote
signer — your keys never touch this machine.

- Watches MPRIS media players on the session bus (YouTube Music in
  Chrome/Chromium, VLC, Spotify, …)
- Publishes `Artist - Title` with an `r` tag linking to a YouTube Music
  search and an `expiration` matching the track length
- Clears the status immediately when you pause, stop, or toggle publishing off
- Sign in by scanning a `nostrconnect://` QR code with a phone signer
  (e.g. [Amber](https://github.com/greenart7c3/Amber)) or by pasting a
  `bunker://` URI
- Enable/disable publishing and filter which player counts, from the panel popup

## Build

Rust 1.85+ and the usual COSMIC build deps (`libwayland-dev`, `libxkbcommon-dev`).

```sh
cargo build --release
```

## Install

With [just](https://github.com/casey/just):

```sh
just install-local   # per-user, no sudo
# or
just && sudo just install   # system-wide
```

Without just, per-user:

```sh
install -Dm0755 target/release/noscrobble ~/.local/bin/noscrobble
install -Dm0644 resources/icon.svg ~/.local/share/icons/hicolor/scalable/apps/io.github.derekross.noscrobble.svg
sed "s|^Exec=noscrobble$|Exec=$HOME/.local/bin/noscrobble|" resources/app.desktop \
  > ~/.local/share/applications/io.github.derekross.noscrobble.desktop
```

Then add it to the panel: **COSMIC Settings → Desktop → Panel → Configure panel
applets → Add applet → noscrobble**.

## Usage

Click the music-note icon in the panel:

1. **Sign in** — scan the QR code with your phone signer, or paste a
   `bunker://` URI. The session is stored in
   `~/.local/share/noscrobble/session.json` (mode 0600) and restored on login.
2. **Publish now playing** — master toggle for publishing.
3. **Player** — restrict publishing to one player (e.g. `chromium`), or
   allow any.

The panel icon shows a music note while active and a stop glyph when
publishing is off or you're signed out.

## Configuration

Settings live in cosmic-config under `io.github.derekross.noscrobble`
(`~/.config/cosmic/io.github.derekross.noscrobble/`): publish relays
(`relays`), NIP-46 handshake relays (`connect_relays`), `enabled`, and
`player_filter`.

## Verify it works

```sh
nak req -k 30315 --author <your-pubkey> wss://relay.primal.net
```

You should see your music status; NIP-38-aware clients (Damus, Amethyst,
Primal) show it on your profile.

## License

This project is licensed under the MIT License — see the [LICENSE](LICENSE) file for details.
