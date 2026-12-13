# Maptorium GPS Gate

Reads NMEA 0183 from one GPS source and shares it with many programs at once,
in the spirit of Franson GPSGate. Runs on Linux and Windows. Settings are changed
in a built-in web page (with an optional admin password); a tray icon shows the state:

- **green**: valid NMEA sentences are arriving;
- **red**: nothing valid for `no_data_timeout_secs` (hover it to see why).

## Sources (one at a time)

| `type`       | Fields                     | Notes |
|--------------|----------------------------|-------|
| `serial`     | `port`, `baud_rate`        | `null` port scans USB/Bluetooth serial ports for NMEA; `null` baud tries 4800, 9600, 38400, 115200, 19200, 57600 |
| `tcp_client` | `host`, `port`             | e.g. another gate, gpsd raw port, a ship's NMEA multiplexer |
| `udp`        | `bind`                     | NMEA datagrams, e.g. `"0.0.0.0:10110"` |
| `file`       | `path`, `interval_ms`      | replays an NMEA log in a loop (testing, demos) |
| `http_json`  | `url`, `interval_ms`, `accept_invalid_certs`, `latitude`, `longitude`, `speed_knots`, `course`, `heading` | polls a JSON API such as FOS Bridge, see below |

A lost source is retried every 3 s. Only `$` sentences with a valid checksum are passed on;
AIS (`!AIVDM`) and other lines are dropped and counted as rejected.

### HTTP JSON (FOS Bridge)

`http_json` sends a GET to `url` every `interval_ms` and turns the answer into
`$GPRMC` (time and date from this computer's clock, position, speed, course) and,
when a heading is found, `$HEHDT`. These go to every output like any other sentence.
Each value is found by a [JSON Pointer](https://www.rfc-editor.org/rfc/rfc6901):
`latitude` and `longitude` (decimal degrees) are required; `speed_knots`, `course`
(over ground) and `heading` may be `null` or missing from the answer, and their fields
stay empty. Numbers may also come as strings. An answer without a valid position, a
non-2xx status or a network error puts the source down with the reason, and it is
polled again 3 s later.

The settings page proposes FOS Bridge 5.03 values: `https://192.168.83.100:8921/api/dms/v1.0/request?type=vessel.navdata_request&local=true`,
`/lat/value`, `/lon/value`, `/sog/value`, `/cog/value`, `/hdg/value`, and
`accept_invalid_certs: true` for its self-signed certificate. The gate does not read
the `status` fields of the answer.

```json
"input": {
  "type": "http_json",
  "url": "https://192.168.83.100:8921/api/dms/v1.0/request?type=vessel.navdata_request&local=true",
  "interval_ms": 1000, "accept_invalid_certs": true,
  "latitude": "/lat/value", "longitude": "/lon/value",
  "speed_knots": "/sog/value", "course": "/cog/value", "heading": "/hdg/value"
}
```

## Outputs (any number)

| `type`           | Fields               | Notes |
|------------------|----------------------|-------|
| `tcp_server`     | `bind`               | every client gets the stream; Maptorium connects here (default `0.0.0.0:2947`) |
| `gpsd`           | `bind`               | speaks the gpsd JSON protocol, see below |
| `udp`            | `target`             | one datagram per sentence; broadcast addresses work |
| `serial`         | `port`, `baud_rate`  | a real port, or on Windows one end of a [com0com](https://com0com.sourceforge.net/) pair, which gives a virtual COM port to apps on the other end |
| `virtual_serial` | `link`               | Linux: a pseudo-terminal behind a symlink, e.g. `/tmp/ttyGPS0`; open it like any serial port |
| `file`           | `path`               | appends every sentence to a log |

## gpsd server

Programs that talk to gpsd (OpenCPN, Navit, foxtrotgps, cgps, gpspipe, chrony,
Python `gps`) connect to a `gpsd` output as if it were gpsd, so gpsd itself is not
needed. Supported: `VERSION` greeting, `?WATCH` with `json` (TPV and SKY objects),
`nmea` or `raw` (the sentences as received), `?POLL`, `?VERSION`, `?DEVICES`, `?DEVICE`.
One TPV is sent per navigation cycle (once a second for most receivers): like gpsd,
the gate learns which sentence ends a cycle. TPV carries time, position, course, speed
(m/s) and altitude above sea level (mode 3 when GGA gives altitude); SKY carries satellites used and HDOP only, without a
per-satellite list.

Clients look for gpsd on port 2947 by default, the same port the default `tcp_server`
output uses for Maptorium. Maptorium reads raw NMEA, not the gpsd protocol, so to run
both, move one of them, e.g. `tcp_server` to `0.0.0.0:10110` (and Maptorium with it),
`gpsd` to `127.0.0.1:2947`. A running system gpsd also holds 2947.

## Settings page

Open `http://127.0.0.1:8947/` in a browser, or click the tray icon (Linux: left click,
Windows: double click; or "Open settings" in its menu). The page shows the live status,
fix and incoming NMEA, and edits the input, the outputs and the gate's own settings,
one tab each. It follows the browser language (English or Russian).

**Autostart.** Tab "General" has "Start the gate when I log in". On Linux it writes
`~/.config/autostart/maptorium-gps-gate.desktop`; on Windows the value "Maptorium GPS Gate"
under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, the same one the installer's
"Start with Windows" sets and its uninstaller removes.

**Admin password.** Without one, anyone who opens the page can change the settings. That
is fine while the page listens on `127.0.0.1` (this computer only). Before setting
`http_bind` to `0.0.0.0:8947` to reach the page from other machines, set a password in
the page's "Admin password" card. Then status stays public, and the settings need a login
(a session cookie, valid for 7 days or until the gate restarts). The page speaks plain
HTTP, so the password crosses the network unencrypted. Use it on a trusted network only.

To reset a forgotten password, stop the gate and delete `config.auth.json` beside the
config file.

## Settings API

The page uses this JSON API; scripts can too.

```sh
curl localhost:8947/api/status        # receiving, counters, link states, current fix
curl localhost:8947/api/nmea          # last 50 raw lines
curl localhost:8947/api/serial-ports  # ports the system reports
curl localhost:8947/api/session       # password set? allowed to change settings?
curl localhost:8947/api/autostart     # {supported, enabled}; PUT {"enabled":true} (needs login)
curl localhost:8947/api/config        # current settings (needs login with a password)
curl -X PUT -H 'content-type: application/json' \
     -d @config.json localhost:8947/api/config   # save and restart the pipeline
```

With a password, log in first and keep the cookie:
`curl -c jar -H 'content-type: application/json' -d '{"password":"..."}' localhost:8947/api/login`,
then pass `-b jar` to the calls above. `PUT /api/password` with `{"password":"..."}`
sets or changes it; `DELETE /api/password` removes it.

`PUT /api/config` takes the whole config; unknown or missing fields are rejected with 422.
Other web pages may only `GET` the status (CORS), so they cannot change settings.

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
Windows `%APPDATA%\maptorium-gps-gate\config.json`. The admin
password hash, if one is set, is in `config.auth.json` beside it.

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
