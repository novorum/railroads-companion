#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod windows_gui;

use railroads_companion::launcher::{launch_game, patch_file};
use railroads_companion::patch::{inspect_executable, PatchProfile};
use railroads_companion::{Error, Result};
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::str::FromStr;

fn main() {
    #[cfg(windows)]
    attach_parent_console();
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.is_empty() {
        #[cfg(windows)]
        return windows_gui::run();
        #[cfg(not(windows))]
        {
            print_help();
            return Ok(());
        }
    }
    let command = args[0].to_string_lossy();
    match command.as_ref() {
        "inspect" => {
            require_length(&args, 2, "inspect <RailRoads.exe>")?;
            inspect(&PathBuf::from(&args[1]))
        }
        "patch" => patch(&args),
        "launch" => launch(&args),
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        _ => Err(Error::InvalidArgument(format!(
            "unknown command {command:?}; run railroads-companion help"
        ))),
    }
}

fn inspect(path: &PathBuf) -> Result<()> {
    let data = fs::read(path)?;
    let inspection = inspect_executable(&data)?;
    println!("Path: {}", path.display());
    println!("Size: {}", inspection.size);
    println!("SHA-256: {}", inspection.sha256);
    println!(
        "Supported original: {}",
        if inspection.supported_original {
            "yes"
        } else {
            "no"
        }
    );
    println!(
        "Large Address Aware: {}",
        if inspection.large_address_aware {
            "yes"
        } else {
            "no"
        }
    );
    println!("Image base: {:#x}", inspection.image_base);
    println!("Sections: {}", inspection.section_count);
    Ok(())
}

fn patch(args: &[OsString]) -> Result<()> {
    if args.len() < 3 {
        return Err(Error::InvalidArgument(
            "usage: patch <input-RailRoads.exe> <output-RailRoads.exe> [--profile <name>]".into(),
        ));
    }
    let input = PathBuf::from(&args[1]);
    let output = PathBuf::from(&args[2]);
    let (profile, remaining) = parse_profile(&args[3..])?;
    if !remaining.is_empty() {
        return Err(Error::InvalidArgument(format!(
            "unexpected patch arguments: {remaining:?}"
        )));
    }
    warn_if_experimental(profile);
    let hash = patch_file(&input, &output, profile)?;
    println!("Profile: {} ({})", profile.as_str(), profile.description());
    println!("Output: {}", output.display());
    println!("SHA-256: {hash}");
    println!("Original executable was not modified.");
    Ok(())
}

fn launch(args: &[OsString]) -> Result<()> {
    if args.len() < 2 {
        return Err(Error::InvalidArgument(
            "usage: launch <game-folder> [--profile <name>] [--original]".into(),
        ));
    }
    let game_dir = PathBuf::from(&args[1]);
    let mut original = false;
    let mut profile = PatchProfile::Laa;
    let mut index = 2;
    while index < args.len() {
        match args[index].to_string_lossy().as_ref() {
            "--original" => {
                original = true;
                index += 1;
            }
            "--profile" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| Error::InvalidArgument("--profile requires a name".into()))?;
                profile = PatchProfile::from_str(&value.to_string_lossy())?;
                index += 2;
            }
            value => {
                return Err(Error::InvalidArgument(format!(
                    "unexpected launch argument {value:?}"
                )))
            }
        }
    }
    if !original {
        warn_if_experimental(profile);
    }
    let report = launch_game(&game_dir, profile, original)?;
    println!("Started process {}", report.process_id);
    println!("Executable: {}", report.executable.display());
    println!("Working directory: {}", report.working_directory.display());
    println!("SHA-256: {}", report.sha256);
    Ok(())
}

fn parse_profile(args: &[OsString]) -> Result<(PatchProfile, &[OsString])> {
    if args.is_empty() {
        return Ok((PatchProfile::Laa, args));
    }
    if args[0] != "--profile" {
        return Ok((PatchProfile::Laa, args));
    }
    let value = args
        .get(1)
        .ok_or_else(|| Error::InvalidArgument("--profile requires a name".into()))?;
    Ok((
        PatchProfile::from_str(&value.to_string_lossy())?,
        &args[2..],
    ))
}

fn warn_if_experimental(profile: PatchProfile) {
    if profile.is_experimental() {
        eprintln!(
            "warning: {} is experimental and has not been runtime-validated",
            profile.as_str()
        );
    }
}

fn require_length(args: &[OsString], expected: usize, usage: &str) -> Result<()> {
    if args.len() != expected {
        return Err(Error::InvalidArgument(format!("usage: {usage}")));
    }
    Ok(())
}

fn print_help() {
    println!("Railroads Companion {}", env!("CARGO_PKG_VERSION"));
    println!();
    println!("Usage:");
    println!("  railroads-companion inspect <RailRoads.exe>");
    println!("  railroads-companion patch <input.exe> <output.exe> [--profile <name>]");
    println!("  railroads-companion launch <game-folder> [--profile <name>] [--original]");
    println!();
    println!("Profiles:");
    for profile in PatchProfile::ALL {
        println!("  {:18} {}", profile.as_str(), profile.description());
    }
    println!();
    println!("With no arguments on Windows, the native launcher window opens.");
}

#[cfg(windows)]
fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    if std::env::args_os().len() > 1 {
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
