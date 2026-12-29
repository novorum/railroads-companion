# Railroads Companion

A portable, native Windows launcher for *Sid Meier's Railroads!* focused on a safe Large Address Aware (LAA) patch, reversible experimental fixes, and no administrator privileges.

> **Early draft:** the patch engine is verified against the supported Steam executable. The Win32 interface cross-compiles, but the GUI and per-user launch shim still require on-device Windows testing. Experimental profiles have not been runtime-validated.

## Current features

- Automatic Steam detection and manual game-folder entry.
- Stable LAA profile.
- Independent experimental memory-threshold and bridge-ripple profiles.
- Strict executable size, SHA-256, PE layout, and original-byte checks.
- Atomic per-user output with verification and rollback to the original executable.
- Native Win32 interface with no installer, Python, WebView2, or elevation manifest.
- Cross-platform patching and inspection commands for automated testing.

The original `RailRoads.exe` is never overwritten. Patched launch copies are stored under `%LOCALAPPDATA%\railroads-companion\cache` by default.

## Supported executable

Only this original Steam v1.100 executable is accepted:

- Size: `7,669,736` bytes
- SHA-256: `f487ecea6ede2f5bb42639b70c8aee32da9e8f6b9c3ab4e3ef8f8946efbc414f`

Other Steam, disc, localized, and modified executables are refused until their byte layouts are analyzed and added explicitly. If launch shows `Unsupported executable`, choose **Launch original** to bypass patching. Provide the executable's size and SHA-256 for compatibility analysis; unknown binaries are never patched automatically.

## Build and run

Install stable Rust, then run:

```powershell
cargo build --release
```

The executable is created at `target\release\railroads-companion.exe`.

### Release workflow

Maintainers can run the **Release** workflow manually from GitHub Actions to produce a downloadable artifact containing the executable and its SHA-256 checksum. Pushing a `v*` tag also publishes a GitHub prerelease with those files and validation notes. Ordinary pushes and merges do not publish releases.

Double-click it to open the native launcher. Start Steam first for the Steam version, choose **Detect Steam** or enter the game folder manually, select **laa**, and choose **Play**. **Launch original** bypasses every patch.

Command-line usage:

```text
railroads-companion inspect <RailRoads.exe>
railroads-companion patch <input.exe> <output.exe> [--profile <name>]
railroads-companion launch <game-folder> [--profile <name>] [--original]
```

Profiles:

| Profile            | Status              | Purpose                                                                         |
| ------------------ | ------------------- | ------------------------------------------------------------------------------- |
| `laa`              | Stable patch engine | Enables Large Address Aware without changing game code                          |
| `memory-threshold` | Experimental        | Changes three reaper threshold branches while preserving the original allocator |
| `ripple-cleanup`   | Experimental        | Cleans up existing bridge ripple effects before rebuilding track visuals        |
| `combined`         | Experimental        | Enables both experimental modules                                               |

Experimental profiles display a warning and require confirmation in the GUI. Back up saves before testing them.

## Validation status and known limitation

Automated tests verify synthetic PE files and, optionally, the real supported executable. Linux and Windows targets pass formatting, Clippy, and tests; CI also builds the Windows release executable.

The launcher starts the per-user patched executable with the original game folder as its working directory. This avoids writing to protected game folders, but Windows DLL and asset resolution must still be validated on the target machine. If the game resolves required files from the executable's own directory rather than the working directory, the shim will need a per-user shadow-folder implementation before it can be considered complete.

See [the testing guide](docs/testing.md) for the required Windows playtest checklist.

## Development

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo check --target x86_64-pc-windows-gnu
```

- [Reverse-engineering notes](docs/reverse-engineering.md)
- [Testing and verified hashes](docs/testing.md)

No game executable, archive, or other copyrighted game asset is stored in this repository.
