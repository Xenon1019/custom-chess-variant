# Vanguard GUI — UI Design Spec (v1)

Locked visual design, layout, and token reference for `gui/web/`. Product scope lives in [SPEC.md](SPEC.md); canonical variant rules live in [../AGENTS.md](../AGENTS.md).

## Approved Reference Mockups

- **Desktop (16:9 landscape)**: [design/desktop-mockup.jpg](design/desktop-mockup.jpg)
- **Android (9:16 portrait)**: [design/android-mockup.jpg](design/android-mockup.jpg)

> Notes vs. mockup placeholders: the eval bar and engine PV strip render **only in Analysis Mode**; FEN always uses Vanguard's normalized `- -` castling/EP fields from `vanguard-wasm`; player bars omit fictional Elo ratings.

## Responsive Layouts

- **Desktop (`>= 1024px`)**: Centered max-width (`1160px`) 2-column layout. Left column holds the optional slim vertical eval bar (Analysis Mode), opponent bar + clock, square board (`min(76vh, 640px)`), and player bar + clock. Right column (`340px–380px`) holds game-over banner (when terminal), engine strip (Analysis Mode), scrollable 2-column Move List (`SAN | UCI` + `|< < > >|`), 2×2 action buttons (`Undo`, `Flip`, `New Game`, `Resign`), and compact settings/FEN footer.
- **Android Portrait (`< 768px`)**: Full-width vertical stack (`100dvh`), zero horizontal overflow, edge-to-edge square board, compact opponent/player rows with clocks, thumb-friendly `>= 44px` toolbar (`|< < > >| Undo Flip`), and bottom tabbed panel (`Moves` | `Controls` | `FEN`).

## Dark-First UI Palette

| Token | Hex | Usage |
|---|---|---|
| `--bg-app` | `#161512` | Page background |
| `--bg-surface` | `#22201d` | Panels, sidebar, modals |
| `--bg-elevated` | `#2e2b27` | Hover states, active pills, inputs |
| `--border` | `#3a3631` | Subtle 1px dividers |
| `--text-primary` | `#ece9e4` | Primary labels & SAN moves |
| `--text-muted` | `#9e988e` | Coordinates, secondary stats, disabled |
| `--accent` | `#4f8f5b` | Active mode, primary actions, active clock |
| `--accent-hover` | `#5fa66c` | Primary hover |
| `--status-mate` | `#c94a4a` | Checkmate banner |
| `--status-stalemate` | `#d4882a` | Distinct **Stalemate (Loss)** amber banner |
| `--status-draw` | `#4b82b8` | Draw banner (3-fold / 50-move / insuff.) |

## Board Themes (4 Selectable)

| Theme | Light Square | Dark Square | Last-Move Tint | Selected Square |
|---|---|---|---|---|
| **Slate** *(default)* | `#cfd6de` | `#6c7d91` | `rgba(246, 213, 92, 0.42)` | `rgba(79, 143, 91, 0.50)` |
| **Walnut** | `#e8d5b5` | `#a4754d` | `rgba(245, 205, 65, 0.45)` | `rgba(92, 158, 92, 0.50)` |
| **Forest** | `#eeeed2` | `#769656` | `rgba(246, 246, 105, 0.50)` | `rgba(45, 130, 181, 0.45)` |
| **Classic** | `#f0d9b5` | `#b58863` | `rgba(205, 210, 106, 0.52)` | `rgba(20, 85, 30, 0.48)` |

## Board Interaction, Pieces & Typography

- **Clean board**: Quiet legal target = centered dot (`26%` square width, `rgba(0,0,0,0.22)`); capture legal target = ring (`rgba(0,0,0,0.26)`); in-check king = radial glow (`#e03e3e`). No extra variant overlays.
- **Pieces**: Crisp inline Staunton SVGs (`fill` + high-contrast stroke); zero external network assets.
- **Motion & Touch**: `130ms ease-out` CSS transform slide on click/engine moves; instant snap on drag-and-drop; `touch-action: none` + pointer capture on board; `>= 44px` tap targets on mobile.
- **Typography** *(system stacks, zero CDN fonts)*: Sans `system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`; Mono `ui-monospace, SFMono-Regular, Menlo, Consolas, monospace` (`tabular-nums` for clocks/stats).
