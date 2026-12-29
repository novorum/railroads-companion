use railroads_companion::patch::{
    apply_profile, inspect_executable, sha256_hex, verify_profile, PatchProfile,
    SUPPORTED_ORIGINAL_SHA256, SUPPORTED_ORIGINAL_SIZE,
};
use railroads_companion::pe::PeImage;
use std::fs;

#[test]
#[ignore = "requires RAILROADS_TEST_ORIGINAL to point to the verified Steam RailRoads.exe"]
fn verified_steam_profiles_match_independent_hashes() {
    let path = std::env::var("RAILROADS_TEST_ORIGINAL")
        .expect("set RAILROADS_TEST_ORIGINAL to the verified Steam RailRoads.exe");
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
}
