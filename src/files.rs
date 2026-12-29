//! 文件顺序只在加载时排序，入队后以用户拖动后的顺序为准。
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

const VIDEO_EXTENSIONS: &[&str] = &["mp4", "avi", "mkv", "mov", "wmv", "flv", "webm"];
const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "sup"];

#[derive(Default)]
struct MediaFiles {
    videos: Vec<String>,
    subtitles: Vec<String>,
}

fn scan(dir: &Path, with_subtitles: bool) -> io::Result<MediaFiles> {
    let mut files = MediaFiles::default();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        let matches = |extensions: &[&str]| extensions.iter().any(|s| s.eq_ignore_ascii_case(ext));
        let group = if matches(VIDEO_EXTENSIONS) {
            &mut files.videos
        } else if with_subtitles && matches(SUBTITLE_EXTENSIONS) {
            &mut files.subtitles
        } else {
            continue;
        };
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = path.file_name().and_then(|s| s.to_str()).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "文件名并非有效 UTF-8，无法安全配对",
            )
        })?;
        group.push(name.to_owned());
    }
    Ok(files)
}

pub fn videos(dir: &Path) -> io::Result<Vec<String>> {
    let mut files = scan(dir, false)?.videos;
    files.sort_by(|a, b| natural_cmp(a, b));
    Ok(files)
}

// 连续数字先比较有效位数，再比较字典序，避免转换成整数时溢出。
fn natural_cmp(left: &str, right: &str) -> Ordering {
    fn number(bytes: &[u8]) -> (&[u8], &[u8]) {
        let end = bytes
            .iter()
            .position(|b| !b.is_ascii_digit())
            .unwrap_or(bytes.len());
        let (digits, rest) = bytes.split_at(end);
        let start = digits.iter().position(|&b| b != b'0').unwrap_or(end);
        (&digits[start..], rest)
    }

    let (mut a, mut b) = (left.as_bytes(), right.as_bytes());
    while let (Some(x), Some(y)) = (a.first(), b.first()) {
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let (n, next_a) = number(a);
            let (m, next_b) = number(b);
            (a, b) = (next_a, next_b);
            n.len().cmp(&m.len()).then_with(|| n.cmp(m))
        } else {
            (a, b) = (&a[1..], &b[1..]);
            x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len()).then_with(|| left.cmp(right))
}

/// 每次执行只扫一次字幕；优先精确匹配，避免将 Show.01.ass 同时分配给 Show.mkv。
#[derive(Default)]
pub struct Subtitles {
    files: HashMap<String, Vec<String>>,
    // 区分大小写的目录中可能存在多个变体，不能任取其一。
    #[cfg(windows)]
    folded: HashMap<String, Option<String>>,
}

impl Subtitles {
    pub fn scan(dir: &Path) -> io::Result<Self> {
        // 未选中的视频也保留同名字幕的优先权，不能让短文件名抢到这些字幕。
        let files = scan(dir, true)?;
        let mut index = Self::default();
        for video in files.videos {
            if let Some((stem, _)) = video.rsplit_once('.') {
                index.add_video(stem);
            }
        }
        for name in files.subtitles {
            index.insert(name);
        }
        Ok(index)
    }

    fn add_video(&mut self, stem: &str) {
        self.files.entry(stem.to_owned()).or_default();
        #[cfg(windows)]
        self.folded
            .entry(stem.to_ascii_lowercase())
            .and_modify(|existing| {
                if existing.as_deref() != Some(stem) {
                    *existing = None;
                }
            })
            .or_insert_with(|| Some(stem.to_owned()));
    }

    fn insert(&mut self, name: String) {
        let Some((stem, _)) = name.rsplit_once('.') else {
            return;
        };
        let base = stem
            .rsplit_once('.')
            .filter(|(_, lang)| subtitle_tag(lang))
            .map(|(video, _)| video);
        for &key in [Some(stem), base].iter().flatten() {
            if let Some(files) = self.files.get_mut(key) {
                files.push(name);
                return;
            }
            #[cfg(windows)]
            if let Some(owner) = self.folded.get(&key.to_ascii_lowercase()) {
                if let Some(owner) = owner {
                    self.files.get_mut(owner).unwrap().push(name);
                }
                return;
            }
        }
    }

    pub fn matching<'a>(&'a self, stem: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
        let len = stem.len();
        self.files
            .get(stem)
            .into_iter()
            .flatten()
            .map(move |name| (name.as_str(), &name[len..]))
    }
}

// 排除纯数字、集号、分辨率和特典标记，保留 es-419、zh-Hans、big5 等标签。
fn subtitle_tag(tag: &str) -> bool {
    if tag.is_empty() || tag.len() > 12 {
        return false;
    }
    let tag = tag.to_ascii_lowercase();
    if crate::episode_number::is_extra(&tag)
        || matches!(tag.as_str(), "flac" | "aac" | "hevc" | "avc")
    {
        return false;
    }
    tag == "big5"
        || tag.split(['-', '_']).enumerate().all(|(i, part)| {
            !part.is_empty()
                && (part.chars().all(char::is_alphabetic)
                    || i == 1 && part.len() == 3 && part.bytes().all(|c| c.is_ascii_digit()))
        })
}

pub fn clean_filename(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '/' => '／',
            '\\' => '＼',
            '<' => '＜',
            '>' => '＞',
            ':' => '：',
            '*' => '＊',
            '?' => '？',
            '"' => '＂',
            '|' => '｜',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
}

pub fn extract_anime_name(file_name: &str) -> Option<String> {
    if file_name.starts_with('[') {
        // 支持：
        // 1) [组名][番剧名][其他]
        // 2) [Rev][组名][番剧名][其他]
        // 3) [组名]番剧名[其他]
        let mut rest = file_name;
        let mut tags: Vec<&str> = Vec::new();

        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else {
                break;
            };
            let tag = &stripped[..end];
            tags.push(tag);
            rest = &stripped[end + 1..];
        }

        if tags.len() >= 3 && tags[0].eq_ignore_ascii_case("rev") {
            let name = tags[2].trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }

        if tags.len() >= 2 {
            let name = tags[1].trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }

        // [组名]番剧名[其他]
        let after_first = rest.trim_start();
        if !after_first.is_empty() {
            let name_part = after_first.split('[').next().unwrap_or("").trim();
            if !name_part.is_empty() {
                return Some(name_part.to_string());
            }
        }
    }

    // 下划线格式：番剧名_其他
    file_name
        .split_once('_')
        .map(|(before, _)| before.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_order_is_stable_and_does_not_overflow() {
        let mut files = [
            "EP10.mkv",
            "ep2.mkv",
            "ep001.mkv",
            "ep11111111111111111111111111.mkv",
            "ep00.mkv",
        ];
        files.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            files,
            [
                "ep00.mkv",
                "ep001.mkv",
                "ep2.mkv",
                "EP10.mkv",
                "ep11111111111111111111111111.mkv"
            ]
        );
    }

    #[test]
    fn scan_skips_directories_and_non_video_files() {
        let dir = crate::test_dir::TestDir::new();
        fs::create_dir(dir.join("fake.mkv")).unwrap();
        for file in ["剧名10.mp4", "剧名2.MKV", "剧名2.sc.ass", "剧名2.txt"] {
            fs::write(dir.join(file), "").unwrap();
        }
        assert_eq!(videos(&dir).unwrap(), ["剧名2.MKV", "剧名10.mp4"]);
    }

    #[test]
    fn exact_stem_takes_priority_over_language_suffix() {
        let mut index = Subtitles::default();
        for stem in ["剧名", "剧名.01"] {
            index.add_video(stem);
        }
        for name in ["剧名.01.ass", "剧名.01.zh-Hans.SRT", "剧名.01.非法!.ass"] {
            index.insert(name.into());
        }
        assert_eq!(index.matching("剧名").count(), 0);
        assert_eq!(
            index.matching("剧名.01").collect::<Vec<_>>(),
            [
                ("剧名.01.ass", ".ass"),
                ("剧名.01.zh-Hans.SRT", ".zh-Hans.SRT")
            ]
        );
    }

    #[test]
    fn subtitle_language_tags_exclude_media_labels() {
        for tag in [
            "tc",
            "SC",
            "简体中文",
            "zh-Hans",
            "es-419",
            "big5",
            "chs_jpn",
        ] {
            assert!(subtitle_tag(tag), "{tag}");
        }
        for tag in ["", "---", "NCOP", "SP01", "1080p", "flac", "01", "EP03"] {
            assert!(!subtitle_tag(tag), "{tag}");
        }
    }

    #[test]
    fn orphaned_episode_subtitles_do_not_fall_back_to_a_shorter_video() {
        let mut index = Subtitles::default();
        index.add_video("Show");
        for name in [
            "Show.03.ass",
            "Show.EP03.srt",
            "Show.1080p.ass",
            "Show.zh-Hans.ass",
        ] {
            index.insert(name.into());
        }
        assert_eq!(
            index.matching("Show").collect::<Vec<_>>(),
            [("Show.zh-Hans.ass", ".zh-Hans.ass")]
        );
    }

    #[cfg(windows)]
    #[test]
    fn subtitle_case_fallback_requires_one_owner() {
        let mut index = Subtitles::default();
        index.add_video("show");
        index.add_video("Show.03");
        for name in ["show.03.ass", "show.03.zh-Hans.ass", "SHOW.en.srt"] {
            index.insert(name.into());
        }
        assert_eq!(
            index.matching("show").collect::<Vec<_>>(),
            [("SHOW.en.srt", ".en.srt")]
        );
        assert_eq!(index.matching("Show.03").count(), 2);
        index.add_video("SHOW.03");
        index.insert("sHow.03.ja.srt".into());
        assert_eq!(index.matching("Show.03").count(), 2);
        assert_eq!(index.matching("SHOW.03").count(), 0);
    }

    #[test]
    fn names_and_reserved_characters() {
        for sample in ["[Rev][组][番名][1080p]", "[组] 番名 [1080p]", "番名_01"] {
            assert_eq!(extract_anime_name(sample).as_deref(), Some("番名"));
        }
        assert_eq!(clean_filename("第一话: 你/我?"), "第一话： 你／我？");
    }
}
