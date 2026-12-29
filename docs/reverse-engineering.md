# Reverse-engineering notes

## Method and baseline

The analysis compared three binaries without redistributing them:

1. The original Steam v1.100 executable archived in `ageekhere/Definitive-SMR-Launcher`.
2. The intermediate memory-patch revision `77441e5` in `marcnewton/Sid-Meier-s-Railroads`.
3. The current ripple-patch revision `f292a4f` in that repository.

The original and current published hashes matched the hotfix project's documentation. Disassembly used `objdump`; independent PE checksum verification used Python `pefile`.

| Binary                    | SHA-256                                                            |
| ------------------------- | ------------------------------------------------------------------ |
| Original                  | `f487ecea6ede2f5bb42639b70c8aee32da9e8f6b9c3ab4e3ef8f8946efbc414f` |
| Intermediate memory patch | `103932d9655e60f583758291eab3ebd575a0121cd4cebe764570844803edb0a7` |
| Published full patch      | `6b0b839f0082c59eb4e49907e852b191d8d579776bb4a35309947a2e156a953a` |

Original → full patch changes 733 byte values across 26 ranges. The intermediate memory revision accounts for 599 differing bytes.

## Confirmed behavior

- The LAA flag changes COFF characteristics from `0x010f` to `0x012f`.
- Vertex and index buffers are created with `D3DPOOL_MANAGED`.
- Cached buffers are reused only for an exact rounded-size match.
- `TrackRenderer::Reap` is called every 200 frames at VA `0x008c21b3`.
- States `5`, `6`, `7`, and `8` age into the exact-size cache; state `9` represents released buffers available for recreation.
- The original reaper uses exact-equality checks at three thresholds, allowing cleanup to be skipped after a pointer moves below the threshold.
- The ripple helper closely matches the game's own track-deletion path, including its visitor layout and effect kill flag.
- The ripple code cave is 146 bytes of zero-filled padding, and the updated section size and PE checksum are correct.

## Why the published memory rewrite is excluded

The published memory patch replaces VA `0x006aee57..0x006af0b4`. Its VB/IB free-stack rebuild preserves only states `2` and `9`.

The original allocator also depends on states `5`, `6`, `7`, and `8`. The replacement can therefore leave allocated buffers outside the free stack and prevent their later release or reuse. This is a concrete cache-loss risk, so neither the published executable nor its 599-byte replacement is included here.

## Implemented patch sites

| Module                    | File offset |           VA | Original → replacement                        |
| ------------------------- | ----------: | -----------: | --------------------------------------------- |
| LAA                       |     `0x14e` |            — | `0f` → `2f`                                   |
| Vertex-buffer threshold   |  `0x2aeea0` | `0x006aee9f` | `85` → `87` (`JNE` → `JA`)                    |
| Index-buffer threshold    |  `0x2aef8f` | `0x006aef8e` | `85` → `87` (`JNE` → `JA`)                    |
| Shader-constant threshold |  `0x2af050` | `0x006af050` | `75` → `77` (`JNE` → `JA`)                    |
| Ripple hook               |  `0x496ee0` | `0x00896ee0` | Six-byte original instruction → call plus NOP |
| Ripple helper             |  `0x5de720` | `0x009de720` | 146 zero bytes → cleanup helper               |
| `.text` virtual size      |     `0x238` |            — | `0x005dd71d` → `0x005dd800`                   |
| PE checksum               |     `0x190` |            — | Recomputed after all selected changes         |

The memory-threshold module preserves the original allocator and changes only the three branch conditions. It is a static candidate, not a proven runtime fix.

The ripple hook's original bytes are `8b 83 7c 01 00 00`; its replacement is `e8 3b 78 14 00 90`. The helper bytes are held in `src/patch.rs` with exact original-byte guards.

## Independent selections and legacy profiles

The patcher represents LAA, memory-threshold, and ripple-cleanup as independent bits. It can generate and detect all eight combinations from the verified pristine original, including the empty selection, which returns the original bytes exactly. Applying a new selection always starts from that pristine original rather than modifying an already patched executable, so unchecking one module reverts only that module.

The four legacy profiles remain available for compatibility with the non-destructive `patch` command and its established output hashes. `memory-threshold` and `ripple-cleanup` legacy profiles implicitly include LAA; the GUI and repeated `--patch` options do not implicitly enable it.

## Verified output hashes

| Profile            | SHA-256                                                            |
| ------------------ | ------------------------------------------------------------------ |
| `laa`              | `a45a0c980948529f1bf192655b96952c6d6b0e2f23b0a0c075866d23edfd462f` |
| `memory-threshold` | `38db1fa4dc8bfd6406ba2f4e57489c4d5e73b1643925ad612628d84ac30f4d34` |
| `ripple-cleanup`   | `d2783c9eac5b03d1db0e0c67684e8f640c4700408b7c67b26f21f8f9bb8065fb` |
| `combined`         | `79f873704d38b80fb68b9e70bae5ba78682a8290c5c5e9f144eca92762ec73da` |

These hashes establish reproducibility only. They do not establish runtime safety or stability.
