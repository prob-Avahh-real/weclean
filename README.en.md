# WeClean

**English** · [中文](README.md)

WeClean is a safety-first cache cleaner for the **WeChat desktop client** on **macOS and Windows**. A shared Rust core owns path discovery, protection rules, retention policy, and deletion. Two front ends sit on top of that core:

- a **Tauri v2** tray application
- a standalone CLI, `weclean`, for unattended or scripted use

Linux can build and test the core library and CLI. Production targets remain macOS and Windows.

## Why the architecture looks like this

Cleanup tools fail in predictable ways: they follow a symlink out of the cache tree, treat a custom path as “whatever the user typed”, or fall back from Recycle Bin to permanent delete. WeClean keeps those decisions in `crates/core` so the GUI and CLI cannot drift apart.

```
discover → classify → protect → retain → dry-run plan → trash/permanent delete → history
```

The core crate has no GUI dependency. Both front ends call the same `scan` / `preview` / `apply` pipeline.

## Non-overridable data-protection invariants

These rules are compiled into `crates/core`. Configuration cannot disable them.

- Chat databases, WAL/SHM/journal sidecars, login material, and user-saved files stay protected even if a custom path points at them.
- Protected directory names are matched case-insensitively: `Msg`, `db_storage`, `FileStorage`, `login`, `config`, `backup`, and related account folders.
- Directory walks never follow nested symlinks. A cache root that is itself a symlink is skipped instead of being traversed.
- Custom paths must be absolute, must resolve to a real file or directory, and are rejected when they are over-broad (`/`, home, Documents, Desktop, WeClean’s own config directory) or escape the WeChat data layout.
- Deletion is re-checked immediately before unlink: protected path, allowed root, symlink leaf, and symlink anywhere between the file and its allowed root.
- `clean` is dry-run unless `--apply` is passed. Real cleanup defaults to the system trash. A trash failure is reported; it is never rewritten as a permanent delete.

## Cross-platform CLI and Tauri v2 desktop

The CLI is the automation surface:

```bash
weclean scan
weclean clean --dry-run
weclean clean --apply
weclean clean --apply --permanent
weclean history
```

`--apply` and `--dry-run` cannot be combined. Without `--apply`, `clean` never deletes.

The desktop app uses the same core through Tauri commands. Closing the window hides it to the tray. The UI defaults to preview, trash-mode deletion, and a confirmation step before apply.

## Automated safety suite

`cargo test` runs unit tests plus two integration suites:

- `crates/core/tests/cleanup_safety.rs` — discovery, retention, whitelist, dry-run, and “never delete chat databases”
- `crates/core/tests/adversarial_safety.rs` — symlink roots, nested symlink escapes, `..` custom paths, relative/over-broad custom paths, SQLite sidecars, trash-failure fallback, and delete-time guards

CI also runs `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo audit`, and the desktop TypeScript typecheck/build.

## Repository layout

```
crates/core          shared discovery, protection, scan, cleanup, history
crates/cli           scan / clean / schedule-export / history
apps/desktop         Tauri v2 + React + TypeScript tray GUI
.github/workflows    CI and release builds
```

## Local verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --exclude weclean-desktop --all-targets -- -D warnings
cargo test --workspace --exclude weclean-desktop

cd apps/desktop
npm ci
npm run typecheck
npm run build
```

See [SECURITY.md](SECURITY.md) for the threat model and reporting notes.

## License

[Apache License 2.0](LICENSE)
