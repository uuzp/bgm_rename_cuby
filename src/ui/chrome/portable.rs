//! macOS 和 Linux 的无边框窗口；按按下时的屏幕坐标计算，避免拖动累积误差。
#[cfg(not(windows))]
use super::DragArea;
use super::{MIN_HEIGHT, MIN_WIDTH};
use fltk::enums::Cursor;
#[cfg(not(windows))]
use fltk::{app, enums::Event, prelude::*, window::Window};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Edges {
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
}

impl Edges {
    fn at(x: i32, y: i32, w: i32, h: i32) -> Self {
        const EDGE: i32 = 6;
        Self {
            left: x < EDGE,
            right: x >= w - EDGE,
            top: y < EDGE,
            bottom: y >= h - EDGE,
        }
    }

    fn cursor(self) -> Cursor {
        if self.left && self.top || self.right && self.bottom {
            Cursor::NWSE
        } else if self.right && self.top || self.left && self.bottom {
            Cursor::NESW
        } else if self.left || self.right {
            Cursor::WE
        } else if self.top || self.bottom {
            Cursor::NS
        } else {
            Cursor::Default
        }
    }

    fn resize(self, rect: (i32, i32, i32, i32), dx: i32, dy: i32) -> (i32, i32, i32, i32) {
        let (mut x, mut y, mut w, mut h) = rect;
        if self.left {
            let delta = dx.min(w - MIN_WIDTH);
            x += delta;
            w -= delta;
        } else if self.right {
            w = (w + dx).max(MIN_WIDTH);
        }
        if self.top {
            let delta = dy.min(h - MIN_HEIGHT);
            y += delta;
            h -= delta;
        } else if self.bottom {
            h = (h + dy).max(MIN_HEIGHT);
        }
        (x, y, w, h)
    }
}

#[cfg(not(windows))]
pub(super) fn show(window: &mut Window, area: DragArea) {
    let mut drag = None;
    let mut cursor = Cursor::Default;
    window.set_border(false);
    window.super_handle_first(false);
    window.handle(move |win, event| {
        let (x, y) = (app::event_x(), app::event_y());
        let (px, py) = (app::event_x_root(), app::event_y_root());
        let edge = if win.maximize_active() {
            Edges::default()
        } else {
            Edges::at(x, y, win.w(), win.h())
        };
        match event {
            Event::Move | Event::Enter | Event::Leave => {
                let next = if event == Event::Leave {
                    Cursor::Default
                } else {
                    edge.cursor()
                };
                if next != cursor {
                    cursor = next;
                    win.set_cursor(cursor);
                }
                next != Cursor::Default
            }
            Event::Push if app::event_button() == 1 => {
                let moving = edge == Edges::default();
                if moving && !area.contains(x, y) {
                    return false;
                }
                if moving && app::event_clicks() {
                    if win.maximize_active() {
                        win.un_maximize();
                    } else {
                        win.maximize();
                    }
                    win.redraw();
                    return true;
                }
                drag = Some((edge, px, py, (win.x(), win.y(), win.w(), win.h())));
                true
            }
            Event::Drag => {
                let Some((edge, start_x, start_y, rect)) = drag else {
                    return false;
                };
                let (dx, dy) = (px - start_x, py - start_y);
                if edge != Edges::default() {
                    let (x, y, w, h) = edge.resize(rect, dx, dy);
                    win.resize(x, y, w, h);
                } else if win.maximize_active() {
                    win.un_maximize();
                    let left = px - (start_x - rect.0) * win.w() / rect.2.max(1);
                    let top = py - (start_y - rect.1);
                    win.set_pos(left, top);
                    drag = Some((edge, px, py, (left, top, win.w(), win.h())));
                } else {
                    win.set_pos(rect.0 + dx, rect.1 + dy);
                }
                true
            }
            Event::Released => drag.take().is_some(),
            _ => false,
        }
    });
    window.show();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resize_preserves_opposite_corner_and_minimum_size() {
        let rect = (-900, 50, 1000, 600);
        let nw = Edges::at(1, 1, 1000, 600);
        assert_eq!(nw.cursor(), Cursor::NWSE);
        assert_eq!(
            nw.resize(rect, 800, 900),
            (-640, 170, MIN_WIDTH, MIN_HEIGHT)
        );
        let se = Edges::at(999, 599, 1000, 600);
        assert_eq!(se.resize(rect, 90, 70), (-900, 50, 1090, 670));
        assert_eq!(Edges::at(998, 1, 1000, 600).cursor(), Cursor::NESW);
        assert_eq!(Edges::at(500, 25, 1000, 600), Edges::default());
    }
}
