use super::{Message, PageKind, chrome, icons, theme::*};
use fltk::{
    app,
    button::Button,
    enums::{Align, Color, Event, FrameType, Key},
    frame::Frame,
    group::Flex,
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
    pub menu: Button,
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
) -> (Header, Frame, Frame) {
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

    let mut menu = Button::default().with_label("菜单");
    menu.emit(sender, Message::ShowMenu { keyboard: false });
    menu.super_handle_first(false);
    menu.handle(move |b, event| {
        if event == Event::KeyDown
            && (matches!(app::event_key(), Key::Enter | Key::KPEnter | Key::Down)
                || app::event_key() == Key::from_char(' '))
        {
            sender.send(Message::ShowMenu { keyboard: true });
            return true;
        }
        if matches!(
            event,
            Event::Enter | Event::Leave | Event::Focus | Event::Unfocus
        ) {
            b.redraw();
        }
        false
    });
    let mut glyph = icons::icon(icons::MENU, BODY, 18);
    let mut active = icons::icon(icons::MENU, BLUE, 18);
    menu.super_draw(false);
    menu.draw(move |m| {
        let (x, y, w, h) = (m.x(), m.y(), m.w(), m.h());
        fill(x, y, w, h, PAPER);
        if m.value() || app::event_inside_widget(m) || m.has_focus() {
            rounded(x, y + 13, w, h - 26, 8, TINT);
        }
        let (icon, color) = if m.value() {
            (&mut active, BLUE)
        } else {
            (&mut glyph, BODY)
        };
        icon.draw(x + 11, y + (h - 18) / 2, 18, 18);
        text(
            "菜单",
            (x + 37, y, w - 37, h),
            NORMAL,
            14,
            color,
            Align::Left,
        );
    });
    bar.fixed(&menu, 78);
    chrome::controls(&mut bar, wind, sender);
    bar.end();
    let mut header = Header {
        bar,
        files,
        tasks,
        menu,
    };
    header.select(PageKind::List);
    (header, brand, gap)
}
