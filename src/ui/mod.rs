use fltk::dialog;

use fltk::{app, frame::Frame, group::Flex, input::Input, prelude::*, window::Window};

use crate::{bangumi_api, cli::CliArgs, platform, queue::Queue, task::Report, transfer::History};
mod chrome;
mod header;
mod icons;
mod layout;
mod library;
mod menu;
mod paths;
mod preview;
mod tasks;
mod theme;

#[derive(Clone)]
enum Message {
    ShowMenu {
        keyboard: bool,
    },
    DismissMenu,
    Register,
    Logout,
    About,
    Exit,
    Minimize,
    ToggleMaximize,
    BrowsePath(paths::Directory),
    ApplyPath(paths::Directory),
    Search,
    OpenPreview,
    Confirm,
    BackToFiles,
    PairBy(crate::pairing::Strategy),
    SelectPair(usize),
    AssignPair,
    SkipPair,
    ResetPair,
    ShowListPage,
    ShowTaskPage,

    FileBrowserPush,
    SearchBrowserPush,
    SelectTask(i32),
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
    header: header::Header,
    menu: menu::Popup,
    paths: paths::Paths,
    list_page: Flex,
    body: Flex,
    columns: Flex,
    preview: preview::Preview,
    start: fltk::button::Button,
    confirm: fltk::button::Button,
    tasks: layout::TaskPanel,
    files: layout::List,
    results: layout::List,
    search_input: Input,
    info_frame: Frame,
    receiver: app::Receiver<Message>,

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
    ui.load_paths(args);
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
            Message::ShowMenu { keyboard } => self.show_menu(keyboard),
            Message::DismissMenu => self.dismiss_menu(),
            Message::Minimize => self.wind.iconize(),
            Message::ToggleMaximize => {
                if self.wind.maximize_active() {
                    self.wind.un_maximize();
                } else {
                    self.wind.maximize();
                }
                self.wind.redraw();
            }
            Message::Exit if self.queue.busy() => {
                self.show_page(PageKind::Task);
                dialog::message_default(
                    "仍有文件正在处理。请等待完成后退出，可在任务页移除等待项。",
                );
            }
            Message::Exit => self.wind.hide(),
            Message::Register => match self.paths.target_dir() {
                Ok(path) => match path.to_str() {
                    Some(target) => show_menu_result(platform::register(target), "右键菜单已注册"),
                    None => self.set_info("目标目录编码无效"),
                },
                Err(e) => self.set_info(&e),
            },
            Message::Logout => show_menu_result(platform::unregister(), "右键菜单已注销"),
            Message::About => {
                if let Err(e) = platform::open_url("https://github.com/uuzp/bgm_rename_cuby") {
                    self.set_info(&format!("打开项目主页失败：{e}"));
                }
            }
            Message::BrowsePath(kind) => self.browse_path(kind),
            Message::ApplyPath(kind) => self.apply_path(kind),
            Message::Search => self.search(),
            Message::OpenPreview => {
                if self.active_page == PageKind::List && !self.preview.panel.visible() {
                    self.open_preview();
                }
            }
            Message::Confirm => {
                if self.active_page == PageKind::List && self.preview.panel.visible() {
                    self.enqueue();
                }
            }
            Message::BackToFiles
            | Message::PairBy(_)
            | Message::SelectPair(_)
            | Message::AssignPair
            | Message::SkipPair
            | Message::ResetPair => self.preview_message(msg),
            Message::ShowListPage => self.show_page(PageKind::List),
            Message::ShowTaskPage => self.show_page(PageKind::Task),
            Message::FileBrowserPush => self.set_info("上下拖动本地文件，调整与右侧剧集的对应顺序"),
            Message::SearchBrowserPush => match self.ui_mode {
                UiMode::SearchResults { .. } => {
                    self.set_info("双击加载剧集，右键打开 Bangumi 网页")
                }
                UiMode::EpisodeList { .. } => {
                    self.set_info("点击「配对预览」核对每个文件的实际目标名")
                }
                UiMode::Idle => self.set_info("在搜索框输入番名，查找 Bangumi 条目"),
            },
            Message::SelectTask(row) => self.select_task(row),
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
        self.info_frame.set_tooltip(message);
    }
}

fn show_menu_result(result: std::io::Result<()>, success: &str) {
    match result {
        Ok(()) => dialog::message_default(success),
        Err(e) => dialog::message_default(&format!("右键菜单操作失败：{e}")),
    }
}
