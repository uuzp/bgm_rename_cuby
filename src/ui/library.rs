use super::{Cuby, Message, UiMode};
use crate::{
    bangumi_api::{self, Episodes, Subject},
    files, platform,
    task::Task,
    transfer::{self, Mode},
};
use fltk::{dialog, prelude::*};

impl Cuby {
    // 换目录和发起新搜索时，连同尚未返回的请求一起作废（包括同名搜索）。
    pub(super) fn reset_search(&mut self) {
        self.request_id += 1;
        self.preview.reset();
        self.show_files();
        self.ui_mode = UiMode::Idle;
        self.results.clear("搜索番名，双击结果加载剧集");
        self.results.update_title("番剧搜索");
    }

    pub(super) fn search(&mut self) {
        self.show_page(super::PageKind::List);
        let query = self.search_input.value().trim().to_owned();
        self.reset_search();
        if query.is_empty() {
            self.set_info("请输入搜索关键词");
            return;
        }
        self.results.clear("正在搜索 Bangumi…");
        self.set_info(&format!("正在搜索：{query}"));
        let sender = self.sender;
        let request = self.request_id;
        std::thread::spawn(move || {
            let result = bangumi_api::search_subjects(&query).map_err(|e| e.to_string());
            sender.send(Message::SearchCompleted { request, result });
        });
    }

    pub(super) fn show_results(&mut self, result: Result<Vec<Subject>, String>) {
        self.results.clear("搜索番名，双击结果加载剧集");
        self.results.update_title("番剧搜索");
        match result {
            Err(e) => self.set_info(&format!("搜索失败：{e}")),
            Ok(subjects) if subjects.is_empty() => self.set_info("未找到相关番剧，请更换关键词"),
            Ok(subjects) => {
                for subject in &subjects {
                    if subject.name_cn.is_empty() {
                        self.results.add(&subject.name);
                    } else {
                        self.results
                            .add(&format!("{} ({})", subject.name_cn, subject.name));
                    }
                }
                self.set_info(&format!("找到 {} 个结果，双击加载剧集", subjects.len()));
                self.results.update_title("搜索结果");
                self.ui_mode = UiMode::SearchResults { subjects };
            }
        }
    }

    fn selected_subject(&self) -> Option<&Subject> {
        let UiMode::SearchResults { subjects } = &self.ui_mode else {
            return None;
        };
        let index = (self.results.browser.value() as usize).checked_sub(1)?;
        subjects.get(index)
    }

    pub(super) fn open_subject(&mut self) {
        if let Some(subject) = self.selected_subject()
            && let Err(e) = platform::open_url(&format!("https://bgm.tv/subject/{}", subject.id))
        {
            self.set_info(&format!("打开 Bangumi 网页失败：{e}"));
        }
    }

    pub(super) fn load_episodes(&mut self) {
        let Some(subject) = self.selected_subject().cloned() else {
            return;
        };
        self.request_id += 1;
        let request = self.request_id;
        let sender = self.sender;
        self.set_info(&format!(
            "正在加载《{}》的剧集信息…",
            subject.display_name()
        ));
        std::thread::spawn(move || {
            let result = bangumi_api::get_episodes(&subject).map_err(|e| e.to_string());
            sender.send(Message::EpisodesCompleted {
                request,
                subject,
                result,
            });
        });
    }

    pub(super) fn show_episodes(&mut self, subject: Subject, result: Result<Episodes, String>) {
        match result {
            Err(e) => self.set_info(&format!("加载剧集失败：{e}")),
            Ok(episodes) if episodes.items.is_empty() => {
                self.set_info("未找到正篇剧集，请选择其他条目")
            }
            Ok(episodes) => {
                self.preview.reset();
                self.results.clear("");
                for name in episodes.formatted_names() {
                    self.results.add(&files::clean_filename(&name));
                }
                self.set_info(&format!(
                    "《{}》共 {} 集，请核对两列的对应顺序",
                    subject.display_name(),
                    episodes.items.len()
                ));
                self.results.update_title("剧集列表");
                self.ui_mode = UiMode::EpisodeList { subject, episodes };
                if self.files.browser.size() > 0 {
                    self.open_preview();
                }
            }
        }
    }

    pub(super) fn build_task(&self) -> Result<Task, String> {
        let source = self.paths.source_dir()?;
        let root = self.paths.target_dir()?;
        let UiMode::EpisodeList { subject, episodes } = &self.ui_mode else {
            return Err("请先搜索并双击选择番剧".into());
        };
        if !self.preview.panel.visible() {
            return Err("请先预览配对".into());
        }
        let pairs = self.preview.confirmed_pairs()?;

        let title = format!("{}({})", subject.display_name(), episodes.year);
        let target = root.join(files::clean_filename(&title));
        let mode = if transfer::different_volumes(&source, &target) {
            let message = format!(
                "源目录和目标目录不在同一卷，无法硬链接。复制视频需要额外空间和时间。\n\n源：{}\n目标：{}\n\n是否继续？",
                source.display(),
                target.display()
            );
            if dialog::choice2_default(&message, "继续复制", "取消", "") != Some(0) {
                return Err("已取消跨盘复制".into());
            }
            Mode::Copy
        } else {
            Mode::HardLink
        };
        let task = Task {
            title,
            source,
            target,
            pairs,
            mode,
        };
        task.check_target()?;
        Ok(task)
    }
}
