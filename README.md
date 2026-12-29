# Railroads Companion

A lightweight, native Windows patcher for *Sid Meier's Railroads!* with a verified backup, independently selectable fixes, and a non-elevated game launcher.

> **Early draft:** the patch engine is verified against the supported Steam executable, including all eight patch combinations. The Win32 interface and in-place replacement still require on-device Windows 11 testing. Experimental patches have not been runtime-validated, and a successful process launch does not prove that the game starts correctly.

## Current features

- Automatic Steam detection and manual game-folder entry.
- Independent Large Address Aware (LAA), memory-threshold, and bridge-ripple patches.
- A verified pristine backup before the first executable change.
- Independent revert: uncheck one patch and choose **Apply selected** to regenerate the executable without it.
- **Restore original** removes every patch while retaining the backup.
- Strict executable size, SHA-256, PE layout, virtual-address, and original-byte checks.
- Atomic executable replacement with post-write verification and rollback if verification fails.
- Native Win32 interface with no installer, Python, WebView2, or elevation manifest.
- Windows-only build, CI, and release workflow.

The patcher updates `RailRoads.exe` in place. Its backup is stored beside the executable as:

```text
RailRoads.exe.railroads-companion-backup
```

Existing backups are never overwritten. Unknown executables and invalid backups block modification. Close the game before applying or restoring patches.

## Permissions

**Launch game** starts the executable from its game folder and does not request administrator elevation.

**Apply selected** and **Restore original** modify files in the game folder and therefore need write access. If Steam is installed in a protected location such as `Program Files`, Windows may require administrator rights or a folder-permission change. The app does not elevate automatically; it reports the Windows error and leaves existing files protected by its validation checks. Back up saves before testing experimental patches.

## Supported executable

Only this pristine Steam v1.100 executable is accepted as the patch baseline:

- Size: `7,669,736` bytes
- SHA-256: `f487ecea6ede2f5bb42639b70c8aee32da9e8f6b9c3ab4e3ef8f8946efbc414f`

Other Steam, disc, localized, and modified executables are refused until their byte layouts are analyzed and added explicitly. If the executable is unrecognized, use Steam's **Verify Integrity of Game Files** to recover the supported original before patching.

## Build and run

Install stable Rust on Windows, then run:

```powershell
cargo build --release --locked
```

The executable is created at `target\release\railroads-companion.exe`. Double-click it to open the native patcher. Start Steam first for automatic detection, or enter the game folder manually.

1. Choose **Detect Steam** or enter the folder containing `RailRoads.exe`, then choose **Refresh**.
2. Select patches individually. Experimental selections display a warning and require confirmation.
3. Choose **Apply selected**. The first changed application creates and verifies the pristine backup.
4. Choose **Launch game** to start the current executable from the game folder.
5. To revert one patch, uncheck it and choose **Apply selected** again. To remove all patches, choose **Restore original**; the backup is retained.

### Release workflow

Maintainers can run the **Release** workflow manually from GitHub Actions to produce a downloadable artifact containing the Windows executable and its SHA-256 checksum. Pushing a `v*` tag also publishes a GitHub prerelease with those files and validation notes. Ordinary pushes and merges do not publish releases.

## Command-line usage

```text
railroads-companion inspect <RailRoads.exe>
railroads-companion status <game-folder>
railroads-companion apply <game-folder> --patch <name> [--patch <name> ...]
railroads-companion apply <game-folder> --profile <name>
railroads-companion restore <game-folder>
railroads-companion launch <game-folder>
railroads-companion patch <input.exe> <output.exe> [--profile <name>]
```

`apply` regenerates the requested combination from the verified pristine backup; it does not incrementally modify an already patched executable. At least one `--patch` or one `--profile` is required. Use `restore` to remove all patches. The legacy `patch` command remains non-destructive and writes a separate output file.

### Independent patches

| Patch               | Status       | Purpose                                                                         |
| ------------------- | ------------ | ------------------------------------------------------------------------------- |
| `laa`               | Patch engine | Enables Large Address Aware without changing game code                          |
| `memory-threshold`  | Experimental | Changes three reaper threshold branches while preserving the original allocator |
| `ripple-cleanup`    | Experimental | Cleans up existing bridge ripple effects before rebuilding track visuals        |

### Legacy profiles

| Profile            | Equivalent independent selection | Status       |
| ------------------ | -------------------------------- | ------------ |
| `laa`              | `laa`                            | Patch engine |
| `memory-threshold` | `laa` + `memory-threshold`       | Experimental |
| `ripple-cleanup`   | `laa` + `ripple-cleanup`         | Experimental |
| `combined`         | All three patches                | Experimental |

The legacy profiles preserve their original hashes. The GUI and `--patch` options allow each module to be enabled without implicitly enabling LAA.

## Validation status

Automated tests cover synthetic PE files, backup creation, unknown-executable and invalid-backup refusal, independent selection changes, restoration, and all eight patch combinations. The optional real-binary test verifies the supported Steam executable, legacy hashes, PE checksums, LAA flags, detection, and exact restoration to the pristine bytes.

Windows CI runs formatting, Clippy, tests, and a release build. These checks do not prove Windows GUI behavior, DLL/asset resolution, game startup, or runtime stability. See [the testing guide](docs/testing.md) for the required on-device playtest and [the reverse-engineering notes](docs/reverse-engineering.md) for patch sites and verified hashes.

## Development

Run these commands on Windows:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

Windows is the only supported target; non-Windows builds are rejected explicitly. Release artifacts contain only the companion executable and its checksum, not game executables or assets. Do not commit game binaries, archives, test output, or crash dumps.
