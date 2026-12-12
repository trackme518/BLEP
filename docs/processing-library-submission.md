# Processing library submission — BLEP

Form: <https://github.com/processing/processing-contributions/issues/new?template=1_new-library.yml>
(choose **💙 New Library**).

Fill it in only after the `v0.1.0` release assets are live and the two links
below return content.

## Properties File URL

```
https://github.com/trackme518/BLEP/releases/latest/download/BLEP.txt
```

`BLEP.txt` is a byte-for-byte copy of `library.properties`, as the guidelines
require. Check it with:

```sh
curl -fsSL https://github.com/trackme518/BLEP/releases/latest/download/BLEP.txt
```

## Home Page URL

```
https://github.com/trackme518/BLEP
```

The guidelines suggest a dedicated home page (GitHub Pages). The repository
README carries the required information for now: abstract, examples, tested
systems, Processing version, dependencies, keywords and a download link.

## Guidelines Confirmation

Tick the single checkbox.

## Additional Remarks

```
BLEP brings Bluetooth Low Energy (central role) to Processing sketches. The
sketch scans for devices, connects, browses GATT services and characteristics,
reads and writes values (with and without response), subscribes to
notifications/indications, and can read RSSI and MTU. It is a central-only
library: the sketch is the client and the sensor or board is the peripheral.

Native core is Rust (btleplug over CoreBluetooth / WinRT / BlueZ), exposed to
sketches through the small `blep` Java API. MIT licensed. Sources, examples and
Javadoc are inside the zip.

Repository: https://github.com/trackme518/BLEP
Latest release: https://github.com/trackme518/BLEP/releases/latest

Artifacts (all with the same base name, stable URLs):
- BLEP.txt  https://github.com/trackme518/BLEP/releases/latest/download/BLEP.txt
- BLEP.zip  https://github.com/trackme518/BLEP/releases/latest/download/BLEP.zip
- BLEP.pdex https://github.com/trackme518/BLEP/releases/latest/download/BLEP.pdex

Built by CI for macOS arm64 (macos-aarch64), macOS Intel (macos-x86_64),
Windows x64 (windows-amd64) and Linux x64 (linux-amd64). Tested with
Processing 4.5.8; examples are Scan, ConnectRead and Notify.

macOS note: Processing's app bundle has no Bluetooth usage strings, so
CoreBluetooth terminates the sketch until NSBluetoothAlwaysUsageDescription and
NSBluetoothPeripheralUsageDescription are added to Processing.app's Info.plist.
I proposed the fix upstream in processing/processing4#1609; until it ships, the
README documents the plutil/codesign/tccutil workaround.

Dependencies: none for users; the Rust core is compiled into the bundled native
library. Building from source needs Rust 1.82+ and JDK 17.
```

## Before submitting

1. `curl -fI` the three release URLs and confirm HTTP 200/302.
2. Download `BLEP.zip`, unzip, confirm `BLEP/library.properties` is at the
   archive root and that `library/` holds `blep.jar` plus the four
   `library/<variant>/` natives.
3. Confirm `library.properties` has `version`, `prettyVersion`, `name`,
   `authors`, `url`, `categories`, `sentence`, `paragraph`, `minRevision`,
   `maxRevision`, `license`.
4. The form parses the `.txt` file at submission time; a validation result is
   posted as a comment, and a pull request is opened automatically if valid.
