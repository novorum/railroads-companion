# Testing guide

## Automated checks

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo clippy --target x86_64-pc-windows-gnu --all-targets -- -D warnings
cargo check --target x86_64-pc-windows-gnu
```

The default suite uses synthetic PE fixtures and does not need game files. The real-binary integration test is ignored by default.

## Verified Steam executable test

Set `RAILROADS_TEST_ORIGINAL` to a legal copy of the supported original executable, then run:

```powershell
$env:RAILROADS_TEST_ORIGINAL = "C:\path\to\RailRoads.exe"
cargo test --test verified_steam -- --ignored --nocapture
```

The test checks the original size and hash, applies every profile, verifies every output hash, and validates every PE checksum and LAA flag. Expected hashes are listed in [the reverse-engineering notes](reverse-engineering.md).

Do not commit the executable, test output, archives, or crash dumps.

## Required Windows playtest

The sandbox checks cannot validate GUI behavior, DLL/asset resolution, or game stability. Perform these tests on Windows 11 with a standard, non-elevated user:

1. Start Steam and confirm the supported original hash with `railroads-companion inspect`.
2. Open the GUI without arguments and test Steam detection and manual folder entry.
3. Select `laa`, choose **Play**, and confirm that the process starts from the per-user cache.
4. Confirm that the original executable's hash is unchanged.
5. Play a normal session and test saving and loading.
6. Choose **Launch original** and confirm that it bypasses the patched copy.
7. Test each experimental profile separately; do not begin with `combined`.
8. For ripple testing, repeatedly build, split, delete, and rebuild bridges and watch for missing effects or rendering artifacts.
9. For memory testing, record private memory usage during a long session and compare it with LAA-only behavior.
10. Test custom maps and the editor before considering either experimental profile stable.
11. Close the game, delete only the per-user cache if desired, and repeat to test regeneration.

If the patched process cannot find DLLs or assets, the per-user executable-plus-working-directory shim is insufficient. Implement and test a per-user shadow folder before release; do not respond by requiring elevation or modifying the original installation.

## Release gate

A profile may leave experimental status only after reproducible patch verification and successful on-device testing show no new crashes, missing assets, rendering artifacts, or save-game problems.
