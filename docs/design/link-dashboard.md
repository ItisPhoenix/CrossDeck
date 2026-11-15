# Link Dashboard — Design Specification

## Overview
The **Link Dashboard** serves as the central command screen for CrossDeck on both Windows and Android. It translates heterogeneous device features into unified, glanceable live tiles following OriginOS atomic card architecture and Apple-inspired restrained glass surfaces.

## Key Principles
1. **Glanceable Telemetry:** Immediate visual confirmation of connection state, active peer details, and link health without navigating submenus.
2. **Two-Tap Access:** Any active capability (Clipboard, Devices, Settings) is accessible within at most two taps from the dashboard.
3. **Atomic State Tiles:**
   - **Clipboard Sync (M2):** Displays real-time history count, sync status, and one-tap access to the clipboard manager.
   - **Device Trust (M1):** Displays connected peer name, link transport (QUIC/TCP), and quick access to pairing and discovery.
   - **File Staging (M3 Spec):** Displays active transfer progress, staging queues, and drop-zone targets.
   - **Phone Browser (M4 Spec):** Displays remote storage consumption, virtual drive mount status, and Drop Edge handles.
   - **Smart Proximity (M5 Spec):** Displays estimated Bluetooth RSSI distance, auto-lock readiness, and notification relay counts.
   - **Screen Mirroring (M6 Spec):** Displays stream readiness, glass-to-glass latency target (<80 ms), and quick mirror launch.

## Layout & Responsive Reflow
- **Windows (Fluent / Mica):**
  - Left navigation rail (232px fixed on desktop, collapsing to 64px icon-only under 850px, and bottom navigation below 560px).
  - Main dashboard grid: CSS grid with `repeat(auto-fit, minmax(280px, 1fr))` ensuring smooth reflow on ultrawide, standard 1080p, and tablet/split-screen views.
  - 1px highlight border (`inset 0 1px 0 rgba(255,255,255,0.15)` in dark, subtle in light).
- **Android (Samsung One UI Inspired):**
  - Collapsing expressive app bar at the top, allowing the user's thumb to reach primary controls in the lower 60% of the screen.
  - Vertical list of atomic cards with 20dp corner radii, subtle borders, and tactile spring ripple on press.
  - Persistent top-bar ConnectionPill showing live connection state with animated pulsing dot.

## Motion & Tactile Feedback
- **Hover:** Micro-elevation (+2px translateY) with soft ambient shadow expansion.
- **Press:** OriginOS spring scale feedback (0.98 scale factor, stiffness 320, damping 28).
- **Reduced Motion:** When `prefers-reduced-motion` is active, all scale and transform transitions are replaced with zero-delay opacity states.
