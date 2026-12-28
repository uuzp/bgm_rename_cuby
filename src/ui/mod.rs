use fltk::dialog;

use fltk::{
    app, browser::HoldBrowser, button::Button, enums, frame::Frame, group::Flex, input::Input,
    menu::MenuButton, misc::Progress, prelude::*, window::Window,
};

use crate::{bangumi_api, cli::CliArgs, platform, queue::Queue, task::Report, transfer::History};
mod layout;
mod library;
mod tasks;

#[derive(Clone)]
enum Message {
    Register,
    Logout,
    About,
    Exit,
    ChooseTarget,
    ChooseSource,
    Search,
    Start,
    ShowListPage,
    ShowTaskPage,

    FileBrowserPush,
    SearchBrowserPush,
    TaskBrowserPush,
    TaskBrowserRightClick {
        x: i32,
        y: i32,
    },
    SearchBrowserDoubleClick,
    SearchBrowserRightClick,
    OpenTaskFolder,
    RemoveQueuedTask,
    RetryTask,

    SearchCompleted {
        request: u64,
        result: Result<Vec<bangumi_api::Subject>, String>,
    },
    EpisodesCompleted {
        request: u64,
        subject: bangumi_api::Subject,
        result: Result<bangumi_api::Episodes, String>,
    },
    Progress {
        id: u64,
        done: usize,
        file: String,
    },
    Finished {
        id: u64,
        history: History,
        result: Result<Report, String>,
    },
}
enum UiMode {
    Idle,
    SearchResults {
        subjects: Vec<bangumi_api::Subject>,
    },
    EpisodeList {
        subject: bangumi_api::Subject,
        episodes: bangumi_api::Episodes,
    },
}

struct Cuby {
    app: app::App,
    sender: app::Sender<Message>,
    wind: Window,
    list_nav_btn: Button,
    task_nav_btn: Button,
    list_page: Flex,
    tasks: layout::TaskPanel,
    file_browser: HoldBrowser,
    search_browser: HoldBrowser,
    search_input: Input,
    info_frame: Frame,
    receiver: app::Receiver<Message>,

    base_path: String,
    anime_path: String,

    ui_mode: UiMode,

    request_id: u64,
    queue: Queue,
    focused_task_id: Option<u64>,
    active_page: PageKind,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum PageKind {
    List,
    Task,
}

pub fn run(args: CliArgs) {
    let mut ui = Cuby::new();
    ui.anime_path = args.anime_path.unwrap_or_default();
    if let Some(source) = args.base_path {
        ui.load_source(source);
    }
    while ui.app.wait() {
        // 多个后台进度通知可能共用一次唤醒。
        while let Some(message) = ui.receiver.recv() {
            ui.handle(message);
            if !ui.wind.shown() {
                return;
            }
        }
    }
}

impl Cuby {
    fn handle(&mut self, msg: Message) {
        match msg {
            Message::Exit if self.queue.busy() => {
                self.show_page(PageKind::Task);
                dialog::message_default(
                    "仍有文件正在处理。请等待完成后退出，可在任务页移除等待项。",
                );
            }
            Message::Exit => self.wind.hide(),
            Message::Register if self.anime_path.is_empty() => self.set_info("请先选择目标目录"),
            Message::Register => {
                show_menu_result(platform::register(&self.anime_path), "右键菜单已注册")
            }
            Message::Logout => show_menu_result(platform::unregister(), "右键菜单已注销"),
            Message::About => {
                if let Err(e) = platform::open_url("https://github.com/uuzp/bgm_rename_cuby") {
                    self.set_info(&format!("打开项目主页失败：{e}"));
                }
            }
            Message::ChooseTarget => self.choose_target(),
            Message::ChooseSource => self.choose_source(),
            Message::Search => self.search(),
            Message::Start => self.enqueue(),
            Message::ShowListPage => self.show_page(PageKind::List),
            Message::ShowTaskPage => self.show_page(PageKind::Task),
            Message::FileBrowserPush => self.set_info(&format!("@ {}", self.base_path)),
            Message::SearchBrowserPush => self.set_info(&format!("@ {}", self.anime_path)),
            Message::TaskBrowserPush => self.select_task(),
            Message::TaskBrowserRightClick { x, y } => self.task_menu(x, y),
            Message::SearchBrowserDoubleClick => self.load_episodes(),
            Message::SearchBrowserRightClick => self.open_subject(),
            Message::OpenTaskFolder => self.open_task_folder(),
            Message::RemoveQueuedTask => self.remove_task(),
            Message::RetryTask => self.retry_task(),
            Message::SearchCompleted { request, result } => {
                if request == self.request_id {
                    self.show_results(result);
                }
            }
            Message::EpisodesCompleted {
                request,
                subject,
                result,
            } => {
                if request == self.request_id {
                    self.show_episodes(subject, result);
                }
            }
            Message::Progress { id, done, file } => {
                self.queue.progress(id, done, &file);
                self.refresh_tasks();
            }
            Message::Finished {
                id,
                history,
                result,
            } => self.finish_task(id, history, result),
        }
    }

    fn set_info(&mut self, message: &str) {
        self.info_frame.set_label(message);
    }
}

fn show_menu_result(result: std::io::Result<()>, success: &str) {
    match result {
        Ok(()) => dialog::message_default(success),
        Err(e) => dialog::message_default(&format!("右键菜单操作失败：{e}")),
    }
}
