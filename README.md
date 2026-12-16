# PipeWire Panel

A window for PipeWire, the Linux sound server.

![The General tab](docs/screenshot.png)

- **General**: server status, buffer and sample rate, for now or permanently
- **Devices**: volume, mute, default device and the mode of each sound card
- **Apps**: volume and output of each app
- **Connections**: connect and disconnect channels between devices
- **Performance**: live load and sound dropouts (xruns)

USB audio interfaces show up when you plug them in and leave the list when you unplug them.

## Install

Download the file for your distribution from the [latest release](../../releases/latest).
Pick `x86_64`/`amd64` for a normal PC, or `aarch64`/`arm64` for ARM computers.

| Distribution | File | Command |
|---|---|---|
| Debian, Ubuntu, Linux Mint, Pop!_OS | `.deb` | `sudo apt install ./pipewire-panel_*.deb` |
| Fedora | `.rpm` | `sudo dnf install ./pipewire-panel-*.rpm` |
| openSUSE | `.rpm` | `sudo zypper install --allow-unsigned-rpm ./pipewire-panel-*.rpm` |
| Arch, Manjaro, EndeavourOS | `.pkg.tar.zst` | `sudo pacman -U ./pipewire-panel-*.pkg.tar.zst` |
| Alpine | `.apk` | `sudo apk add --allow-untrusted ./pipewire-panel_*.apk` |
| Any other with glibc | `.AppImage` | `chmod +x PipeWire_Panel-*.AppImage`, then open it |
| By hand | `.tar.gz` | `sudo tar -xzf pipewire-panel-*.tar.gz -C /usr/local --strip-components=1` |

### What it needs

- PipeWire with `pipewire-pulse`, which is what most distributions use today
- `pw-metadata`, `pw-link` and `pw-top`, and `pactl` version 16 or newer. The packages install
  them; with the AppImage or the `.tar.gz`, install them yourself.
- glibc 2.28 or newer (2018), except the Alpine package
- "Restart PipeWire" needs systemd. Everything else works without it.

## Build it yourself

```sh
cargo run --release
```

The packages are made by [packages.yml](.github/workflows/packages.yml), which also installs
each one on its distribution before a release is published.

## Notes

Permanent settings are saved in one file, `~/.config/pipewire/pipewire.conf.d/90-pipewire-panel.conf`.
Delete it, or use "Delete saved defaults", to go back to the original values.

This is an independent project, not affiliated with the PipeWire project.

## License

[MIT](LICENSE). The libraries and fonts built into the program keep their own licenses, listed in
`THIRD-PARTY-LICENSES.txt` inside each package.
