use crate::patch::{
    apply_profile, apply_selection_with_baseline, detect_selection_with_baseline, sha256_hex,
    validate_original_with_baseline, verify_profile, verify_selection_with_baseline, PatchProfile,
    PatchSelection, SUPPORTED_ORIGINAL_SHA256, SUPPORTED_ORIGINAL_SIZE,
};
use crate::{Error, Result};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

const STEAM_APP_ID: u32 = 7600;
pub const BACKUP_FILE_NAME: &str = "RailRoads.exe.railroad-patcher-backup";
const COMPATIBILITY_BACKUP_FILE_NAME: &str = "RailRoads.exe.railroads-companion-backup";

#[derive(Clone, Debug)]
pub struct InstallationStatus {
    pub game_dir: PathBuf,
    pub executable: PathBuf,
    pub backup: PathBuf,
    pub current_sha256: String,
    pub backup_sha256: Option<String>,
    pub original_sha256: Option<String>,
    pub selection: Option<PatchSelection>,
    pub backup_exists: bool,
    pub backup_valid: bool,
}

impl InstallationStatus {
    pub fn is_ready(&self) -> bool {
        self.original_sha256.is_some()
            && self.selection.is_some()
            && (!self.backup_exists || self.backup_valid)
    }

    pub fn can_restore(&self) -> bool {
        self.backup_exists && self.backup_valid && self.selection.is_some()
    }
}

#[derive(Clone, Debug)]
pub struct PatchReport {
    pub executable: PathBuf,
    pub backup: PathBuf,
    pub sha256: String,
    pub selection: PatchSelection,
    pub backup_created: bool,
    pub changed: bool,
}

#[derive(Clone, Debug)]
pub struct LaunchReport {
    pub executable: PathBuf,
    pub working_directory: PathBuf,
    pub sha256: String,
    pub process_id: u32,
    pub selection: PatchSelection,
}

#[derive(Clone, Debug)]
struct Installation {
    status: InstallationStatus,
    original: Option<Vec<u8>>,
    current: Vec<u8>,
}

pub fn detect_steam_game() -> Result<Option<PathBuf>> {
    let Ok(steam) = steamlocate::locate() else {
        return Ok(None);
    };
    let Ok(Some((app, library))) = steam.find_app(STEAM_APP_ID) else {
        return Ok(None);
    };
    let path = library.resolve_app_dir(&app);
    if path.join("RailRoads.exe").is_file() {
        Ok(Some(path))
    } else {
        Ok(None)
    }
}

pub fn validate_game_dir(game_dir: &Path) -> Result<PathBuf> {
    let executable = game_dir.join("RailRoads.exe");
    if !executable.is_file() {
        return Err(Error::GameNotFound(format!(
            "{} does not contain RailRoads.exe",
            game_dir.display()
        )));
    }
    Ok(fs::canonicalize(game_dir)?)
}

pub fn inspect_installation(game_dir: &Path) -> Result<InstallationStatus> {
    inspect_installation_with_baseline(game_dir, SUPPORTED_ORIGINAL_SIZE, SUPPORTED_ORIGINAL_SHA256)
}

fn inspect_installation_with_baseline(
    game_dir: &Path,
    expected_size: usize,
    expected_hash: &str,
) -> Result<InstallationStatus> {
    Ok(read_installation(game_dir, expected_size, expected_hash)?.status)
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn read_installation(
    game_dir: &Path,
    expected_size: usize,
    expected_hash: &str,
) -> Result<Installation> {
    let game_dir = validate_game_dir(game_dir)?;
    let executable = game_dir.join("RailRoads.exe");
    let current_backup = game_dir.join(BACKUP_FILE_NAME);
    let compatibility_backup = game_dir.join(COMPATIBILITY_BACKUP_FILE_NAME);
    let current = fs::read(&executable)?;
    let current_sha256 = sha256_hex(&current);
    let current_data = read_optional(&current_backup)?;
    let compatibility_data = read_optional(&compatibility_backup)?;
    let (backup, backup_data) = match (current_data, compatibility_data) {
        (Some(_), Some(_)) => {
            return Err(Error::InvalidOutput(format!(
                "both {} and {} exist; no files were changed. Remove the duplicate backup manually before continuing",
                current_backup.display(),
                compatibility_backup.display()
            )));
        }
        (Some(data), None) => (current_backup, Some(data)),
        (None, Some(data)) => (compatibility_backup, Some(data)),
        (None, None) => (current_backup, None),
    };
    let backup_exists = backup_data.is_some();
    let backup_sha256 = backup_data.as_ref().map(|data| sha256_hex(data));
    let mut backup_valid = false;
    let mut original = None;
    let mut original_sha256 = None;
    let mut selection = None;

    if let Some(backup_data) = backup_data {
        if validate_original_with_baseline(&backup_data, expected_size, expected_hash).is_ok() {
            backup_valid = true;
            original_sha256 = Some(sha256_hex(&backup_data));
            selection = detect_selection_with_baseline(
                &backup_data,
                &current,
                expected_size,
                expected_hash,
            )?;
            original = Some(backup_data);
        }
    } else if validate_original_with_baseline(&current, expected_size, expected_hash).is_ok() {
        original_sha256 = Some(current_sha256.clone());
        selection = Some(PatchSelection::NONE);
        original = Some(current.clone());
    }

    let status = InstallationStatus {
        game_dir,
        executable,
        backup,
        current_sha256,
        backup_sha256,
        original_sha256,
        selection,
        backup_exists,
        backup_valid,
    };
    Ok(Installation {
        status,
        original,
        current,
    })
}

fn verified_installation(installation: Installation) -> Result<Installation> {
    if installation.status.backup_exists && !installation.status.backup_valid {
        return Err(Error::InvalidOutput(format!(
            "backup {} is not the supported pristine original; no files were changed. Restore or remove the invalid backup manually before continuing",
            installation.status.backup.display()
        )));
    }
    if installation.original.is_none() || installation.status.selection.is_none() {
        return Err(Error::UnsupportedExecutable(format!(
            "current executable SHA-256 {} is not the supported original or a verified patch combination; no files were changed. Restore the original with Steam Verify Integrity or provide a valid backup",
            installation.status.current_sha256
        )));
    }
    Ok(installation)
}

pub fn apply_patches(game_dir: &Path, selection: PatchSelection) -> Result<PatchReport> {
    apply_patches_with_baseline(
        game_dir,
        selection,
        SUPPORTED_ORIGINAL_SIZE,
        SUPPORTED_ORIGINAL_SHA256,
    )
}

fn apply_patches_with_baseline(
    game_dir: &Path,
    selection: PatchSelection,
    expected_size: usize,
    expected_hash: &str,
) -> Result<PatchReport> {
    let installation =
        verified_installation(read_installation(game_dir, expected_size, expected_hash)?)?;
    let original = installation.original.as_deref().ok_or_else(|| {
        Error::UnsupportedExecutable("no verified pristine original is available".into())
    })?;
    let desired = apply_selection_with_baseline(original, selection, expected_size, expected_hash)?;
    if installation.current == desired {
        return Ok(PatchReport {
            executable: installation.status.executable.clone(),
            backup: installation.status.backup.clone(),
            sha256: installation.status.current_sha256.clone(),
            selection,
            backup_created: false,
            changed: false,
        });
    }

    let backup_created = if installation.status.backup_exists {
        false
    } else {
        create_backup(
            &installation.status.backup,
            original,
            expected_size,
            expected_hash,
        )?;
        true
    };
    let hash = write_verified(
        &installation,
        &desired,
        selection,
        expected_size,
        expected_hash,
    )?;
    Ok(PatchReport {
        executable: installation.status.executable.clone(),
        backup: installation.status.backup.clone(),
        sha256: hash,
        selection,
        backup_created,
        changed: true,
    })
}

pub fn restore_original(game_dir: &Path) -> Result<PatchReport> {
    restore_original_with_baseline(game_dir, SUPPORTED_ORIGINAL_SIZE, SUPPORTED_ORIGINAL_SHA256)
}

fn restore_original_with_baseline(
    game_dir: &Path,
    expected_size: usize,
    expected_hash: &str,
) -> Result<PatchReport> {
    let installation = read_installation(game_dir, expected_size, expected_hash)?;
    if installation.status.backup_exists && !installation.status.backup_valid {
        return Err(Error::InvalidOutput(format!(
            "backup {} is not the supported pristine original; no files were changed",
            installation.status.backup.display()
        )));
    }
    if !installation.status.backup_exists
        && installation.status.selection == Some(PatchSelection::NONE)
        && installation.original.is_some()
    {
        return Ok(PatchReport {
            executable: installation.status.executable.clone(),
            backup: installation.status.backup.clone(),
            sha256: installation.status.current_sha256.clone(),
            selection: PatchSelection::NONE,
            backup_created: false,
            changed: false,
        });
    }
    let installation = verified_installation(installation)?;
    if !installation.status.backup_exists {
        return Err(Error::InvalidArgument(
            "no verified backup exists; restore the original with Steam Verify Integrity before patching"
                .into(),
        ));
    }
    let original = installation.original.as_deref().ok_or_else(|| {
        Error::UnsupportedExecutable("no verified pristine original is available".into())
    })?;
    if installation.current.as_slice() == original {
        return Ok(PatchReport {
            executable: installation.status.executable.clone(),
            backup: installation.status.backup.clone(),
            sha256: installation.status.current_sha256.clone(),
            selection: PatchSelection::NONE,
            backup_created: false,
            changed: false,
        });
    }
    let desired = original.to_vec();
    let hash = write_verified(
        &installation,
        &desired,
        PatchSelection::NONE,
        expected_size,
        expected_hash,
    )?;
    Ok(PatchReport {
        executable: installation.status.executable.clone(),
        backup: installation.status.backup.clone(),
        sha256: hash,
        selection: PatchSelection::NONE,
        backup_created: false,
        changed: true,
    })
}

pub fn launch_game(game_dir: &Path) -> Result<LaunchReport> {
    let installation = verified_installation(read_installation(
        game_dir,
        SUPPORTED_ORIGINAL_SIZE,
        SUPPORTED_ORIGINAL_SHA256,
    )?)?;
    let selection = installation.status.selection.ok_or_else(|| {
        Error::UnsupportedExecutable("current patch state is not recognized".into())
    })?;
    spawn_executable(
        &installation.status.executable,
        &installation.status.game_dir,
        installation.status.current_sha256,
        selection,
    )
}

pub fn patch_file(input: &Path, output: &Path, profile: PatchProfile) -> Result<String> {
    let input_absolute = std::path::absolute(input)?;
    let output_absolute = std::path::absolute(output)?;
    if input_absolute == output_absolute {
        return Err(Error::InvalidArgument(
            "input and output must be different for the non-destructive patch command".into(),
        ));
    }
    let original = fs::read(input)?;
    let patched = apply_profile(&original, profile)?;
    let hash = sha256_hex(&patched);
    atomic_write(output, &patched)?;
    if let Err(error) = verify_profile(&original, &fs::read(output)?, profile) {
        let _ = fs::remove_file(output);
        return Err(error);
    }
    Ok(hash)
}

fn create_backup(
    path: &Path,
    original: &[u8],
    expected_size: usize,
    expected_hash: &str,
) -> Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let write_result = file.write_all(original).and_then(|_| file.sync_all());
    drop(file);
    if let Err(error) = write_result {
        let _ = fs::remove_file(path);
        return Err(error.into());
    }
    let verification = (|| -> Result<()> {
        let written = fs::read(path)?;
        if written != original {
            return Err(Error::InvalidOutput(
                "backup bytes differ from the pristine original".into(),
            ));
        }
        validate_original_with_baseline(&written, expected_size, expected_hash)
    })();
    if verification.is_err() {
        let _ = fs::remove_file(path);
    }
    verification
}

fn write_verified(
    installation: &Installation,
    desired: &[u8],
    selection: PatchSelection,
    expected_size: usize,
    expected_hash: &str,
) -> Result<String> {
    let original = installation.original.as_deref().ok_or_else(|| {
        Error::UnsupportedExecutable("no verified pristine original is available".into())
    })?;
    let current = fs::read(&installation.status.executable)?;
    if current.as_slice() != installation.current.as_slice() {
        return Err(Error::UnsupportedExecutable(
            "executable changed while the patcher was running; no files were changed".into(),
        ));
    }
    let backup = fs::read(&installation.status.backup)?;
    if backup != original {
        return Err(Error::InvalidOutput(
            "backup changed while the patcher was running; no files were changed".into(),
        ));
    }

    atomic_write(&installation.status.executable, desired)?;
    let verification = (|| -> Result<()> {
        let actual = fs::read(&installation.status.executable)?;
        verify_selection_with_baseline(original, &actual, selection, expected_size, expected_hash)?;
        Ok(())
    })();
    if let Err(error) = verification {
        let rollback = (|| -> Result<()> {
            atomic_write(&installation.status.executable, &installation.current)?;
            let restored = fs::read(&installation.status.executable)?;
            if restored != installation.current {
                return Err(Error::InvalidOutput(
                    "rollback bytes do not match the prior executable".into(),
                ));
            }
            Ok(())
        })();
        return match rollback {
            Ok(()) => Err(error),
            Err(rollback_error) => Err(Error::InvalidOutput(format!(
                "{error}; rollback also failed: {rollback_error}. Use the verified backup to restore the original manually"
            ))),
        };
    }
    Ok(sha256_hex(desired))
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or_else(|| {
        Error::InvalidArgument(format!("output path {} has no parent", path.display()))
    })?;
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("RailRoads.exe");
    for counter in 0..100u32 {
        let temporary =
            path.with_file_name(format!(".{file_name}.{}.{counter}.tmp", std::process::id()));
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        };
        let result = (|| -> Result<()> {
            file.write_all(data)?;
            file.sync_all()?;
            drop(file);
            replace_file(&temporary, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        return result;
    }
    Err(Error::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not allocate a temporary output file",
    )))
}

fn replace_file(temporary: &Path, destination: &Path) -> Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let temporary = wide(temporary);
    let destination = wide(destination);
    let result = unsafe {
        MoveFileExW(
            temporary.as_ptr(),
            destination.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn spawn_executable(
    executable: &Path,
    working_directory: &Path,
    hash: String,
    selection: PatchSelection,
) -> Result<LaunchReport> {
    let child = Command::new(executable)
        .current_dir(working_directory)
        .spawn()?;
    Ok(LaunchReport {
        executable: executable.to_path_buf(),
        working_directory: working_directory.to_path_buf(),
        sha256: hash,
        process_id: child.id(),
        selection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_hash_constant_has_the_expected_length() {
        assert_eq!(crate::patch::SUPPORTED_ORIGINAL_SHA256.len(), 64);
    }

    #[test]
    fn patch_file_rejects_overwriting_the_input() {
        let root = std::env::temp_dir().join(format!(
            "railroad-patcher-test-{}-{}",
            std::process::id(),
            line!()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("RailRoads.exe");
        fs::write(&path, b"original").unwrap();
        let error = patch_file(&path, &path, PatchProfile::Laa).unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
        assert_eq!(fs::read(&path).unwrap(), b"original");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn atomic_write_replaces_an_existing_file() {
        let root = std::env::temp_dir().join(format!(
            "railroad-patcher-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let path = root.join("output.bin");
        atomic_write(&path, b"first").unwrap();
        atomic_write(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        fs::remove_dir_all(root).unwrap();
    }

    fn installation(root: &Path) -> (Vec<u8>, String) {
        fs::create_dir_all(root).unwrap();
        let original = crate::patch::fixture();
        let hash = sha256_hex(&original);
        fs::write(root.join("RailRoads.exe"), &original).unwrap();
        (original, hash)
    }

    fn apply_fixture(
        root: &Path,
        original: &[u8],
        hash: &str,
        selection: PatchSelection,
    ) -> PatchReport {
        apply_patches_with_baseline(root, selection, original.len(), hash).unwrap()
    }

    #[test]
    fn apply_creates_backup_and_selection_changes_revert_independently() {
        let root = std::env::temp_dir().join(format!(
            "railroad-patcher-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let (original, hash) = installation(&root);
        let all = PatchSelection::ALL;
        let report = apply_fixture(&root, &original, &hash, all);
        assert!(report.backup_created);
        assert!(report.changed);
        assert_eq!(fs::read(root.join(BACKUP_FILE_NAME)).unwrap(), original);
        assert_eq!(
            fs::read(root.join("RailRoads.exe")).unwrap(),
            apply_selection_with_baseline(&original, all, original.len(), &hash).unwrap()
        );

        let laa_only = PatchSelection::NONE.with(crate::patch::PatchModule::Laa, true);
        let report = apply_fixture(&root, &original, &hash, laa_only);
        assert!(!report.backup_created);
        assert!(report.changed);
        assert_eq!(fs::read(root.join(BACKUP_FILE_NAME)).unwrap(), original);
        let current = fs::read(root.join("RailRoads.exe")).unwrap();
        assert_eq!(current[0x14e], 0x2f);
        assert_eq!(current[0x2aeea0], 0x85);
        assert_eq!(
            &current[0x496ee0..0x496ee6],
            &[0x8b, 0x83, 0x7c, 0x01, 0x00, 0x00]
        );

        let restored = restore_original_with_baseline(&root, original.len(), &hash).unwrap();
        assert!(restored.changed);
        assert_eq!(fs::read(root.join("RailRoads.exe")).unwrap(), original);
        assert_eq!(fs::read(root.join(BACKUP_FILE_NAME)).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn every_selection_can_be_reverted_from_the_fully_patched_state() {
        let root = std::env::temp_dir().join(format!(
            "railroad-patcher-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let (original, hash) = installation(&root);
        apply_fixture(&root, &original, &hash, PatchSelection::ALL);

        for bits in 0..8 {
            let selection = PatchSelection::from_bits(bits);
            let report = apply_fixture(&root, &original, &hash, selection);
            assert!(!report.backup_created);
            assert_eq!(
                fs::read(root.join("RailRoads.exe")).unwrap(),
                apply_selection_with_baseline(&original, selection, original.len(), &hash).unwrap()
            );
            assert_eq!(
                inspect_installation_with_baseline(&root, original.len(), &hash)
                    .unwrap()
                    .selection,
                Some(selection)
            );
            assert_eq!(fs::read(root.join(BACKUP_FILE_NAME)).unwrap(), original);
            apply_fixture(&root, &original, &hash, PatchSelection::ALL);
        }

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unknown_current_executable_is_never_overwritten() {
        let root = std::env::temp_dir().join(format!(
            "railroad-patcher-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let (original, hash) = installation(&root);
        apply_fixture(&root, &original, &hash, PatchSelection::ALL);
        let executable = root.join("RailRoads.exe");
        let mut unknown = fs::read(&executable).unwrap();
        unknown[0x1000] ^= 1;
        fs::write(&executable, &unknown).unwrap();

        assert!(
            apply_patches_with_baseline(&root, PatchSelection::NONE, original.len(), &hash,)
                .is_err()
        );
        assert!(restore_original_with_baseline(&root, original.len(), &hash).is_err());
        assert_eq!(fs::read(&executable).unwrap(), unknown);
        assert_eq!(fs::read(root.join(BACKUP_FILE_NAME)).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn invalid_backup_is_not_replaced() {
        let root = std::env::temp_dir().join(format!(
            "railroad-patcher-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let (original, hash) = installation(&root);
        let backup = root.join(BACKUP_FILE_NAME);
        fs::write(&backup, b"not a valid backup").unwrap();

        assert!(
            apply_patches_with_baseline(&root, PatchSelection::ALL, original.len(), &hash,)
                .is_err()
        );
        assert_eq!(fs::read(&backup).unwrap(), b"not a valid backup");
        assert_eq!(fs::read(root.join("RailRoads.exe")).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_without_backup_is_a_noop_only_for_the_pristine_original() {
        let root = std::env::temp_dir().join(format!(
            "railroad-patcher-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let (original, hash) = installation(&root);
        let report = restore_original_with_baseline(&root, original.len(), &hash).unwrap();
        assert!(!report.changed);
        assert!(!report.backup_created);
        assert_eq!(fs::read(root.join("RailRoads.exe")).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn compatibility_backup_is_used_without_being_rewritten() {
        let root = std::env::temp_dir().join(format!(
            "railroad-patcher-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let (original, hash) = installation(&root);
        let backup = fs::canonicalize(&root)
            .unwrap()
            .join(COMPATIBILITY_BACKUP_FILE_NAME);
        fs::write(&backup, &original).unwrap();
        let selection = PatchSelection::NONE.with(crate::patch::PatchModule::Laa, true);

        let report = apply_fixture(&root, &original, &hash, selection);
        assert!(!report.backup_created);
        assert_eq!(report.backup, backup);
        assert_eq!(fs::read(&backup).unwrap(), original);
        assert_eq!(
            fs::read(root.join("RailRoads.exe")).unwrap(),
            apply_selection_with_baseline(&original, selection, original.len(), &hash).unwrap()
        );

        let restored = restore_original_with_baseline(&root, original.len(), &hash).unwrap();
        assert!(restored.changed);
        assert_eq!(fs::read(root.join("RailRoads.exe")).unwrap(), original);
        assert_eq!(fs::read(&backup).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_backup_names_are_refused() {
        let root = std::env::temp_dir().join(format!(
            "railroad-patcher-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let (original, hash) = installation(&root);
        let current_backup = root.join(BACKUP_FILE_NAME);
        let compatibility_backup = root.join(COMPATIBILITY_BACKUP_FILE_NAME);
        fs::write(&current_backup, &original).unwrap();
        fs::write(&compatibility_backup, &original).unwrap();

        assert!(
            apply_patches_with_baseline(&root, PatchSelection::ALL, original.len(), &hash).is_err()
        );
        assert_eq!(fs::read(root.join("RailRoads.exe")).unwrap(), original);
        assert_eq!(fs::read(current_backup).unwrap(), original);
        assert_eq!(fs::read(compatibility_backup).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }
}
