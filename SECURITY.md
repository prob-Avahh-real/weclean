# Security model

WeClean deletes files. The core library therefore treats path handling as a safety boundary, not a convenience feature.

## Assets

- WeChat chat databases and sidecar files (`*.db`, `*.sqlite*`, `-wal` / `-shm` / `-journal`)
- Account and login material
- User-saved files under `FileStorage` / `file_storage`
- Anything outside the discovered WeChat roots or a validated custom path

## Invariants

1. Protection lists are hardcoded in `crates/core/src/protect.rs` and cannot be turned off from config, CLI flags, or the desktop UI.
2. Scans do not follow nested symlinks. A cleanup target that is itself a symlink is ignored.
3. Custom paths must be absolute. Relative paths, symlink custom paths, home/Documents/Desktop, and paths that resolve outside WeChat-related locations are rejected.
4. `apply` re-validates every candidate immediately before deletion: protection, root containment, symlink leaf, and symlink components between the file and the allowed root.
5. Dry-run is the default. Permanent delete requires an explicit flag or desktop setting. Trash errors do not fall back to `remove_file` / `remove_dir_all`.

## Adversarial tests

The suite in `crates/core/tests/adversarial_safety.rs` covers symlink roots, nested symlink escapes, `..` custom paths, over-broad custom paths, SQLite sidecars, and trash failure. `crates/core/tests/cleanup_safety.rs` covers the product-level “never delete chat data” cases.

## Reporting

If you find a path that can escape these checks, open a GitHub issue with a minimal fixture tree and the `scan` / `clean --dry-run` output. Do not include real chat databases or account files.
