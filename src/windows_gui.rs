use railroads_companion::launcher::{
    apply_patches, detect_steam_game, inspect_installation, launch_game, restore_original,
    InstallationStatus,
};
use railroads_companion::patch::{PatchModule, PatchSelection};
use railroads_companion::Result;
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetStockObject, UpdateWindow, WHITE_BRUSH};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::SS_CENTERIMAGE;
use windows_sys::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetDlgItem, GetMessageW,
    GetWindowTextLengthW, GetWindowTextW, LoadCursorW, MessageBoxW, PostQuitMessage,
    RegisterClassW, SendMessageW, SetWindowTextW, ShowWindow, TranslateMessage, BM_GETCHECK,
    BM_SETCHECK, BS_AUTOCHECKBOX, BS_GROUPBOX, CW_USEDEFAULT, ES_AUTOHSCROLL, ES_MULTILINE,
    ES_READONLY, IDC_ARROW, IDYES, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_YESNO, MSG, SW_SHOW,
    WM_COMMAND, WM_CREATE, WM_DESTROY, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
    WS_EX_CLIENTEDGE, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    WS_VSCROLL,
};

const IDC_GAME_EDIT: i32 = 101;
const IDC_DETECT_BUTTON: i32 = 102;
const IDC_PATCH_LAA: i32 = 103;
const IDC_PATCH_MEMORY: i32 = 104;
const IDC_PATCH_RIPPLE: i32 = 105;
const IDC_APPLY_BUTTON: i32 = 106;
const IDC_RESTORE_BUTTON: i32 = 107;
const IDC_LAUNCH_BUTTON: i32 = 108;
const IDC_REFRESH_BUTTON: i32 = 109;
const IDC_STATUS: i32 = 110;
const IDC_PATCH_GROUP: i32 = 111;

pub fn run() -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(null());
        if instance.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let class_name = wide("RailroadsCompanionWindow");
        let window_class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetStockObject(WHITE_BRUSH),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        if RegisterClassW(&window_class) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let title = wide("Railroads Companion");
        let window = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            780,
            570,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        ShowWindow(window, SW_SHOW);
        UpdateWindow(window);
        initialize_detection(window);
        let mut message: MSG = std::mem::zeroed();
        loop {
            let result = GetMessageW(&mut message, null_mut(), 0, 0);
            if result == -1 {
                return Err(std::io::Error::last_os_error().into());
            }
            if result == 0 {
                break;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        Ok(())
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            create_controls(window);
            0
        }
        WM_COMMAND => {
            match (wparam & 0xffff) as i32 {
                IDC_DETECT_BUTTON => detect_and_display(window),
                IDC_APPLY_BUTTON => apply_from_window(window),
                IDC_RESTORE_BUTTON => restore_from_window(window),
                IDC_LAUNCH_BUTTON => launch_from_window(window),
                IDC_REFRESH_BUTTON => refresh_status(window),
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

#[derive(Default)]
struct ControlSpec<'a> {
    class: &'a str,
    text: &'a str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    ex_style: u32,
    style: u32,
    id: i32,
}

unsafe fn create_controls(window: HWND) {
    let instance = GetModuleHandleW(null());
    create_control(
        window,
        instance,
        ControlSpec {
            class: "STATIC",
            text: "Game folder:",
            x: 12,
            y: 10,
            width: 88,
            height: 25,
            style: WS_CHILD | WS_VISIBLE | SS_CENTERIMAGE,
            ..Default::default()
        },
    );
    create_control(
        window,
        instance,
        ControlSpec {
            class: "EDIT",
            x: 108,
            y: 10,
            width: 450,
            height: 25,
            ex_style: WS_EX_CLIENTEDGE,
            style: WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            id: IDC_GAME_EDIT,
            ..Default::default()
        },
    );
    create_control(
        window,
        instance,
        ControlSpec {
            class: "BUTTON",
            text: "Detect Steam",
            x: 570,
            y: 10,
            width: 178,
            height: 27,
            style: WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            id: IDC_DETECT_BUTTON,
            ..Default::default()
        },
    );
    create_control(
        window,
        instance,
        ControlSpec {
            class: "BUTTON",
            text: "Patches (select individually)",
            x: 12,
            y: 47,
            width: 736,
            height: 145,
            style: WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32,
            id: IDC_PATCH_GROUP,
            ..Default::default()
        },
    );
    for (module, id, y) in [
        (PatchModule::Laa, IDC_PATCH_LAA, 70),
        (PatchModule::MemoryThreshold, IDC_PATCH_MEMORY, 103),
        (PatchModule::RippleCleanup, IDC_PATCH_RIPPLE, 136),
    ] {
        create_control(
            window,
            instance,
            ControlSpec {
                class: "BUTTON",
                text: module.description(),
                x: 26,
                y,
                width: 700,
                height: 25,
                style: WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                id,
                ..Default::default()
            },
        );
    }
    for (text, id, x, width) in [
        ("Apply selected", IDC_APPLY_BUTTON, 12, 145),
        ("Restore original", IDC_RESTORE_BUTTON, 167, 155),
        ("Launch game", IDC_LAUNCH_BUTTON, 332, 135),
        ("Refresh", IDC_REFRESH_BUTTON, 477, 100),
    ] {
        create_control(
            window,
            instance,
            ControlSpec {
                class: "BUTTON",
                text,
                x,
                y: 207,
                width,
                height: 30,
                style: WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                id,
                ..Default::default()
            },
        );
    }
    create_control(
        window,
        instance,
        ControlSpec {
            class: "EDIT",
            text: "Select patches and choose Apply selected. Uncheck a patch and apply again to revert only that patch.",
            x: 12,
            y: 252,
            width: 736,
            height: 270,
            ex_style: WS_EX_CLIENTEDGE,
            style: WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | WS_VSCROLL
                | ES_MULTILINE as u32
                | ES_READONLY as u32,
            id: IDC_STATUS,
        },
    );
}

unsafe fn create_control(parent: HWND, instance: *mut c_void, spec: ControlSpec<'_>) -> HWND {
    let class = wide(spec.class);
    let text = wide(spec.text);
    CreateWindowExW(
        spec.ex_style,
        class.as_ptr(),
        text.as_ptr(),
        spec.style,
        spec.x,
        spec.y,
        spec.width,
        spec.height,
        parent,
        spec.id as usize as *mut c_void,
        instance,
        null(),
    )
}

unsafe fn initialize_detection(window: HWND) {
    match detect_steam_game() {
        Ok(Some(path)) => set_edit_text(window, IDC_GAME_EDIT, &path.to_string_lossy()),
        Ok(None) => set_status(
            window,
            "Enter the folder containing RailRoads.exe, or choose Detect Steam.\r\n\r\nThe first changed Apply creates a verified backup beside the executable. Launching does not request elevation. Apply and Restore need write access to the game folder; protected folders may require administrator rights, which this app will not request automatically.",
        ),
        Err(error) => set_status(window, &error.to_string()),
    }
    refresh_status(window);
}

unsafe fn detect_and_display(window: HWND) {
    match detect_steam_game() {
        Ok(Some(path)) => {
            set_edit_text(window, IDC_GAME_EDIT, &path.to_string_lossy());
            refresh_status(window);
        }
        Ok(None) => set_status(
            window,
            "Steam version 7600 was not detected. Enter the game folder manually, then choose Refresh.",
        ),
        Err(error) => show_error(window, &error.to_string()),
    }
}

unsafe fn refresh_status(window: HWND) {
    let game_dir = window_text(window, IDC_GAME_EDIT);
    if game_dir.is_empty() {
        return;
    }
    match inspect_installation(Path::new(&game_dir)) {
        Ok(status) => {
            set_selection(window, status.selection.unwrap_or(PatchSelection::NONE));
            set_status(window, &status_text(&status));
        }
        Err(error) => set_status(window, &error.to_string()),
    }
}

unsafe fn apply_from_window(window: HWND) {
    let Some(game_dir) = game_dir_from_window(window) else {
        return;
    };
    let selection = selected_patches(window);
    if selection.is_experimental() && !confirm_experimental(window, selection) {
        return;
    }
    match apply_patches(Path::new(&game_dir), selection) {
        Ok(report) => {
            refresh_status(window);
            set_status(
                window,
                &format!(
                    "Apply complete.\r\nPatches: {}\r\nExecutable changed: {}\r\nBackup created: {}\r\nSHA-256: {}\r\nBackup: {}",
                    report.selection.description(),
                    yes_no(report.changed),
                    yes_no(report.backup_created),
                    report.sha256,
                    report.backup.display()
                ),
            );
        }
        Err(error) => show_error(window, &format!("{error}\r\n\r\nClose the game and check write access to the game folder. Protected folders may require administrator rights; this app does not elevate automatically. Existing backups are never overwritten.")),
    }
}

unsafe fn restore_from_window(window: HWND) {
    let Some(game_dir) = game_dir_from_window(window) else {
        return;
    };
    let question = wide("Restore the verified original executable? This removes all enabled patches but keeps the backup for future use.");
    let title = wide("Restore original");
    let answer = MessageBoxW(
        window,
        question.as_ptr(),
        title.as_ptr(),
        MB_YESNO | MB_ICONWARNING,
    );
    if answer != IDYES {
        return;
    }
    match restore_original(Path::new(&game_dir)) {
        Ok(report) => {
            refresh_status(window);
            set_status(
                window,
                &format!(
                    "Restore complete.\r\nExecutable changed: {}\r\nSHA-256: {}\r\nBackup retained: {}",
                    yes_no(report.changed),
                    report.sha256,
                    report.backup.display()
                ),
            );
        }
        Err(error) => show_error(window, &format!("{error}\r\n\r\nClose the game and check write access to the game folder. Protected folders may require administrator rights; this app does not elevate automatically.")),
    }
}

unsafe fn launch_from_window(window: HWND) {
    let Some(game_dir) = game_dir_from_window(window) else {
        return;
    };
    match launch_game(Path::new(&game_dir)) {
        Ok(report) => set_status(
            window,
            &format!(
                "Started process {}.\r\nPatches: {}\r\nExecutable: {}\r\nWorking directory: {}\r\nSHA-256: {}",
                report.process_id,
                report.selection.description(),
                report.executable.display(),
                report.working_directory.display(),
                report.sha256
            ),
        ),
        Err(error) => show_error(window, &error.to_string()),
    }
}

unsafe fn game_dir_from_window(window: HWND) -> Option<String> {
    let game_dir = window_text(window, IDC_GAME_EDIT);
    if game_dir.is_empty() {
        show_error(window, "Enter the folder containing RailRoads.exe first.");
        None
    } else {
        Some(game_dir)
    }
}

unsafe fn confirm_experimental(window: HWND, selection: PatchSelection) -> bool {
    let question = wide(&format!(
        "The selection '{}' includes experimental patches that may cause crashes or rendering problems. Apply it anyway?",
        selection.description()
    ));
    let title = wide("Experimental patches");
    MessageBoxW(
        window,
        question.as_ptr(),
        title.as_ptr(),
        MB_YESNO | MB_ICONWARNING,
    ) == IDYES
}

unsafe fn selected_patches(window: HWND) -> PatchSelection {
    let mut selection = PatchSelection::NONE;
    for (module, id) in [
        (PatchModule::Laa, IDC_PATCH_LAA),
        (PatchModule::MemoryThreshold, IDC_PATCH_MEMORY),
        (PatchModule::RippleCleanup, IDC_PATCH_RIPPLE),
    ] {
        let control = GetDlgItem(window, id);
        let checked = SendMessageW(control, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT;
        selection = selection.with(module, checked);
    }
    selection
}

unsafe fn set_selection(window: HWND, selection: PatchSelection) {
    for (module, id) in [
        (PatchModule::Laa, IDC_PATCH_LAA),
        (PatchModule::MemoryThreshold, IDC_PATCH_MEMORY),
        (PatchModule::RippleCleanup, IDC_PATCH_RIPPLE),
    ] {
        let control = GetDlgItem(window, id);
        let state = if selection.contains(module) {
            BST_CHECKED
        } else {
            BST_UNCHECKED
        };
        SendMessageW(control, BM_SETCHECK, state as WPARAM, 0);
    }
}

fn status_text(status: &InstallationStatus) -> String {
    let current = status
        .selection
        .map(|selection| selection.description())
        .unwrap_or_else(|| "Unrecognized executable; patching and launching are blocked".into());
    let backup = if !status.backup_exists {
        "No backup yet. The first changed Apply creates a verified backup.".to_string()
    } else if !status.backup_valid {
        "Invalid backup; no changes are allowed until it is restored or removed manually."
            .to_string()
    } else if status.can_restore() {
        "Verified pristine backup; Restore original is available.".to_string()
    } else {
        "Verified pristine backup, but the current executable is unrecognized. Restore is blocked until the executable is recovered with Steam Verify Integrity.".to_string()
    };
    format!(
        "Current patches: {current}\r\nCurrent SHA-256: {}\r\n\r\nBackup: {}\r\n{backup}\r\nBackup SHA-256: {}\r\n\r\nSelect patches and choose Apply selected. Uncheck one patch and Apply selected to revert only that patch. Restore original removes all patches and keeps the backup.\r\n\r\nThe executable is updated in place, atomically and with post-write verification. Close the game before applying or restoring patches. Launching does not request elevation. Apply and Restore need write access to the game folder; protected folders may require administrator rights, which this app will not request automatically.",
        status.current_sha256,
        status.backup.display(),
        status
            .backup_sha256
            .as_deref()
            .unwrap_or("not available")
    )
}

unsafe fn window_text(window: HWND, id: i32) -> String {
    let control = GetDlgItem(window, id);
    let length = GetWindowTextLengthW(control);
    let mut buffer = vec![0u16; length as usize + 1];
    let written = GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32);
    OsString::from_wide(&buffer[..written as usize])
        .to_string_lossy()
        .into_owned()
}

unsafe fn set_edit_text(window: HWND, id: i32, text: &str) {
    let control = GetDlgItem(window, id);
    let text = wide(text);
    SetWindowTextW(control, text.as_ptr());
}

unsafe fn set_status(window: HWND, text: &str) {
    set_edit_text(window, IDC_STATUS, text);
}

unsafe fn show_error(window: HWND, message: &str) {
    set_status(window, message);
    let message = wide(message);
    let title = wide("Railroads Companion");
    MessageBoxW(
        window,
        message.as_ptr(),
        title.as_ptr(),
        MB_OK | MB_ICONERROR,
    );
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
