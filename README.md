# BLEP

[![Build](https://github.com/trackme518/BLEP/actions/workflows/build.yml/badge.svg)](https://github.com/trackme518/BLEP/actions/workflows/build.yml)

Bluetooth Low Energy for [Processing](https://processing.org), powered by a Rust core.

BLEP lets a sketch scan for BLE devices, connect to them, browse their GATT
services, read and write characteristics, and subscribe to notifications. It is
a central-role library: the sketch is the client, the sensor or board is the
peripheral.

- Package: `blep`
- Library folder: `BLEP`
- Platforms: macOS (CoreBluetooth), Windows (WinRT), Linux (BlueZ)
- Tested with Processing 4.5.8 on macOS 26 (Apple Silicon) and Processing 4.5.7 on Windows 11

## Repository layout

The repository root *is* the Processing library, following the
[Processing library guidelines](https://github.com/processing/processing4/wiki/Library-Guidelines):

```
library.properties          library metadata shown in the PDE
library/BLEP.jar            compiled Java API
library/<platform>/         native core (libblep.dylib / .so / blep.dll)
examples/                   example sketches (Scan, ConnectRead, Notify)
reference/                  API reference generated with Javadoc
src/blep/                   Java API sources
rust/                       Rust workspace behind the native core
  crates/blep-core/         portable BLE engine (btleplug)
  crates/blep-jni/          JNI cdylib loaded by the Java API
  crates/blep-cli/          `blep` command line tool
scripts/build.sh            builds everything and refreshes library/ + reference/
LICENSE                     MIT license
THIRD_PARTY.md              third-party notices (btleplug, BSD 3-Clause)
third_party/                full license texts of bundled dependencies
```

## Install (Processing)

Download `BLEP.zip` from the
[latest release](https://github.com/trackme518/BLEP/releases/latest) and unzip
it into your sketchbook's `libraries` folder, so the result is
`libraries/BLEP/library.properties`. Alternatively, copy (or symlink) this
repository there:

```sh
ln -s /path/to/BLEP ~/Documents/Processing/libraries/BLEP
```

Restart Processing. The library then appears under **Sketch > Import Library >
BLEP**, and the examples under **File > Examples... > Contributed Libraries >
BLEP**.

Native code lives in `library/<platform>/`, using Processing 4's variant names
(`macos-aarch64`, `windows-amd64`, ...), so the library folder is self-contained.

## macOS: Bluetooth permission

Processing's app bundle ships camera and microphone usage strings but no
Bluetooth ones. When a sketch touches CoreBluetooth, macOS therefore kills the
sketch instead of asking for permission, and the PDE only reports
`Could not run the sketch (Target VM failed to initialize).`

Until [processing/processing4#1609](https://github.com/processing/processing4/pull/1609)
is merged, add the usage descriptions to the installed app and re-sign it:

```sh
sudo plutil -insert NSBluetoothAlwaysUsageDescription \
  -string "Sketch needs Bluetooth to talk to BLE devices." \
  /Applications/Processing.app/Contents/Info.plist

sudo plutil -insert NSBluetoothPeripheralUsageDescription \
  -string "Sketch needs Bluetooth to talk to BLE devices." \
  /Applications/Processing.app/Contents/Info.plist

sudo codesign --force --deep --sign - /Applications/Processing.app

tccutil reset Bluetooth org.processing.app
```

If a key is already present, `plutil` reports an error; use `-replace` instead
of `-insert`. Re-run this after every Processing update, because the app bundle
is replaced. Once the pull request is merged and released, no patch is needed.

## Quick start

```java
import blep.*;

BleAdapter adapter;
BleDevice sensor;

void setup() {
  size(400, 200);
  Ble.start();
  adapter = Ble.adapter();
  adapter.onDeviceFound(device -> println("found", device.name(), device.address()));
  adapter.startScan();
}

void draw() {
  if (sensor == null) {
    BleDevice found;
    try {
      found = adapter.findByName("ESP", 2000);
    } catch (BlepException error) {
      found = null;
    }
    if (found != null) {
      sensor = found;
      sensor.connect();
      println("services:", sensor.services());
    }
  }
}

void mousePressed() {
  if (sensor != null) {
    byte[] value = sensor.read("2a19");   // battery level
    println("battery", value[0] + "%");
  }
}

void exit() {
  Ble.stop();
  super.exit();
}
```

Notifications:

```java
sensor.subscribe("ffe4", data -> println(Ble.hex(data)));
```

## Java API at a glance

| Class | Purpose |
| --- | --- |
| `Ble` | `start()`, `stop()`, adapters, `scan(ms)`, `findByName`, UUID/hex helpers |
| `BleAdapter` | scan control, discovered devices, `onDeviceFound`, `findByAddress` |
| `BleDevice` | connect/disconnect, services, read/write, subscribe, RSSI, MTU |
| `BleService` | service UUID, primary flag, characteristics |
| `BleCharacteristic` | properties, read/write, notify/indicate, descriptors |
| `BleDescriptor` | read/write descriptor values |
| `BlepException` | runtime error with numeric `code()` |

Blocking calls (`connect`, `read`, `findByName`, ...) are meant for setup or
`draw()`; event callbacks arrive on the `BLEP-events` thread.

Full reference: open [`reference/index.html`](reference/index.html).

## Build from source

Requirements: Rust 1.82+, JDK 17+ (Processing 4 uses JDK 17). On Linux also
install the D-Bus headers (`libdbus-1-dev` and `pkg-config`).

```sh
./scripts/build.sh
```

The script runs `scripts/build-native.sh` (release cdylib copied to
`library/<platform>/`) and then `scripts/package.sh` (compiles
`src/blep/*.java` with `--release 17`, writes `library/BLEP.jar`, regenerates
`reference/`). Run them individually to build only one part.

### Continuous integration

`.github/workflows/build.yml` builds the native library on macOS (Apple Silicon
and Intel), Windows (x64) and Linux (x64), then jars the Java API and publishes
`BLEP.zip`, `BLEP.txt` and `BLEP.pdex` — the release artifacts the Processing
Contribution Manager expects. Pushing a `v*` tag attaches them to the GitHub
release, where they stay downloadable at stable URLs:

- `https://github.com/trackme518/BLEP/releases/latest/download/BLEP.txt`
- `https://github.com/trackme518/BLEP/releases/latest/download/BLEP.zip`
- `https://github.com/trackme518/BLEP/releases/latest/download/BLEP.pdex`

Other variants (`windows-aarch64`, `linux-aarch64`, `linux-arm`) only need an
extra matrix entry when those runners are available.

Command line tool:

```sh
cd rust
cargo run -p blep-cli -- adapters
cargo run -p blep-cli -- scan 5
cargo run -p blep-cli -- read <address> <service> <characteristic>
```

## Platform notes

- **macOS**: CoreBluetooth hides hardware addresses; BLEP reports the
  per-device CoreBluetooth UUID instead. The app needs Bluetooth permission.
- **Linux**: BlueZ must be running and the user needs D-Bus access.
- **Windows**: WinRT; Bluetooth must be enabled in Settings.

## License

MIT. Copyright (c) 2026 V. Leischner (Vojtech Leischner). See [LICENSE](LICENSE).

## Third-party

The native library statically links [btleplug](https://github.com/deviceplug/btleplug)
0.13.5, which is BSD 3-Clause (Copyright (c) 2020-2021, Nonpolynomial). BSD 3-Clause
is compatible with MIT; the notice and full license text ship with the library in
[THIRD_PARTY.md](THIRD_PARTY.md) and
[third_party/btleplug-LICENSE.md](third_party/btleplug-LICENSE.md), and are also
embedded in `BLEP.jar` under `blep/`.
