name := 'noscrobble'
appid := 'io.github.derekross.noscrobble'

rootdir := ''
prefix := '/usr'

base-dir := absolute_path(clean(rootdir / prefix))
cargo-target-dir := env('CARGO_TARGET_DIR', 'target')
bin-src := cargo-target-dir / 'release' / name
bin-dst := base-dir / 'bin' / name
desktop-dst := base-dir / 'share' / 'applications' / appid + '.desktop'
metainfo-dst := base-dir / 'share' / 'metainfo' / appid + '.metainfo.xml'
icon-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / appid + '.svg'

# Local (per-user) install locations
local-bin := home_directory() / '.local' / 'bin' / name
local-desktop := home_directory() / '.local' / 'share' / 'applications' / appid + '.desktop'
local-icon := home_directory() / '.local' / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / appid + '.svg'

default: build-release

build-debug *args:
    cargo build {{args}}

build-release *args: (build-debug '--release' args)

check *args:
    cargo clippy --all-features {{args}}

run *args:
    env RUST_BACKTRACE=full RUST_LOG=noscrobble=debug cargo run --release {{args}}

# System-wide install (run with sudo)
install:
    install -Dm0755 {{bin-src}} {{bin-dst}}
    install -Dm0644 resources/app.desktop {{desktop-dst}}
    install -Dm0644 resources/app.metainfo.xml {{metainfo-dst}}
    install -Dm0644 resources/icon.svg {{icon-dst}}

uninstall:
    rm -f {{bin-dst}} {{desktop-dst}} {{metainfo-dst}} {{icon-dst}}

# Per-user install (no sudo). Uses an absolute Exec path since the panel
# may not have ~/.local/bin in PATH.
install-local: build-release
    install -Dm0755 {{bin-src}} {{local-bin}}
    install -Dm0644 resources/icon.svg {{local-icon}}
    mkdir -p {{parent_directory(local-desktop)}}
    sed 's|^Exec=noscrobble$|Exec={{local-bin}}|' resources/app.desktop > {{local-desktop}}

uninstall-local:
    rm -f {{local-bin}} {{local-desktop}} {{local-icon}}
