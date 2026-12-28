use super::{Message, PageKind, chrome, icons, theme::*};
use fltk::{
    app,
    button::Button,
    draw,
    enums::{Align, Color, FrameType},
    frame::Frame,
    group::Flex,
    menu::MenuButton,
    prelude::*,
};

fn tab(sender: app::Sender<Message>, name: &str, path: &str, event: Message) -> Button {
    let mut b = Button::default().with_label(name);
    b.emit(sender, event);
    let mut selected = icons::icon(path, BLUE, 19);
    let mut normal = icons::icon(path, MUTED, 19);
    b.super_draw(false);
    hover(&mut b);
    b.draw(move |b| {
        let (x, y, w, h) = (b.x(), b.y(), b.w(), b.h());
        let active = b.label_color() == BLUE;
        fill(x, y, w, h, PAPER);
        if app::event_inside_widget(b) || b.has_focus() {
            rounded(x + 3, y + 11, w - 6, h - 22, 9, Color::from_hex(0xF4F8FF));
        }
        if active {
            rounded(x + 15, y + h - 3, w - 30, 3, 2, BLUE);
        }
        let icon = if active { &mut selected } else { &mut normal };
        icon.draw(x + 17, y + (h - 19) / 2, 19, 19);
        text(
            &b.label(),
            (x + 44, y, w - 44, h),
            if active { BOLD } else { NORMAL },
            15,
            b.label_color(),
            Align::Left,
        );
    });
    b
}

pub(super) struct Header {
    pub bar: Flex,
    files: Button,
    tasks: Button,
}

impl Header {
    pub fn select(&mut self, page: PageKind) {
        for (btn, kind) in [
            (&mut self.files, PageKind::List),
            (&mut self.tasks, PageKind::Task),
        ] {
            btn.set_label_color(if page == kind { BLUE } else { BODY });
            btn.redraw();
        }
    }
}

pub(super) fn header(
    sender: app::Sender<Message>,
    wind: &mut fltk::window::Window,
) -> (Header, chrome::DragArea) {
    let mut bar = Flex::default().row();
    bar.set_margins(22, 0, 12, 0);
    bar.set_pad(4);
    bar.set_frame(FrameType::FlatBox);
    bar.set_color(PAPER);

    let mut logo = icons::logo();
    wind.set_icon(Some(logo.clone()));
    logo.scale(44, 44, true, true);
    let mut brand = Frame::default();
    brand.draw(move |f| {
        let (x, y, h) = (f.x(), f.y(), f.h());
        logo.draw(x, y + (h - 44) / 2, 44, 44);
        text("Cuby", (x + 52, y - 1, 86, h), BOLD, 26, INK, Align::Left);
        fill(x + 142, y + (h - 24) / 2, 1, 24, LINE);
    });
    bar.fixed(&brand, 157);
    let files = tab(sender, "文件整理", icons::LIST, Message::ShowListPage);
    let tasks = tab(sender, "任务队列", icons::QUEUE, Message::ShowTaskPage);
    bar.fixed(&files, 122);
    bar.fixed(&tasks, 122);
    let gap = spacer();

    let mut menu = MenuButton::default().with_label("菜单");
    menu.add_choice("注册右键菜单|注销右键菜单|_关于 Cuby|退出");
    menu.set_text_size(14);
    menu.set_text_color(INK);
    menu.set_color(PAPER);
    menu.set_selection_color(TINT);
    menu.set_callback(move |m| match m.value() {
        0 => sender.send(Message::Register),
        1 => sender.send(Message::Logout),
        2 => sender.send(Message::About),
        3 => sender.send(Message::Exit),
        _ => (),
    });
    let mut glyph = icons::icon(icons::MENU, BODY, 18);
    menu.super_draw(false);
    hover(&mut menu);
    menu.draw(move |m| {
        let (x, y, w, h) = (m.x(), m.y(), m.w(), m.h());
        fill(x, y, w, h, PAPER);
        if app::event_inside_widget(m) || m.has_focus() {
            rounded(x, y + 13, w, h - 26, 8, TINT);
        }
        glyph.draw(x + 11, y + (h - 18) / 2, 18, 18);
        text(
            "菜单",
            (x + 37, y, w - 37, h),
            NORMAL,
            14,
            BODY,
            Align::Left,
        );
    });
    bar.fixed(&menu, 78);
    chrome::controls(&mut bar, wind, sender);
    bar.end();
    let mut header = Header { bar, files, tasks };
    header.select(PageKind::List);
    (header, chrome::DragArea { brand, gap })
}

fn folder(sender: app::Sender<Message>, source: bool) -> Button {
    let mut b = Button::default();
    let (title, placeholder, icon, color, tint, event) = if source {
        (
            "源目录",
            "选择视频所在文件夹",
            icons::FOLDER,
            BLUE,
            TINT,
            Message::ChooseSource,
        )
    } else {
        (
            "目标目录",
            "选择整理后的保存位置",
            icons::TARGET,
            GREEN,
            Color::from_hex(0xE0F7F3),
            Message::ChooseTarget,
        )
    };
    b.emit(sender, event);
    b.set_tooltip(placeholder);
    b.super_draw(false);
    hover(&mut b);
    let mut folder = icons::icon(icon, color, 23);
    let mut chevron = icons::icon(icons::CHEVRON, MUTED, 17);
    b.draw(move |b| {
        let (x, y, w, h) = (b.x(), b.y(), b.w(), b.h());
        let bg = if b.value() {
            TINT
        } else if app::event_inside_widget(b) || b.has_focus() {
            Color::from_hex(0xF5F9FF)
        } else {
            PAPER
        };
        rounded(x, y, w, h, 10, bg);
        rounded(x + 12, y + (h - 42) / 2, 42, 42, 11, tint);
        folder.draw(x + 22, y + (h - 23) / 2, 23, 23);
        chevron.draw(x + w - 30, y + (h - 17) / 2, 17, 17);
        let left = x + 68;
        text(
            title,
            (left, y + h / 2 - 23, w - 106, 22),
            BOLD,
            15,
            INK,
            Align::Left,
        );
        let path = b.label();
        draw::set_font(NORMAL, 13);
        let (value, fg) = if path.is_empty() {
            (placeholder.to_owned(), MUTED)
        } else {
            (path_label(&path, w - 107), BODY)
        };
        text(
            &value,
            (left, y + h / 2 + 1, w - 106, 22),
            NORMAL,
            13,
            fg,
            Align::Left,
        );
    });
    b
}

pub(super) struct Paths {
    pub bar: Flex,
    pub source: Button,
    pub target: Button,
}

impl Paths {
    pub fn update(&mut self, source: &str, target: &str) {
        for (button, path) in [(&mut self.source, source), (&mut self.target, target)] {
            if !path.is_empty() {
                button.set_label(path);
                button.set_tooltip(path);
                button.redraw();
            }
        }
    }
}

pub(super) fn paths(sender: app::Sender<Message>) -> Paths {
    let mut bar = Flex::default().row();
    bar.set_frame(CARD);
    bar.set_margin(7);
    bar.set_pad(6);
    let source = folder(sender, true);
    let mut arrow = Frame::default();
    let mut icon = icons::icon(icons::ARROW, MUTED, 18);
    arrow.draw(move |f| {
        let (x, y) = (f.x() + f.w() / 2, f.y() + f.h() / 2);
        rounded(x - 16, y - 16, 32, 32, 16, CANVAS);
        icon.draw(x - 9, y - 9, 18, 18);
    });
    bar.fixed(&arrow, 36);
    let target = folder(sender, false);
    bar.end();
    Paths {
        bar,
        source,
        target,
    }
}
