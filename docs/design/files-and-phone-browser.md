# File Transfer, Phone Browser & Drop Edge — Design Specification

## Overview
CrossDeck M3 and M4 introduce high-throughput peer-to-peer file transfer and seamless filesystem interaction between Windows and Android. This specification defines the interaction models, visual affordances, and edge zones before implementation.

## Key Interaction Affordances
1. **Lazy Staging & Drag-and-Drop:**
   - Dragging a file from the Phone Browser tab into Windows Explorer initiates lazy streaming over QUIC streams without pre-downloading the entire directory tree.
   - Dropping any file or folder into the CrossDeck window highlights a glass drop target with an accent border and progress indicator.
2. **Drop Edge (Android Gesture):**
   - An unobtrusive edge handle docked on the side of the Android screen.
   - Swiping or dragging content (photos, files, text selections) into the Drop Edge immediately stages the content and broadcasts it to the paired Windows PC.
3. **Phone Tray (Windows Flyout):**
   - A lightweight, floating flyout anchored to the Windows taskbar or system tray.
   - Displays recent transfers, active upload/download throughput (with transfer velocity curves), and one-click quick send.
4. **Resumable Transfer Progress Cards:**
   - Atomic cards displaying filename, file size, percentage bar, current throughput (MB/s), and estimated time remaining.
   - Visual states: In progress (accent progress bar), Paused (amber warning stripe), Interrupted/Reconnecting (pulsing dot), Completed (green checkmark).

## Accessibility & Contrast
- High-visibility progress indicators with explicit percentage text for screen readers (aria-valuenow, TalkBack progress events).
- Drag zones clearly demarcated with dashed borders and keyboard-accessible "Select Files" fallback buttons.
