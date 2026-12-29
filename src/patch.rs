use crate::pe::{checksum, read_u32, write_checksum, PeImage};
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::str::FromStr;

pub const SUPPORTED_ORIGINAL_SIZE: usize = 7_669_736;
pub const SUPPORTED_ORIGINAL_SHA256: &str =
    "f487ecea6ede2f5bb42639b70c8aee32da9e8f6b9c3ab4e3ef8f8946efbc414f";
pub const LAA_SHA256: &str = "a45a0c980948529f1bf192655b96952c6d6b0e2f23b0a0c075866d23edfd462f";
pub const MEMORY_THRESHOLD_SHA256: &str =
    "38db1fa4dc8bfd6406ba2f4e57489c4d5e73b1643925ad612628d84ac30f4d34";
pub const RIPPLE_CLEANUP_SHA256: &str =
    "d2783c9eac5b03d1db0e0c67684e8f640c4700408b7c67b26f21f8f9bb8065fb";
pub const COMBINED_SHA256: &str =
    "79f873704d38b80fb68b9e70bae5ba78682a8290c5c5e9f144eca92762ec73da";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PatchModule {
    Laa,
    MemoryThreshold,
    RippleCleanup,
}

impl PatchModule {
    pub const ALL: [Self; 3] = [Self::Laa, Self::MemoryThreshold, Self::RippleCleanup];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Laa => "laa",
            Self::MemoryThreshold => "memory-threshold",
            Self::RippleCleanup => "ripple-cleanup",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Laa => "Large Address Aware (stable)",
            Self::MemoryThreshold => "Minimal reaper threshold changes (experimental)",
            Self::RippleCleanup => "Bridge ripple cleanup (experimental)",
        }
    }

    pub fn is_experimental(self) -> bool {
        self != Self::Laa
    }

    fn bit(self) -> u8 {
        match self {
            Self::Laa => 1,
            Self::MemoryThreshold => 2,
            Self::RippleCleanup => 4,
        }
    }
}

impl FromStr for PatchModule {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "laa" => Ok(Self::Laa),
            "memory-threshold" => Ok(Self::MemoryThreshold),
            "ripple-cleanup" => Ok(Self::RippleCleanup),
            _ => Err(Error::InvalidArgument(format!(
                "unknown patch {value:?}; expected laa, memory-threshold, or ripple-cleanup"
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PatchSelection(u8);

impl PatchSelection {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(7);

    pub fn from_bits(bits: u8) -> Self {
        Self(bits & 7)
    }

    pub fn bits(self) -> u8 {
        self.0
    }

    pub fn contains(self, module: PatchModule) -> bool {
        self.0 & module.bit() != 0
    }

    pub fn with(self, module: PatchModule, enabled: bool) -> Self {
        if enabled {
            Self(self.0 | module.bit())
        } else {
            Self(self.0 & !module.bit())
        }
    }

    pub fn is_experimental(self) -> bool {
        self.0 & 6 != 0
    }

    pub fn description(self) -> String {
        let names: Vec<&str> = PatchModule::ALL
            .into_iter()
            .filter(|module| self.contains(*module))
            .map(PatchModule::as_str)
            .collect();
        if names.is_empty() {
            "none (original)".into()
        } else {
            names.join(" + ")
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PatchProfile {
    Laa,
    MemoryThreshold,
    RippleCleanup,
    Combined,
}

impl PatchProfile {
    pub const ALL: [Self; 4] = [
        Self::Laa,
        Self::MemoryThreshold,
        Self::RippleCleanup,
        Self::Combined,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Laa => "laa",
            Self::MemoryThreshold => "memory-threshold",
            Self::RippleCleanup => "ripple-cleanup",
            Self::Combined => "combined",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Laa => "Large Address Aware (stable)",
            Self::MemoryThreshold => "Minimal reaper threshold changes (experimental)",
            Self::RippleCleanup => "Bridge ripple cleanup (experimental)",
            Self::Combined => "Memory threshold and ripple cleanup (experimental)",
        }
    }

    pub fn is_experimental(self) -> bool {
        self != Self::Laa
    }

    pub fn expected_sha256(self) -> &'static str {
        match self {
            Self::Laa => LAA_SHA256,
            Self::MemoryThreshold => MEMORY_THRESHOLD_SHA256,
            Self::RippleCleanup => RIPPLE_CLEANUP_SHA256,
            Self::Combined => COMBINED_SHA256,
        }
    }

    pub fn selection(self) -> PatchSelection {
        match self {
            Self::Laa => PatchSelection::NONE.with(PatchModule::Laa, true),
            Self::MemoryThreshold => PatchSelection::NONE
                .with(PatchModule::Laa, true)
                .with(PatchModule::MemoryThreshold, true),
            Self::RippleCleanup => PatchSelection::NONE
                .with(PatchModule::Laa, true)
                .with(PatchModule::RippleCleanup, true),
            Self::Combined => PatchSelection::ALL,
        }
    }
}

impl FromStr for PatchProfile {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "laa" => Ok(Self::Laa),
            "memory-threshold" => Ok(Self::MemoryThreshold),
            "ripple-cleanup" => Ok(Self::RippleCleanup),
            "combined" => Ok(Self::Combined),
            _ => Err(Error::InvalidArgument(format!(
                "unknown profile {value:?}; expected laa, memory-threshold, ripple-cleanup, or combined"
            ))),
        }
    }
}

#[derive(Clone, Copy)]
struct Patch {
    name: &'static str,
    offset: usize,
    expected: &'static [u8],
    replacement: &'static [u8],
}

const LAA: Patch = Patch {
    name: "LAA characteristics",
    offset: 0x14e,
    expected: &[0x0f],
    replacement: &[0x2f],
};

const MEMORY_BRANCHES: [Patch; 3] = [
    Patch {
        name: "vertex-buffer threshold",
        offset: 0x2aeea0,
        expected: &[0x85],
        replacement: &[0x87],
    },
    Patch {
        name: "index-buffer threshold",
        offset: 0x2aef8f,
        expected: &[0x85],
        replacement: &[0x87],
    },
    Patch {
        name: "shader-constant threshold",
        offset: 0x2af050,
        expected: &[0x75],
        replacement: &[0x77],
    },
];

const RIPPLE_HOOK: Patch = Patch {
    name: "ripple cleanup hook",
    offset: 0x496ee0,
    expected: &[0x8b, 0x83, 0x7c, 0x01, 0x00, 0x00],
    replacement: &[0xe8, 0x3b, 0x78, 0x14, 0x00, 0x90],
};

const RIPPLE_HELPER: Patch = Patch {
    name: "ripple cleanup helper",
    offset: 0x5de720,
    expected: &[0u8; 146],
    replacement: &RIPPLE_HELPER_BYTES,
};

const TEXT_VIRTUAL_SIZE: Patch = Patch {
    name: "text virtual size",
    offset: 0x238,
    expected: &[0x1d, 0xd7, 0x5d, 0x00],
    replacement: &[0x00, 0xd8, 0x5d, 0x00],
};

const RIPPLE_HELPER_BYTES: [u8; 146] = [
    0x51, 0x52, 0x56, 0x57, 0x83, 0xec, 0x20, 0x8b, 0xb3, 0x8c, 0x01, 0x00, 0x00, 0x8b, 0xbb, 0x90,
    0x01, 0x00, 0x00, 0x3b, 0xf7, 0x74, 0x6d, 0x33, 0xc0, 0x89, 0x44, 0x24, 0x04, 0x89, 0x44, 0x24,
    0x08, 0x89, 0x44, 0x24, 0x0c, 0x89, 0x44, 0x24, 0x10, 0x89, 0x44, 0x24, 0x18, 0x89, 0x44, 0x24,
    0x1c, 0x8b, 0x06, 0x85, 0xc0, 0x74, 0x3a, 0xc7, 0x40, 0x0c, 0x01, 0x00, 0x00, 0x00, 0x8b, 0x50,
    0x08, 0x85, 0xd2, 0x74, 0x2c, 0x8b, 0x42, 0x04, 0x85, 0xc0, 0x74, 0x25, 0xc7, 0x04, 0x24, 0x6c,
    0xe1, 0xa1, 0x00, 0xc6, 0x44, 0x24, 0x10, 0x01, 0xc7, 0x44, 0x24, 0x14, 0x04, 0x00, 0x00, 0x00,
    0x8d, 0x0c, 0x24, 0x6a, 0x00, 0x6a, 0x00, 0x51, 0x50, 0xe8, 0xd2, 0xf9, 0xab, 0xff, 0x83, 0xc4,
    0x10, 0x83, 0xc6, 0x04, 0x3b, 0xf7, 0x72, 0xb9, 0x8b, 0x83, 0x8c, 0x01, 0x00, 0x00, 0x89, 0x83,
    0x90, 0x01, 0x00, 0x00, 0x83, 0xc4, 0x20, 0x5f, 0x5e, 0x5a, 0x59, 0x8b, 0x83, 0x7c, 0x01, 0x00,
    0x00, 0xc3,
];

const RIPPLE_PATCHES: [Patch; 3] = [RIPPLE_HOOK, RIPPLE_HELPER, TEXT_VIRTUAL_SIZE];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Inspection {
    pub size: usize,
    pub sha256: String,
    pub supported_original: bool,
    pub large_address_aware: bool,
    pub image_base: u32,
    pub section_count: usize,
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut output = String::with_capacity(64);
    for byte in digest {
        output.push_str(&format!("{byte:02x}"));
    }
    output
}

pub fn inspect_executable(data: &[u8]) -> Result<Inspection> {
    let pe = PeImage::parse(data)?;
    let sha256 = sha256_hex(data);
    Ok(Inspection {
        size: data.len(),
        supported_original: data.len() == SUPPORTED_ORIGINAL_SIZE
            && sha256 == SUPPORTED_ORIGINAL_SHA256,
        large_address_aware: pe.is_large_address_aware(data)?,
        sha256,
        image_base: pe.image_base(),
        section_count: pe.sections().len(),
    })
}

pub fn apply_profile(original: &[u8], profile: PatchProfile) -> Result<Vec<u8>> {
    apply_selection(original, profile.selection())
}

#[cfg(test)]
fn apply_profile_with_baseline(
    original: &[u8],
    profile: PatchProfile,
    expected_size: usize,
    expected_hash: &str,
) -> Result<Vec<u8>> {
    apply_selection_with_baseline(original, profile.selection(), expected_size, expected_hash)
}

pub fn apply_selection(original: &[u8], selection: PatchSelection) -> Result<Vec<u8>> {
    apply_selection_with_baseline(
        original,
        selection,
        SUPPORTED_ORIGINAL_SIZE,
        SUPPORTED_ORIGINAL_SHA256,
    )
}

pub(crate) fn apply_selection_with_baseline(
    original: &[u8],
    selection: PatchSelection,
    expected_size: usize,
    expected_hash: &str,
) -> Result<Vec<u8>> {
    let pe = validated_pe(original, expected_size, expected_hash)?;
    apply_validated(original, selection, &pe)
}

fn apply_validated(original: &[u8], selection: PatchSelection, pe: &PeImage) -> Result<Vec<u8>> {
    if selection == PatchSelection::NONE {
        return Ok(original.to_vec());
    }
    verify_virtual_addresses(pe, original, selection)?;
    let mut output = original.to_vec();
    for patch in patches_for(selection) {
        let end = patch
            .offset
            .checked_add(patch.expected.len())
            .ok_or_else(|| Error::InvalidOutput("patch offset overflow".into()))?;
        if output.get(patch.offset..end) != Some(patch.expected) {
            return Err(Error::PatchMismatch {
                patch: patch.name,
                offset: patch.offset,
            });
        }
        output[patch.offset..end].copy_from_slice(patch.replacement);
    }
    write_checksum(&mut output, pe.checksum_offset())?;
    Ok(output)
}

fn validated_pe(original: &[u8], expected_size: usize, expected_hash: &str) -> Result<PeImage> {
    let actual_hash = sha256_hex(original);
    if original.len() != expected_size || actual_hash != expected_hash {
        return Err(Error::UnsupportedExecutable(format!(
            "expected size {expected_size} and SHA-256 {expected_hash}, got size {} and SHA-256 {actual_hash}",
            original.len()
        )));
    }
    PeImage::parse(original)
}

pub(crate) fn validate_original_with_baseline(
    original: &[u8],
    expected_size: usize,
    expected_hash: &str,
) -> Result<()> {
    validated_pe(original, expected_size, expected_hash).map(|_| ())
}

pub fn validate_original(original: &[u8]) -> Result<()> {
    validate_original_with_baseline(original, SUPPORTED_ORIGINAL_SIZE, SUPPORTED_ORIGINAL_SHA256)
}

pub fn verify_profile(original: &[u8], patched: &[u8], profile: PatchProfile) -> Result<String> {
    verify_selection(original, patched, profile.selection())
}

#[cfg(test)]
fn verify_profile_with_baseline(
    original: &[u8],
    patched: &[u8],
    profile: PatchProfile,
    expected_size: usize,
    expected_hash: &str,
) -> Result<String> {
    verify_selection_with_baseline(
        original,
        patched,
        profile.selection(),
        expected_size,
        expected_hash,
    )
}

pub fn verify_selection(
    original: &[u8],
    patched: &[u8],
    selection: PatchSelection,
) -> Result<String> {
    verify_selection_with_baseline(
        original,
        patched,
        selection,
        SUPPORTED_ORIGINAL_SIZE,
        SUPPORTED_ORIGINAL_SHA256,
    )
}

pub(crate) fn verify_selection_with_baseline(
    original: &[u8],
    patched: &[u8],
    selection: PatchSelection,
    expected_size: usize,
    expected_hash: &str,
) -> Result<String> {
    let expected =
        apply_selection_with_baseline(original, selection, expected_size, expected_hash)?;
    if patched != expected {
        return Err(Error::InvalidOutput(format!(
            "bytes do not match the {} selection",
            selection.description()
        )));
    }
    if selection != PatchSelection::NONE {
        let pe = PeImage::parse(patched)?;
        let stored_checksum = read_u32(patched, pe.checksum_offset())?;
        let computed_checksum = checksum(patched, pe.checksum_offset())?;
        if stored_checksum != computed_checksum {
            return Err(Error::InvalidOutput(format!(
                "checksum is {stored_checksum:#x}, expected {computed_checksum:#x}"
            )));
        }
    }
    Ok(sha256_hex(patched))
}

pub fn detect_selection(original: &[u8], candidate: &[u8]) -> Result<Option<PatchSelection>> {
    detect_selection_with_baseline(
        original,
        candidate,
        SUPPORTED_ORIGINAL_SIZE,
        SUPPORTED_ORIGINAL_SHA256,
    )
}

pub(crate) fn detect_selection_with_baseline(
    original: &[u8],
    candidate: &[u8],
    expected_size: usize,
    expected_hash: &str,
) -> Result<Option<PatchSelection>> {
    let pe = validated_pe(original, expected_size, expected_hash)?;
    if candidate.len() != original.len() {
        return Ok(None);
    }
    for bits in 0..8 {
        let selection = PatchSelection::from_bits(bits);
        if candidate == apply_validated(original, selection, &pe)? {
            return Ok(Some(selection));
        }
    }
    Ok(None)
}

fn patches_for(selection: PatchSelection) -> Vec<Patch> {
    let mut patches = Vec::new();
    if selection.contains(PatchModule::Laa) {
        patches.push(LAA);
    }
    if selection.contains(PatchModule::MemoryThreshold) {
        patches.extend(MEMORY_BRANCHES);
    }
    if selection.contains(PatchModule::RippleCleanup) {
        patches.extend(RIPPLE_PATCHES);
    }
    patches
}

fn verify_virtual_addresses(pe: &PeImage, data: &[u8], selection: PatchSelection) -> Result<()> {
    let mut addresses = Vec::new();
    if selection.contains(PatchModule::MemoryThreshold) {
        addresses.extend([
            (0x006a_ee9f, 0x2a_ee9f, 6),
            (0x006a_ef8e, 0x2a_ef8e, 6),
            (0x006a_f050, 0x2a_f050, 2),
        ]);
    }
    if selection.contains(PatchModule::RippleCleanup) {
        addresses.extend([(0x0089_6ee0, 0x49_6ee0, 6), (0x009d_e720, 0x5d_e720, 146)]);
    }
    for (virtual_address, expected_offset, length) in addresses {
        let actual_offset = pe.va_to_offset(data, virtual_address, length)?;
        if actual_offset != expected_offset {
            return Err(Error::InvalidPe(format!(
                "VA {virtual_address:#x} maps to {actual_offset:#x}, expected {expected_offset:#x}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn fixture() -> Vec<u8> {
    fn put_u16(data: &mut [u8], offset: usize, value: u16) {
        data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u32(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    let mut data = vec![0u8; 0x60_0000];
    data[0..2].copy_from_slice(b"MZ");
    put_u32(&mut data, 0x3c, 0x138);
    data[0x138..0x13c].copy_from_slice(b"PE\0\0");
    put_u16(&mut data, 0x138 + 6, 1);
    put_u16(&mut data, 0x138 + 20, 0xe0);
    put_u16(&mut data, 0x14e, 0x010f);
    put_u16(&mut data, 0x150, 0x10b);
    put_u32(&mut data, 0x150 + 28, 0x40_0000);
    data[0x230..0x235].copy_from_slice(b".text");
    put_u32(&mut data, 0x238, 0x5d_d71d);
    put_u32(&mut data, 0x23c, 0x1000);
    put_u32(&mut data, 0x240, 0x5d_f000);
    put_u32(&mut data, 0x244, 0x1000);
    data[0x2aeea0] = 0x85;
    data[0x2aef8f] = 0x85;
    data[0x2af050] = 0x75;
    data[0x496ee0..0x496ee6].copy_from_slice(RIPPLE_HOOK.expected);
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pe::read_u16;

    fn apply_fixture(data: &[u8], profile: PatchProfile) -> Result<Vec<u8>> {
        let hash = sha256_hex(data);
        apply_profile_with_baseline(data, profile, data.len(), &hash)
    }

    fn verify_fixture(original: &[u8], patched: &[u8], profile: PatchProfile) -> Result<String> {
        let hash = sha256_hex(original);
        verify_profile_with_baseline(original, patched, profile, original.len(), &hash)
    }

    #[test]
    fn laa_only_sets_the_memory_flag() {
        let original = fixture();
        let output = apply_fixture(&original, PatchProfile::Laa).unwrap();
        let pe = PeImage::parse(&output).unwrap();
        assert!(pe.is_large_address_aware(&output).unwrap());
        assert_eq!(output[0x2aeea0], 0x85);
        assert_eq!(output[0x496ee0], RIPPLE_HOOK.expected[0]);
        assert_eq!(
            verify_fixture(&original, &output, PatchProfile::Laa).unwrap(),
            sha256_hex(&output)
        );
    }

    #[test]
    fn memory_profile_changes_only_the_three_branches() {
        let original = fixture();
        let output = apply_fixture(&original, PatchProfile::MemoryThreshold).unwrap();
        assert_eq!(output[0x2aeea0], 0x87);
        assert_eq!(output[0x2aef8f], 0x87);
        assert_eq!(output[0x2af050], 0x77);
        assert_eq!(&output[0x496ee0..0x496ee6], RIPPLE_HOOK.expected);
        assert!(output[0x5de720..0x5de7b2].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn ripple_profile_installs_the_hook_helper_and_section_size() {
        let original = fixture();
        let output = apply_fixture(&original, PatchProfile::RippleCleanup).unwrap();
        assert_eq!(&output[0x496ee0..0x496ee6], RIPPLE_HOOK.replacement);
        assert_eq!(output[0x5de720..0x5de7b2], RIPPLE_HELPER_BYTES);
        assert_eq!(read_u32(&output, 0x238).unwrap(), 0x5d_d800);
        assert_eq!(output[0x2aeea0], 0x85);
    }

    #[test]
    fn combined_profile_applies_both_experimental_modules() {
        let original = fixture();
        let output = apply_fixture(&original, PatchProfile::Combined).unwrap();
        assert_eq!(output[0x2aeea0], 0x87);
        assert_eq!(&output[0x496ee0..0x496ee6], RIPPLE_HOOK.replacement);
        assert_eq!(
            verify_fixture(&original, &output, PatchProfile::Combined).unwrap(),
            sha256_hex(&output)
        );
    }

    #[test]
    fn rejects_an_unsupported_baseline_hash() {
        let original = fixture();
        let error = apply_profile_with_baseline(&original, PatchProfile::Laa, original.len(), "00")
            .unwrap_err();
        assert!(matches!(error, Error::UnsupportedExecutable(_)));
    }

    #[test]
    fn rejects_unexpected_original_bytes_even_with_a_matching_hash() {
        let mut original = fixture();
        original[0x2aeea0] = 0x90;
        let hash = sha256_hex(&original);
        let error = apply_profile_with_baseline(
            &original,
            PatchProfile::MemoryThreshold,
            original.len(),
            &hash,
        )
        .unwrap_err();
        assert!(matches!(
            error,
            Error::PatchMismatch {
                offset: 0x2aeea0,
                ..
            }
        ));
    }

    #[test]
    fn verification_rejects_a_single_unexpected_change() {
        let original = fixture();
        let mut output = apply_fixture(&original, PatchProfile::Laa).unwrap();
        output[0x1000] ^= 1;
        assert!(verify_fixture(&original, &output, PatchProfile::Laa).is_err());
    }

    #[test]
    fn parses_the_fixture_characteristics() {
        let original = fixture();
        let pe = PeImage::parse(&original).unwrap();
        assert_eq!(read_u16(&original, 0x14e).unwrap(), 0x010f);
        assert_eq!(pe.image_base(), 0x40_0000);
        assert_eq!(pe.sections().len(), 1);
    }

    #[test]
    fn independent_selections_are_detectable_and_reversible() {
        let original = fixture();
        let hash = sha256_hex(&original);
        for bits in 0..8 {
            let selection = PatchSelection::from_bits(bits);
            let output =
                apply_selection_with_baseline(&original, selection, original.len(), &hash).unwrap();
            assert_eq!(
                detect_selection_with_baseline(&original, &output, original.len(), &hash).unwrap(),
                Some(selection)
            );
            assert_eq!(
                verify_selection_with_baseline(
                    &original,
                    &output,
                    selection,
                    original.len(),
                    &hash,
                )
                .unwrap(),
                sha256_hex(&output)
            );
            assert_eq!(
                apply_selection_with_baseline(
                    &original,
                    PatchSelection::NONE,
                    original.len(),
                    &hash
                )
                .unwrap(),
                original
            );
        }
    }

    #[test]
    fn detection_rejects_an_unrecognized_executable() {
        let original = fixture();
        let hash = sha256_hex(&original);
        let mut candidate =
            apply_selection_with_baseline(&original, PatchSelection::ALL, original.len(), &hash)
                .unwrap();
        candidate[0x1000] ^= 1;
        assert_eq!(
            detect_selection_with_baseline(&original, &candidate, original.len(), &hash).unwrap(),
            None
        );
    }
}
