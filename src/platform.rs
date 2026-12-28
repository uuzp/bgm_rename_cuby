//! 操作系统集成。注册表只在用户显式点击菜单时写入。
use std::{io, path::Path};
#[cfg(windows)]
mod registry;
#[cfg(windows)]
pub use registry::{register, unregister};

#[cfg(not(windows))]
pub fn register(_: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "当前平台不支持注册右键菜单",
    ))
}
#[cfg(not(windows))]
pub fn unregister() -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "当前平台不支持注销右键菜单",
    ))
}

#[cfg(windows)]
pub fn open_url(url: &str) -> io::Result<()> {
    use windows_sys::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW, ShellExecuteExW};
    let file: Vec<_> = url.encode_utf16().chain([0]).collect();
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_FLAG_NO_UI;
    info.lpVerb = windows_sys::w!("open");
    info.lpFile = file.as_ptr();
    info.nShow = 1;
    // file 在同步调用结束前保持有效。
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn open_url(url: &str) -> io::Result<()> {
    open_path(Path::new(url))
}

pub fn open_path(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    std::process::Command::new(program).arg(path).spawn()?;
    Ok(())
}
