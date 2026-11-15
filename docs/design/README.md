# CrossDeck 3.0 — Design System & UX Foundation (M-UI)

## 1. Design Language & Philosophy

CrossDeck 3.0 delivers a cohesive, restrained, and tactile cross-platform experience across Windows 11 (Tauri 2 / Svelte 5) and Android 16 (Kotlin / Jetpack Compose). The design system intentionally synthesizes four world-class design philosophies:

1. **Apple-Inspired Clarity & Restrained Glass:**
   - Frosted translucent surfaces with multi-layered specular highlights (`inset 0 1px 0 rgba(255, 255, 255, 0.15)` in dark, subtle in light) and soft ambient shadows.
   - **Glass Discipline:** Translucency is applied strictly to top-level and floating surfaces (navigation rail, top bar, modal sheets, quick-action tray, connection pills). Content cards remain near-solid to ensure 100% typography legibility.
2. **OriginOS Fluid & Purposeful Spring Motion:**
   - Physics-based spring tokens with stiffness **320**, damping **28**, and nominal duration **180 ms**.
   - Tactile micro-interactions: interactive buttons and atomic tiles compress on press (`transform: scale(0.98)`).
3. **Samsung One UI Thumb Reachability:**
   - Expressive top title hierarchy with collapsible headers on scroll.
   - All critical navigation items and primary interactive cards sit comfortably in the lower 60% of the screen for natural one-handed thumb interaction.
4. **Native Windows Fluent & Mica Behavior:**
   - System title bar integration, clean window borders, and native Mica/Acrylic material backing with immediate fallback to solid surfaces when low power or reduced transparency is requested.

---

## 2. Design Tokens Reference (`design/tokens.json`)

Design tokens are maintained in a single source of truth at `design/tokens.json` and consumed synchronously by both Windows and Android builds via `scripts/sync-config.mjs`.

### Color Palettes & Surface Themes

All foreground tokens meet or exceed **WCAG AA contrast (≥ 4.5:1)** against their corresponding content surfaces, automatically validated in CI via `scripts/config.test.mjs`:

| Theme | Background | Surface | Primary Text | Muted Text | Success | Warning |
| --- | --- | --- | --- | --- | --- | --- |
| **Light** | `#EFF2FA` | `#FFFFFF` | `#182036` (12.4:1) | `#505B72` (5.1:1) | `#17613D` (6.2:1) | `#805000` (5.8:1) |
| **Dark** | `#0E1422` | `#1C2538` | `#F4F6FC` (13.6:1) | `#B9C4DA` (8.3:1) | `#77D4AB` (9.5:1) | `#F4C36B` (11.0:1) |
| **AMOLED** | `#000000` | `#141414` | `#FFFFFF` (19.8:1) | `#BBBBBB` (10.9:1) | `#77D4AB` (12.1:1) | `#F4C36B` (14.0:1) |

### 8-Color User Accent Palette

Users can personalize CrossDeck with 8 curated, accessibility-tested accent choices:

1. **CrossDeck Blue (Default):** `#4568DC`
2. **Electric Cyan:** `#00A3FF`
3. **Emerald Teal:** `#10B981`
4. **Sky Blue:** `#0284C7`
5. **Royal Violet:** `#8B5CF6`
6. **Sunset Ember:** `#F97316`
7. **Vivid Rose:** `#F43F5E`
8. **Solar Amber:** `#D97706`

### Radii & Spacing Grid

- **Radii:** `sm: 8px/dp`, `md: 12-14px/dp`, `card: 20px/dp`, `surface: 28px/dp`, `pill: 999px/dp`.
- **Spacing:** `xs: 4px/dp`, `small: 8px/dp`, `medium: 16px/dp`, `large: 24px/dp`, `xl: 32px/dp`, `xxl: 48px/dp`.

---

## 3. Reusable Component Catalog

### Windows (Tauri 2 / Svelte 5)
Located in `apps/windows/src/components/`:
- `ConnectionPill.svelte`: Live status capsule with animated pulsing indicator, peer details, and aria-live announcements.
- `LiveTile.svelte`: OriginOS-style atomic widget for dashboard overviews with hover lift, badge indicator, and tap callback.
- `Modal.svelte`: Accessible glass dialog with backdrop blur, focus trapping, Escape key dismiss, and aria labeling.
- `SearchInput.svelte`: Rounded search field with search glyph, clear button, and focus ring.
- `AccentPicker.svelte`: Palette swatches for the 8 accent colors with active checkmarks and keyboard navigation.
- `EmptyState.svelte`: Clean illustration glyph, bold message, description, and action button.

### Android (Kotlin / Jetpack Compose)
Located in `apps/android/app/src/main/java/io/github/itisphoenix/crossdeck3/ui/`:
- `CrossDeckTheme.kt`: Dynamic Material 3 theme provider supporting System, Light, Dark, and AMOLED modes with 8-accent palette selection and Inter variable font hierarchy.
- `Components.kt`:
  * `ConnectionPill`: Top-bar live connection indicator with animated pulsing halo.
  * `OneUiHeader`: Samsung One UI collapsible expressive header with kicker, headline, and subtitle.
  * `CrossDeckCard`: Standard 20dp card with 1px border highlight and tactile click ripple.
  * `LiveTileCard`: Atomic dashboard tile with icon container and state badge.
  * `SearchField`: Rounded search input with search icon and clear button.
  * `AccentSelector`: Interactive circular swatches for the 8 palette choices.
  * `EmptyStateView`: Centered empty state with glyph and optional retry/action button.

---

## 4. Screen Specifications

- **Link Dashboard (`link-dashboard.md`):** High-level command center with live tiles for Clipboard (M2), Devices (M1), File Transfer (M3), Phone Browser (M4), Proximity (M5), and Screen Mirroring (M6).
- **Live Clipboard (M2):** Search bar, kind filter chips (All, Text, Links, Images, Files, Pinned), quick-send text input, clear unpinned action, clip inspection modal, and automatic credit card / password privacy exclusion.
- **Device Management (M1):** Bilateral pairing flow featuring 6-digit TLS exporter verification code, expiry countdown, nearby mDNS/BLE discovery, manual IP connection, and instant revocation modal.
- **Macro Pad & Deck (`deck-macro-pad.md`):** Programmable action keys with tactile spring depress and status indicators.
- **Settings:** Appearance mode (System / Light / Dark / AMOLED), 8-accent color picker, glass transparency toggle, Windows autostart on sign-in, and Android permissions wizard with deep links.

---

## 5. Future Feature Architecture (Design Specifications)

Detailed interaction models, wireframes, and timing constraints are documented in separate specifications:
- [Link Dashboard Specification](link-dashboard.md)
- [Deck Macro Pad Specification](deck-macro-pad.md)
- [File Transfer & Phone Browser Specification](files-and-phone-browser.md)
- [Notifications & Proximity Lock Specification](notifications-and-proximity.md)
- [Screen Mirroring Specification](screen-mirroring.md)

---

## 6. Visual Evidence & Screenshots

Native captures across Windows 11 and Android 16:

| Theme | Windows 11 Shell | Android 16 Shell |
| --- | --- | --- |
| **Light** | ![Windows Light](../../design/screenshots/windows-light.png) | ![Android Light](../../design/screenshots/android-light.png) |
| **Dark** | ![Windows Dark](../../design/screenshots/windows-dark.png) | ![Android Dark](../../design/screenshots/android-dark.png) |
| **Solid / AMOLED** | ![Windows Solid](../../design/screenshots/windows-solid.png) | ![Android Dark](../../design/screenshots/android-dark.png) |

---

## 7. Accessibility Compliance & Verification

- **Contrast:** Every text and icon token meets or exceeds WCAG AA (≥ 4.5:1) against surface colors.
- **Reduced Transparency:** `prefers-reduced-transparency: reduce` and the in-app "Solid mode" toggle immediately disable all blur filters and replace semi-transparent backgrounds with 100% opaque tokens.
- **Reduced Motion:** `prefers-reduced-motion: reduce` suppresses all spring scales, hover translations, and pulse animations.
- **High Contrast:** High-contrast media query (`forced-colors: active`) applies OS `CanvasText` and `Canvas` borders and surfaces.
- **Screen Readers:**
  * Windows: Full keyboard tab order, explicit `:focus-visible` outlines (2px solid accent with 2px offset), aria labels, and dialog focus containment.
  * Android: TalkBack semantic labels (`contentDescription`) on all interactive buttons, tiles, and status indicators. Minimum touch targets exceed 48×48 dp.
