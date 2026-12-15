# QRGenerator

A fast, native **GPUI 0.3.0** desktop app with an embedded **Axum 0.8 + Tokio** LAN file-streaming server. Share links, text snippets, and local files directly from your PC to your mobile device via QR code — no web UI required.

## Highlights

- **Native GPUI Desktop UI**: GPU-accelerated frameless window styled with shadcn/ui Zinc aesthetics, Oklab gradients, customizable button border radii, web-style mouse cursors, and native GPU motion animations.
- **Link & Text QR**: Instant QR generation (`Direct QR` or `Axum /t/{token}` plain-text stream), clipboard paste/copy, `L/M/Q/H` error correction, and crisp SVG export.
- **Axum + Tokio Streaming**: Zero-buffer async streaming over LAN (`GET /f/{token}/{filename}`) with full **RFC 9110 `Range`** seeking (`206 Partial Content`), inline playback or attachment download, and live transfer telemetry inside the desktop app.
- **6 Dark-to-White Themes**: `Zinc Dark`, `Slate Dark`, `Neutral`, `Slate Mist`, `Stone Light`, and `Zinc Light` (`Ctrl+T` or titlebar swatches).
- **Responsive Across Displays**: Scales cleanly from compact Mobile (`<640px`) and Tablet (`640–1023px`) windows through PC, 2K, 4K, and 8K displays.

## Release Builds & Icons

Tagging `v*` (or running `Release Desktop Builds` via `workflow_dispatch`) builds packaged release artifacts with native OS app icons for:

| OS | Architecture | Target Triple | Artifact |
| --- | --- | --- | --- |
| Linux | x86_64 | `x86_64-unknown-linux-gnu` | `.tar.gz` (`.desktop` + PNG/SVG icons + `install.sh`) |
| Linux | ARM64 | `aarch64-unknown-linux-gnu` | `.tar.gz` (`.desktop` + PNG/SVG icons + `install.sh`) |
| Windows | x86_64 | `x86_64-pc-windows-msvc` | `.zip` (embedded `.ico` + `VS_VERSION_INFO`) |
| Windows | ARM64 | `aarch64-pc-windows-msvc` | `.zip` (embedded `.ico` + `VS_VERSION_INFO`) |
| macOS | Intel x86_64 | `x86_64-apple-darwin` | `.dmg` (`QRGenerator.app` + `AppIcon.icns`) |
| macOS | Apple Silicon ARM64 | `aarch64-apple-darwin` | `.dmg` (`QRGenerator.app` + `AppIcon.icns`) |

## Quickstart

```bash
# Activate repository git hooks
make hooks

# Run native GPUI desktop app + embedded Axum server
make run

# Run pure Axum LAN server headless
make run-headless PORT=7878

# Run formatting, clippy, unit/integration tests, and tracker check
make check
```

See [PROJECT.md](PROJECT.md) for architecture details and the live completeness tracker, and [COMMIT_RULES.md](COMMIT_RULES.md) for commit conventions.
