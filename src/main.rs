#![windows_subsystem = "windows"]

#[cfg(not(windows))]
compile_error!("Railroads Companion supports Windows only.");

mod windows_gui;

use railroads_companion::launcher::{
    apply_patches, inspect_installation, launch_game, patch_file, restore_original, PatchReport,
};
use railroads_companion::patch::{inspect_executable, PatchModule, PatchProfile, PatchSelection};
use railroads_companion::{Error, Result};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

fn main() {
    attach_parent_console();
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.is_empty() {
        return windows_gui::run();
    }
    let command = args[0].to_string_lossy();
    match command.as_ref() {
        "inspect" => {
            require_length(&args, 2, "inspect <RailRoads.exe>")?;
            inspect(&PathBuf::from(&args[1]))
        }
        "status" => {
            require_length(&args, 2, "status <game-folder>")?;
            status(&PathBuf::from(&args[1]))
        }
        "apply" => apply(&args),
        "restore" => {
            require_length(&args, 2, "restore <game-folder>")?;
            restore(&PathBuf::from(&args[1]))
        }
        "patch" => patch(&args),
        "launch" => {
            require_length(&args, 2, "launch <game-folder>")?;
            launch(&PathBuf::from(&args[1]))
        }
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

fn status(game_dir: &Path) -> Result<()> {
    let status = inspect_installation(game_dir)?;
    println!("Game folder: {}", status.game_dir.display());
    println!("Executable: {}", status.executable.display());
    println!("Current SHA-256: {}", status.current_sha256);
    match status.selection {
        Some(selection) => println!("Current patches: {}", selection.description()),
        None => println!("Current patches: unrecognized executable"),
    }
    println!("Backup: {}", status.backup.display());
    println!("Backup exists: {}", yes_no(status.backup_exists));
    println!("Backup valid: {}", yes_no(status.backup_valid));
    if let Some(ref hash) = status.backup_sha256 {
        println!("Backup SHA-256: {hash}");
    }
    if let Some(ref hash) = status.original_sha256 {
        println!("Pristine original SHA-256: {hash}");
    }
    println!("Ready for patching: {}", yes_no(status.is_ready()));
    println!("Restore available: {}", yes_no(status.can_restore()));
    Ok(())
}

fn apply(args: &[OsString]) -> Result<()> {
    if args.len() < 2 {
        return Err(Error::InvalidArgument(
            "usage: apply <game-folder> --patch <name> [--patch <name> ...] (or --profile <name>)"
                .into(),
        ));
    }
    let game_dir = PathBuf::from(&args[1]);
    let mut selection = PatchSelection::NONE;
    let mut patch_specified = false;
    let mut profile_specified = false;
    let mut index = 2;
    while index < args.len() {
        match args[index].to_string_lossy().as_ref() {
            "--patch" => {
                if profile_specified {
                    return Err(Error::InvalidArgument(
                        "--patch cannot be combined with --profile".into(),
                    ));
                }
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| Error::InvalidArgument("--patch requires a name".into()))?;
                let module = PatchModule::from_str(&value.to_string_lossy())?;
                selection = selection.with(module, true);
                patch_specified = true;
                index += 2;
            }
            "--profile" => {
                if patch_specified || profile_specified {
                    return Err(Error::InvalidArgument(
                        "--profile cannot be combined with --patch or repeated".into(),
                    ));
                }
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| Error::InvalidArgument("--profile requires a name".into()))?;
                let profile = PatchProfile::from_str(&value.to_string_lossy())?;
                selection = profile.selection();
                profile_specified = true;
                index += 2;
            }
            value => {
                return Err(Error::InvalidArgument(format!(
                    "unexpected apply argument {value:?}"
                )))
            }
        }
    }
    if !patch_specified && !profile_specified {
        return Err(Error::InvalidArgument(
            "specify at least one --patch or one --profile; use restore to remove all patches"
                .into(),
        ));
    }
    warn_if_experimental(selection);
    let report = apply_patches(&game_dir, selection)?;
    print_report(&report);
    Ok(())
}

fn restore(game_dir: &Path) -> Result<()> {
    let report = restore_original(game_dir)?;
    print_report(&report);
    Ok(())
}

fn launch(game_dir: &Path) -> Result<()> {
    let report = launch_game(game_dir)?;
    println!("Started process {}", report.process_id);
    println!("Executable: {}", report.executable.display());
    println!("Working directory: {}", report.working_directory.display());
    println!("Patches: {}", report.selection.description());
    println!("SHA-256: {}", report.sha256);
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
    warn_if_experimental(profile.selection());
    let hash = patch_file(&input, &output, profile)?;
    println!("Profile: {} ({})", profile.as_str(), profile.description());
    println!("Output: {}", output.display());
    println!("SHA-256: {hash}");
    println!("Input executable was not modified.");
    Ok(())
}

fn print_report(report: &PatchReport) {
    println!("Executable: {}", report.executable.display());
    println!("Backup: {}", report.backup.display());
    println!("Patches: {}", report.selection.description());
    println!("SHA-256: {}", report.sha256);
    println!("Backup created: {}", yes_no(report.backup_created));
    println!("Executable changed: {}", yes_no(report.changed));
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

fn warn_if_experimental(selection: PatchSelection) {
    if selection.is_experimental() {
        eprintln!(
            "warning: {} includes experimental patches that have not been runtime-validated",
            selection.description()
        );
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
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
    println!("  railroads-companion status <game-folder>");
    println!("  railroads-companion apply <game-folder> --patch <name> [--patch <name> ...]");
    println!("  railroads-companion apply <game-folder> --profile <name>");
    println!("  railroads-companion restore <game-folder>");
    println!("  railroads-companion launch <game-folder>");
    println!("  railroads-companion patch <input.exe> <output.exe> [--profile <name>]");
    println!();
    println!("Patches (can be enabled independently):");
    for module in PatchModule::ALL {
        println!("  {:18} {}", module.as_str(), module.description());
    }
    println!();
    println!("Legacy profiles for the non-destructive patch command:");
    for profile in PatchProfile::ALL {
        println!("  {:18} {}", profile.as_str(), profile.description());
    }
    println!();
    println!("With no arguments, the native Windows patcher window opens.");
}

fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    if std::env::args_os().len() > 1 {
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
