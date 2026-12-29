use super::{Cuby, Message, PageKind, UiMode, chrome, header, icons, theme::*};
use crate::queue::Queue;
use fltk::{
    app,
    browser::HoldBrowser,
    button::Button,
    draw,
    enums::{Align, CallbackTrigger, Event, FrameType, LabelType},
    frame::Frame,
    group::{Flex, Group},
    image::SvgImage,
    input::Input,
    misc::Progress,
    prelude::*,
    window::Window,
};

impl Cuby {
    pub(super) fn new() -> Self {
        let app = app::App::default().with_scheme(app::Scheme::Gtk);
        super::theme::init();
        let (sender, receiver) = app::channel::<Message>();
        let mut wind = Window::default()
            .with_size(1120, 704)
            .with_label(concat!("Cuby  ·  ", env!("CARGO_PKG_VERSION")));
        wind.set_color(CANVAS);
        let mut root = Flex::default_fill().column();
        root.set_pad(0);
        let (header, brand, gap) = header::header(sender, &mut wind);
        root.fixed(&header.bar, chrome::HEIGHT);
        root.fixed(&rule(), 1);

        let pages = Group::default_fill();
        let mut list_page = Flex::default_fill().column();
        list_page.set_pad(0);

        let mut body = Flex::default().column();
        body.set_margins(22, 18, 22, 18);
        body.set_pad(16);
        let paths = super::paths::Paths::new(sender);
        body.fixed(&paths.bar, 80);
        let mut columns = Flex::default().row();
        columns.set_pad(16);
        let files = files_card(sender);
        let (results, search_input) = results_card(sender);
        columns.end();
        let preview = super::preview::Preview::new(sender);
        body.end();

        let (footer, info_frame, actions) = footer(sender);
        list_page.fixed(&footer, 70);
        list_page.end();
        let mut tasks = task_panel(sender);
        tasks.page.hide();
        pages.end();
        root.end();

        let menu = super::menu::Popup::new(&mut wind, sender);
        wind.resizable(&root);
        wind.end();
        wind.size_range(chrome::MIN_WIDTH, chrome::MIN_HEIGHT, 0, 0);
        wind.set_callback(move |_| sender.send(Message::Exit));
        chrome::show(
            &mut wind,
            chrome::DragArea {
                brand,
                gap,
                menu_layer: menu.layer.clone(),
            },
        );
        Self {
            app,
            sender,
            receiver,
            wind,
            header,
            menu,
            paths,
            list_page,
            body,
            columns,
            preview,
            actions,
            tasks,
            files,
            results,
            search_input,
            info_frame,
            ui_mode: UiMode::Idle,
            request_id: 0,
            queue: Queue::default(),
            focused_task_id: None,
            active_page: PageKind::List,
        }
    }

    pub(super) fn show_page(&mut self, page: PageKind) {
        self.dismiss_menu();
        self.active_page = page;
        self.header.select(page);
        match page {
            PageKind::List => {
                self.tasks.page.hide();
                self.list_page.show();
            }
            PageKind::Task => {
                self.list_page.hide();
                self.tasks.page.show();
                self.refresh_tasks();
            }
        }
    }
}

fn card() -> Flex {
    let mut panel = Flex::default().column();
    panel.set_frame(CARD);
    panel.set_margins(12, 0, 12, 12);
    panel.set_pad(0);
    panel
}

fn card_header(panel: &mut Flex) -> Flex {
    let mut bar = Flex::default().row();
    bar.set_margins(6, 13, 5, 13);
    bar.set_pad(8);
    panel.fixed(&bar, 64);
    bar
}

/// 浏览器借用行图标，列表持有它直到窗口关闭。文字始终是原始文件名。
pub(super) struct List {
    pub browser: HoldBrowser,
    title: Frame,
    row_icon: SvgImage,
}

impl List {
    pub fn add(&mut self, name: &str) {
        self.browser.add(name);
        self.browser
            .set_icon(self.browser.size(), Some(self.row_icon.clone()));
    }

    pub fn update_title(&mut self, name: &str) {
        let count = self.browser.size();
        let label = if count == 0 {
            name.to_owned()
        } else {
            format!("{name}\t{count}")
        };
        if self.title.label() != label {
            self.title.set_label(&label);
        }
    }

    pub fn clear(&mut self, description: &str) {
        self.browser.clear();
        self.browser.set_label(description);
        self.browser.redraw();
    }
}

fn heading(name: &str, icon: &str) -> Frame {
    let mut title = Frame::default().with_label(name);
    let mut symbol = icons::icon(icon, if icon == icons::TV { PINK } else { BLUE }, 21);
    title.super_draw(false);
    title.draw(move |f| {
        let (x, y, w, h) = (f.x(), f.y(), f.w(), f.h());
        fill(x, y, w, h, PAPER);

        let label = f.label();
        let (title, count) = label.split_once('\t').unwrap_or((&label, ""));
        let (title, inset) = if w < 110 {
            (
                match title {
                    "番剧搜索" => "番剧",
                    "搜索结果" => "结果",
                    "剧集列表" => "剧集",
                    other => other,
                },
                0,
            )
        } else {
            symbol.draw(x, y + (h - 21) / 2, 21, 21);
            (title, 29)
        };
        text(
            title,
            (x + inset, y, w - inset, h),
            BOLD,
            16,
            INK,
            Align::Left,
        );
        let left = draw::width(title).ceil() as i32 + inset + 9;
        draw::set_font(BOLD, 12);
        let size = draw::width(count).ceil() as i32 + 12;
        if !count.is_empty() && left + size <= w {
            rounded(x + left, y + (h - 22) / 2, size, 22, 8, TINT);
            text(count, (x + left, y, size, h), BOLD, 12, BLUE, Align::Center);
        }
    });
    title
}

fn list(
    panel: &mut Flex,
    title: Frame,
    art: &str,
    empty: &'static str,
    description: &str,
    file: bool,
) -> List {
    panel.fixed(&rule(), 1);
    panel.fixed(&spacer(), 8);
    let mut browser = HoldBrowser::default();
    browser.set_frame(FrameType::FlatBox);
    browser.set_color(PAPER);
    browser.set_selection_color(TINT);
    browser.set_text_size(15);
    browser.set_format_char('\x1f');
    browser.set_label_type(LabelType::None);
    browser.set_label(description);
    browser.set_scrollbar_size(10);
    for mut scroll in [browser.scrollbar(), browser.hscrollbar()] {
        scroll.set_frame(FrameType::FlatBox);
        scroll.set_slider_frame(FrameType::RFlatBox);
        scroll.set_color(CANVAS);
        scroll.set_selection_color(fltk::enums::Color::from_hex(0xB6C8E2));
    }
    let mut image = icons::svg_image(art);
    browser.draw(move |b| {
        if b.size() != 0 {
            return;
        }
        let (x, y, w, h) = (b.x(), b.y(), b.w(), b.h());
        let height = (h - 74).clamp(0, 144);
        let width = height * 200 / 144;
        let top = y + (h - height - 64) / 2 - 5;
        fill(x, y, w, h, PAPER);
        if height > 24 {
            if image.width() != width {
                image.scale(width, height, true, true);
            }
            image.draw(x + (w - width) / 2, top, width, height);
        }
        text(
            empty,
            (x, top + height + 7, w, 24),
            BOLD,
            17,
            INK,
            Align::Center,
        );
        text(
            &b.label(),
            (x, top + height + 37, w, 22),
            NORMAL,
            14,
            MUTED,
            Align::Center,
        );
    });
    List {
        browser,
        title,
        row_icon: icons::row(file),
    }
}

fn files_card(sender: app::Sender<Message>) -> List {
    let mut panel = card();
    let bar = card_header(&mut panel);
    let title = heading("本地文件", icons::FILM);
    let mut hint = Frame::default().with_label("拖动调整顺序");
    hint.set_label_size(13);
    hint.set_label_color(MUTED);
    hint.set_align(Align::Right | Align::Inside);
    bar.end();
    let mut files = list(
        &mut panel,
        title,
        include_str!("../../images/ui/files.svg"),
        "还没有视频文件",
        "输入或选择源目录，载入要整理的视频",
        true,
    );
    let mut drag_item = 0;
    // FLTK 先更新选中行，松手时再移动一次，避免快速拖动漏掉起点。
    files.browser.super_handle_first(true);
    files.browser.handle(move |b, event| {
        match event {
            Event::Push => {
                drag_item = b.value();
                sender.send(Message::FileBrowserPush);
            }
            Event::Released => {
                let current = b.value();
                if drag_item > 0 && current > 0 && drag_item != current {
                    b.move_item(current, drag_item);
                    b.select(current);
                }
                drag_item = 0;
            }
            _ => (),
        }
        false
    });
    panel.end();
    files
}

fn search_box(sender: app::Sender<Message>) -> Input {
    let mut field = Flex::default().row();
    field.set_frame(FrameType::RFlatBox);
    field.set_color(CANVAS);
    field.set_margins(10, 4, 8, 4);
    field.set_pad(6);
    let mut lens = Frame::default();
    let mut icon = icons::icon(icons::SEARCH, MUTED, 17);
    lens.draw(move |f| icon.draw(f.x(), f.y() + (f.h() - 17) / 2, 17, 17));
    field.fixed(&lens, 17);
    let mut input = Input::default();
    input.set_frame(FrameType::FlatBox);
    input.set_color(CANVAS);
    input.set_text_color(INK);
    input.set_text_size(14);
    input.set_trigger(CallbackTrigger::EnterKeyAlways);
    input.emit(sender, Message::Search);
    input.draw(|i| {
        if i.value().is_empty() && !i.has_focus() {
            text(
                if i.w() < 90 {
                    "番名"
                } else {
                    "输入番剧名称"
                },
                (i.x() + 3, i.y(), i.w() - 3, i.h()),
                NORMAL,
                14,
                MUTED,
                Align::Left,
            );
        }
    });
    input.handle(|i, event| {
        if matches!(event, Event::Focus | Event::Unfocus) {
            i.redraw();
        }
        false
    });
    field.end();
    input
}

fn results_card(sender: app::Sender<Message>) -> (List, Input) {
    let mut panel = card();
    let mut bar = card_header(&mut panel);
    let title = heading("番剧搜索", icons::TV);
    // 窄窗口给搜索输入留出可用宽度；数量标记仍保留。
    bar.fixed(&title, 150);
    let heading = title.clone();
    bar.resize_callback(move |bar, _, _, width, _| {
        let wanted = if width < 405 { 86 } else { 150 };
        if heading.w() != wanted {
            bar.fixed(&heading, wanted);
            bar.layout();
        }
    });
    let input = search_box(sender);
    let mut search = button("搜索", true, None);
    search.emit(sender, Message::Search);
    bar.fixed(&search, 66);
    bar.end();
    let mut results = list(
        &mut panel,
        title,
        include_str!("../../images/ui/search.svg"),
        "查找番剧",
        "搜索番名，双击结果加载剧集",
        false,
    );
    results.browser.handle(move |_, event| {
        if event == Event::Push {
            sender.send(if app::event_button() == 3 {
                Message::SearchBrowserRightClick
            } else if app::event_clicks() {
                Message::SearchBrowserDoubleClick
            } else {
                Message::SearchBrowserPush
            });
        }
        false
    });
    panel.end();
    (results, input)
}

pub(super) struct Actions {
    bar: Flex,
    pub start: Button,
    pub confirm: Button,
}

impl Actions {
    pub fn show_confirm(&mut self, previewing: bool) {
        if previewing {
            self.start.hide();
            self.confirm.show();
        } else {
            self.confirm.hide();
            self.start.show();
        }
        // 兄弟控件切换可见性时，FLTK 不一定会主动重排嵌套的 Flex。
        self.bar.layout();
        self.bar.redraw();
    }
}

fn footer(sender: app::Sender<Message>) -> (Flex, Frame, Actions) {
    let mut footer = Flex::default().column();
    footer.set_frame(FrameType::FlatBox);
    footer.set_color(PAPER);
    footer.set_pad(0);
    footer.fixed(&rule(), 1);
    let mut bar = Flex::default().row();
    bar.set_margins(24, 13, 22, 13);
    bar.set_pad(10);
    let mut badge = Frame::default();
    let mut i = icons::icon(icons::INFO, MUTED, 18);
    badge.draw(move |f| i.draw(f.x(), f.y() + (f.h() - 18) / 2, 18, 18));
    bar.fixed(&badge, 18);
    let mut status =
        Frame::default().with_label("输入目录后按回车应用，也可以点「浏览」选择文件夹");
    status.super_draw(false);
    status.draw(|f| {
        fill(f.x(), f.y(), f.w(), f.h(), PAPER);
        text(
            &f.label(),
            (f.x(), f.y(), f.w(), f.h()),
            NORMAL,
            14,
            BODY,
            Align::Left,
        );
    });
    // 请求可能在鼠标按下与松开之间完成。两个动作分属独立按钮，旧回调永远不执行整理。
    let mut action = |label: &str, message: Message| {
        let mut b = button(label, true, Some(icons::icon(icons::PLAY, PAPER, 18)));
        b.set_callback(move |button| {
            if button.visible_r() && (app::event() != Event::Released || !app::event_clicks()) {
                sender.send(message.clone());
            }
        });
        bar.fixed(&b, 138);
        b
    };
    let start = action("配对预览", Message::OpenPreview);
    let mut confirm = action("确认整理", Message::Confirm);
    confirm.hide();
    bar.end();
    footer.end();
    (
        footer,
        status,
        Actions {
            bar,
            start,
            confirm,
        },
    )
}

pub(super) struct TaskPanel {
    pub page: Flex,
    pub list: List,
    pub summary: Flex,
    pub progress: Progress,
    pub status: Frame,
    pub open: Button,
    pub remove: Button,
    pub retry: Button,
    pub detail: Frame,
}

fn task_panel(sender: app::Sender<Message>) -> TaskPanel {
    let mut page = Flex::default_fill().column();
    page.set_margins(22, 18, 22, 18);
    page.set_pad(16);
    let mut panel = card();
    let mut bar = card_header(&mut panel);
    let title = heading("任务队列", icons::QUEUE);
    let mut open = button("打开目录", false, None);
    let mut remove = button("移除", false, None);
    let mut retry = button("重试", false, None);
    open.emit(sender, Message::OpenTaskFolder);
    remove.emit(sender, Message::RemoveQueuedTask);
    retry.emit(sender, Message::RetryTask);
    for (b, width) in [(&mut open, 94), (&mut remove, 68), (&mut retry, 68)] {
        b.deactivate();
        bar.fixed(b, width);
    }
    bar.end();
    let mut tasks = list(
        &mut panel,
        title,
        include_str!("../../images/ui/queue.svg"),
        "暂无整理任务",
        "在「文件整理」页确认配对后添加任务",
        false,
    );
    tasks.browser.set_trigger(CallbackTrigger::Changed);
    tasks
        .browser
        .set_callback(move |b| sender.send(Message::SelectTask(b.value())));
    tasks.browser.super_handle_first(true);
    tasks.browser.handle(move |b, event| {
        if event == Event::Push && app::event_button() == 3 {
            sender.send(Message::SelectTask(b.value()));
            sender.send(Message::TaskBrowserRightClick {
                x: app::event_x(),
                y: app::event_y(),
            });
        }
        false
    });
    panel.end();

    let mut summary = card();
    summary.set_margins(20, 12, 20, 14);
    summary.set_pad(8);
    let mut status = Frame::default();
    status.set_label_color(INK);
    status.set_label_font(BOLD);
    status.set_label_size(15);
    status.set_align(Align::Inside | Align::Left | Align::Clip);
    summary.fixed(&status, 24);
    let mut progress = Progress::default();
    progress.set_minimum(0.);
    progress.set_maximum(100.);
    progress.set_frame(FrameType::FlatBox);
    progress.set_color(CANVAS);
    progress.set_selection_color(BLUE);
    summary.fixed(&progress, 6);
    let mut detail = Frame::default();
    detail.super_draw(false);
    detail.draw(|f| {
        fill(f.x(), f.y(), f.w(), f.h(), PAPER);
        for (index, line) in f.label().lines().enumerate() {
            let y = f.y() + index as i32 * 23;
            if index < 2 {
                let label = if index == 0 {
                    "源目录"
                } else {
                    "目标目录"
                };
                text(label, (f.x(), y, 70, 23), NORMAL, 14, MUTED, Align::Left);
                let width = f.w() - 74;
                let path = path_label(line, width);
                text(
                    &path,
                    (f.x() + 74, y, width, 23),
                    NORMAL,
                    14,
                    BODY,
                    Align::Left,
                );
            } else {
                text(line, (f.x(), y, f.w(), 23), NORMAL, 14, BODY, Align::Left);
            }
        }
    });
    summary.end();
    page.fixed(&summary, 148);
    summary.hide();
    page.end();

    TaskPanel {
        page,
        summary,
        list: tasks,
        progress,
        status,
        open,
        remove,
        retry,
        detail,
    }
}
