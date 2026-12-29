//! 两种菜单共享窗内浮层。菜单打开时主事件循环仍可处理搜索和任务进度。
use super::{Cuby, Message, icons, theme::*};
use fltk::{
    app,
    button::Button,
    enums::{Align, Color, Damage, Event, Key},
    frame::Frame,
    image::SvgImage,
    prelude::*,
    window::Window,
};
use std::{cell::RefCell, rc::Rc};

const PAD: i32 = 7;
const ROW: i32 = 40;
const GAP: i32 = 9;
const RED: Color = Color::from_hex(0xD64A63);
const DISABLED: Color = Color::from_hex(0xA3B1C5);

struct Item {
    label: String,
    action: Message,
    icon: SvgImage,
    // 任务菜单的可用状态与工具栏按钮同步，不另存一份队列状态。
    button: Option<(Button, SvgImage)>,
}

impl Item {
    fn new(label: &str, path: &str, color: Color, action: Message) -> Self {
        Self {
            label: label.into(),
            action,
            icon: icons::icon(path, color, 18),
            button: None,
        }
    }

    fn task(button: &Button, path: &str, action: Message) -> Self {
        let mut item = Self::new(&button.label(), path, BLUE, action);
        item.button = Some((button.clone(), icons::icon(path, DISABLED, 18)));
        item
    }

    fn enabled(&self) -> bool {
        self.button.as_ref().is_none_or(|(b, _)| b.active())
    }
}

enum Anchor {
    Header(Button),
    Pointer(i32, i32),
}

struct Panel {
    anchor: Anchor,
    items: Vec<Item>,
    hot: Option<usize>,
    pressed: Option<usize>,
    shadow: SvgImage,
    external: SvgImage,
}

impl Panel {
    fn new(anchor: Anchor, items: Vec<Item>) -> Self {
        let (w, h) = anchor.size(items.len());
        // 多层低透明度圆角，阴影处仍能看到下方内容。
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}">"#,
            w + 16,
            h + 16
        );
        for inset in 0..8 {
            svg.push_str(&format!(
                r##"<rect x="{inset}" y="{inset}" width="{}" height="{}" rx="{}" fill="#1A3969" fill-opacity=".016"/>"##,
                w + 16 - inset * 2, h + 16 - inset * 2, 21 - inset,
            ));
        }
        svg.push_str("</svg>");
        Self {
            anchor,
            items,
            hot: None,
            pressed: None,
            shadow: icons::svg_image(&svg),
            external: icons::icon(icons::EXTERNAL, MUTED, 15),
        }
    }

    fn draw(&mut self, width: i32, height: i32) {
        let (x, y, w, h) = self.anchor.bounds(width, height, self.items.len());
        self.shadow.draw(x - 8, y - 4, w + 16, h + 16);
        rounded(x, y, w, h, 14, LINE);
        rounded(x + 1, y + 1, w - 2, h - 2, 13, PAPER);
        if matches!(self.anchor, Anchor::Header(_)) {
            fill(x + 16, y + PAD + 2 * ROW + GAP / 2, w - 32, 1, LINE);
        }
        for (index, item) in self.items.iter_mut().enumerate() {
            let top = y + self.anchor.row_top(index);
            let enabled = item.enabled();
            let hot = self.hot == Some(index) && enabled;
            let exit = matches!(item.action, Message::Exit);
            if hot {
                let bg = match (exit, self.pressed == Some(index)) {
                    (true, true) => Color::from_hex(0xFFDFE6),
                    (true, false) => Color::from_hex(0xFFF0F3),
                    (false, true) => Color::from_hex(0xDCEAFF),
                    (false, false) => TINT,
                };
                rounded(x + PAD, top + 1, w - 2 * PAD, ROW - 2, 9, bg);
            }
            let fg = if !enabled {
                DISABLED
            } else if exit {
                RED
            } else if hot {
                BLUE
            } else {
                INK
            };
            let icon = match &mut item.button {
                Some((_, inactive)) if !enabled => inactive,
                _ => &mut item.icon,
            };
            icon.draw(x + 19, top + (ROW - 18) / 2, 18, 18);
            text(
                &item.label,
                (x + 49, top, w - 61, ROW),
                NORMAL,
                14,
                fg,
                Align::Left,
            );
            if matches!(item.action, Message::About) {
                self.external.draw(x + w - 33, top + 12, 15, 15);
            }
        }
    }

    fn step(&mut self, backwards: bool) {
        let n = self.items.len();
        let start = self.hot.unwrap_or(if backwards { 0 } else { n - 1 });
        self.hot = (1..=n)
            .map(|i| {
                if backwards {
                    (start + n - i) % n
                } else {
                    (start + i) % n
                }
            })
            .find(|&i| self.items[i].enabled());
    }

    fn handle(&mut self, layer: &Frame, event: Event, sender: app::Sender<Message>) -> bool {
        let previous = (self.hot, self.pressed);
        let choose = |index: Option<usize>| {
            sender.send(Message::DismissMenu);
            if let Some(i) = index
                && self.items[i].enabled()
            {
                sender.send(self.items[i].action.clone());
            }
        };
        match event {
            Event::Focus | Event::MouseWheel => return true,
            Event::Unfocus | Event::Hide => sender.send(Message::DismissMenu),
            Event::KeyDown => match app::event_key() {
                Key::Escape => sender.send(Message::DismissMenu),
                Key::Up => self.step(true),
                Key::Down => self.step(false),
                Key::Tab => self.step(app::is_event_shift()),
                Key::Home => self.hot = self.items.iter().position(Item::enabled),
                Key::End => self.hot = self.items.iter().rposition(Item::enabled),
                Key::Enter | Key::KPEnter => choose(self.hot),
                k if k == Key::from_char(' ') => choose(self.hot),
                _ => return false,
            },
            Event::Leave => self.hot = None,
            Event::Enter | Event::Move | Event::Drag | Event::Push | Event::Released => {
                let (x, y, w, h) = self.anchor.bounds(layer.w(), layer.h(), self.items.len());
                let inside = app::event_inside(x, y, w, h);
                // 显示透明层也会产生 Enter，不能因此抹掉键盘选中的第一项。
                if event == Event::Enter && !inside {
                    return true;
                }
                self.hot = self.items.iter().enumerate().position(|(i, item)| {
                    item.enabled()
                        && app::event_inside(x + PAD, y + self.anchor.row_top(i), w - 2 * PAD, ROW)
                });
                match event {
                    Event::Push if !inside => sender.send(Message::DismissMenu),
                    Event::Push if app::event_button() == 1 => self.pressed = self.hot,
                    Event::Released if app::event_button() == 1 => {
                        if let Some(index) = self.pressed.take()
                            && self.hot == Some(index)
                        {
                            choose(Some(index));
                        } else if !inside {
                            sender.send(Message::DismissMenu);
                        }
                    }
                    _ => (),
                }
            }
            _ => return false,
        }
        if previous != (self.hot, self.pressed)
            && let Some(mut win) = layer.window()
        {
            let (x, y, w, h) = self.anchor.bounds(layer.w(), layer.h(), self.items.len());
            win.set_damage_area(Damage::All, x + PAD, y + PAD, w - 2 * PAD, h - 2 * PAD);
        }
        true
    }
}

impl Anchor {
    fn size(&self, count: usize) -> (i32, i32) {
        let width = if matches!(self, Self::Header(_)) {
            198
        } else {
            154
        };
        (width, self.row_top(count) + PAD)
    }

    fn row_top(&self, index: usize) -> i32 {
        let gap = if index >= 2 && matches!(self, Self::Header(_)) {
            GAP
        } else {
            0
        };
        PAD + index as i32 * ROW + gap
    }

    fn bounds(&self, width: i32, height: i32, count: usize) -> (i32, i32, i32, i32) {
        let (w, h) = self.size(count);
        let (x, y) = match self {
            Self::Header(b) => (b.x() + b.w() - w, b.y() + b.h() - 6),
            Self::Pointer(x, y) => (
                if x + w + 10 > width { x - w } else { *x },
                if y + h + 12 > height { y - h } else { *y },
            ),
        };
        (
            x.clamp(10, (width - w - 10).max(10)),
            y.clamp(10, (height - h - 12).max(10)),
            w,
            h,
        )
    }
}

pub(super) struct Popup {
    pub layer: Frame,
    current: Rc<RefCell<Option<Panel>>>,
}

impl Popup {
    pub fn new(wind: &mut Window, sender: app::Sender<Message>) -> Self {
        // 透明层只负责拦截输入，避免点到菜单后面的搜索、整理等按钮。
        let mut layer = Frame::default_fill();
        layer.hide();
        let current = Rc::new(RefCell::new(None::<Panel>));
        let events = current.clone();
        layer.handle(move |layer, event| {
            events
                .borrow_mut()
                .as_mut()
                .is_some_and(|p| p.handle(layer, event, sender))
        });
        // FLTK 可能单独重绘下方的控件，最后绘制菜单以保持正确的叠放顺序。
        let paint = current.clone();
        wind.draw(move |win| {
            if let Some(panel) = paint.borrow_mut().as_mut() {
                panel.draw(win.w(), win.h());
            }
        });
        Self { layer, current }
    }

    fn show(&mut self, panel: Panel) {
        self.current.replace(Some(panel));
        self.layer.show();
        if self.layer.take_focus().is_err() {
            app::set_focus(&self.layer);
        }
        if let Some(mut wind) = self.layer.window() {
            wind.redraw();
        }
    }
}

impl Cuby {
    pub(super) fn show_menu(&mut self, keyboard: bool) {
        self.header.menu.set_value(true);
        let mut panel = Panel::new(
            Anchor::Header(self.header.menu.clone()),
            vec![
                Item::new("注册右键菜单", icons::ADD_MENU, BLUE, Message::Register),
                Item::new("注销右键菜单", icons::REMOVE_MENU, MUTED, Message::Logout),
                Item::new("关于 Cuby", icons::INFO, GREEN, Message::About),
                Item::new("退出", icons::POWER, RED, Message::Exit),
            ],
        );
        if keyboard {
            panel.step(false);
        }
        self.menu.show(panel);
    }

    pub(super) fn task_menu(&mut self, x: i32, y: i32) {
        self.select_task();
        if self.focused_task_id.is_none() {
            return;
        }
        self.menu.show(Panel::new(
            Anchor::Pointer(x, y),
            vec![
                Item::task(&self.tasks.open, icons::FOLDER, Message::OpenTaskFolder),
                Item::task(&self.tasks.remove, icons::REMOVE, Message::RemoveQueuedTask),
                Item::task(&self.tasks.retry, icons::RETRY, Message::RetryTask),
            ],
        ));
    }

    pub(super) fn dismiss_menu(&mut self) {
        let Some(panel) = self.menu.current.take() else {
            return;
        };
        let focused = self.menu.layer.has_focus();
        self.menu.layer.hide();
        self.header.menu.set_value(false);
        if focused {
            let _ = match panel.anchor {
                Anchor::Header(_) => self.header.menu.take_focus(),
                Anchor::Pointer(..) => self.tasks.list.browser.take_focus(),
            };
        }
    }
}

#[cfg(test)]
mod tests;
