# Maptorium GPS Gate

Reads NMEA 0183 from one GPS source and shares it with many programs at once,
in the spirit of Franson GPSGate. Runs on Linux and Windows. Settings are changed
over a small HTTP JSON API; a tray icon shows the state:

- **green**: valid NMEA sentences are arriving;
- **red**: nothing valid for `no_data_timeout_secs` (hover it to see why).

## Sources (one at a time)

| `type`       | Fields                     | Notes |
|--------------|----------------------------|-------|
| `serial`     | `port`, `baud_rate`        | `null` port scans USB/Bluetooth serial ports for NMEA; `null` baud tries 4800, 9600, 38400, 115200, 19200, 57600 |
| `tcp_client` | `host`, `port`             | e.g. another gate, gpsd raw port, a ship's NMEA multiplexer |
| `udp`        | `bind`                     | NMEA datagrams, e.g. `"0.0.0.0:10110"` |
| `file`       | `path`, `interval_ms`      | replays an NMEA log in a loop (testing, demos) |

A lost source is retried every 3 s. Only lines with a valid checksum are passed on.

## Outputs (any number)

| `type`           | Fields               | Notes |
|------------------|----------------------|-------|
| `tcp_server`     | `bind`               | every client gets the stream; Maptorium connects here (default `0.0.0.0:2947`) |
| `udp`            | `target`             | one datagram per sentence; broadcast addresses work |
| `serial`         | `port`, `baud_rate`  | a real port, or on Windows one end of a [com0com](https://com0com.sourceforge.net/) pair, which gives a virtual COM port to apps on the other end |
| `virtual_serial` | `link`               | Linux: a pseudo-terminal behind a symlink, e.g. `/tmp/ttyGPS0`; open it like any serial port |
| `file`           | `path`               | appends every sentence to a log |

## Settings API

Default address `http://127.0.0.1:8947` (`http_bind`; a change applies after restart).

```sh
curl localhost:8947/api/status        # receiving, counters, link states, current fix
curl localhost:8947/api/nmea          # last 50 raw lines
curl localhost:8947/api/serial-ports  # ports the system reports
curl localhost:8947/api/config        # current settings
curl -X PUT -H 'content-type: application/json' \
     -d @config.json localhost:8947/api/config   # save and restart the pipeline
```

`PUT` takes the whole config; unknown or missing fields are rejected with 422.
Browsers may only `GET` (CORS), so a web page cannot change settings.

Example config:

```json
{
  "http_bind": "127.0.0.1:8947",
  "no_data_timeout_secs": 5,
  "input": { "type": "serial", "port": null, "baud_rate": null },
  "outputs": [
    { "type": "tcp_server", "bind": "0.0.0.0:2947" },
    { "type": "virtual_serial", "link": "/tmp/ttyGPS0" },
    { "type": "udp", "target": "192.168.1.255:10110" }
  ]
}
```

The config file is created on first start:
Linux `~/.config/maptorium-gps-gate/config.json`,
Windows `%APPDATA%\maptorium-gps-gate\config.json`.

## Install

- **Debian, Ubuntu, Mint**: the `.deb` from [Releases](https://github.com/gunyakov/maptorium-gps-gate/releases)
  (amd64 and arm64): `sudo apt install ./maptorium-gps-gate_*.deb`.
- **openSUSE, Fedora**: rpms from the openSUSE Build Service,
  [home:GoodZon:maptorium](https://build.opensuse.org/project/show/home:GoodZon:maptorium).
- **Windows 10/11**: the `-setup.exe` from Releases (installs for the current user, no
  administrator rights; optional autostart), or the portable zip.

## Run

```sh
maptorium-gps-gate [--config FILE] [--no-tray]
```

- Linux tray uses StatusNotifierItem over D-Bus (KDE, XFCE systray, GNOME with the
  AppIndicator extension); no GTK needed. Without a tray host the gate runs headless.
  Autostart: `cp /usr/share/applications/maptorium-gps-gate.desktop ~/.config/autostart/`.
- Serial ports on Linux need the `dialout` group: `sudo usermod -aG dialout $USER`.
- Windows release builds have no console window; quit from the tray menu. The first
  start may ask the firewall to allow the TCP output for other machines.

## Build and package

```sh
cargo build --release
sh packaging/build-deb.sh                  # dist/*.deb
sh packaging/build-windows.sh              # Git Bash + Inno Setup 6 + 7-Zip
sh packaging/obs/publish.sh <osc checkout> v0.1.0   # rpms on OBS
```

A tag `v<version>` builds the debs and the Windows installer in GitHub Actions and
publishes them as a release.

## Topologies

- **One machine**: GPS on USB → gate → Maptorium on `127.0.0.1:2947`, OpenCPN on `/tmp/ttyGPS0`.
- **Bridge**: gate A with `serial` input on network A; gate B with `tcp_client` input pointing at A.
