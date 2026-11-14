# M1 user guide

Install the Windows build and sideload the Android APK, then open both apps on the
same local network. Builds are unsigned; Windows can show Unknown Publisher.

## Pair once

1. In Devices, choose the nearby device and press Pair.
2. Compare the six-digit code on both screens; confirm on the phone.
3. Confirm the matching code on the PC.

Neither side is trusted after only one confirmation. Do not approve different codes.
If the pairing window expired, use Find nearby on the visible device page. New devices
have no feature permissions in M1. Clipboard/files/mirroring/Deck actions are not built.

## Everyday connection

Windows runs in the tray and starts at sign-in after first successful setup. Closing
its window hides it; Quit CrossDeck stops the service. Settings can disable startup.
Android uses a foreground connected-device service and restores it after boot/unlock.
Use the phone's Settings page to allow its quiet connection notification and review
battery/OEM background restrictions. Bluetooth wake hints are optional and require
Nearby devices consent; LAN pairing works without them.

Android and Windows control when radios, networks and user profiles become available.
On the test Moto, WiFi reassociation adds several seconds before app reconnect;
measured app p95 after Android's native callback is 704 ms, versus 8240 ms inclusive.
CrossDeck reconnects automatically; repeatedly pressing Pair is unnecessary.
The OS can stop apps, and explicit user stops are respected. Unlocking the OS after a
reboot is an OS prerequisite, not a CrossDeck pairing tap.

## Device management

Devices shows actual live/trusted/nearby state. Revoke asks for confirmation, removes
saved trust and closes the channel; pairing is required again. Manual IP:port is a
fallback when discovery is blocked; default service port is 45455.

Keys remain in OS-protected storage. A missing or invalid key produces an error while
preserving saved data; no automatic reset occurs. Restore the original protected key
and matching app data, or deliberately reset the app only after deciding to discard
its saved pairings. Never send protected-key files or database contents in bug reports.

## Build and checks

Run scripts/bootstrap.ps1, Cargo fmt/clippy/tests, Windows npm check/test/build, and
Android assembleDebug/lintDebug. The Android helper builds actual Rust libraries for
arm64/x86_64 and generates UniFFI Kotlin. No generated library/binding is a mock.
Local-only session timing journals contain fixed events/timestamps/process ids, cap at
1 MiB, and contain no names, addresses, codes, keys or user content.
