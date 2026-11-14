# M0 design spike

Shared tokens: ../../design/tokens.json. Native glass only on top-level or decorative
surfaces; content cards remain opaque and text stays sharp. Both shells expose dark
and solid-surface modes. OS high-contrast/reduced-transparency checks remain separate
acceptance work; decorative blur is not evidence of a full Android backdrop-blur system.

Native Windows 11/WebView2 and Moto g85/Android 16 captures, 2026-11-14:

| Windows light | Windows dark |
| --- | --- |
| ![Windows light](../../design/screenshots/windows-light.png) | ![Windows dark](../../design/screenshots/windows-dark.png) |

| Android light | Android dark |
| --- | --- |
| ![Android light](../../design/screenshots/android-light.png) | ![Android dark](../../design/screenshots/android-dark.png) |

[Windows solid fallback](../../design/screenshots/windows-solid.png) was toggled manually.
Android spike uses decorative RenderEffect blur, not a general backdrop-blur compositor.
Full design/accessibility and OEM fallback acceptance belong to later milestones.
