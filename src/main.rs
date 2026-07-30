#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::ffi::{c_void, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, GetSysColorBrush, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    COLOR_WINDOW, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC,
    HFONT, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemServices::SS_PATHELLIPSIS;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;

const IDC_PASSWORD: i32 = 1000;
const IDC_OK: usize = 1001;
const IDC_CANCEL: usize = 1002;
const IDC_PROGRESS_CANCEL: usize = 1100;
const IDC_PROGRESS_LABEL: usize = 1101;
const IDC_COMPRESS_FORMAT: usize = 1200;
const IDC_COMPRESS_LEVEL: usize = 1201;
const IDC_COMPRESS_PASSWORD: usize = 1202;
const IDC_COMPRESS_START: usize = 1203;
const IDC_COMPRESS_CANCEL: usize = 1204;

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn show_message(title: &str, text: &str, flags: MESSAGEBOX_STYLE) {
    let title = wide(title);
    let text = wide(text);
    unsafe {
        let _ = MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), flags);
    }
}

fn create_ui_font(height: i32, semibold: bool) -> HFONT {
    let face = wide("Segoe UI");
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            if semibold {
                FW_SEMIBOLD.0 as i32
            } else {
                FW_NORMAL.0 as i32
            },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

fn set_control_font(hwnd: HWND, font: HFONT) {
    unsafe {
        let _ = SendMessageW(
            hwnd,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
    }
}

fn center_window(hwnd: HWND, width: i32, height: i32) {
    unsafe {
        let x = (GetSystemMetrics(SM_CXSCREEN) - width).max(0) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - height).max(0) / 2;
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[allow(clippy::manual_dangling_ptr)]
fn app_icon(instance: HINSTANCE) -> HICON {
    unsafe { LoadIconW(Some(instance), PCWSTR(1usize as *const u16)).unwrap_or_default() }
}

fn rgb(red: u8, green: u8, blue: u8) -> COLORREF {
    COLORREF(red as u32 | (green as u32) << 8 | (blue as u32) << 16)
}

fn paint_static_text(wparam: WPARAM) -> LRESULT {
    unsafe {
        let hdc = HDC(wparam.0 as *mut c_void);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, rgb(30, 41, 59));
        LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
    }
}

fn main() {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let action = match parse_args(&args) {
        Ok(value) => value,
        Err(error) => {
            show_message("WinC", &error, MB_OK | MB_ICONERROR);
            return;
        }
    };

    let engine = match find_7z() {
        Some(path) => path,
        None => {
            show_message(
                "WinC",
                "未找到 7-Zip 引擎。\n\n请重新安装 WinC，或将 7z.exe 和 7z.dll 放到 WinC.exe 同目录。",
                MB_OK | MB_ICONERROR,
            );
            return;
        }
    };

    match action {
        AppAction::Extract {
            archive,
            destination,
        } => run_extract_flow(&engine, &archive, &destination),
        AppAction::Compress { input } => run_compress_flow(&engine, &input),
    }
}

enum AppAction {
    Extract {
        archive: PathBuf,
        destination: PathBuf,
    },
    Compress {
        input: PathBuf,
    },
}

fn run_extract_flow(engine: &Path, archive: &Path, destination: &Path) {
    if !archive.is_file() {
        show_message("WinC", "找不到指定的压缩包。", MB_OK | MB_ICONERROR);
        return;
    }

    if let Err(error) = std::fs::create_dir_all(destination) {
        show_message(
            "WinC",
            &format!("无法创建目标目录：{error}"),
            MB_OK | MB_ICONERROR,
        );
        return;
    }

    match extract(engine, archive, destination, None) {
        Ok(()) => {
            show_message(
                "WinC",
                &format!("解压完成。\n\n目标：{}", destination.display()),
                MB_OK | MB_ICONINFORMATION,
            );
        }
        Err(first_error) if first_error.cancelled => {
            show_message("WinC", "解压已取消。", MB_OK | MB_ICONINFORMATION);
        }
        Err(first_error) => {
            let password = match password_dialog(archive) {
                Some(value) if !value.is_empty() => value,
                _ => {
                    show_message("WinC", &first_error.message, MB_OK | MB_ICONERROR);
                    return;
                }
            };

            match extract(engine, archive, destination, Some(&password)) {
                Ok(()) => show_message(
                    "WinC",
                    &format!("解压完成。\n\n目标：{}", destination.display()),
                    MB_OK | MB_ICONINFORMATION,
                ),
                Err(error) if error.cancelled => {
                    show_message("WinC", "解压已取消。", MB_OK | MB_ICONINFORMATION)
                }
                Err(error) => show_message("WinC", &error.message, MB_OK | MB_ICONERROR),
            }
        }
    }
}

fn parse_args(args: &[OsString]) -> Result<AppAction, String> {
    if args.len() < 2 {
        return Err("请从资源管理器右键菜单选择 WinC 操作。".to_string());
    }

    let mode = args[0].to_string_lossy();
    let input = PathBuf::from(&args[1]);
    if mode == "--compress" {
        return Ok(AppAction::Compress { input });
    }
    if mode != "--extract-here" && mode != "--extract-folder" {
        return Err("未知命令。".to_string());
    }

    let parent = input
        .parent()
        .map(Path::to_path_buf)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));

    let destination = if mode == "--extract-folder" {
        parent.join(input.file_stem().unwrap_or_default())
    } else {
        parent
    };
    Ok(AppAction::Extract {
        archive: input,
        destination,
    })
}

#[derive(Clone, Copy)]
enum ArchiveFormat {
    SevenZip,
    Zip,
}

impl ArchiveFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::SevenZip => "7z",
            Self::Zip => "zip",
        }
    }

    fn type_argument(self) -> &'static str {
        match self {
            Self::SevenZip => "-t7z",
            Self::Zip => "-tzip",
        }
    }
}

#[derive(Clone, Copy)]
enum CompressionLevel {
    Fast,
    Normal,
    Maximum,
}

impl CompressionLevel {
    fn argument(self) -> &'static str {
        match self {
            Self::Fast => "-mx=1",
            Self::Normal => "-mx=5",
            Self::Maximum => "-mx=9",
        }
    }
}

struct CompressOptions {
    format: ArchiveFormat,
    level: CompressionLevel,
    password: String,
}

fn run_compress_flow(engine: &Path, input: &Path) {
    if !input.exists() {
        show_message("WinC", "找不到要压缩的文件或文件夹。", MB_OK | MB_ICONERROR);
        return;
    }

    let Some(options) = compress_dialog(input) else {
        return;
    };
    let output = unique_archive_path(input, options.format);
    match compress(engine, input, &output, &options) {
        Ok(()) => show_message(
            "WinC",
            &format!("压缩完成。\n\n文件：{}", output.display()),
            MB_OK | MB_ICONINFORMATION,
        ),
        Err(error) if error.cancelled => {
            show_message("WinC", "压缩已取消。", MB_OK | MB_ICONINFORMATION)
        }
        Err(error) => show_message("WinC", &error.message, MB_OK | MB_ICONERROR),
    }
}

fn unique_archive_path(input: &Path, format: ArchiveFormat) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let base = if input.is_dir() {
        input.file_name()
    } else {
        input.file_stem()
    }
    .filter(|name| !name.is_empty())
    .unwrap_or_else(|| std::ffi::OsStr::new("archive"))
    .to_string_lossy();
    let extension = format.extension();
    let first = parent.join(format!("{base}.{extension}"));
    if !first.exists() {
        return first;
    }
    for index in 1..10_000 {
        let candidate = parent.join(format!("{base} ({index}).{extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{base}-new.{extension}"))
}

fn find_7z() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("7z.exe"));
            candidates.push(dir.join("7zz.exe"));
            candidates.push(dir.join("bin").join("7z.exe"));
        }
    }
    if let Ok(program_files) = env::var("ProgramFiles") {
        candidates.push(PathBuf::from(program_files).join(r"7-Zip\7z.exe"));
    }
    if let Ok(program_files_x86) = env::var("ProgramFiles(x86)") {
        candidates.push(PathBuf::from(program_files_x86).join(r"7-Zip\7z.exe"));
    }
    if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local_app_data).join(r"Programs\7-Zip\7z.exe"));
    }

    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    for name in ["7z.exe", "7zz.exe"] {
        if let Ok(output) = Command::new("where.exe").arg(name).output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !path.is_empty() {
                    return Some(PathBuf::from(path));
                }
            }
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OperationKind {
    Extract,
    Compress,
}

struct TaskError {
    message: String,
    cancelled: bool,
}

fn extract(
    engine: &Path,
    archive: &Path,
    destination: &Path,
    password: Option<&str>,
) -> Result<(), TaskError> {
    let mut command = Command::new(engine);
    command
        .arg("x")
        .arg(archive)
        .arg(format!("-o{}", destination.display()));
    command.args(["-y", "-aoa", "-sccUTF-8", "-bsp1"]);
    if let Some(password) = password {
        // 7-Zip accepts UTF-8 password text. The value is kept only for this
        // short-lived child process and is never written to disk.
        command.arg(format!("-p{password}"));
    }
    run_7z_command(
        command,
        archive,
        OperationKind::Extract,
        "解压失败。压缩包可能需要密码，或文件已损坏。",
    )
}

fn compress(
    engine: &Path,
    input: &Path,
    output: &Path,
    options: &CompressOptions,
) -> Result<(), TaskError> {
    let mut command = Command::new(engine);
    command
        .arg("a")
        .arg(options.format.type_argument())
        .arg(options.level.argument())
        .arg(output)
        .args(["-y", "-sccUTF-8", "-bsp1"]);

    if !options.password.is_empty() {
        command.arg(format!("-p{}", options.password));
        match options.format {
            ArchiveFormat::SevenZip => {
                command.arg("-mhe=on");
            }
            ArchiveFormat::Zip => {
                command.arg("-mem=AES256");
            }
        }
    }

    if let (Some(parent), Some(name)) = (input.parent(), input.file_name()) {
        command.current_dir(parent).arg(name);
    } else {
        command.arg(input);
    }

    run_7z_command(
        command,
        input,
        OperationKind::Compress,
        "创建压缩包失败。请检查目标目录权限和可用磁盘空间。",
    )
}

fn run_7z_command(
    mut command: Command,
    subject: &Path,
    kind: OperationKind,
    fallback_error: &str,
) -> Result<(), TaskError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| TaskError {
        message: format!("无法启动 7-Zip：{error}"),
        cancelled: false,
    })?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (sender, receiver) = mpsc::channel();
    let stdout_thread = spawn_output_reader(stdout, sender.clone(), false);
    let stderr_thread = spawn_output_reader(stderr, sender, true);
    let mut progress = ProgressDialog::new(subject, kind);
    let (status, cancelled, stderr_text) = progress.run(&mut child, &receiver);
    let _ = stdout_thread.join();
    let _ = stderr_thread.join();
    if status.map(|value| value.success()).unwrap_or(false) {
        return Ok(());
    }

    Err(TaskError {
        message: if stderr_text.is_empty() {
            fallback_error.to_string()
        } else {
            format!("任务失败：\n{stderr_text}")
        },
        cancelled,
    })
}

fn spawn_output_reader(
    stream: Option<impl Read + Send + 'static>,
    sender: Sender<(bool, String)>,
    is_stderr: bool,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let Some(mut stream) = stream else { return };
        let mut line = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let count = match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => count,
            };
            for byte in &buffer[..count] {
                if *byte == b'\r' || *byte == b'\n' {
                    if !line.is_empty() {
                        let text = String::from_utf8_lossy(&line).trim().to_string();
                        let _ = sender.send((is_stderr, text));
                        line.clear();
                    }
                } else {
                    line.push(*byte);
                }
            }
        }
        if !line.is_empty() {
            let text = String::from_utf8_lossy(&line).trim().to_string();
            let _ = sender.send((is_stderr, text));
        }
    })
}

struct ProgressState {
    label: HWND,
    bar: HWND,
    regular_font: HFONT,
    title_font: HFONT,
    archive_name: String,
    kind: OperationKind,
    cancelled: bool,
}

struct ProgressDialog {
    hwnd: HWND,
    state: Box<ProgressState>,
    started: Instant,
    kind: OperationKind,
}

impl ProgressDialog {
    fn new(subject: &Path, kind: OperationKind) -> Self {
        let class_name = wide("WinCProgressDialog");
        let instance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let window_class = WNDCLASSW {
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            hInstance: HINSTANCE(instance.0),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            lpfnWndProc: Some(progress_wnd_proc),
            hIcon: app_icon(HINSTANCE(instance.0)),
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut c_void),
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&window_class);
            InitCommonControls();
        }

        let filename = subject
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_else(|| std::borrow::Cow::Borrowed("压缩包"));
        let mut state = Box::new(ProgressState {
            label: HWND::default(),
            bar: HWND::default(),
            regular_font: HFONT::default(),
            title_font: HFONT::default(),
            archive_name: filename.to_string(),
            kind,
            cancelled: false,
        });
        let state_ptr = &mut *state as *mut ProgressState;
        let verb = if kind == OperationKind::Extract {
            "正在解压"
        } else {
            "正在压缩"
        };
        let title = wide(&format!("WinC - {verb}：{filename}"));
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                520,
                235,
                None,
                None,
                Some(HINSTANCE(instance.0)),
                Some(state_ptr as *const _),
            )
            .unwrap_or_default()
        };
        unsafe {
            let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            center_window(hwnd, 520, 235);
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        Self {
            hwnd,
            state,
            started: Instant::now(),
            kind,
        }
    }

    fn run(
        &mut self,
        child: &mut Child,
        receiver: &Receiver<(bool, String)>,
    ) -> (Option<std::process::ExitStatus>, bool, String) {
        let mut percent = 0u32;
        let mut stderr_text = String::new();
        let mut cancelled = false;

        let status = loop {
            while let Ok((is_stderr, text)) = receiver.try_recv() {
                if is_stderr && !text.is_empty() {
                    if !stderr_text.is_empty() {
                        stderr_text.push('\n');
                    }
                    stderr_text.push_str(&text);
                }
                if let Some(value) = parse_progress(&text) {
                    percent = value;
                }
            }
            self.update(percent, cancelled);

            unsafe {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).into() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }

            if self.state.cancelled && !cancelled {
                cancelled = true;
                let _ = child.kill();
            }
            if cancelled {
                break child.wait().ok();
            }
            if let Ok(Some(value)) = child.try_wait() {
                break Some(value);
            }
            thread::sleep(Duration::from_millis(50));
        };

        while let Ok((is_stderr, text)) = receiver.try_recv() {
            if is_stderr && !text.is_empty() {
                if !stderr_text.is_empty() {
                    stderr_text.push('\n');
                }
                stderr_text.push_str(&text);
            }
        }
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
        (status, cancelled, stderr_text)
    }

    fn update(&self, percent: u32, cancelled: bool) {
        let action = if self.kind == OperationKind::Extract {
            "解压"
        } else {
            "压缩"
        };
        let status = if cancelled {
            format!("正在取消{action}，请稍候…")
        } else if percent == 0 {
            format!("正在扫描文件并准备{action}…")
        } else if percent < 100 {
            let elapsed = self.started.elapsed();
            let remaining = elapsed.mul_f64((100 - percent) as f64 / percent as f64);
            format!(
                "正在{action}… {}%    预计剩余 {}",
                percent,
                format_duration(remaining)
            )
        } else {
            "正在完成写入…".to_string()
        };
        let status = wide(&status);
        unsafe {
            let _ = SetWindowTextW(self.state.label, PCWSTR(status.as_ptr()));
            let _ = SendMessageW(
                self.state.bar,
                PBM_SETPOS,
                Some(WPARAM(percent as usize)),
                Some(LPARAM(0)),
            );
        }
    }
}

fn parse_progress(text: &str) -> Option<u32> {
    text.split_whitespace().find_map(|part| {
        let value = part.trim_end_matches('%');
        if value.len() != part.len() - 1 || value.is_empty() {
            return None;
        }
        value.parse::<u32>().ok().filter(|value| *value <= 100)
    })
}

fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds >= 3600 {
        format!("{}小时{}分", seconds / 3600, (seconds % 3600) / 60)
    } else if seconds >= 60 {
        format!("{}分{}秒", seconds / 60, seconds % 60)
    } else {
        format!("{}秒", seconds)
    }
}

unsafe extern "system" fn progress_wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            let state = &mut *(create.lpCreateParams as *mut ProgressState);
            state.regular_font = create_ui_font(16, false);
            state.title_font = create_ui_font(22, true);
            let headline = wide(if state.kind == OperationKind::Extract {
                "正在解压文件"
            } else {
                "正在创建压缩包"
            });
            let filename = wide(&state.archive_name);
            let status = wide(if state.kind == OperationKind::Extract {
                "正在扫描文件并准备解压…"
            } else {
                "正在扫描文件并准备压缩…"
            });
            let cancel = wide("取消");
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let headline_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(headline.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                24,
                18,
                460,
                30,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let filename_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(filename.as_ptr()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SS_PATHELLIPSIS.0),
                24,
                52,
                460,
                22,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let bar = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("msctls_progress32"),
                w!(""),
                WS_CHILD | WS_VISIBLE,
                24,
                84,
                460,
                16,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let status_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(status.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                24,
                112,
                460,
                24,
                Some(hwnd),
                Some(HMENU(IDC_PROGRESS_LABEL as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let cancel_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                PCWSTR(cancel.as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                384,
                151,
                100,
                32,
                Some(hwnd),
                Some(HMENU(IDC_PROGRESS_CANCEL as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            set_control_font(headline_hwnd, state.title_font);
            set_control_font(filename_hwnd, state.regular_font);
            set_control_font(status_hwnd, state.regular_font);
            set_control_font(cancel_hwnd, state.regular_font);
            state.label = status_hwnd;
            state.bar = bar;
            let _ = SendMessageW(
                state.bar,
                PBM_SETRANGE32,
                Some(WPARAM(0)),
                Some(LPARAM(100)),
            );
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ProgressState;
            if id == IDC_PROGRESS_CANCEL && !state_ptr.is_null() {
                (*state_ptr).cancelled = true;
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => paint_static_text(wparam),
        WM_CLOSE => {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ProgressState;
            if !state_ptr.is_null() {
                (*state_ptr).cancelled = true;
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

struct PasswordState {
    edit: HWND,
    regular_font: HFONT,
    title_font: HFONT,
    archive_name: String,
    password: String,
    done: bool,
    cancelled: bool,
}

unsafe extern "system" fn password_wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            let state = &mut *(create.lpCreateParams as *mut PasswordState);
            state.regular_font = create_ui_font(16, false);
            state.title_font = create_ui_font(22, true);
            let headline = wide("需要密码才能继续");
            let filename = wide(&state.archive_name);
            let edit = wide("");
            let cue = wide("输入压缩包密码");
            let privacy = wide("密码仅用于本次解压，不会保存。");
            let ok = wide("确定");
            let cancel = wide("取消");
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let headline_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(headline.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                22,
                18,
                390,
                30,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let filename_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(filename.as_ptr()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SS_PATHELLIPSIS.0),
                22,
                52,
                390,
                22,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let edit_hwnd = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                w!("EDIT"),
                PCWSTR(edit.as_ptr()),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WINDOW_STYLE(ES_PASSWORD as u32)
                    | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                22,
                82,
                390,
                32,
                Some(hwnd),
                Some(HMENU(IDC_PASSWORD as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            );
            let privacy_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(privacy.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                22,
                124,
                390,
                22,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let ok_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                PCWSTR(ok.as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                242,
                154,
                80,
                32,
                Some(hwnd),
                Some(HMENU(IDC_OK as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let cancel_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                PCWSTR(cancel.as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                332,
                154,
                80,
                32,
                Some(hwnd),
                Some(HMENU(IDC_CANCEL as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            state.edit = edit_hwnd.unwrap_or_default();
            set_control_font(headline_hwnd, state.title_font);
            set_control_font(filename_hwnd, state.regular_font);
            set_control_font(state.edit, state.regular_font);
            set_control_font(privacy_hwnd, state.regular_font);
            set_control_font(ok_hwnd, state.regular_font);
            set_control_font(cancel_hwnd, state.regular_font);
            let _ = SendMessageW(
                state.edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(cue.as_ptr() as isize)),
            );
            let _ = SetFocus(Some(state.edit));
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PasswordState;
            if !state_ptr.is_null() && (id == IDC_OK || id == IDC_CANCEL) {
                let state = &mut *state_ptr;
                state.cancelled = id == IDC_CANCEL;
                if id == IDC_OK && !state.edit.0.is_null() {
                    let length = GetWindowTextLengthW(state.edit) as usize;
                    let mut buffer = vec![0u16; length + 1];
                    GetWindowTextW(state.edit, &mut buffer);
                    state.password = String::from_utf16_lossy(&buffer[..length]);
                }
                state.done = true;
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => paint_static_text(wparam),
        WM_CLOSE => {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PasswordState;
            if !state_ptr.is_null() {
                (*state_ptr).cancelled = true;
                (*state_ptr).done = true;
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn password_dialog(archive: &Path) -> Option<String> {
    let class_name = wide("WinCPasswordDialog");
    let instance = unsafe { GetModuleHandleW(None).ok()? };
    let window_class = WNDCLASSW {
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).ok()? },
        hInstance: HINSTANCE(instance.0),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        lpfnWndProc: Some(password_wnd_proc),
        hIcon: app_icon(HINSTANCE(instance.0)),
        hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut c_void),
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&window_class);
    }

    let mut state = Box::new(PasswordState {
        edit: HWND::default(),
        regular_font: HFONT::default(),
        title_font: HFONT::default(),
        archive_name: archive
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        password: String::new(),
        done: false,
        cancelled: false,
    });
    let state_ptr = &mut *state as *mut PasswordState;
    let caption = wide("WinC - 需要密码");
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(caption.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            460,
            245,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            Some(state_ptr as *const _),
        )
    };
    let hwnd = match hwnd {
        Ok(hwnd) => hwnd,
        Err(_) => return None,
    };
    if hwnd.0.is_null() {
        return None;
    }
    unsafe {
        let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        center_window(hwnd, 460, 245);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            if !IsDialogMessageW(hwnd, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if state.done {
                break;
            }
        }
    }

    if state.cancelled {
        return None;
    }
    Some(state.password)
}

struct CompressDialogState {
    format_combo: HWND,
    level_combo: HWND,
    password_edit: HWND,
    regular_font: HFONT,
    title_font: HFONT,
    input_name: String,
    options: Option<CompressOptions>,
    done: bool,
    cancelled: bool,
}

unsafe extern "system" fn compress_wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            let state = &mut *(create.lpCreateParams as *mut CompressDialogState);
            state.regular_font = create_ui_font(16, false);
            state.title_font = create_ui_font(22, true);

            let headline = wide("创建压缩包");
            let filename = wide(&state.input_name);
            let format_label = wide("压缩格式");
            let level_label = wide("压缩级别");
            let password_label = wide("密码（可选）");
            let password_cue = wide("不填写则不加密");
            let note = wide("输出文件保存在原文件旁；重名时会自动添加序号。");
            let start = wide("开始压缩");
            let cancel = wide("取消");
            let format_7z = wide("7Z（压缩率高）");
            let format_zip = wide("ZIP（兼容性好）");
            let level_fast = wide("快速");
            let level_normal = wide("标准（推荐）");
            let level_maximum = wide("最高");
            let instance = GetModuleHandleW(None).unwrap_or_default();

            let headline_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(headline.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                22,
                18,
                460,
                30,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let filename_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(filename.as_ptr()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SS_PATHELLIPSIS.0),
                22,
                52,
                460,
                22,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let format_label_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(format_label.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                22,
                88,
                220,
                22,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let level_label_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(level_label.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                266,
                88,
                220,
                22,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let format_combo = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                w!("COMBOBOX"),
                w!(""),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
                22,
                112,
                220,
                180,
                Some(hwnd),
                Some(HMENU(IDC_COMPRESS_FORMAT as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let level_combo = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                w!("COMBOBOX"),
                w!(""),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
                266,
                112,
                220,
                180,
                Some(hwnd),
                Some(HMENU(IDC_COMPRESS_LEVEL as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let password_label_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(password_label.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                22,
                158,
                220,
                22,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let password_edit = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                w!("EDIT"),
                w!(""),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WINDOW_STYLE(ES_PASSWORD as u32)
                    | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                22,
                182,
                464,
                32,
                Some(hwnd),
                Some(HMENU(IDC_COMPRESS_PASSWORD as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let note_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR(note.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                22,
                226,
                464,
                22,
                Some(hwnd),
                None,
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let start_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                PCWSTR(start.as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                276,
                268,
                120,
                32,
                Some(hwnd),
                Some(HMENU(IDC_COMPRESS_START as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();
            let cancel_hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                PCWSTR(cancel.as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                406,
                268,
                80,
                32,
                Some(hwnd),
                Some(HMENU(IDC_COMPRESS_CANCEL as *mut c_void)),
                Some(HINSTANCE(instance.0)),
                None,
            )
            .unwrap_or_default();

            for control in [
                filename_hwnd,
                format_label_hwnd,
                level_label_hwnd,
                format_combo,
                level_combo,
                password_label_hwnd,
                password_edit,
                note_hwnd,
                start_hwnd,
                cancel_hwnd,
            ] {
                set_control_font(control, state.regular_font);
            }
            set_control_font(headline_hwnd, state.title_font);

            for item in [&format_7z, &format_zip] {
                let _ = SendMessageW(
                    format_combo,
                    CB_ADDSTRING,
                    None,
                    Some(LPARAM(item.as_ptr() as isize)),
                );
            }
            for item in [&level_fast, &level_normal, &level_maximum] {
                let _ = SendMessageW(
                    level_combo,
                    CB_ADDSTRING,
                    None,
                    Some(LPARAM(item.as_ptr() as isize)),
                );
            }
            let _ = SendMessageW(format_combo, CB_SETCURSEL, Some(WPARAM(0)), None);
            let _ = SendMessageW(level_combo, CB_SETCURSEL, Some(WPARAM(1)), None);
            let _ = SendMessageW(
                password_edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(password_cue.as_ptr() as isize)),
            );

            state.format_combo = format_combo;
            state.level_combo = level_combo;
            state.password_edit = password_edit;
            let _ = SetFocus(Some(format_combo));
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CompressDialogState;
            if state_ptr.is_null() {
                return LRESULT(0);
            }
            let state = &mut *state_ptr;
            if id == IDC_COMPRESS_START {
                let format_index = SendMessageW(state.format_combo, CB_GETCURSEL, None, None).0;
                let level_index = SendMessageW(state.level_combo, CB_GETCURSEL, None, None).0;
                let length = GetWindowTextLengthW(state.password_edit) as usize;
                let mut buffer = vec![0u16; length + 1];
                GetWindowTextW(state.password_edit, &mut buffer);
                state.options = Some(CompressOptions {
                    format: if format_index == 1 {
                        ArchiveFormat::Zip
                    } else {
                        ArchiveFormat::SevenZip
                    },
                    level: match level_index {
                        0 => CompressionLevel::Fast,
                        2 => CompressionLevel::Maximum,
                        _ => CompressionLevel::Normal,
                    },
                    password: String::from_utf16_lossy(&buffer[..length]),
                });
                state.done = true;
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            if id == IDC_COMPRESS_CANCEL {
                state.cancelled = true;
                state.done = true;
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => paint_static_text(wparam),
        WM_CLOSE => {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CompressDialogState;
            if !state_ptr.is_null() {
                (*state_ptr).cancelled = true;
                (*state_ptr).done = true;
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn compress_dialog(input: &Path) -> Option<CompressOptions> {
    let class_name = wide("WinCCompressDialog");
    let instance = unsafe { GetModuleHandleW(None).ok()? };
    let window_class = WNDCLASSW {
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).ok()? },
        hInstance: HINSTANCE(instance.0),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        lpfnWndProc: Some(compress_wnd_proc),
        hIcon: app_icon(HINSTANCE(instance.0)),
        hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut c_void),
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&window_class);
    }

    let mut state = Box::new(CompressDialogState {
        format_combo: HWND::default(),
        level_combo: HWND::default(),
        password_edit: HWND::default(),
        regular_font: HFONT::default(),
        title_font: HFONT::default(),
        input_name: input
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        options: None,
        done: false,
        cancelled: false,
    });
    let state_ptr = &mut *state as *mut CompressDialogState;
    let caption = wide("WinC - 创建压缩包");
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(caption.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            530,
            350,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            Some(state_ptr as *const _),
        )
        .ok()?
    };
    unsafe {
        let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        center_window(hwnd, 530, 350);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            if !IsDialogMessageW(hwnd, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if state.done {
                break;
            }
        }
    }
    if state.cancelled {
        None
    } else {
        state.options
    }
}

#[cfg(test)]
mod tests {
    use super::{format_duration, parse_args, parse_progress, AppAction};
    use std::ffi::OsString;
    use std::time::Duration;

    #[test]
    fn extracts_here_to_archive_parent() {
        let args = vec![
            OsString::from("--extract-here"),
            OsString::from(r"C:\tmp\demo.zip"),
        ];
        match parse_args(&args).unwrap() {
            AppAction::Extract { destination, .. } => {
                assert_eq!(destination, std::path::PathBuf::from(r"C:\tmp"));
            }
            AppAction::Compress { .. } => panic!("expected extract action"),
        }
    }

    #[test]
    fn extracts_folder_to_archive_stem() {
        let args = vec![
            OsString::from("--extract-folder"),
            OsString::from(r"C:\tmp\demo.zip"),
        ];
        match parse_args(&args).unwrap() {
            AppAction::Extract { destination, .. } => {
                assert_eq!(destination, std::path::PathBuf::from(r"C:\tmp\demo"));
            }
            AppAction::Compress { .. } => panic!("expected extract action"),
        }
    }

    #[test]
    fn parses_compress_action() {
        let args = vec![
            OsString::from("--compress"),
            OsString::from(r"C:\tmp\reports"),
        ];
        match parse_args(&args).unwrap() {
            AppAction::Compress { input } => {
                assert_eq!(input, std::path::PathBuf::from(r"C:\tmp\reports"));
            }
            AppAction::Extract { .. } => panic!("expected compress action"),
        }
    }

    #[test]
    fn parses_seven_zip_progress_lines() {
        assert_eq!(parse_progress("  37% 1 - 2 files"), Some(37));
        assert_eq!(parse_progress("Everything is Ok"), None);
        assert_eq!(parse_progress("101%"), None);
    }

    #[test]
    fn formats_remaining_time_for_people() {
        assert_eq!(format_duration(Duration::from_secs(9)), "9秒");
        assert_eq!(format_duration(Duration::from_secs(75)), "1分15秒");
        assert_eq!(format_duration(Duration::from_secs(3660)), "1小时1分");
    }
}
