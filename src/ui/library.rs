use super::{Cuby, Message, UiMode};
use crate::{
    bangumi_api::{self, Episodes, Subject},
    files, platform,
    task::Task,
    transfer::{self, Mode},
};
use fltk::{dialog, prelude::*};
use std::path::{Path, PathBuf};

fn choose_folder(title: &str) -> Option<String> {
    let mut dialog = dialog::NativeFileChooser::new(dialog::FileDialogType::BrowseDir);
    dialog.set_title(title);
    dialog.show();
    let path = dialog.filename();
    if !path.is_dir() {
        return None;
    }
    path.into_os_string().into_string().ok()
}

impl Cuby {
    pub(super) fn choose_target(&mut self) {
        if let Some(target) = choose_folder("选择目标目录（A）") {
            self.show_page(super::PageKind::List);
            self.anime_path = target;
            self.paths.update(&self.base_path, &self.anime_path);
            self.set_info("已选择目标目录");
        }
    }

    pub(super) fn choose_source(&mut self) {
        if let Some(source) = choose_folder("选择源目录（B）") {
            self.load_source(source);
        }
    }

    // 换目录和发起新搜索时，连同尚未返回的请求一起作废（包括同名搜索）。
    fn reset_search(&mut self) {
        self.request_id += 1;
        self.ui_mode = UiMode::Idle;
        self.results.clear("搜索番名，双击结果加载剧集");
        self.results.update_title("番剧搜索");
    }

    pub(super) fn load_source(&mut self, source: String) {
        self.show_page(super::PageKind::List);
        self.reset_search();
        self.files.clear("当前目录没有可处理的视频");
        self.base_path = source;
        self.paths.update(&self.base_path, &self.anime_path);
        let path = Path::new(&self.base_path);
        let folder = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let query = files::extract_anime_name(folder).unwrap_or_else(|| folder.to_owned());
        self.search_input.set_value(&query);
        match files::videos(path) {
            Ok(files) => {
                for file in files {
                    self.files.add(&file);
                }
                self.set_info(&format!(
                    "已载入 {} 个视频，请搜索番剧并选择对应条目",
                    self.files.browser.size()
                ));
            }
            Err(e) => self.set_info(&format!("读取源目录失败：{e}")),
        }
        self.files.update_title("本地文件");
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
            }
        }
    }

    pub(super) fn build_task(&self) -> Result<Task, String> {
        let source = PathBuf::from(&self.base_path);
        if !source.is_dir() {
            return Err("请选择有效的源目录（B）".into());
        }
        if self.anime_path.is_empty() {
            return Err("请选择目标目录（A）".into());
        }
        let UiMode::EpisodeList { subject, episodes } = &self.ui_mode else {
            return Err("请先搜索并双击选择番剧".into());
        };
        let videos = (1..=self.files.browser.size())
            .map(|i| self.files.browser.text(i))
            .collect::<Option<Vec<_>>>()
            .ok_or("文件列表已改变，请重新选择源目录")?;
        if videos.is_empty() {
            return Err("源目录中没有可处理的视频".into());
        }

        // FLTK 把第二个按钮作为回车默认项；关闭对话框和回车均不得提交。
        let names = episodes.formatted_names();
        if videos.len() != names.len() {
            let message = format!(
                "文件 {} 个，正篇 {} 集。程序只按两列顺序配对，不会自动跳过缺集，多出的文件不处理。\n请确认顺序正确后再继续。",
                videos.len(),
                names.len()
            );
            if dialog::choice2_default(&message, "继续", "返回检查", "") != Some(0) {
                return Err("未加入队列，请检查文件与剧集顺序".into());
            }
        }

        let title = format!("{}({})", subject.display_name(), episodes.year);
        let target = Path::new(&self.anime_path).join(files::clean_filename(&title));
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
        Ok(Task {
            title,
            source,
            target,
            videos,
            names,
            mode,
        })
    }
}
