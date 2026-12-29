use railroads_companion::launcher::{detect_steam_game, launch_game};
use railroads_companion::patch::PatchProfile;
use railroads_companion::{Error, Result};
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetStockObject, UpdateWindow, WHITE_BRUSH};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::SS_CENTERIMAGE;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetDlgItem, GetMessageW,
    GetWindowTextLengthW, GetWindowTextW, LoadCursorW, MessageBoxW, PostQuitMessage,
    RegisterClassW, SendMessageW, SetWindowTextW, ShowWindow, TranslateMessage, CBS_DROPDOWNLIST,
    CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CW_USEDEFAULT, ES_AUTOHSCROLL, ES_MULTILINE,
    ES_READONLY, IDC_ARROW, IDYES, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_YESNO, MSG, SW_SHOW,
    WM_COMMAND, WM_CREATE, WM_DESTROY, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
    WS_EX_CLIENTEDGE, WS_GROUP, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

const IDC_GAME_EDIT: i32 = 101;
const IDC_PROFILE_COMBO: i32 = 102;
const IDC_PLAY_BUTTON: i32 = 103;
const IDC_ORIGINAL_BUTTON: i32 = 104;
const IDC_DETECT_BUTTON: i32 = 105;
const IDC_STATUS: i32 = 106;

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
            700,
            300,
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
                IDC_PLAY_BUTTON => launch_from_window(window, false),
                IDC_ORIGINAL_BUTTON => launch_from_window(window, true),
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
            width: 442,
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
            x: 560,
            y: 10,
            width: 120,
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
            class: "STATIC",
            text: "Profile:",
            x: 12,
            y: 47,
            width: 88,
            height: 25,
            style: WS_CHILD | WS_VISIBLE | SS_CENTERIMAGE,
            ..Default::default()
        },
    );
    let combo = create_control(
        window,
        instance,
        ControlSpec {
            class: "COMBOBOX",
            x: 108,
            y: 47,
            width: 242,
            height: 120,
            style: WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_GROUP | CBS_DROPDOWNLIST as u32,
            id: IDC_PROFILE_COMBO,
            ..Default::default()
        },
    );
    for profile in PatchProfile::ALL {
        let name = wide(profile.as_str());
        SendMessageW(combo, CB_ADDSTRING, 0, name.as_ptr() as LPARAM);
    }
    SendMessageW(combo, CB_SETCURSEL, 0, 0);
    create_control(
        window,
        instance,
        ControlSpec {
            class: "BUTTON",
            text: "Play",
            x: 370,
            y: 47,
            width: 125,
            height: 28,
            style: WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            id: IDC_PLAY_BUTTON,
            ..Default::default()
        },
    );
    create_control(
        window,
        instance,
        ControlSpec {
            class: "BUTTON",
            text: "Launch original",
            x: 505,
            y: 47,
            width: 175,
            height: 28,
            style: WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            id: IDC_ORIGINAL_BUTTON,
            ..Default::default()
        },
    );
    create_control(
        window,
        instance,
        ControlSpec {
            class: "EDIT",
            text: "Only LAA is stable. Other profiles are experimental.",
            x: 12,
            y: 92,
            width: 668,
            height: 145,
            ex_style: WS_EX_CLIENTEDGE,
            style: WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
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
        Ok(Some(path)) => {
            set_edit_text(window, IDC_GAME_EDIT, &path.to_string_lossy());
            set_status(window, "Steam installation detected. Select a profile and choose Play.");
        }
        Ok(None) => set_status(
            window,
            "Enter the folder containing RailRoads.exe, or choose Detect Steam. Only LAA is stable; other profiles are experimental.",
        ),
        Err(error) => set_status(window, &error.to_string()),
    }
}

unsafe fn detect_and_display(window: HWND) {
    match detect_steam_game() {
        Ok(Some(path)) => {
            set_edit_text(window, IDC_GAME_EDIT, &path.to_string_lossy());
            set_status(window, "Steam installation detected.");
        }
        Ok(None) => set_status(
            window,
            "Steam version 7600 was not detected. Enter the game folder manually.",
        ),
        Err(error) => show_error(window, &error.to_string()),
    }
}

unsafe fn launch_from_window(window: HWND, original: bool) {
    let game_dir = window_text(window, IDC_GAME_EDIT);
    if game_dir.is_empty() {
        show_error(window, "Enter the folder containing RailRoads.exe first.");
        return;
    }
    let profile = selected_profile(window).unwrap_or(PatchProfile::Laa);
    if !original && profile.is_experimental() {
        let question = wide(&format!(
            "The {} profile is experimental and may cause crashes or rendering problems. Continue?",
            profile.as_str()
        ));
        let title = wide("Experimental profile");
        let answer = MessageBoxW(
            window,
            question.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        );
        if answer != IDYES {
            return;
        }
    }
    match launch_game(Path::new(&game_dir), profile, original) {
        Ok(report) => set_status(
            window,
            &format!(
                "Started process {}.\r\nExecutable: {}\r\nWorking directory: {}\r\nSHA-256: {}",
                report.process_id,
                report.executable.display(),
                report.working_directory.display(),
                report.sha256
            ),
        ),
        Err(error) => {
            let message = match &error {
                Error::UnsupportedExecutable(_) => format!(
                    "{error}\r\n\r\nUse Launch original to bypass patching. Disc, localized, and already patched executables require separate analysis before support can be added."
                ),
                _ => error.to_string(),
            };
            show_error(window, &message);
        }
    }
}

unsafe fn selected_profile(window: HWND) -> Option<PatchProfile> {
    let combo = GetDlgItem(window, IDC_PROFILE_COMBO);
    match SendMessageW(combo, CB_GETCURSEL, 0, 0) {
        0 => Some(PatchProfile::Laa),
        1 => Some(PatchProfile::MemoryThreshold),
        2 => Some(PatchProfile::RippleCleanup),
        3 => Some(PatchProfile::Combined),
        _ => None,
    }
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

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
