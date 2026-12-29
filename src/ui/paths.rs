//! 两个目录共用同一套输入、浏览和启动参数处理。只有成功扫描的源目录才能入队。
use super::{Cuby, Message, icons, theme::*};
use crate::{cli::CliArgs, files};
use fltk::{
    app,
    button::Button,
    dialog, draw,
    enums::{Align, CallbackTrigger, Color, Event, FrameType},
    frame::Frame,
    group::Flex,
    input::Input,
    prelude::*,
};
use std::{io, path::PathBuf};

#[derive(Clone, Copy)]
pub(super) enum Directory {
    Source,
    Target,
}

impl Directory {
    fn label(self) -> &'static str {
        match self {
            Self::Source => "源目录",
            Self::Target => "目标目录",
        }
    }
}

pub(super) struct Paths {
    pub bar: Flex,
    source: Input,
    target: Input,
    loaded_source: Option<PathBuf>,
}

// 兼容资源管理器的「复制文件地址」，不拆分路径中的空格。
fn path_text(value: &str) -> &str {
    // 全角空格等字符可以是目录名的一部分。Unix 还允许首尾 ASCII 空格。
    let outer = value.trim_ascii();
    let unquoted = outer
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .filter(|s| !s.contains('"'));
    unquoted.unwrap_or(if cfg!(windows) || outer.is_empty() {
        outer
    } else {
        value
    })
}

fn absolute(value: &str, kind: Directory) -> Result<PathBuf, String> {
    let value = path_text(value);
    let label = kind.label();
    if value.is_empty() {
        return Err(format!("请输入或选择{label}"));
    }
    if value.contains(['\r', '\n', '\0']) || cfg!(windows) && value.contains('"') {
        return Err(format!("{label}格式不正确，请只填写一个目录"));
    }
    std::path::absolute(value).map_err(|e| format!("{label}路径无效：{e}"))
}

/// 允许目标目录尚未创建，但拒绝把现有文件当作目录。这里只检查，不写入。
fn target_dir(value: &str) -> Result<PathBuf, String> {
    let path = absolute(value, Directory::Target)?;
    for dir in path.ancestors() {
        match dir.metadata() {
            Ok(meta) if meta.is_dir() => return Ok(path),
            Ok(_) => return Err(format!("目标路径中包含文件：{}", dir.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("目标目录不可用：{e}")),
        }
    }
    Err("找不到目标目录所在的驱动器或共享位置".into())
}

fn field(sender: app::Sender<Message>, kind: Directory) -> Input {
    let (placeholder, icon, accent, tint) = match kind {
        Directory::Source => ("输入或粘贴视频所在目录", icons::FOLDER, BLUE, TINT),
        Directory::Target => (
            "输入或粘贴整理后的保存位置",
            icons::TARGET,
            GREEN,
            Color::from_hex(0xE0F7F3),
        ),
    };
    let mut column = Flex::default().column();
    column.set_margins(10, 0, 10, 2);
    column.set_pad(3);
    let mut label = Frame::default().with_label(kind.label());
    label.set_align(Align::Left | Align::Inside);
    label.set_label_color(INK);
    label.set_label_size(14);
    label.set_label_font(BOLD);
    column.fixed(&label, 23);

    let mut row = Flex::default().row();
    row.set_pad(7);
    let mut wrap = Flex::default().row();
    wrap.set_margins(10, 3, 10, 3);
    wrap.set_frame(FrameType::RFlatBox);
    wrap.set_color(CANVAS);
    let mut input = Input::default();
    input.set_frame(FrameType::FlatBox);
    input.set_color(CANVAS);
    input.set_cursor_color(accent);
    input.set_text_color(INK);
    input.set_text_size(14);
    input.set_tooltip("输入路径后按回车或移开焦点应用");
    input.set_trigger(CallbackTrigger::EnterKeyAlways);
    input.emit(sender, Message::ApplyPath(kind));
    input.handle(|i, event| {
        // 回车可重试同一路径。FLTK 会在回调后清除 changed，失焦不再重复扫描。
        if matches!(event, Event::Unfocus | Event::Hide) && i.changed() {
            i.do_callback();
        }
        if matches!(event, Event::Focus | Event::Unfocus) {
            i.redraw();
        }
        false
    });
    input.draw(move |i| {
        let (x, y, w, h) = (i.x(), i.y(), i.w(), i.h());
        if i.has_focus() {
            fill(x, y + h - 1, w, 1, accent);
            return;
        }
        // 失焦时只缩略显示，编辑框里保留可复制的完整路径。
        fill(x, y, w, h, CANVAS);
        let value = i.value();
        draw::set_font(NORMAL, 14);
        let (name, fg) = if value.is_empty() {
            (placeholder.to_owned(), MUTED)
        } else {
            (path_label(&value, w - 6), BODY)
        };
        text(&name, (x + 3, y, w - 6, h), NORMAL, 14, fg, Align::Left);
    });
    wrap.end();

    let mut browse = Button::default().with_label("浏览");
    browse.set_tooltip(&format!("选择{}", kind.label()));
    browse.emit(sender, Message::BrowsePath(kind));
    hover(&mut browse);
    browse.super_draw(false);
    let mut glyph = icons::icon(icon, accent, 18);
    browse.draw(move |b| {
        let (x, y, w, h) = (b.x(), b.y(), b.w(), b.h());
        let highlight = b.value() || b.has_focus() || app::event_inside_widget(b);
        fill(x, y, w, h, PAPER);
        rounded(x, y, w, h, 9, if highlight { accent } else { tint });
        rounded(x + 1, y + 1, w - 2, h - 2, 8, tint);
        glyph.draw(x + 11, y + (h - 18) / 2, 18, 18);
        text(
            "浏览",
            (x + 35, y, w - 35, h),
            BOLD,
            14,
            accent,
            Align::Left,
        );
    });
    row.fixed(&browse, 76);
    row.end();
    column.end();
    input
}

impl Paths {
    pub fn new(sender: app::Sender<Message>) -> Self {
        let mut bar = Flex::default().row();
        bar.set_frame(CARD);
        bar.set_margin(7);
        bar.set_pad(3);
        let source = field(sender, Directory::Source);
        let mut arrow = Frame::default();
        let mut icon = icons::icon(icons::ARROW, MUTED, 18);
        arrow.draw(move |f| {
            let (x, y) = (f.x() + f.w() / 2, f.y() + f.h() / 2);
            rounded(x - 15, y - 15, 30, 30, 15, CANVAS);
            icon.draw(x - 9, y - 9, 18, 18);
        });
        bar.fixed(&arrow, 30);
        let target = field(sender, Directory::Target);
        bar.end();
        Self {
            bar,
            source,
            target,
            loaded_source: None,
        }
    }

    fn input(&mut self, kind: Directory) -> &mut Input {
        match kind {
            Directory::Source => &mut self.source,
            Directory::Target => &mut self.target,
        }
    }

    fn finish_edit(&mut self, kind: Directory) {
        let input = self.input(kind);
        let raw = input.value();
        let value = path_text(&raw);
        if value != raw {
            input.set_value(value);
        }
        input.set_tooltip(if value.is_empty() {
            "输入路径后按回车或移开焦点应用"
        } else {
            value
        });
    }

    pub fn source_dir(&self) -> Result<PathBuf, String> {
        let source = absolute(&self.source.value(), Directory::Source)?;
        if self.loaded_source.as_ref() != Some(&source) || !source.is_dir() {
            return Err("源目录尚未载入或已不可用，请检查路径后按回车".into());
        }
        Ok(source)
    }

    pub fn target_dir(&self) -> Result<PathBuf, String> {
        target_dir(&self.target.value())
    }
}

impl Cuby {
    pub(super) fn load_paths(&mut self, args: CliArgs) {
        let has_source = args.base_path.is_some();
        if let Some(value) = args.base_path {
            self.paths.source.set_value(&value);
            self.apply_path(Directory::Source);
        }
        if let Some(value) = args.anime_path {
            self.paths.target.set_value(&value);
            self.paths.finish_edit(Directory::Target);
            // 启动时优先保留源目录扫描结果，但不能掩盖目标路径错误。
            self.check_target(!has_source);
        }
    }

    pub(super) fn browse_path(&mut self, kind: Directory) {
        let mut chooser = dialog::NativeFileChooser::new(dialog::FileDialogType::BrowseDir);
        chooser.set_title(&format!("选择{}", kind.label()));
        if let Ok(path) = absolute(&self.paths.input(kind).value(), kind)
            && let Some(dir) = path.ancestors().find(|p| p.is_dir())
        {
            let _ = chooser.set_directory(&dir);
        }
        chooser.show();
        let path = chooser.filename();
        if path.is_dir() {
            if let Some(value) = path.to_str() {
                self.paths.input(kind).set_value(value);
                self.apply_path(kind);
            } else {
                self.set_info("无法显示此目录的文件名编码");
            }
        }
    }

    pub(super) fn apply_path(&mut self, kind: Directory) {
        self.paths.finish_edit(kind);
        match kind {
            Directory::Source => self.reload_source(),
            Directory::Target => self.check_target(true),
        }
    }

    fn check_target(&mut self, show_success: bool) {
        match self.paths.target_dir() {
            Err(e) => self.set_info(&e),
            Ok(_) if !show_success => (),
            Ok(_) if self.paths.loaded_source.is_none() => {
                self.set_info("已设置目标目录，请输入或选择有效的源目录")
            }
            Ok(_) => self.set_info("已设置目标目录"),
        }
    }

    fn reload_source(&mut self) {
        // 无效输入和清空也必须撤销旧文件、旧配对与在途的请求。
        self.paths.loaded_source = None;
        self.reset_search();
        self.files.clear("请输入或选择有效的源目录");
        self.files.update_title("本地文件");
        self.search_input.set_value("");
        let path = match absolute(&self.paths.source.value(), Directory::Source) {
            Ok(path) => path,
            Err(e) => {
                self.set_info(&e);
                return;
            }
        };
        let files = match files::videos(&path) {
            Ok(files) => files,
            Err(e) => {
                self.set_info(&format!("读取源目录失败：{e}"));
                return;
            }
        };
        let folder = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let query = files::extract_anime_name(folder).unwrap_or_else(|| folder.to_owned());
        self.search_input.set_value(&query);
        self.paths.loaded_source = Some(path);
        if files.is_empty() {
            self.files.clear("当前目录没有可处理的视频");
            self.set_info("源目录中没有可处理的视频");
            return;
        }
        for file in &files {
            self.files.add(file);
        }
        self.files.update_title("本地文件");
        self.set_info(&format!(
            "已载入 {} 个视频，请搜索并双击选择番剧",
            files.len()
        ));
    }
}

#[cfg(test)]
mod tests;
