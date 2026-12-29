//! 窗口按钮和导航共用同一行，只有品牌与空白区可以拖动。
use super::{Message, icons, theme};
use fltk::{
    app, button::Button, enums::Color, frame::Frame, group::Flex, prelude::*, window::Window,
};

#[cfg(any(not(windows), test))]
mod portable;
#[cfg(windows)]
mod windows;

pub(super) const MIN_WIDTH: i32 = 740;
pub(super) const MIN_HEIGHT: i32 = 480;
pub(super) const HEIGHT: i32 = 60;

pub(super) struct DragArea {
    pub brand: Frame,
    pub gap: Frame,
    pub menu_layer: Frame,
}

impl DragArea {
    fn contains(&self, x: i32, y: i32) -> bool {
        // 菜单展开时，标题栏空白处的首次点击也应收起菜单，而不是开始拖动。
        !self.menu_layer.visible()
            && (0..HEIGHT).contains(&y)
            && (x < self.brand.x() + self.brand.w()
                || (self.gap.x()..self.gap.x() + self.gap.w()).contains(&x))
    }
}

pub(super) fn show(window: &mut Window, area: DragArea) {
    #[cfg(windows)]
    windows::show(window, area);
    #[cfg(not(windows))]
    portable::show(window, area);
}

const MINIMIZE: &str = "M4 12h16";
const MAXIMIZE: &str = "M6 5h12a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z";
const RESTORE: &str = "M9 7V4h11v11h-3M4 9h11v11H4z";
const CLOSE: &str = "M5 5l14 14M5 19 19 5";

pub(super) fn controls(bar: &mut Flex, window: &Window, sender: app::Sender<Message>) {
    let mut separator = Frame::default();
    separator.draw(|f| {
        theme::fill(
            f.x() + f.w() / 2,
            f.y() + (f.h() - 22) / 2,
            1,
            22,
            theme::LINE,
        )
    });
    bar.fixed(&separator, 18);
    for (name, path, action) in [
        ("最小化", MINIMIZE, Message::Minimize),
        ("最大化 / 还原", MAXIMIZE, Message::ToggleMaximize),
        ("关闭", CLOSE, Message::Exit),
    ] {
        let mut button = Button::default().with_label(name);
        button.set_tooltip(name);
        button.emit(sender, action);
        button.super_draw(false);
        theme::hover(&mut button);
        let mut icon = icons::icon(path, theme::BODY, 17);
        let mut restore = (path == MAXIMIZE).then(|| icons::icon(RESTORE, theme::BODY, 17));
        let mut close = (path == CLOSE).then(|| icons::icon(CLOSE, Color::White, 17));
        let win = window.clone();
        button.draw(move |b| {
            let (x, y) = (b.x() + b.w() / 2, b.y() + b.h() / 2);
            theme::fill(b.x(), b.y(), b.w(), b.h(), theme::PAPER);
            let hot = app::event_inside_widget(b) || b.value();
            if hot || b.has_focus() {
                let bg = match (path == CLOSE && hot, b.value()) {
                    (true, true) => Color::from_hex(0xC4324D),
                    (true, false) => Color::from_hex(0xEC526B),
                    (false, true) => Color::from_hex(0xDDE8FC),
                    _ => theme::TINT,
                };
                theme::rounded(x - 17, y - 17, 34, 34, 9, bg);
            }
            let glyph = if hot && let Some(close) = &mut close {
                close
            } else if win.maximize_active()
                && let Some(restore) = &mut restore
            {
                restore
            } else {
                &mut icon
            };
            glyph.draw(x - 8, y - 8, 17, 17);
        });
        bar.fixed(&button, 36);
    }
}
