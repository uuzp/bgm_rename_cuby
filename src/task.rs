//! 入队时冻结两个列表及路径，执行与重试都不再读界面。
use crate::files::{Subtitles, clean_filename};
use crate::transfer::{History, Mode, Outcome};
use std::io;
use std::path::PathBuf;

pub struct Task {
    pub title: String,
    pub source: PathBuf,
    pub target: PathBuf,
    pub videos: Vec<String>,
    pub names: Vec<String>,
    pub mode: Mode,
}

#[derive(Clone, Default)]
pub struct Report {
    videos: usize,
    subtitles: usize,
    reused: usize,
    failures: usize,
    skipped: usize,
    issues: Vec<String>,
}

impl Report {
    pub fn complete(&self) -> bool {
        self.issues.is_empty()
    }
    pub fn has_output(&self) -> bool {
        self.videos + self.subtitles + self.reused > 0
    }

    pub fn summary(&self, mode: Mode) -> String {
        format!(
            "视频{} {}，字幕复制 {}，复用 {}，跳过 {}，失败 {}",
            mode.label(),
            self.videos,
            self.subtitles,
            self.reused,
            self.skipped,
            self.failures
        )
    }

    pub fn details(&self) -> String {
        const LIMIT: usize = 12;
        let mut text = self
            .issues
            .iter()
            .take(LIMIT)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        if self.issues.len() > LIMIT {
            text.push_str(&format!("\n其余 {} 条省略", self.issues.len() - LIMIT));
        }
        text
    }

    fn skip(&mut self, file: &str, reason: &str) {
        self.skipped += 1;
        self.issues.push(format!("跳过 {file}：{reason}"));
    }

    /// 返回目标是否属于当前任务；只有确认视频可用，才可在它旁边补字幕。
    fn record(&mut self, name: &str, result: io::Result<Outcome>, is_video: bool) -> bool {
        match result {
            Ok(Outcome::Created) if is_video => self.videos += 1,
            Ok(Outcome::Created) => self.subtitles += 1,
            Ok(Outcome::Reused) => self.reused += 1,
            Ok(Outcome::Conflict) => {
                self.skip(name, "目标已存在或已被修改");
                return false;
            }
            Err(error) => {
                self.failures += 1;
                self.issues.push(format!("失败 {name}：{error}"));
                return false;
            }
        }
        true
    }
}

impl Task {
    pub fn run(
        &self,
        history: &mut History,
        mut progress: impl FnMut(usize, &str),
    ) -> Result<Report, String> {
        let subtitles = Subtitles::scan(&self.source, &self.videos)
            .map_err(|e| format!("读取源目录失败：{e}"))?;
        std::fs::create_dir_all(&self.target).map_err(|e| format!("创建目标目录失败：{e}"))?;
        let mut report = Report::default();
        for (index, video) in self.videos.iter().enumerate() {
            if let Some(name) = self.names.get(index) {
                self.process_episode(
                    video,
                    &clean_filename(name),
                    &subtitles,
                    history,
                    &mut report,
                );
            } else {
                report.skip(video, "超出剧集范围");
            }
            progress(index + 1, video);
        }
        Ok(report)
    }

    fn process_episode(
        &self,
        video: &str,
        name: &str,
        subtitles: &Subtitles,
        history: &mut History,
        report: &mut Report,
    ) {
        let Some((stem, ext)) = video.rsplit_once('.') else {
            report.skip(video, "缺少视频扩展名");
            return;
        };
        let target = self.target.join(format!("{name}.{ext}"));
        let result = history.transfer(&self.source.join(video), &target, self.mode);
        if !report.record(video, result, true) {
            return;
        }

        for (sub, suffix) in subtitles.matching(stem) {
            let target = self.target.join(format!("{name}{suffix}"));
            let result = history.transfer(&self.source.join(sub), &target, Mode::Copy);
            report.record(sub, result, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::fs;

    fn sample(dir: &TestDir) -> Task {
        let source = dir.join("source");
        fs::create_dir(&source).unwrap();
        for file in ["E01.mkv", "E01.sc.ass", "E01.tc.ass", "E01.srt", "E02.mkv"] {
            fs::write(source.join(file), file).unwrap();
        }
        Task {
            title: "示例".into(),
            source,
            target: dir.join("示例(2026)"),
            videos: vec!["E01.mkv".into(), "E02.mkv".into()],
            names: vec!["ep1 - 甲".into(), "ep2 - 乙".into()],
            mode: Mode::HardLink,
        }
    }

    #[test]
    fn manual_order_and_subtitle_suffixes_are_preserved() {
        let dir = TestDir::new();
        let mut task = sample(&dir);
        task.videos.reverse();
        let mut progress = Vec::new();
        let report = task
            .run(&mut History::default(), |n, _| progress.push(n))
            .unwrap();
        assert_eq!(progress, [1, 2]);
        assert!(report.complete());
        assert_eq!((report.videos, report.subtitles), (2, 3));
        for ext in ["mkv", "sc.ass", "tc.ass", "srt"] {
            assert_eq!(
                fs::read_to_string(task.target.join(format!("ep2 - 乙.{ext}"))).unwrap(),
                format!("E01.{ext}")
            );
        }
        fs::write(task.source.join("E01.mkv"), "linked").unwrap();
        assert_eq!(
            fs::read(task.target.join("ep2 - 乙.mkv")).unwrap(),
            b"linked"
        );
    }

    #[test]
    fn retries_recover_missing_subtitles_and_a_failed_video() {
        let dir = TestDir::new();
        let mut task = sample(&dir);
        task.mode = Mode::Copy;
        fs::create_dir(&task.target).unwrap();
        let conflict = task.target.join("ep1 - 甲.sc.ass");
        fs::write(&conflict, "keep").unwrap();
        fs::remove_file(task.source.join("E02.mkv")).unwrap();
        let mut history = History::default();
        let report = task.run(&mut history, |_, _| {}).unwrap();
        assert_eq!((report.videos, report.skipped, report.failures), (1, 1, 1));
        assert_eq!(fs::read(&conflict).unwrap(), b"keep");
        fs::remove_file(&conflict).unwrap();
        fs::write(task.source.join("E02.mkv"), "restored").unwrap();
        let retry = task.run(&mut history, |_, _| {}).unwrap();
        assert!(retry.complete());
        assert_eq!((retry.videos, retry.subtitles, retry.reused), (1, 1, 3));
        assert_eq!(fs::read(conflict).unwrap(), b"E01.sc.ass");
        assert_eq!(
            fs::read(task.target.join("ep2 - 乙.mkv")).unwrap(),
            b"restored"
        );
    }

    #[test]
    fn unrelated_video_never_gets_subtitles_even_on_retry() {
        let dir = TestDir::new();
        let task = sample(&dir);
        fs::create_dir(&task.target).unwrap();
        let conflict = task.target.join("ep1 - 甲.mkv");
        fs::write(&conflict, "foreign").unwrap();
        let mut history = History::default();
        for _ in 0..2 {
            let report = task.run(&mut history, |_, _| {}).unwrap();
            assert_eq!(report.skipped, 1);
            assert!(!task.target.join("ep1 - 甲.sc.ass").exists());
            assert_eq!(fs::read(&conflict).unwrap(), b"foreign");
        }
    }

    #[test]
    fn changed_copy_is_not_reused() {
        let dir = TestDir::new();
        let mut task = sample(&dir);
        task.mode = Mode::Copy;
        let mut history = History::default();
        task.run(&mut history, |_, _| {}).unwrap();
        let dest = task.target.join("ep1 - 甲.mkv");
        fs::write(&dest, "changed").unwrap();
        fs::File::options()
            .write(true)
            .open(&dest)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))
            .unwrap();
        let report = task.run(&mut history, |_, _| {}).unwrap();
        assert_eq!(report.skipped, 1);
        assert_eq!(fs::read(dest).unwrap(), b"changed");
        assert_eq!(fs::read(task.source.join("E01.mkv")).unwrap(), b"E01.mkv");
    }
}
