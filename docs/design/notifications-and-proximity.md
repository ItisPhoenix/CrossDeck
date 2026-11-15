# Notifications Relay & Proximity Auto-Lock — Design Specification

## Overview
CrossDeck M5 bridges system alerts and physical security through low-latency notification mirrors and BLE-calibrated walk-away auto-lock.

## 1. Notification Toast Mirroring
- **Windows Integration:**
  - Phone alerts appear as native Windows toast notifications within 300 ms of arrival on the phone.
  - Notification toasts feature direct inline reply text fields and dismissal sync: dismissing on PC dismisses the notification shade item on Android.
- **Privacy Controls:**
  - Content masking options in CrossDeck Settings: "Show full message", "Show sender only", or "Hide notification contents on PC".
  - Sensitive notification category blacklists (banking, OTPs, password managers).

## 2. Proximity Walk-Away Lock
- **Calibration Wizard:**
  - 3-step interactive calibration measuring stationary RSSI signal distribution between PC and phone over a 60-second learning window.
  - Generates adaptive hysteresis thresholds:
    * Near threshold (e.g. -65 dBm): Phone is at desk, PC remains unlocked.
    * Far threshold (e.g. -85 dBm): User has walked away, triggers PC lock within 5 to 10 seconds.
- **Visual Telemetry:**
  - Proximity tile on the Link Dashboard displays live signal strength (RSSI), battery impact gauge (<2% per hour), and security lock status.
