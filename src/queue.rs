//! 队列只由界面线程修改。先把一项改为运行中，再把它交给后台，
//! 因而“已移除”和“已开始”不会同时发生。
use crate::task::{Report, Task};
use crate::transfer::History;
use std::sync::Arc;

#[derive(Default)]
pub struct Queue {
    entries: Vec<Entry>,
    next_id: u64,
}

pub struct Entry {
    pub id: u64,
    pub task: Arc<Task>,
    pub status: Status,
    pub done: usize,
    pub detail: String,
    history: History,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Queued,
    Running,
    Completed,
    Partial,
    Failed,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "等待中",
            Self::Running => "进行中",
            Self::Completed => "已完成",
            Self::Partial => "部分完成",
            Self::Failed => "失败",
        }
    }

    pub fn retryable(self) -> bool {
        matches!(self, Self::Partial | Self::Failed)
    }
}

impl Queue {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn busy(&self) -> bool {
        self.entries
            .iter()
            .any(|e| matches!(e.status, Status::Queued | Status::Running))
    }

    fn push(&mut self, task: Arc<Task>, history: History) -> u64 {
        self.next_id += 1;
        self.entries.push(Entry {
            id: self.next_id,
            task,
            history,
            status: Status::Queued,
            done: 0,
            detail: "等待执行".into(),
        });
        self.next_id
    }

    pub fn add(&mut self, task: Task) -> u64 {
        self.push(Arc::new(task), History::default())
    }

    /// 同一任务只允许从最近一次尝试继续。移除尚未开始的重试后，上一条自动恢复。
    pub fn can_retry(&self, entry: &Entry) -> bool {
        entry.status.retryable()
            && !self
                .entries
                .iter()
                .rev()
                .take_while(|other| other.id > entry.id)
                .any(|other| Arc::ptr_eq(&other.task, &entry.task))
    }

    pub fn retry(&mut self, id: u64) -> Option<u64> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.id == id && self.can_retry(e))?;
        Some(self.push(entry.task.clone(), entry.history.clone()))
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let Some(index) = self
            .entries
            .iter()
            .position(|e| e.id == id && e.status == Status::Queued)
        else {
            return false;
        };
        self.entries.remove(index);
        true
    }

    pub fn start_next(&mut self) -> Option<(u64, Arc<Task>, History)> {
        if self.entries.iter().any(|e| e.status == Status::Running) {
            return None;
        }
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.status == Status::Queued)?;
        entry.status = Status::Running;
        entry.detail = "准备处理文件".into();
        Some((
            entry.id,
            entry.task.clone(),
            std::mem::take(&mut entry.history),
        ))
    }

    fn running(&mut self, id: u64) -> Option<&mut Entry> {
        self.entries
            .iter_mut()
            .find(|e| e.id == id && e.status == Status::Running)
    }

    pub fn progress(&mut self, id: u64, done: usize, file: &str) {
        if let Some(entry) = self.running(id) {
            entry.done = done;
            entry.detail = format!("已处理：{file}");
        }
    }

    pub fn finish(
        &mut self,
        id: u64,
        history: History,
        result: Result<Report, String>,
    ) -> Option<&Entry> {
        let entry = self.running(id)?;
        entry.history = history;
        match result {
            Ok(report) => {
                entry.done = entry.task.pairs.len();
                entry.detail = report.summary(entry.task.mode);
                entry.status = if report.complete() {
                    Status::Completed
                } else if report.has_output() {
                    Status::Partial
                } else {
                    Status::Failed
                };
            }
            Err(message) => {
                entry.status = Status::Failed;
                entry.detail = message;
            }
        }
        Some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Pair;
    use crate::transfer::Mode;

    fn task() -> Task {
        Task {
            title: "Test".into(),
            source: "src".into(),
            target: "dst".into(),
            pairs: vec![Pair::new("e1.mkv", "ep1")],
            mode: Mode::Copy,
        }
    }

    #[test]
    fn retry_uses_only_the_latest_history_even_when_an_older_attempt_is_selected() {
        let mut queue = Queue::default();
        let first = queue.add(task());
        let (_, _, history) = queue.start_next().unwrap();
        queue.finish(first, history, Err("offline".into())).unwrap();
        let cancelled = queue.retry(first).unwrap();
        assert!(queue.retry(first).is_none());
        assert!(queue.remove(cancelled));
        let second = queue.retry(first).unwrap();
        let (_, _, history) = queue.start_next().unwrap();
        assert!(queue.retry(first).is_none());
        queue
            .finish(second, history, Err("offline".into()))
            .unwrap();
        assert!(queue.retry(first).is_none());
        let third = queue.retry(second).unwrap();
        let (_, _, history) = queue.start_next().unwrap();
        queue.finish(third, history, Ok(Report::default())).unwrap();
        assert!(queue.retry(second).is_none());
    }

    #[test]
    fn only_waiting_jobs_can_be_removed_and_only_one_job_runs() {
        let mut queue = Queue::default();
        let first = queue.add(task());
        let second = queue.add(task());
        let third = queue.add(task());
        let (id, _, history) = queue.start_next().unwrap();
        assert_eq!(first, id);
        assert!(queue.start_next().is_none());
        assert!(!queue.remove(first));
        assert!(queue.remove(second));
        assert!(queue.retry(first).is_none());
        queue.finish(id, history, Err("offline".into())).unwrap();
        let retry = queue.retry(first).unwrap();
        assert_eq!(queue.start_next().unwrap().0, third);
        assert!(
            queue
                .finish(id, History::default(), Ok(Report::default()))
                .is_none()
        );
        assert!(queue.busy());
        queue
            .finish(third, History::default(), Ok(Report::default()))
            .unwrap();
        assert_eq!(queue.start_next().unwrap().0, retry);
        queue
            .finish(retry, History::default(), Ok(Report::default()))
            .unwrap();
        assert!(!queue.busy());
        assert!(queue.retry(retry).is_none());
    }
}
