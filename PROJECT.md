# QRGenerator

Native Rust **GPUI 0.3.0** desktop utility paired with an embedded **Axum 0.8 + Tokio** LAN file-streaming server — built so you can share links, plain text, and local files straight from your PC to your mobile device by scanning a QR code.

---

## 1. What This Project Is

1. **Instant Link & Text QR Bridge (Desktop -> Mobile)**
   - Paste or type any URL or text snippet inside the native GPUI desktop composer.
   - Generates a pixel-snapped, GPU-rendered QR code in real time (`Direct QR` for instant offline scan, or `Axum /t/{token}` plain-text stream for long snippets).
   - Supports SVG export (`Export SVG`) and 4 error-correction levels (`L / M / Q / H`).

2. **Embedded Axum + Tokio LAN File Streamer (Zero Web UI)**
   - Controlled directly inside the GPUI desktop app (Start/Stop server, LAN IP switcher, file picker, drag-and-drop, inline vs download mode toggle, revoke tokens, live transfer activity).
   - Serves files directly over HTTP on your local network at `GET /f/{token}/{filename}` with **full RFC 9110 `Range` streaming** (`206 Partial Content`, `Accept-Ranges: bytes`, 64 KiB async `ReaderStream` chunks — never buffers large files in RAM).
   - Mobile devices scan the QR code and stream or download the file natively via the phone's browser/media player/downloader.

3. **Native GPUI Custom Chrome & Dark-to-White Theme Spectrum**
   - Frameless client-side window (`WindowDecorations::Client`) with custom draggable titlebar, edge/corner resize hitboxes, and custom Minimize / Maximize / Close controls.
   - **6 themes ordered smoothly from Dark to White**: `Obsidian` -> `Midnight` -> `Graphite` -> `Mist` -> `Sand` -> `Pure White` (`Ctrl+T` or titlebar swatches).
   - **Responsive layout** across Mobile (`<640px`), Tablet (`640-1023px`), PC (`1024-1919px`), 2K (`1920-2879px`), 4K (`2880-5119px`), and 8K (`>=5120px`) window/display sizes.

---

## 2. Architecture & Module Map

```text
QRGenerator/
├── .github/workflows/
│   └── release.yml            # Multi-OS release builds (Linux/Win/macOS x86_64 + ARM64)
├── .gitignore                 # Root Rust, OS, IDE, secret, and temp ignores
├── .pre-commit-config.yaml    # Declarative pre-commit hook definitions
├── .githooks/                 # Active git hooks (pre-commit + commit-msg)
├── scripts/
│   └── generate_icons.py      # Reproducible supersampled app icon generator
├── COMMIT_RULES.md            # Conventional Commits & tracker sync rules
├── Makefile                   # Build, lint, test, smoke, hooks, tracker checks
├── PROJECT.md                 # Project overview + live completeness tracker
├── README.md                  # Quickstart & usage guide
└── desktop/
    ├── Cargo.toml             # gpui 0.3.0, gpui_platform 0.3.0, axum 0.8, tokio, qrcode
    ├── build.rs               # Windows icon & version resource compiler
    ├── assets/
    │   ├── icons/             # .svg, 1024/512/256 .png, multi-size .ico
    │   └── lucide/            # Embedded Lucide icon SVGs + ISC/MIT license
    ├── packaging/             # Linux .desktop + install.sh, macOS Info.plist
    ├── resources/windows/     # app.rc (1 ICON + VS_VERSION_INFO)
    └── src/
        ├── main.rs            # Entrypoint: GPUI desktop, --headless Axum, --smoke-test
        ├── qr.rs              # QR matrix generation (L/M/Q/H) & crisp SVG export
        ├── network.rs         # LAN IPv4 discovery, URL builders, byte formatting
        ├── server/
        │   ├── mod.rs         # ShareState, ServerController (Tokio runtime thread)
        │   └── routes.rs      # Pure Axum streaming (/health, /f/{token}, /t/{token})
        └── ui/
            ├── mod.rs         # QrBridgeApp view, tabs, motion animations & desktop controls
            ├── components.rs  # shadcn/ui Button variants, Cards, Badges & web cursors
            ├── icons.rs       # Embedded Lucide SVG icons tinted via gpui::svg()
            ├── titlebar.rs    # Custom frameless titlebar, hand drag & live beacon
            ├── theme.rs       # 6 shadcn Zinc->Light Oklab gradient themes & ButtonRadius
            ├── responsive.rs  # Mobile -> Tablet -> PC -> 2K -> 4K -> 8K metrics
            ├── qr_canvas.rs   # Pixel-snapped GPU canvas QR renderer
            └── text_input.rs  # Native GPUI focusable UTF-8 text input with focus ring
```

---

## 3. Common Commands

```bash
make hooks          # Activate .githooks (pre-commit & commit-msg)
make run            # Launch native GPUI desktop app + embedded Axum server
make run-headless   # Launch pure Axum LAN streaming server without GUI
make check          # Run fmt-check, clippy (-D warnings), cargo test, tracker-check
make smoke          # Run GPUI native frameless window 2-frame smoke test
```

---

## Approach & Completeness Tracker

> **Policy:** Update this section before every commit that touches `desktop/src/`, `desktop/Cargo.toml`, or `Makefile`. The `.githooks/pre-commit` hook blocks commits when code changes are staged without `PROJECT.md`.

**Last Updated:** 2026-12-16 07:03 +06:00  
**Overall Progress:** 100% (Replaced compact control text with embedded Lucide icons + tooltips across titlebar, tabs, buttons, stats, drop zone, and file cards)

| Area | Deliverable | Status | Progress | Verification Notes |
| --- | --- | --- | --- | --- |
| Repo Hygiene | Root `.gitignore` & remove nested `desktop/.git` | `[x]` Done | 100% | `.gitignore` verified; `desktop/.git` removed; `git status` clean |
| QR Engine | `desktop/src/qr.rs` (`QrMatrix`, `QrEcLevel`, SVG) | `[x]` Done | 100% | Unit tests passed (empty guard, L/M/Q/H, Unicode, crisp SVG export) |
| LAN Discovery | `desktop/src/network.rs` (LAN IPv4 priority, RFC 3986 URLs, clipboard path parser) | `[x]` Done | 100% | Unit tests passed (Wi-Fi/LAN priority, ASCII URL encoding, `file://` URI parsing) |
| Axum Streamer | `desktop/src/server/` (`ShareState`, non-blocking `ServerController::stop`, `HEAD`, `ETag`, `If-Range`, `nosniff`) | `[x]` Done | 100% | Integration tests (incl. 8MB stalled-download stop `<250ms` + port rebind) + live `curl` verified |
| Native GPUI UI | `desktop/src/ui/` (Custom titlebar, 6 themes, Mobile-8K layout, QR canvas, TextInput) | `[x]` Done | 100% | Unit tests + `make smoke` (debug & release binary) 2-frame render verified |
| shadcn/ui & Motion | `components.rs`, `icons.rs`, Oklab gradients, `ButtonRadius`, `ShadcnTooltip`, web cursors, GPU animations | `[x]` Done | 100% | Embedded Lucide SVGs (18 icons, ~8 KB, ISC/MIT) with tooltips verified in Dark/Light screenshots + `make check` + `make smoke` |
| Icons & Packaging | `scripts/generate_icons.py`, `.ico`/`.png`/`.svg`, `build.rs`, `app.rc`, `.desktop`, `Info.plist` | `[x]` Done | 100% | 7-size `.ico`, valid `Info.plist`, X11/Wayland runtime icon test passed |
| CI/CD Release | `.github/workflows/release.yml` (Linux/Win/macOS x86_64 + ARM64) | `[x]` Done | 100% | YAML + 6-target tag-based release matrix verified (`v*` tags) |
| Tooling & Rules | `Makefile`, `COMMIT_RULES.md`, `.githooks/`, `.pre-commit-config.yaml` | `[x]` Done | 100% | `core.hooksPath=.githooks`; `pre-commit` & `commit-msg` verified on commits |
| End-to-End QA | `make check`, `make smoke`, release build & `--smoke-test` | `[x]` Done | 100% | `fmt-check`, `clippy -D warnings` (0 warnings), `cargo test` (19/19 passed), debug + release `--smoke-test` passed |
