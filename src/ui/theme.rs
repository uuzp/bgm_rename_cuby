//! 颜色和控件绘制集中在这里。保留 FLTK 原生按钮、焦点和键盘行为。
use fltk::{
    app,
    button::Button,
    draw,
    enums::{Align, Color, Event, Font, FrameType},
    frame::Frame,
    image::SvgImage,
    prelude::*,
};

pub const CANVAS: Color = Color::from_hex(0xF3F6FB);
pub const PAPER: Color = Color::White;
pub const INK: Color = Color::from_hex(0x1B2B48);
pub const BODY: Color = Color::from_hex(0x3D506D);
pub const MUTED: Color = Color::from_hex(0x697D98);
pub const LINE: Color = Color::from_hex(0xDFE7F2);
pub const BLUE: Color = Color::from_hex(0x356FEA);
pub const TINT: Color = Color::from_hex(0xEAF2FF);
pub const GREEN: Color = Color::from_hex(0x0A9786);
pub const PINK: Color = Color::from_hex(0xF16B9A);
pub const NORMAL: Font = Font::Helvetica;
pub const BOLD: Font = Font::HelveticaBold;
pub const CARD: FrameType = FrameType::FreeBoxType;

pub fn init() {
    #[cfg(windows)]
    {
        // Windows 的 FLTK 字体名称以样式字符开头。
        Font::set_font(NORMAL, " Microsoft YaHei UI");
        Font::set_font(BOLD, "BMicrosoft YaHei UI");
    }
    #[cfg(target_os = "macos")]
    {
        Font::set_font(NORMAL, "PingFangSC-Regular");
        Font::set_font(BOLD, "PingFangSC-Semibold");
    }
    app::set_foreground_color(46, 64, 93);
    app::set_scrollbar_size(12);
    app::set_selection_color(211, 229, 255);
    app::set_frame_type_cb(
        CARD,
        |x, y, w, h, _| {
            fill(x, y, w, h, CANVAS);
            rounded(x, y, w, h, 14, LINE);
            rounded(x + 1, y + 1, w - 2, h - 2, 13, PAPER);
        },
        1,
        1,
        2,
        2,
    );
}

pub fn fill(x: i32, y: i32, w: i32, h: i32, color: Color) {
    draw::draw_rect_fill(x, y, w, h, color);
}

pub fn rounded(x: i32, y: i32, w: i32, h: i32, r: i32, color: Color) {
    draw::draw_rbox(x, y, w, h, r, true, color);
}

pub fn text(
    s: &str,
    rect: (i32, i32, i32, i32),
    font: Font,
    size: i32,
    color: Color,
    align: Align,
) {
    let (x, y, w, h) = rect;
    draw::set_font(font, size);
    draw::set_draw_color(color);
    draw::draw_text2(
        &s.replace('@', "@@"),
        x,
        y,
        w,
        h,
        align | Align::Inside | Align::Clip,
    );
}

/// 保留路径末尾的目录名；缩略文字永远不参与实际文件操作。
pub fn path_label(s: &str, width: i32) -> String {
    if draw::width(s) <= width as f64 {
        return s.to_owned();
    }
    let prefix = s
        .get(..3)
        .filter(|p| p.ends_with(":\\"))
        .unwrap_or_default();
    let mut start = s.len();
    let available = width as f64 - draw::width(&format!("{prefix}…"));
    for (i, _) in s.char_indices().rev() {
        if draw::width(&s[i..]) > available {
            break;
        }
        start = i;
    }
    let tail = &s[start..];
    // 如果能容下末级目录，省略被截断的上级路径片段。
    let suffix = tail
        .find(['/', '\\'])
        .map(|pos| &tail[pos..])
        .unwrap_or(tail);
    format!("{prefix}…{suffix}")
}

pub fn spacer() -> Frame {
    Frame::default()
}

pub fn rule() -> Frame {
    let mut f = Frame::default();
    f.set_frame(FrameType::FlatBox);
    f.set_color(LINE);
    f
}

pub fn hover(w: &mut impl WidgetBase) {
    w.handle(|w, event| {
        match event {
            Event::Enter | Event::Leave | Event::Focus | Event::Unfocus => w.redraw(),
            _ => (),
        }
        false
    });
}

pub fn button(label: &str, primary: bool, icon: Option<SvgImage>) -> Button {
    let mut b = Button::default().with_label(label);
    b.set_color(if primary { BLUE } else { CANVAS });
    let mut icon = icon;
    hover(&mut b);
    b.super_draw(false);
    b.draw(move |b| {
        let (x, y, w, h) = (b.x(), b.y(), b.w(), b.h());
        let primary = b.color() == BLUE;
        let over = b.active() && app::event_inside_widget(b);
        let (bg, fg) = if !b.active() {
            (Color::from_hex(0xF1F4F9), Color::from_hex(0x98A7BC))
        } else if primary {
            (
                if b.value() {
                    Color::from_hex(0x214FB3)
                } else if over {
                    Color::from_hex(0x285FD6)
                } else {
                    BLUE
                },
                PAPER,
            )
        } else {
            (
                if b.value() {
                    Color::from_hex(0xDCEAFF)
                } else if over {
                    TINT
                } else {
                    Color::from_hex(0xF1F5FB)
                },
                if over { BLUE } else { BODY },
            )
        };
        fill(x, y, w, h, PAPER);
        rounded(
            x,
            y,
            w,
            h,
            9,
            if b.has_focus() {
                Color::from_hex(0x98BFFF)
            } else {
                bg
            },
        );
        rounded(x + 2, y + 2, w - 4, h - 4, 7, bg);
        let offset = if let Some(icon) = &mut icon {
            icon.draw(x + 18, y + (h - 18) / 2, 18, 18);
            19
        } else {
            0
        };
        text(
            &b.label(),
            (x + offset, y, w - offset, h),
            if primary { BOLD } else { NORMAL },
            if h >= 40 { 16 } else { 14 },
            fg,
            Align::Center,
        );
    });
    b
}
