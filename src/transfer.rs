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

        match mode {
            Mode::HardLink => fs::hard_link(source, target)?,
            Mode::Copy => copy_new(File::open(source)?, target, original.len)?,
        }
        let output = Stamp::read(target)?;
        self.0
            .insert(target.to_owned(), (source.to_owned(), original, output));
        Ok(Outcome::Created)
    }
}

fn copy_new(mut input: impl io::Read, target: &Path, expected: u64) -> io::Result<()> {
    let mut output = File::create_new(target)?;
    let result = io::copy(&mut input, &mut output).and_then(|count| {
        if count != expected {
            return Err(io::Error::other("复制期间源文件长度发生变化"));
        }
        output.sync_all()
    });
    drop(output);
    if let Err(error) = result {
        // 只有独占创建成功才会走到这里；Windows 删除前必须先关闭文件。
        if let Err(cleanup) = fs::remove_file(target) {
            return Err(io::Error::other(format!(
                "{error}；清理未完成文件 {} 失败：{cleanup}",
                target.display()
            )));
        }
        return Err(error);
    }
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
