use railroad_patcher::patch::{
    apply_profile, apply_selection, detect_selection, inspect_executable, sha256_hex,
    verify_profile, verify_selection, PatchModule, PatchProfile, PatchSelection,
    SUPPORTED_ORIGINAL_SHA256, SUPPORTED_ORIGINAL_SIZE,
};
use railroad_patcher::pe::PeImage;
use std::fs;

#[test]
#[ignore = "requires RAILROAD_PATCHER_TEST_ORIGINAL to point to the verified Steam RailRoads.exe"]
fn verified_steam_profiles_match_independent_hashes() {
    let path = std::env::var("RAILROAD_PATCHER_TEST_ORIGINAL")
        .expect("set RAILROAD_PATCHER_TEST_ORIGINAL to the verified Steam RailRoads.exe");
    let original = fs::read(path).expect("read the verified original executable");
    assert_eq!(original.len(), SUPPORTED_ORIGINAL_SIZE);
    assert_eq!(sha256_hex(&original), SUPPORTED_ORIGINAL_SHA256);
    assert!(inspect_executable(&original).unwrap().supported_original);

    for profile in PatchProfile::ALL {
        let output = apply_profile(&original, profile).unwrap();
        assert_eq!(output.len(), SUPPORTED_ORIGINAL_SIZE);
        assert_eq!(sha256_hex(&output), profile.expected_sha256());
        assert_eq!(
            verify_profile(&original, &output, profile).unwrap(),
            profile.expected_sha256()
        );
        assert!(PeImage::parse(&output)
            .unwrap()
            .is_large_address_aware(&output)
            .unwrap());
    }

    for bits in 0..8 {
        let selection = PatchSelection::from_bits(bits);
        let output = apply_selection(&original, selection).unwrap();
        assert_eq!(output.len(), SUPPORTED_ORIGINAL_SIZE);
        assert_eq!(
            detect_selection(&original, &output).unwrap(),
            Some(selection),
            "selection {:02x} was not detected",
            selection.bits()
        );
        assert_eq!(
            verify_selection(&original, &output, selection).unwrap(),
            sha256_hex(&output)
        );
        assert_eq!(
            PeImage::parse(&output)
                .unwrap()
                .is_large_address_aware(&output)
                .unwrap(),
            selection.contains(PatchModule::Laa),
            "unexpected LAA state for selection {:02x}",
            selection.bits()
        );
        assert_eq!(
            apply_selection(&original, PatchSelection::NONE).unwrap(),
            original,
            "NONE did not reproduce the pristine executable"
        );
    }
}
