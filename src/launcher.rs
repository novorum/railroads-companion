use crate::patch::{apply_profile, sha256_hex, verify_profile, PatchProfile};
use crate::{Error, Result};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;

const STEAM_APP_ID: u32 = 7600;

#[derive(Clone, Debug)]
pub struct PreparedLaunch {
    pub executable: PathBuf,
    pub working_directory: PathBuf,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct LaunchReport {
    pub executable: PathBuf,
    pub working_directory: PathBuf,
    pub sha256: String,
    pub process_id: u32,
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

pub fn patch_file(input: &Path, output: &Path, profile: PatchProfile) -> Result<String> {
    let input_absolute = std::path::absolute(input)?;
    let output_absolute = std::path::absolute(output)?;
    if input_absolute == output_absolute {
        return Err(Error::InvalidArgument(
            "input and output must be different; the original executable is never overwritten"
                .into(),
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

pub fn prepare_launch(game_dir: &Path, profile: PatchProfile) -> Result<PreparedLaunch> {
    let game_dir = validate_game_dir(game_dir)?;
    let original_path = game_dir.join("RailRoads.exe");
    let original = fs::read(&original_path)?;
    let original_hash = sha256_hex(&original);
    let patched = apply_profile(&original, profile)?;
    let output_hash = sha256_hex(&patched);
    let cache_dir = data_dir()?
        .join("cache")
        .join(&original_hash)
        .join(profile.as_str());
    let executable = cache_dir.join("RailRoads.exe");
    let reuse = fs::read(&executable)
        .ok()
        .is_some_and(|cached| verify_profile(&original, &cached, profile).is_ok());
    if !reuse {
        atomic_write(&executable, &patched)?;
    }
    verify_profile(&original, &fs::read(&executable)?, profile)?;
    Ok(PreparedLaunch {
        executable,
        working_directory: game_dir,
        sha256: output_hash,
    })
}

pub fn launch_game(game_dir: &Path, profile: PatchProfile, original: bool) -> Result<LaunchReport> {
    if original {
        let game_dir = validate_game_dir(game_dir)?;
        let executable = game_dir.join("RailRoads.exe");
        let hash = sha256_hex(&fs::read(&executable)?);
        return spawn_executable(&executable, &game_dir, hash);
    }
    let prepared = prepare_launch(game_dir, profile)?;
    spawn_executable(
        &prepared.executable,
        &prepared.working_directory,
        prepared.sha256,
    )
}

pub fn data_dir() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("RAILROADS_COMPANION_DATA_DIR") {
        return Ok(PathBuf::from(path));
    }
    #[cfg(windows)]
    if let Some(path) = std::env::var_os("LOCALAPPDATA") {
        return Ok(PathBuf::from(path).join("railroads-companion"));
    }
    #[cfg(not(windows))]
    {
        if let Some(path) = std::env::var_os("XDG_DATA_HOME") {
            return Ok(PathBuf::from(path).join("railroads-companion"));
        }
        if let Some(path) = std::env::var_os("HOME") {
            return Ok(PathBuf::from(path).join(".local/share/railroads-companion"));
        }
    }
    Ok(std::env::temp_dir().join("railroads-companion"))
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

#[cfg(not(windows))]
fn replace_file(temporary: &Path, destination: &Path) -> Result<()> {
    fs::rename(temporary, destination)?;
    Ok(())
}

#[cfg(windows)]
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

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

#[cfg(windows)]
fn spawn_executable(
    executable: &Path,
    working_directory: &Path,
    hash: String,
) -> Result<LaunchReport> {
    let child = Command::new(executable)
        .current_dir(working_directory)
        .spawn()?;
    Ok(LaunchReport {
        executable: executable.to_path_buf(),
        working_directory: working_directory.to_path_buf(),
        sha256: hash,
        process_id: child.id(),
    })
}

#[cfg(not(windows))]
fn spawn_executable(
    _executable: &Path,
    _working_directory: &Path,
    _hash: String,
) -> Result<LaunchReport> {
    Err(Error::UnsupportedPlatform(
        "launching the game is only available on Windows; patching and verification are cross-platform".into(),
    ))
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
            "railroads-companion-test-{}-{}",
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
            "railroads-companion-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let path = root.join("output.bin");
        atomic_write(&path, b"first").unwrap();
        atomic_write(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        fs::remove_dir_all(root).unwrap();
    }
}
