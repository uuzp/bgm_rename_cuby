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
    shell_open(std::ffi::OsStr::new(url))
}

#[cfg(windows)]
pub fn open_path(path: &Path) -> io::Result<()> {
    let directory = directory_path(path)?;
    shell_open(directory.as_os_str())
}

#[cfg(windows)]
fn directory_path(path: &Path) -> io::Result<std::path::PathBuf> {
    // Shell 也能启动程序，目录入口不能将普通文件交给它。
    let path = std::path::absolute(path)?;
    if !path.metadata()?.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(path)
}

#[cfg(windows)]
fn shell_target(target: &std::ffi::OsStr) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    if target.as_encoded_bytes().contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(target.encode_wide().chain([0]).collect())
}

#[cfg(windows)]
fn shell_open(target: &std::ffi::OsStr) -> io::Result<()> {
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    let file = shell_target(target)?;
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC;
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

#[cfg(not(windows))]
pub fn open_path(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    std::process::Command::new(program).arg(path).spawn()?;
    Ok(())
}

#[cfg(all(windows, test))]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::{ffi::OsStr, fs};

    #[test]
    fn shell_paths_are_absolute_unicode_and_nul_terminated() {
        let dir = TestDir::new();
        let path = dir.join("番剧 & 자막 🧊");
        fs::create_dir(&path).unwrap();
        assert!(directory_path(Path::new(".")).unwrap().is_absolute());
        let absolute = directory_path(&path).unwrap();
        let units = shell_target(absolute.as_os_str()).unwrap();
        assert_eq!(units.last(), Some(&0));
        assert_eq!(
            String::from_utf16(&units[..units.len() - 1]).unwrap(),
            path.to_str().unwrap()
        );
    }

    #[test]
    fn invalid_shell_targets_are_rejected_before_launch() {
        let dir = TestDir::new();
        let file = dir.join("not-a-folder.txt");
        fs::write(&file, b"test").unwrap();
        assert_eq!(
            directory_path(&file).unwrap_err().kind(),
            io::ErrorKind::NotADirectory
        );
        assert_eq!(
            directory_path(&dir.join("missing")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            directory_path(Path::new(".\0suffix")).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            shell_target(OsStr::new("https://example.com/\0suffix"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    #[ignore = "需要 Windows 桌面；先将 CUBY_SMOKE_DIR 指向已创建的临时目录"]
    fn open_directory_smoke() {
        let dir = std::env::var_os("CUBY_SMOKE_DIR").expect("请设置 CUBY_SMOKE_DIR");
        open_path(Path::new(&dir)).unwrap();
    }
}
