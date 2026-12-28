use super::{Cuby, Message, PageKind};
use crate::{
    platform,
    queue::{Entry, Status},
    task::Report,
    transfer::History,
};
use fltk::{dialog, prelude::*};

// 和原有零位小数格式一致，但不把浮点格式化代码带进发布文件。
fn display_percent(percent: f64) -> u32 {
    percent.round_ties_even() as u32
}

impl Cuby {
    pub(super) fn enqueue(&mut self) {
        match self.build_task() {
            Ok(task) => {
                let id = self.queue.add(task);
                self.focused_task_id = Some(id);
                self.set_info(&format!("已加入任务队列：#{id}"));
                self.start_next();
            }
            Err(e) => self.set_info(&e),
        }
    }

    fn start_next(&mut self) {
        if let Some((id, task, mut history)) = self.queue.start_next() {
            let sender = self.sender;
            std::thread::spawn(move || {
                let result = task.run(&mut history, |done, file| {
                    sender.send(Message::Progress {
                        id,
                        done,
                        file: file.to_owned(),
                    });
                });
                sender.send(Message::Finished {
                    id,
                    history,
                    result,
                });
            });
        }
        self.refresh_tasks();
    }

    pub(super) fn finish_task(
        &mut self,
        id: u64,
        history: History,
        result: Result<Report, String>,
    ) {
        let details = result
            .as_ref()
            .ok()
            .map(Report::details)
            .unwrap_or_default();
        let Some(entry) = self.queue.finish(id, history, result) else {
            return;
        };
        let summary = format!("#{} {}：{}", id, entry.task.title, entry.detail);
        self.set_info(&summary);
        self.start_next();
        if !details.is_empty() {
            dialog::message_default(&format!("{summary}\n\n{details}"));
        }
    }

    fn selected_task(&self) -> Option<&Entry> {
        self.queue
            .entries()
            .iter()
            .find(|entry| Some(entry.id) == self.focused_task_id)
    }

    pub(super) fn select_task(&mut self) {
        let index = (self.tasks.list.browser.value() as usize).checked_sub(1);
        self.focused_task_id = index
            .and_then(|i| self.queue.entries().get(i))
            .map(|e| e.id);
        self.refresh_tasks();
    }

    pub(super) fn task_menu(&mut self, x: i32, y: i32) {
        self.select_task();
        if self.selected_task().is_none() {
            return;
        }
        self.tasks
            .menu
            .resize(x - self.wind.x(), y - self.wind.y(), 1, 1);
        match self
            .tasks
            .menu
            .popup()
            .and_then(|item| item.label())
            .as_deref()
        {
            Some("打开目录") => self.open_task_folder(),
            Some("移除") => self.remove_task(),
            Some("重试") => self.retry_task(),
            _ => (),
        }
    }

    pub(super) fn open_task_folder(&mut self) {
        let Some(entry) = self.selected_task() else {
            return;
        };
        let task = &entry.task;
        let path = task
            .target
            .ancestors()
            .take(2)
            .find(|p| p.is_dir())
            .unwrap_or(&task.source);
        if let Err(e) = platform::open_path(path) {
            dialog::message_default(&format!("打开任务目录失败：{e}"));
        }
    }

    pub(super) fn remove_task(&mut self) {
        let Some(id) = self.focused_task_id else {
            return;
        };
        if self.queue.remove(id) {
            self.focused_task_id = self.queue.entries().last().map(|e| e.id);
            self.set_info(&format!("已移除等待任务 #{id}"));
            self.refresh_tasks();
        } else {
            dialog::message_default("只能移除等待中的任务");
        }
    }

    pub(super) fn retry_task(&mut self) {
        let Some(id) = self.focused_task_id else {
            return;
        };
        if let Some(new_id) = self.queue.retry(id) {
            self.focused_task_id = Some(new_id);
            self.set_info(&format!("任务 #{id} 已重新入队：#{new_id}"));
            self.start_next();
        } else {
            dialog::message_default("只能重试失败或部分完成的任务");
        }
    }

    pub(super) fn refresh_tasks(&mut self) {
        if self.active_page != PageKind::Task {
            return;
        }
        let entries = self.queue.entries();
        let selection = entries
            .iter()
            .position(|entry| Some(entry.id) == self.focused_task_id);
        if entries.is_empty() || self.tasks.list.browser.size() as usize > entries.len() {
            self.tasks.list.browser.clear();
        }
        for (index, entry) in entries.iter().enumerate() {
            let row = index as i32 + 1;
            let line = format!(
                "#{:02} [{}] {} ({}/{})",
                entry.id,
                entry.status.label(),
                entry.task.title,
                entry.done,
                entry.task.videos.len()
            );
            if row > self.tasks.list.browser.size() {
                self.tasks.list.add(&line);
            } else if self.tasks.list.browser.text(row).as_deref() != Some(&line) {
                self.tasks.list.browser.set_text(row, &line);
            }
        }

        self.tasks.list.update_title("任务队列");
        let entry = selection.map(|i| &entries[i]);
        if let Some(i) = selection {
            let row = i as i32 + 1;
            if self.tasks.list.browser.value() != row {
                self.tasks.list.browser.select(row);
            }
        }
        for (button, enabled) in [
            (&mut self.tasks.open, entry.is_some()),
            (
                &mut self.tasks.remove,
                entry.is_some_and(|e| e.status == Status::Queued),
            ),
            (
                &mut self.tasks.retry,
                entry.is_some_and(|e| e.status.retryable()),
            ),
        ] {
            if enabled {
                button.activate();
            } else {
                button.deactivate();
            }
        }

        let Some(entry) = entry else {
            self.tasks.summary.hide();
            self.tasks.page.layout();
            return;
        };
        if !self.tasks.summary.visible() {
            self.tasks.summary.show();
            self.tasks.page.layout();
        }
        let count = entry.task.videos.len();
        let percent = 100. * entry.done as f64 / count.max(1) as f64;
        self.tasks.progress.set_value(percent);
        let color = match entry.status {
            Status::Completed => super::theme::GREEN,
            Status::Failed | Status::Partial => fltk::enums::Color::from_hex(0xC46135),
            _ => super::theme::BLUE,
        };
        self.tasks.progress.set_selection_color(color);
        self.tasks.status.set_label_color(color);
        self.tasks.status.set_label(&format!(
            "{}    ·    {} / {}   ({}%)     {}",
            entry.status.label(),
            entry.done,
            count,
            display_percent(percent),
            entry.task.title
        ));
        let details = format!(
            "{}\n{}\n{}",
            entry.task.source.display(),
            entry.task.target.display(),
            entry.detail
        );
        self.tasks.detail.set_label(&details);
        self.tasks.detail.set_tooltip(&details);
    }
}

#[test]
fn percent_label_preserves_rounding() {
    for total in 1..=128 {
        for done in 0..=total {
            let percent = 100.0 * done as f64 / total as f64;
            assert_eq!(
                display_percent(percent).to_string(),
                format!("{percent:.0}")
            );
        }
    }
}
