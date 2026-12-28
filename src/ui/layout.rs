use super::*;
use fltk::{enums::Event, group::Group};

fn style_nav_button(button: &mut Button, active: bool) {
    button.clear_visible_focus();
    button.set_label_size(16);
    button.set_label_color(enums::Color::from_hex_str("#31404D").unwrap());

    if active {
        button.set_frame(enums::FrameType::RFlatBox);
        button.set_color(enums::Color::from_hex_str("#F7FBFF").unwrap());
    } else {
        button.set_frame(enums::FrameType::FlatBox);
        button.set_color(enums::Color::from_hex_str("#E8E8E8").unwrap());
        button.set_label_color(enums::Color::from_hex_str("#55636F").unwrap());
    }
}

fn style_toolbar_button(button: &mut impl WidgetExt) {
    button.clear_visible_focus();
    button.set_frame(enums::FrameType::ThinUpBox);
    button.set_color(enums::Color::from_hex_str("#EFEFEF").unwrap());
    button.set_label_color(enums::Color::from_hex_str("#2D3944").unwrap());
    button.set_label_size(14);
}

impl Cuby {
    pub(super) fn new() -> Self {
        // 创建应用和窗口
        let app = app::App::default();
        let (sender, receiver) = app::channel::<Message>();
        let mut wind = Window::default()
            .with_size(1200, 600)
            .with_label("BGM Rename Cuby");

        let mut shell = Flex::default_fill().column();
        shell.set_margin(0);
        shell.set_pad(0);

        let (top_bar, search_input) = toolbar(sender);
        let mut body_shell = Flex::default_fill().row();
        body_shell.set_margin(0);
        body_shell.set_pad(0);

        let mut nav_col = Flex::default().column();
        nav_col.set_margin(0);
        nav_col.set_pad(0);
        nav_col.set_frame(enums::FrameType::FlatBox);
        nav_col.set_color(enums::Color::from_hex_str("#DCDCDC").unwrap());
        let top_spacer = Frame::default();

        let mut list_nav_btn = Button::default().with_label("列\n表");
        list_nav_btn.emit(sender, Message::ShowListPage);
        let mut task_nav_btn = Button::default().with_label("任\n务");
        task_nav_btn.emit(sender, Message::ShowTaskPage);
        style_nav_button(&mut list_nav_btn, true);
        style_nav_button(&mut task_nav_btn, false);
        nav_col.fixed(&top_spacer, 22);
        nav_col.fixed(&list_nav_btn, 92);
        nav_col.fixed(&task_nav_btn, 92);
        nav_col.end();

        let content_group = Group::default_fill();

        let (list_page, file_browser, search_browser, info_frame) = list_page(sender);
        let mut tasks = task_panel(sender);
        tasks.page.hide();

        content_group.end();

        body_shell.fixed(&nav_col, 50);
        body_shell.end();

        shell.fixed(&top_bar, 40);
        shell.end();

        wind.resizable(&shell);
        wind.end();
        wind.size_range(700, 400, 0, 0);
        wind.set_callback(move |_| sender.send(Message::Exit));
        wind.show();
        Self {
            app,
            sender,
            wind,
            list_nav_btn,
            task_nav_btn,
            list_page,
            tasks,
            file_browser,
            search_browser,
            search_input,
            info_frame,
            receiver,

            base_path: String::new(),
            anime_path: String::new(),
            ui_mode: UiMode::Idle,
            request_id: 0,
            queue: Queue::default(),
            focused_task_id: None,
            active_page: PageKind::List,
        }
    }

    pub(super) fn show_page(&mut self, page: PageKind) {
        self.active_page = page;
        match self.active_page {
            PageKind::List => {
                self.list_page.show();
                self.tasks.page.hide();
                style_nav_button(&mut self.list_nav_btn, true);
                style_nav_button(&mut self.task_nav_btn, false);
            }
            PageKind::Task => {
                self.list_page.hide();
                self.tasks.page.show();
                self.refresh_tasks();
                style_nav_button(&mut self.list_nav_btn, false);
                style_nav_button(&mut self.task_nav_btn, true);
            }
        }
    }
}

fn toolbar(sender: app::Sender<Message>) -> (Flex, Input) {
    let mut top_bar = Flex::default().row();
    top_bar.set_margin(4);
    top_bar.set_pad(8);

    let mut menu_group = Flex::default().row();
    menu_group.set_margin(0);
    menu_group.set_pad(0);
    let mut menu_btn = MenuButton::default().with_label("菜单");
    menu_btn.add_choice("注册");
    menu_btn.add_choice("注销");
    menu_btn.add_choice("关于");
    menu_btn.add_choice("退出");
    style_toolbar_button(&mut menu_btn);
    menu_btn.set_callback(move |m| match m.choice().unwrap_or_default().as_str() {
        "注册" => sender.send(Message::Register),
        "注销" => sender.send(Message::Logout),
        "关于" => sender.send(Message::About),
        "退出" => sender.send(Message::Exit),
        _ => (),
    });
    menu_group.fixed(&menu_btn, 74);
    menu_group.end();

    let mut path_group = Flex::default().row();
    path_group.set_margin(0);
    path_group.set_pad(6);
    let mut btn_b = Button::default().with_label("|🌀|");
    btn_b.emit(sender, Message::ChooseSource);
    style_toolbar_button(&mut btn_b);
    btn_b.set_tooltip("选择源目录（B）");
    let mut btn_a = Button::default().with_label("|🎬|");
    btn_a.emit(sender, Message::ChooseTarget);
    style_toolbar_button(&mut btn_a);
    btn_a.set_tooltip("选择目标目录（A）");
    path_group.fixed(&btn_b, 52);
    path_group.fixed(&btn_a, 52);
    path_group.end();

    let mut search_group = Flex::default().row();
    search_group.set_margin(0);
    search_group.set_pad(6);
    let mut search_input = Input::default();
    search_input.set_frame(enums::FrameType::DownBox);
    search_input.set_text_size(14);
    let mut search_btn = Button::default().with_label("🔍");
    search_btn.emit(sender, Message::Search);
    style_toolbar_button(&mut search_btn);
    search_group.fixed(&search_input, 360);
    search_group.fixed(&search_btn, 58);
    search_group.end();

    top_bar.fixed(&menu_group, 74);
    top_bar.fixed(&path_group, 110);
    top_bar.fixed(&search_group, 424);
    let _bar_fill = Frame::default();
    top_bar.end();

    (top_bar, search_input)
}

fn list_page(sender: app::Sender<Message>) -> (Flex, HoldBrowser, HoldBrowser, Frame) {
    let mut list_page = Flex::default_fill().column();
    list_page.set_margin(0);
    list_page.set_pad(4);

    // 中区域：文件列表和搜索列表
    let mut mid_flex = Flex::default().row();

    let mut file_browser = HoldBrowser::default();
    file_browser.set_selection_color(enums::Color::from_hex_str("#9999FF").unwrap());

    {
        file_browser.set_format_char('\x1f');
        // FLTK 先更新选中行，松手时再移动一次，避免快速拖动漏掉起点。
        file_browser.super_handle_first(true);
        let mut drag_item = 0;
        file_browser.handle(move |browser, event| match event {
            Event::Push => {
                drag_item = browser.value();
                sender.send(Message::FileBrowserPush);
                false
            }
            Event::Released => {
                let current = browser.value();
                if drag_item > 0 && current > 0 && drag_item != current {
                    browser.move_item(current, drag_item);
                    browser.select(current);
                }
                drag_item = 0;
                false
            }
            _ => false,
        });
    }

    let mut search_browser = HoldBrowser::default();
    search_browser.set_format_char('\x1f');
    search_browser.set_selection_color(enums::Color::from_hex_str("#39C5BB").unwrap());

    {
        search_browser.handle(move |_browser, event| match event {
            Event::Push => {
                if app::event_button() == 3 {
                    sender.send(Message::SearchBrowserRightClick);
                } else if app::event_clicks() {
                    sender.send(Message::SearchBrowserDoubleClick);
                } else {
                    sender.send(Message::SearchBrowserPush);
                }
                false
            }
            _ => false,
        });
    }
    mid_flex.fixed(&search_browser, 400);
    mid_flex.end();

    // 下区域：路径信息Frame和开始按钮
    let mut bottom_flex = Flex::default().row();
    let mut info_frame = Frame::default().with_label("@");
    info_frame.set_align(enums::Align::Left | enums::Align::Inside);

    // 创建一个垂直布局来包含按钮和底部边距
    let mut btn_container = Flex::default().column();
    let mut start_btn = Button::default().with_label("开始");
    start_btn.emit(sender, Message::Start);

    let bottom_margin = Frame::default();
    btn_container.fixed(&bottom_margin, 2);
    btn_container.end();

    let right_margin = Frame::default();

    // 开始按钮布局
    bottom_flex.fixed(&btn_container, 60);
    bottom_flex.fixed(&right_margin, 5);
    bottom_flex.end();

    list_page.fixed(&bottom_flex, 30);
    list_page.end();

    (list_page, file_browser, search_browser, info_frame)
}

pub(super) struct TaskPanel {
    pub(super) page: Flex,
    pub(super) browser: HoldBrowser,
    pub(super) menu: MenuButton,
    pub(super) progress: Progress,
    pub(super) status: Frame,
    pub(super) open: Button,
    pub(super) remove: Button,
    pub(super) retry: Button,
    pub(super) detail: Frame,
}

fn task_panel(sender: app::Sender<Message>) -> TaskPanel {
    let mut task_page = Flex::default_fill().column();
    task_page.set_margin(2);
    task_page.set_pad(6);

    let mut task_header = Frame::default().with_label("任务队列");
    task_header.set_align(enums::Align::Left | enums::Align::Inside);
    task_header.set_label_size(20);
    task_page.fixed(&task_header, 32);

    let mut task_browser = HoldBrowser::default();
    task_browser.add("当前还没有排队任务");

    {
        task_browser.handle(move |_browser, event| match event {
            Event::Push => {
                if app::event_button() == 3 {
                    sender.send(Message::TaskBrowserRightClick {
                        x: app::event_x_root(),
                        y: app::event_y_root(),
                    });
                } else {
                    sender.send(Message::TaskBrowserPush);
                }
                false
            }
            _ => false,
        });
    }

    let mut task_context_menu = MenuButton::new(0, 0, 1, 1, None);
    task_context_menu.add_choice("打开目录");
    task_context_menu.add_choice("移除");
    task_context_menu.add_choice("重试");
    task_context_menu.hide();

    let mut task_progress = Progress::default();
    task_progress.set_minimum(0.0);
    task_progress.set_maximum(100.0);
    task_progress.set_value(0.0);
    task_progress.set_label("0%");

    let mut task_status_row = Flex::default().row();
    let mut task_status_frame = Frame::default().with_label("状态：空闲");
    task_status_frame.set_align(enums::Align::Left | enums::Align::Inside);
    let mut task_open_folder_btn = Button::default().with_label("📁");
    task_open_folder_btn.emit(sender, Message::OpenTaskFolder);
    task_open_folder_btn.set_tooltip("打开任务对应文件夹");
    let mut task_remove_btn = Button::default().with_label("移除");
    task_remove_btn.emit(sender, Message::RemoveQueuedTask);
    task_remove_btn.set_tooltip("移除等待中的任务");
    let mut task_retry_btn = Button::default().with_label("重试");
    task_retry_btn.emit(sender, Message::RetryTask);
    task_retry_btn.set_tooltip("重新加入失败或部分完成的任务");
    task_status_row.fixed(&task_open_folder_btn, 36);
    task_status_row.fixed(&task_remove_btn, 52);
    task_status_row.fixed(&task_retry_btn, 52);
    task_status_row.end();

    let mut task_detail_frame = Frame::default().with_label("在列表页点击「开始」添加任务。");
    task_detail_frame.set_align(enums::Align::Left | enums::Align::Inside | enums::Align::Top);

    task_page.fixed(&task_progress, 26);
    task_page.fixed(&task_status_row, 28);
    task_page.fixed(&task_detail_frame, 100);
    task_open_folder_btn.deactivate();
    task_remove_btn.deactivate();
    task_retry_btn.deactivate();
    task_page.end();

    TaskPanel {
        page: task_page,
        browser: task_browser,
        menu: task_context_menu,
        progress: task_progress,
        status: task_status_frame,
        open: task_open_folder_btn,
        remove: task_remove_btn,
        retry: task_retry_btn,
        detail: task_detail_frame,
    }
}
