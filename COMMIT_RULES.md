# Commit Rules & Pre-Commit Workflow

This repository enforces **Conventional Commits**, automated **Rust quality gates**, and **live tracker synchronization** so collaborators can always rely on `PROJECT.md` without reading stale status data.

---

## 1. Commit Message Format

Every commit message must follow:

```text
<type>(<optional-scope>): <imperative subject>
```

### Allowed `<type>` values
- `feat`: New user-facing feature (UI control, Axum endpoint, QR mode, theme)
- `fix`: Bug fix
- `docs`: Documentation or `PROJECT.md` / `README.md` updates
- `style`: Formatting (`rustfmt`) or visual polish with no logic change
- `refactor`: Code restructuring without behavior change
- `perf`: Performance or streaming optimization
- `test`: Adding or updating unit/integration tests
- `build`: `Cargo.toml`, `Cargo.lock`, `Makefile`, or dependency changes
- `ci`: CI or git hook / pre-commit configuration
- `chore`: Maintenance tasks
- `revert`: Reverting a previous commit

### Subject Rules
- Lowercase imperative mood (`add range streaming`, not `Added range streaming`)
- **72 characters or fewer**
- **No trailing period**
- Optional scopes: `ui`, `theme`, `titlebar`, `qr`, `server`, `network`, `build`, `hooks`, `docs`

### Valid Examples
```text
feat(server): add RFC 9110 byte-range streaming via axum
feat(ui): build custom frameless gpui titlebar with 6 themes
docs(tracker): update PROJECT.md completion state before commit
```

---

## 2. Mandatory Pre-Commit Tracker Rule

Whenever you stage changes under `desktop/src/`, `desktop/Cargo.toml`, or `Makefile`, you **must update and stage `PROJECT.md`** in the same commit so the completeness percentage, checklist, and `Last Updated` timestamp stay accurate.

- The `.githooks/pre-commit` hook automatically checks this and blocks commits with stale tracker data.
- Emergency bypass (only when intentional): `ALLOW_STALE_TRACKER=1 git commit ...`

---

## 3. Automated Pre-Commit Checks

Activate the local hooks once per clone:

```bash
make hooks
```

Before every commit, `.githooks/pre-commit` verifies:
1. No `.env` / secret files or nested `.git` directories are staged.
2. `PROJECT.md` is staged alongside code/build changes.
3. `cargo fmt --manifest-path desktop/Cargo.toml --all -- --check` passes.
4. `cargo clippy --manifest-path desktop/Cargo.toml --all-targets -- -D warnings` passes.
5. `cargo test --manifest-path desktop/Cargo.toml --all-targets` passes.

Run everything manually anytime with:

```bash
make check
```
