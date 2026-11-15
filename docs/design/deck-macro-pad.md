# Deck Macro Pad — Design Specification

## Overview
The **Deck** module turns a connected smartphone or secondary PC into a tactile, low-latency programmable macro pad and control surface. It combines physical-button clarity with software-defined dynamism.

## Structural Anatomy
1. **Dial Strip / Slider Zone (Top Row):**
   - High-precision rotary or linear virtual controls for system volume, media scrub, display brightness, and app-specific parameters.
   - Micro-haptic steps on Android when dragging rotary dials or slider thumbs.
2. **Action Grid (Center Surface):**
   - 4x2 or 4x3 grid on mobile; 4x4 or 8x2 layout on desktop.
   - Large, rounded rectangular keys with 20px radii, high-contrast Lucide icons, and bold primary labels.
   - Live status badges: e.g. Mute state (red indicator when microphone is muted, green when live).
3. **Multi-Action & Long-Press Model:**
   - Tap: Primary macro trigger (e.g. paste clipboard item #1, toggle media play/pause, trigger hotkey).
   - Long-press (>400 ms): Reveals secondary options or configuration flyout (reassign key, adjust parameters).

## Visual Styling
- **Apple Glass & OriginOS Aesthetic:**
  - Frosted glass cards with high-contrast glyphs meeting WCAG AA contrast against both dark (#1C2538), light (#FFFFFF), and AMOLED (#141414) surfaces.
  - Tactile spring depress: key depresses to `scale(0.95)` with instantaneous feedback (<30 ms target latency).
  - High-contrast mode: bold 2px borders using `CanvasText` for maximum visibility in accessibility environments.
