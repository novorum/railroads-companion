# Testing guide

Railroads Companion supports Windows only. Run the automated checks on Windows with stable Rust:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

The default suite uses synthetic PE fixtures and does not need game files. It covers patch generation and detection, all eight independent selections, backup creation and retention, independent revert, restoration, unknown-executable refusal, and invalid-backup refusal. The real-binary integration test is ignored by default.

## Verified Steam executable test

Set `RAILROADS_TEST_ORIGINAL` to a legal copy of the supported pristine executable, then run:

```powershell
$env:RAILROADS_TEST_ORIGINAL = "C:\path\to\RailRoads.exe"
cargo test --locked --test verified_steam -- --ignored --nocapture
```

The test checks the original size and SHA-256, verifies the four legacy profile hashes, generates and detects all eight independent patch selections, validates PE checksums and LAA flags, and confirms that the empty selection reproduces the pristine bytes exactly. Expected legacy hashes are listed in [the reverse-engineering notes](reverse-engineering.md).

Do not commit the executable, test output, archives, backups, or crash dumps.

## Required Windows 11 playtest

Cross-compilation and automated tests cannot validate the Win32 layout, Windows file replacement, DLL/asset resolution, game startup, or stability. Perform these tests on Windows 11, first with a standard non-elevated user:

1. Start Steam and confirm the supported original size and hash with `railroads-companion inspect`.
2. Open the GUI without arguments. Test Steam detection, manual folder entry, **Refresh**, control alignment, and readable status/error text.
3. Confirm that **Launch game** starts the executable from the game folder without requesting elevation. A reported process ID alone is not proof of successful game startup; confirm that the game actually reaches its menu.
4. Close the game. Select only `laa`, choose **Apply selected**, and confirm that `RailRoads.exe.railroads-companion-backup` is created beside the executable and matches the supported pristine SHA-256.
5. Confirm that the patched executable has the expected hash and that **Launch game** starts it from the game folder. Play a normal session and test saving and loading.
6. Close the game. Enable each experimental patch independently, applying and launching one at a time rather than starting with all patches enabled.
7. Starting from all patches enabled, uncheck one patch at a time and choose **Apply selected**. After each application, confirm that only the requested module is removed, the other selections remain, and the backup hash is unchanged.
8. Choose **Restore original**. Confirm that the executable exactly matches the pristine hash and that the backup remains available for another apply/restore cycle.
9. Test an unrecognized executable and an invalid backup in a disposable copy of the game folder. Confirm that Apply, Restore, and Launch refuse them without overwriting either file.
10. Test a game folder where your user lacks write permission. Confirm that Apply and Restore report the Windows error, do not request elevation automatically, and do not damage the executable or backup. If the folder is protected, administrator rights or a permission change may be required for patching; launching still does not require elevation.
11. For ripple testing, repeatedly build, split, delete, and rebuild bridges and watch for missing effects or rendering artifacts.
12. For memory testing, record private memory usage during a long session and compare it with LAA-only behavior.
13. Test custom maps and the editor before considering either experimental patch stable.

If the game does not start, record the executable path, working directory, SHA-256, Windows error text, and whether the process exits immediately. Do not claim that the in-place approach fixes startup until this playtest confirms it.

## Release gate

A patch may leave experimental status only after reproducible binary verification and successful on-device testing show no new crashes, missing assets, rendering artifacts, startup failures, or save-game problems. No release should be described as runtime-validated until that testing has actually been performed.
