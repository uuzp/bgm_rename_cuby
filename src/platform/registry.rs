use std::io;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, REG_SZ, RegCloseKey, RegCreateKeyW, RegDeleteTreeW, RegSetValueExW,
};
const MENU: &str = r"Directory\shell\Add To Cuby";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn check(status: u32) -> io::Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

struct Key(HKEY);

impl Key {
    fn create(path: &str) -> io::Result<Self> {
        let mut handle = std::ptr::null_mut();
        check(unsafe { RegCreateKeyW(HKEY_CLASSES_ROOT, wide(path).as_ptr(), &mut handle) })?;
        Ok(Self(handle))
    }

    fn set(&self, name: &str, value: &str) -> io::Result<()> {
        let data = wide(value);
        // REG_SZ 的长度按字节计算，包含末尾的 NUL。
        check(unsafe {
            RegSetValueExW(
                self.0,
                wide(name).as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                std::mem::size_of_val(data.as_slice()) as u32,
            )
        })
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

pub fn register(target: &str) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let exe = exe.display();
    let menu = Key::create(MENU)?;
    menu.set("", "Add To Cuby")?;
    menu.set("Icon", &format!(r#""{exe}",0"#))?;
    // 引号前的尾随反斜杠需要成对转义（例如 D:\）。
    let trailing = target.len() - target.trim_end_matches('\\').len();
    let escape = "\\".repeat(trailing);
    let command = format!(r#""{exe}" -b "%1" -a "{target}{escape}""#);
    Key::create(&format!(r"{MENU}\command"))?.set("", &command)
}

pub fn unregister() -> io::Result<()> {
    let status = unsafe { RegDeleteTreeW(HKEY_CLASSES_ROOT, wide(MENU).as_ptr()) };
    if status == 2 { Ok(()) } else { check(status) }
}
