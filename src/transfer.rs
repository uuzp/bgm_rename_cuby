//! 文件写入边界。无论目标是否在检查后才出现，均不覆盖它。
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug)]
pub enum Mode {
    HardLink,
    Copy,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::HardLink => "硬链接",
            Self::Copy => "复制",
        }
    }
}

#[cfg(windows)]
pub fn different_volumes(source: &Path, target: &Path) -> bool {
    use std::path::Component;
    fn prefix(path: &Path) -> Option<String> {
        match path.components().next()? {
            Component::Prefix(p) => Some(p.as_os_str().to_string_lossy().to_ascii_lowercase()),
            _ => None,
        }
    }
    matches!((prefix(source),prefix(target)), (Some(a),Some(b)) if a != b)
}

#[cfg(unix)]
pub fn different_volumes(source: &Path, target: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let parent = target.ancestors().find_map(|p| p.metadata().ok());
    matches!((source.metadata(),parent), (Ok(a),Some(b)) if a.dev()!=b.dev())
}

#[derive(Clone, PartialEq)]
struct Stamp {
    len: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}

impl Stamp {
    fn read(path: &Path) -> io::Result<Self> {
        let meta = path.symlink_metadata()?;
        if !meta.is_file() {
            return Err(io::Error::other("不是普通文件"));
        }
        Ok(Self {
            len: meta.len(),
            modified: meta.modified()?,
            created: meta.created().ok(),
        })
    }
}

// 只在同一个任务的重试间传递。按源和目标双向核对，不用“文件存在”代替成功。
#[derive(Clone, Default)]
pub struct History(HashMap<PathBuf, (PathBuf, Stamp, Stamp)>);

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Created,
    Reused,
    Conflict,
}

impl History {
    pub fn transfer(&mut self, source: &Path, target: &Path, mode: Mode) -> io::Result<Outcome> {
        let original = Stamp::read(source)?;
        if target.try_exists()? {
            if let Some((path, before, after)) = self.0.get(target)
                && path == source
                && *before == original
                && Stamp::read(target).is_ok_and(|current| current == *after)
            {
                return Ok(Outcome::Reused);
            }
            return Ok(Outcome::Conflict);
        }

        let result = match mode {
            Mode::HardLink => fs::hard_link(source, target),
            Mode::Copy => copy_new(File::open(source)?, target, original.len),
        };
        if let Err(error) = result {
            return if error.kind() == io::ErrorKind::AlreadyExists {
                Ok(Outcome::Conflict)
            } else {
                Err(error)
            };
        }
        let output = Stamp::read(target)?;
        self.0
            .insert(target.to_owned(), (source.to_owned(), original, output));
        Ok(Outcome::Created)
    }
}

fn copy_new(mut input: impl io::Read, target: &Path, expected: u64) -> io::Result<()> {
    // 只清理本次的临时副本。即使同步软件在复制中写入同名目标，也不删除或覆盖它。
    let parent = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    // tempfile 的 Windows 提交直接调用 Win32。两端均使用带长路径前缀的绝对路径。
    #[cfg(windows)]
    let parent = parent.canonicalize()?;
    #[cfg(windows)]
    let target = parent.join(target.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    let mut builder = tempfile::Builder::new();
    builder.prefix(".cuby-").suffix(".part");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // 沿用 File::create_new 的默认权限，由 umask 收窄。
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut output = builder.tempfile_in(parent)?;
    if io::copy(&mut input, output.as_file_mut())? != expected {
        return Err(io::Error::other("复制期间源文件长度发生变化"));
    }
    output.as_file().sync_all()?;
    output.persist_noclobber(target).map_err(|err| err.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn incomplete_copy_removes_only_new_file() {
        let dir = TestDir::new();
        let path = dir.join("output.mkv");
        assert!(copy_new(&b"short"[..], &path, 10).is_err());
        assert!(!path.exists());
        fs::write(&path, "old").unwrap();
        assert!(copy_new(&b"new"[..], &path, 3).is_err());
        assert_eq!(fs::read(path).unwrap(), b"old");
    }

    #[test]
    #[cfg(windows)]
    fn staged_copy_supports_long_windows_directories() {
        let dir = TestDir::new();
        let parent = (0..6).fold(dir.to_path_buf(), |path, _| path.join("a".repeat(55)));
        fs::create_dir_all(&parent).unwrap();
        let path = parent.join("示例.ass");
        copy_new(&b"ok"[..], &path, 2).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"ok");
    }

    #[test]
    fn competing_file_created_during_copy_survives_success_and_failure() {
        struct ConcurrentWriter<'a>(&'a Path, bool);
        impl io::Read for ConcurrentWriter<'_> {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                assert!(!self.0.exists(), "复制中不能出现未完成的目标");
                fs::write(self.0, b"other")?;
                if self.1 {
                    Err(io::Error::other("读取中断"))
                } else {
                    Ok(0)
                }
            }
        }
        for fail in [false, true] {
            let dir = TestDir::new();
            let path = dir.join("video.mkv");
            assert!(copy_new(ConcurrentWriter(&path, fail), &path, 0).is_err());
            assert_eq!(fs::read(path).unwrap(), b"other");
            assert_eq!(fs::read_dir(&*dir).unwrap().count(), 1);
        }
    }

    #[cfg(windows)]
    #[test]
    fn volume_prefixes_are_case_insensitive() {
        assert!(!different_volumes(
            Path::new(r"D:\one"),
            Path::new(r"d:\two")
        ));
        assert!(different_volumes(
            Path::new(r"D:\one"),
            Path::new(r"E:\two")
        ));
        assert!(different_volumes(
            Path::new(r"\\nas\a"),
            Path::new(r"\\nas\b")
        ));
    }
}
