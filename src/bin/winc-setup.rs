#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::core::PCWSTR;
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MESSAGEBOX_STYLE,
};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const APP: &[u8] = include_bytes!("../../target/release/winc.exe");
const ENGINE: &[u8] = include_bytes!("../../vendor/7z.exe");
const ENGINE_DLL: &[u8] = include_bytes!("../../vendor/7z.dll");

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn message(title: &str, text: &str, flags: MESSAGEBOX_STYLE) {
    let title = wide(title);
    let text = wide(text);
    unsafe {
        let _ = MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), flags);
    }
}

fn main() {
    let uninstall = env::args().any(|arg| arg == "--uninstall");
    let result = if uninstall {
        uninstall_app()
    } else {
        install_app()
    };
    if let Err(error) = result {
        message("WinC 安装程序", &error, MB_OK | MB_ICONERROR);
    }
}

fn install_app() -> Result<(), String> {
    let install_dir = app_dir()?;
    fs::create_dir_all(&install_dir).map_err(|error| format!("无法创建安装目录：{error}"))?;
    let app = install_dir.join("winc.exe");
    fs::write(&app, APP).map_err(|error| format!("无法写入 WinC.exe：{error}"))?;
    fs::write(install_dir.join("7z.exe"), ENGINE)
        .map_err(|error| format!("无法写入 7-Zip 解压引擎：{error}"))?;
    fs::write(install_dir.join("7z.dll"), ENGINE_DLL)
        .map_err(|error| format!("无法写入 7-Zip 解码库：{error}"))?;

    let current = env::current_exe().map_err(|error| format!("无法定位安装程序：{error}"))?;
    let uninstaller = install_dir.join("uninstall.exe");
    fs::copy(&current, &uninstaller).map_err(|error| format!("无法创建卸载程序：{error}"))?;
    register_shell_menu(&app)?;
    register_uninstaller(&uninstaller)?;
    // Ask Explorer to reload per-user shell verbs immediately.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };

    message(
        "WinC 安装程序",
        &format!(
            "安装完成。\n\n现在可以在压缩包上右键使用 WinC。\n\n安装位置：{}",
            install_dir.display()
        ),
        MB_OK | MB_ICONINFORMATION,
    );
    Ok(())
}

fn app_dir() -> Result<PathBuf, String> {
    let local =
        env::var_os("LOCALAPPDATA").ok_or_else(|| "找不到 LOCALAPPDATA 环境变量。".to_string())?;
    Ok(PathBuf::from(local).join("WinC"))
}

fn register_shell_menu(app: &Path) -> Result<(), String> {
    let classes = RegKey::predef(HKEY_CURRENT_USER);
    let base = classes
        .create_subkey(r"Software\Classes\*\shell")
        .map_err(|error| format!("无法打开资源管理器菜单：{error}"))?
        .0;

    let entries = [
        ("WinC.ExtractHere", "WinC：解压到此处", "--extract-here"),
        (
            "WinC.ExtractFolder",
            "WinC：解压到文件夹",
            "--extract-folder",
        ),
        ("WinC.Compress", "WinC：添加到压缩包…", "--compress"),
    ];
    for (key_name, label, mode) in entries {
        let (key, _) = base
            .create_subkey(key_name)
            .map_err(|error| format!("无法注册右键菜单：{error}"))?;
        key.set_value("", &label)
            .map_err(|error| format!("无法设置菜单名称：{error}"))?;
        key.set_value("Icon", &app.to_string_lossy().to_string())
            .map_err(|error| format!("无法设置菜单图标：{error}"))?;
        let (command, _) = key
            .create_subkey("command")
            .map_err(|error| format!("无法创建菜单命令：{error}"))?;
        let command_line = format!("\"{}\" {} \"%1\"", app.display(), mode);
        command
            .set_value("", &command_line)
            .map_err(|error| format!("无法设置菜单命令：{error}"))?;
    }

    let directory_base = classes
        .create_subkey(r"Software\Classes\Directory\shell")
        .map_err(|error| format!("无法打开文件夹右键菜单：{error}"))?
        .0;
    let (directory_key, _) = directory_base
        .create_subkey("WinC.Compress")
        .map_err(|error| format!("无法注册文件夹压缩菜单：{error}"))?;
    directory_key
        .set_value("", &"WinC：添加到压缩包…")
        .map_err(|error| format!("无法设置文件夹菜单名称：{error}"))?;
    directory_key
        .set_value("Icon", &app.to_string_lossy().to_string())
        .map_err(|error| format!("无法设置文件夹菜单图标：{error}"))?;
    let (directory_command, _) = directory_key
        .create_subkey("command")
        .map_err(|error| format!("无法创建文件夹菜单命令：{error}"))?;
    directory_command
        .set_value("", &format!("\"{}\" --compress \"%1\"", app.display()))
        .map_err(|error| format!("无法设置文件夹菜单命令：{error}"))?;
    Ok(())
}

fn register_uninstaller(uninstaller: &Path) -> Result<(), String> {
    let classes = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = classes
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\WinC")
        .map_err(|error| format!("无法注册卸载信息：{error}"))?;
    key.set_value("DisplayName", &"WinC")
        .map_err(|error| format!("无法写入卸载信息：{error}"))?;
    key.set_value("Publisher", &"WinC")
        .map_err(|error| format!("无法写入卸载信息：{error}"))?;
    key.set_value(
        "UninstallString",
        &format!("\"{}\" --uninstall", uninstaller.display()),
    )
    .map_err(|error| format!("无法写入卸载命令：{error}"))?;
    Ok(())
}

fn uninstall_app() -> Result<(), String> {
    let classes = RegKey::predef(HKEY_CURRENT_USER);
    for key in [
        r"Software\Classes\*\shell\WinC.ExtractHere",
        r"Software\Classes\*\shell\WinC.ExtractFolder",
        r"Software\Classes\*\shell\WinC.Compress",
        r"Software\Classes\Directory\shell\WinC.Compress",
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\WinC",
    ] {
        let _ = classes.delete_subkey_all(key);
    }

    let install_dir = app_dir()?;
    let delete_command = format!(
        "/C ping 127.0.0.1 -n 2 > nul & rmdir /S /Q \"{}\"",
        install_dir.display()
    );
    Command::new("cmd.exe")
        .args(["/D", &delete_command])
        .spawn()
        .map_err(|error| format!("无法启动清理程序：{error}"))?;
    message("WinC", "WinC 已卸载。", MB_OK | MB_ICONINFORMATION);
    Ok(())
}
