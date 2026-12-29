//! 入队时冻结已确认的配对及路径，执行与重试都不再读界面。
use crate::files::{Subtitles, clean_filename};
use crate::transfer::{History, Mode, Outcome};
use std::io;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub video: String,
    /// 清理后的目标基名，视频与外挂字幕共用。
    pub name: String,
}

impl Pair {
    pub fn new(video: &str, episode_name: &str) -> Self {
        Self {
            video: video.to_owned(),
            name: clean_filename(episode_name),
        }
    }

    pub fn target_name(&self) -> String {
        match self.video.rsplit_once('.') {
            Some((_, ext)) => format!("{}.{ext}", self.name),
            None => self.name.clone(),
        }
    }
}

pub struct Task {
    pub title: String,
    pub source: PathBuf,
    pub target: PathBuf,
    pub pairs: Vec<Pair>,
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
    pub fn check_target(&self) -> Result<(), String> {
        if self.target.is_dir() {
            let source = self
                .source
                .canonicalize()
                .map_err(|e| format!("无法检查源目录：{e}"))?;
            let target = self
                .target
                .canonicalize()
                .map_err(|e| format!("无法检查目标目录：{e}"))?;
            if source == target {
                return Err("输出番剧文件夹与源目录相同，请更换目标目录".into());
            }
        }
        Ok(())
    }

    pub fn run(
        &self,
        history: &mut History,
        mut progress: impl FnMut(usize, &str),
    ) -> Result<Report, String> {
        if self.pairs.is_empty() {
            return Err("没有可执行的配对".into());
        }
        self.check_target()?;
        let subtitles =
            Subtitles::scan(&self.source).map_err(|e| format!("读取源目录失败：{e}"))?;
        std::fs::create_dir_all(&self.target).map_err(|e| format!("创建目标目录失败：{e}"))?;
        let mut report = Report::default();
        for (index, pair) in self.pairs.iter().enumerate() {
            self.process_episode(pair, &subtitles, history, &mut report);
            progress(index + 1, &pair.video);
        }
        Ok(report)
    }

    fn process_episode(
        &self,
        pair: &Pair,
        subtitles: &Subtitles,
        history: &mut History,
        report: &mut Report,
    ) {
        let Some((stem, _)) = pair.video.rsplit_once('.') else {
            report.skip(&pair.video, "缺少视频扩展名");
            return;
        };
        let target = self.target.join(pair.target_name());
        let result = history.transfer(&self.source.join(&pair.video), &target, self.mode);
        if !report.record(&pair.video, result, true) {
            return;
        }

        for (sub, suffix) in subtitles.matching(stem) {
            let target = self.target.join(format!("{}{suffix}", pair.name));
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
            pairs: vec![
                Pair::new("E01.mkv", "ep1 - 甲"),
                Pair::new("E02.mkv", "ep2 - 乙"),
            ],
            mode: Mode::HardLink,
        }
    }

    #[test]
    fn manual_order_and_subtitle_suffixes_are_preserved() {
        let dir = TestDir::new();
        let mut task = sample(&dir);
        task.pairs = vec![
            Pair::new("E02.mkv", "ep1 - 甲"),
            Pair::new("E01.mkv", "ep2 - 乙"),
        ];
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
    fn missing_episode_does_not_shift_video_or_subtitles_on_retry() {
        use crate::queue::{Queue, Status};

        let dir = TestDir::new();
        let mut task = sample(&dir);
        fs::remove_file(task.source.join("E02.mkv")).unwrap();
        for file in ["E03.MKV", "E03.sc.ass", "E03.tc.ass", "NCOP.mkv"] {
            fs::write(task.source.join(file), file).unwrap();
        }
        let third = Pair::new("E03.MKV", "ep3 - 丙:续/完");
        assert_eq!(third.target_name(), "ep3 - 丙：续／完.MKV");
        task.pairs[1] = third;
        fs::create_dir(&task.target).unwrap();
        let blocked = task.target.join("ep3 - 丙：续／完.tc.ass");
        fs::write(&blocked, "keep").unwrap();

        let mut queue = Queue::default();
        let id = queue.add(task);
        let (_, task, mut history) = queue.start_next().unwrap();
        let mut progress = Vec::new();
        let result = task.run(&mut history, |n, file| progress.push((n, file.to_owned())));
        assert_eq!(progress, [(1, "E01.mkv".into()), (2, "E03.MKV".into())]);
        let entry = queue.finish(id, history, result).unwrap();
        assert_eq!((entry.status, entry.done), (Status::Partial, 2));
        assert_eq!(fs::read(&blocked).unwrap(), b"keep");

        // 重试前补入第 2 集也不改变已确认的两对文件。
        fs::remove_file(&blocked).unwrap();
        fs::write(task.source.join("E02.mkv"), "late").unwrap();
        let retry = queue.retry(id).unwrap();
        let (_, task, mut history) = queue.start_next().unwrap();
        let result = task.run(&mut history, |_, _| {});
        let entry = queue.finish(retry, history, result).unwrap();
        assert_eq!((entry.status, entry.done), (Status::Completed, 2));
        assert_eq!(fs::read_dir(&task.target).unwrap().count(), 7);
        for suffix in ["MKV", "sc.ass", "tc.ass"] {
            let file = task.target.join(format!("ep3 - 丙：续／完.{suffix}"));
            assert_eq!(fs::read_to_string(file).unwrap(), format!("E03.{suffix}"));
        }
    }

    #[test]
    fn excluded_video_keeps_priority_for_its_exact_subtitle() {
        let dir = TestDir::new();
        let mut task = sample(&dir);
        for file in ["Show.mkv", "Show.01.mkv", "Show.01.ass", "Show.en.ass"] {
            fs::write(task.source.join(file), file).unwrap();
        }
        task.pairs = vec![Pair::new("Show.mkv", "ep1")];
        let report = task.run(&mut History::default(), |_, _| {}).unwrap();
        assert!(report.complete());
        assert_eq!((report.videos, report.subtitles), (1, 1));
        assert!(!task.target.join("ep1.01.ass").exists());
        assert_eq!(
            fs::read(task.target.join("ep1.en.ass")).unwrap(),
            b"Show.en.ass"
        );
    }

    #[test]
    fn final_output_folder_must_not_be_the_source() {
        let dir = TestDir::new();
        let mut task = sample(&dir);
        task.target = task.source.join(".");
        assert!(task.run(&mut History::default(), |_, _| panic!()).is_err());
        assert_eq!(fs::read_dir(&task.source).unwrap().count(), 5);
        task.target = task.source.join("整理");
        assert!(
            task.run(&mut History::default(), |_, _| {})
                .unwrap()
                .complete()
        );
    }

    #[test]
    fn empty_plan_creates_no_directory() {
        let dir = TestDir::new();
        let mut task = sample(&dir);
        task.pairs.clear();
        assert!(task.run(&mut History::default(), |_, _| panic!()).is_err());
        assert!(!task.target.exists());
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
