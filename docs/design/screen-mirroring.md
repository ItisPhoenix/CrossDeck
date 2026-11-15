# Screen Mirroring & Low-Latency Remote Display — Design Specification

## Overview
CrossDeck M6 enables low-latency 1080p 60 fps screen mirroring from Android to Windows with bi-directional touch and mouse injection.

## Visual Design & Floating Controls
1. **Restrained Glass Floating Toolbar:**
   - Overlaid on top of the mirrored display with subtle blur (`backdrop-filter: blur(24px)`).
   - Controls: Back, Home, App Switcher, Screen Rotation lock, Volume, Fullscreen, and Pin on top.
   - Auto-hides when mouse cursor leaves the mirror window or during full-screen media playback.
2. **Glass-to-Glass Performance Target:**
   - Monitored real-time latency target: <80 ms glass-to-glass (sub-50 ms goal over 5 GHz WiFi).
   - Live telemetry overlay toggled via Settings: displays FPS, hardware decoder buffer status, frame drop counts, and one-way network RTT.
3. **Touch & Keyboard Emulation:**
   - PC mouse clicks map to multi-touch coordinate taps.
   - Mouse drag translates to fluid swipe gestures with inertia.
   - Physical PC keyboard input routes into Android text fields without double-typing or IME contention.
