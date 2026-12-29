//! 预览与执行共享同一个 Plan，不从表格中的省略文字反推文件名。
use super::{Cuby, Message, UiMode, icons, theme::*};
use crate::{
    pairing::{Choice, Plan, Status, Strategy},
    task::Pair,
};
use fltk::{
    app,
    button::Button,
    dialog, draw,
    enums::{Align, CallbackTrigger, Color, Event, FrameType, Key},
    frame::Frame,
    group::Flex,
    input::IntInput,
    prelude::*,
    table::{Table, TableContext},
};
use std::{cell::RefCell, rc::Rc};

type Model = Rc<RefCell<Option<Plan>>>;

pub(super) struct Preview {
    pub panel: Flex,
    model: Model,
    title: Frame,
    table: Table,
    by_number: Button,
    by_total: Button,
    by_season: Button,
    by_order: Button,
    summary: Frame,
    input: IntInput,
    selection_label: Frame,
    selected: usize,
}

// 长篇常常只整理其中一段；连续缺集按范围显示，避免超长提示。
fn missing_summary(numbers: &[u64]) -> String {
    if numbers.is_empty() {
        return "所有正篇均已配对".to_owned();
    }
    let mut ranges = Vec::new();
    let mut remaining = numbers;
    while let Some((&first, tail)) = remaining.split_first() {
        let mut last = first;
        remaining = tail;
        while let Some((&next, tail)) = remaining.split_first() {
            if last.checked_add(1) != Some(next) {
                break;
            }
            last = next;
            remaining = tail;
        }
        ranges.push(if last == first {
            first.to_string()
        } else {
            format!("{first}–{last}")
        });
    }
    format!("未配正篇 {} 集：{}", numbers.len(), ranges.join("、"))
}

fn badge(status: Status) -> (&'static str, Color, Color) {
    use Status::*;
    let warning = Color::from_hex(0xAB5518);
    let warm = Color::from_hex(0xFFF1DC);
    match status {
        Matched => ("已匹配", GREEN, Color::from_hex(0xE2F8F2)),
        Season => ("季内匹配", GREEN, Color::from_hex(0xE2F8F2)),
        NumberConflict => ("编号冲突", warning, warm),
        MixedSeasons => ("多季混合", warning, warm),
        Ordered => ("按顺序", BLUE, TINT),
        Manual => ("手动指定", BLUE, TINT),
        Skipped => ("已跳过", MUTED, CANVAS),
        Extra => ("附加视频", MUTED, CANVAS),
        Unknown => ("待指定", warning, warm),
        Ambiguous => ("集号不明", warning, warm),
        OutOfRange => ("超出范围", warning, warm),
        Duplicate => (
            "重复集号",
            Color::from_hex(0xBE3A58),
            Color::from_hex(0xFFE9F0),
        ),
        DuplicateMetadata => ("条目重复", warning, warm),
    }
}

fn fit(table: &mut Table) {
    let width = (table.w() - 18 - 74 - 114).max(100);
    let left = width / 2;
    for (col, w) in [left, 74, width - left, 114].into_iter().enumerate() {
        table.set_col_width(col as i32, w);
    }
}

fn make_table(sender: app::Sender<Message>, model: Model) -> Table {
    let mut table = Table::default();
    // FLTK 选中单元格时只重绘一部分；不让容器底色盖住其余行和滚动条。
    table.set_frame(FrameType::NoBox);
    table.set_table_frame(FrameType::NoBox);
    table.set_color(PAPER);
    table.set_cols(4);
    table.set_col_header(true);
    table.set_col_header_height(34);
    table.set_scrollbar_size(11);
    table.end();
    for mut bar in [table.scrollbar(), table.hscrollbar()] {
        bar.set_frame(FrameType::FlatBox);
        bar.set_slider_frame(FrameType::RFlatBox);
        bar.set_color(CANVAS);
        bar.set_selection_color(Color::from_hex(0xB6C8E2));
    }
    table.resize_callback(|t, _, _, _, _| fit(t));
    let mut movie = icons::icon(icons::FILM, BLUE, 17);
    table.draw_cell(move |t, ctx, r, c, x, y, w, h| {
        let centered = matches!(c, 1 | 3);
        let align = if centered { Align::Center } else { Align::Left };
        let rect = (x + 10, y, w - 20, h);
        if ctx == TableContext::ColHeader {
            let headings = ["本地文件", "集号", "目标文件名", "配对状态"];
            fill(x, y, w, h, CANVAS);
            text(headings[c as usize], rect, BOLD, 13, MUTED, align);
            return;
        }
        if ctx != TableContext::Cell {
            return;
        }
        let state = model.borrow();
        let Some(row) = state.as_ref().and_then(|plan| plan.rows.get(r as usize)) else {
            return;
        };
        let selected = t.is_selected(r, 0);
        fill(x, y, w, h, if selected { TINT } else { PAPER });
        fill(x, y + h - 1, w, 1, CANVAS);
        let (label, fg, bg) = badge(row.status);
        match c {
            0 => {
                if selected {
                    fill(x, y, 3, h - 1, BLUE);
                }
                movie.draw(x + 12, y + (h - 17) / 2, 17, 17);
                draw::set_font(NORMAL, 14);
                let name = path_label(&row.video, w - 50);
                text(&name, (x + 38, y, w - 48, h), NORMAL, 14, INK, Align::Left);
            }
            1 => text(
                &row.number
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "—".into()),
                rect,
                BOLD,
                14,
                fg,
                align,
            ),
            2 => {
                if let Some(name) = row.target() {
                    text(&name, rect, NORMAL, 14, BODY, align);
                } else {
                    text("不处理", rect, NORMAL, 13, MUTED, align);
                }
            }
            3 => {
                rounded(x + (w - 82) / 2, y + (h - 24) / 2, 82, 24, 9, bg);
                text(label, rect, NORMAL, 13, fg, align);
            }
            _ => (),
        }
    });
    // 不使用原生多选：编辑区一次只作用于一个文件。
    table.super_handle_first(false);
    table.handle(move |table, event| {
        match event {
            Event::Push => {
                for bar in [table.scrollbar(), table.hscrollbar()] {
                    if bar.visible() && app::event_inside_widget(&bar) {
                        return false;
                    }
                }
                if app::event_button() == 1
                    && let Some((TableContext::Cell, r, _, _)) = table.cursor2rowcol()
                    && (0..table.rows()).contains(&r)
                {
                    let _ = table.take_focus();
                    sender.send(Message::SelectPair(r as usize));
                }
                // 表头和空白处不能触发 FLTK 原生整列/多行选择。
                return true;
            }
            Event::KeyDown if table.rows() > 0 => {
                let page =
                    ((table.h() - table.col_header_height()) / table.row_height(0).max(1)).max(1);
                let row = table.get_selection().0;
                let last = table.rows() - 1;
                let index = match app::event_key() {
                    Key::Up => row - 1,
                    Key::Down => row + 1,
                    Key::PageUp => row - page,
                    Key::PageDown => row + page,
                    Key::Home => 0,
                    Key::End => last,
                    Key::Left | Key::Right => return true,
                    _ => return false,
                };
                sender.send(Message::SelectPair(index.clamp(0, last) as usize));
                return true;
            }
            Event::Focus | Event::Unfocus => {
                table.redraw();
                return true;
            }
            _ => (),
        }
        false
    });
    table
}

impl Preview {
    pub fn new(sender: app::Sender<Message>) -> Self {
        let model = Rc::new(RefCell::new(None));
        let mut panel = Flex::default().column();
        panel.set_frame(CARD);
        panel.set_margins(14, 0, 14, 0);
        panel.set_pad(0);
        let mut header = Flex::default().row();
        header.set_margins(0, 10, 0, 10);
        header.set_pad(8);
        let mut back = button("返回列表", false, None);
        back.emit(sender, Message::BackToFiles);
        header.fixed(&back, 92);
        let mut title = Frame::default();
        title.super_draw(false);
        title.draw(|f| {
            let (x, y, w, h) = (f.x(), f.y(), f.w(), f.h());
            fill(x, y, w, h, PAPER);
            draw::set_font(BOLD, 16);
            let full = f.label();
            let label = if draw::width(&full) > w as f64 {
                // 窄窗口优先保留番名末尾的季度和年份，完整标题可悬停查看。
                path_label(full.strip_prefix("配对预览   ·   ").unwrap_or(&full), w - 2)
            } else {
                full
            };
            text(&label, (x, y, w, h), BOLD, 16, INK, Align::Left);
        });
        let mut by_number = button("按集号", true, None);
        by_number.emit(sender, Message::PairBy(Strategy::Number));
        by_number.set_tooltip("自动识别集号。S02E03 优先按季内集号，普通编号有两种对应时暂停处理");
        let mut by_total = button("总集号", false, None);
        by_total.emit(sender, Message::PairBy(Strategy::Total));
        by_total.set_tooltip("将所有文件名中的集号视为 Bangumi 总集号");
        let mut by_season = button("季内号", false, None);
        by_season.emit(sender, Message::PairBy(Strategy::Season));
        by_season.set_tooltip("按所选条目中的季内编号匹配，输出与手动指定仍使用总集号");
        let mut by_order = button("按顺序", false, None);
        by_order.emit(sender, Message::PairBy(Strategy::Order));
        by_order.set_tooltip("按列表顺序配对，不自动留出缺集；附加视频不占位");
        header.fixed(&by_number, 85);
        header.fixed(&by_total, 76);
        header.fixed(&by_season, 76);
        header.fixed(&by_order, 85);
        header.end();
        panel.fixed(&header, 56);

        let table = make_table(sender, model.clone());
        panel.fixed(&rule(), 1);
        let mut controls = Flex::default().row();
        controls.set_margins(0, 10, 0, 10);
        controls.set_pad(7);
        let mut summary = Frame::default();
        summary.set_label_size(13);
        summary.set_label_color(BODY);
        summary.set_align(Align::Left | Align::Inside | Align::Clip);
        let mut label = Frame::default().with_label("指定集号");
        label.set_label_color(BODY);
        label.set_label_size(14);
        controls.fixed(&label, 115);
        let mut input = IntInput::default();
        input.set_frame(FrameType::FlatBox);
        input.set_color(CANVAS);
        input.set_text_color(INK);
        input.set_text_size(15);
        input.set_trigger(CallbackTrigger::EnterKeyAlways);
        input.emit(sender, Message::AssignPair);
        input.set_tooltip("选中一行，输入目标集号，按回车或点击应用");
        controls.fixed(&input, 64);
        for (name, width, msg) in [
            ("应用", 62, Message::AssignPair),
            ("跳过", 62, Message::SkipPair),
            ("恢复自动", 86, Message::ResetPair),
        ] {
            let mut b = button(name, false, None);
            b.emit(sender, msg);
            controls.fixed(&b, width);
        }
        controls.end();
        panel.fixed(&controls, 54);
        panel.end();
        panel.hide();
        Self {
            panel,
            model,
            title,
            table,
            by_number,
            by_total,
            by_season,
            by_order,
            summary,
            input,
            selection_label: label,
            selected: 0,
        }
    }

    fn refresh(&mut self) {
        {
            let state = self.model.borrow();
            let Some(plan) = state.as_ref() else { return };
            for (btn, strategy) in [
                (&mut self.by_number, Strategy::Number),
                (&mut self.by_total, Strategy::Total),
                (&mut self.by_season, Strategy::Season),
                (&mut self.by_order, Strategy::Order),
            ] {
                btn.set_color(if plan.strategy == strategy {
                    BLUE
                } else {
                    CANVAS
                });
                btn.redraw();
            }
            let summary = missing_summary(&plan.missing);
            self.summary.set_label(&summary);
            self.summary.set_tooltip(&summary);
        }
        self.select(self.selected);
    }

    fn select(&mut self, index: usize) {
        let state = self.model.borrow();
        let Some(row) = state.as_ref().and_then(|p| p.rows.get(index)) else {
            return;
        };
        self.selected = index;
        let r = index as i32;
        self.table.set_selection(r, 0, r, 3);
        if let Some((_, y, _, h)) = self.table.find_cell(TableContext::Cell, r, 0) {
            let top = self.table.y() + self.table.col_header_height();
            let bottom = self.table.y() + self.table.h();
            if y < top {
                self.table.set_row_position(r);
            } else if y + h > bottom {
                let visible = ((bottom - top) / h.max(1)).max(1);
                self.table.set_row_position((r + 1 - visible).max(0));
            }
        }
        self.input
            .set_value(&row.number.map(|n| n.to_string()).unwrap_or_default());
        let target = row.target().unwrap_or_else(|| match row.status {
            Status::MixedSeasons => "识别到多个季度。请先跳过其他季度的文件".into(),
            Status::NumberConflict => {
                "可对应不同集。请选择「总集号」「季内号」或手动指定总集号".into()
            }
            Status::Duplicate => "有多个文件指向同一集，请跳过多余版本或指定其他集号".into(),
            _ => "不处理".into(),
        });
        let detail = format!("{}\n→ {target}", row.video);
        let kind = if state.as_ref().is_some_and(Plan::has_season_numbers) {
            "总集"
        } else {
            "集号"
        };
        self.selection_label
            .set_label(&format!("第 {} 行 · {kind}", index + 1));
        self.selection_label.set_tooltip(&detail);
        self.input.set_tooltip(&detail);
        self.table.redraw();
    }

    pub fn reset(&mut self) {
        self.panel.hide();
        self.model.replace(None);
        self.table.set_rows(0);
        self.selected = 0;
    }

    pub fn focus_table(&mut self) {
        if self.table.visible_r() {
            let _ = self.table.take_focus();
        }
    }

    fn check_edit(&self) -> Result<(), &'static str> {
        let state = self.model.borrow();
        let plan = state.as_ref().ok_or("请先预览配对")?;
        let current = plan
            .rows
            .get(self.selected)
            .and_then(|r| r.number)
            .map(|n| n.to_string())
            .unwrap_or_default();
        if self.input.value() != current {
            return Err("指定集号尚未应用，请先点「应用」或「恢复自动」");
        }
        Ok(())
    }

    pub fn confirmed_pairs(&self) -> Result<Vec<Pair>, String> {
        self.check_edit()?;
        let state = self.model.borrow();
        let plan = state.as_ref().ok_or("请先预览配对")?;
        let pairs: Vec<_> = plan.pairs().cloned().collect();
        if pairs.is_empty() {
            return Err("没有可执行的配对，请先指定集号".into());
        }
        let pending = plan.pending();
        if pending > 0 || plan.strategy == Strategy::Order {
            let warning = if plan.strategy == Strategy::Order {
                "按顺序配对不会为缺集留空，请核对集名。\n"
            } else {
                ""
            };
            let msg = format!(
                "{warning}只整理已配对的 {} 个视频。另有 {} 个待确认、{} 个已跳过，不会处理这些文件。",
                pairs.len(),
                pending,
                plan.skipped()
            );
            if dialog::choice2_default(&msg, "仅整理已配对", "返回检查", "") != Some(0) {
                return Err("未加入队列，仍可修改配对".into());
            }
        }
        Ok(pairs)
    }
}

impl Cuby {
    pub(super) fn show_files(&mut self) {
        self.preview.panel.hide();
        self.columns.show();
        self.body.layout();
        self.actions.show_confirm(false);
        self.set_info("拖动本地文件可调整顺序，点击「配对预览」核对结果");
    }

    pub(super) fn open_preview(&mut self) {
        if let Err(e) = self.paths.source_dir() {
            self.set_info(&e);
            return;
        }
        let UiMode::EpisodeList { subject, episodes } = &self.ui_mode else {
            self.set_info("请先搜索并双击选择番剧");
            return;
        };
        let Some(videos) = (1..=self.files.browser.size())
            .map(|i| self.files.browser.text(i))
            .collect::<Option<Vec<_>>>()
        else {
            self.set_info("文件列表已改变，请重新选择源目录");
            return;
        };
        if videos.is_empty() {
            self.set_info("请选择包含视频的源目录");
            return;
        }
        let title = format!("配对预览   ·   {}", subject.title());
        self.preview.title.set_label(&title);
        self.preview.title.set_tooltip(&title);
        let count = videos.len() as i32;
        {
            let mut state = self.preview.model.borrow_mut();
            if let Some(plan) = state.as_mut() {
                plan.reorder(videos);
            } else {
                *state = Some(Plan::new(videos, episodes));
            }
        }
        let seasonal = self
            .preview
            .model
            .borrow()
            .as_ref()
            .is_some_and(Plan::has_season_numbers);
        self.preview
            .by_number
            .set_label(if seasonal { "自动" } else { "按集号" });
        for button in [&mut self.preview.by_total, &mut self.preview.by_season] {
            if seasonal {
                button.show();
            } else {
                button.hide();
            }
        }
        self.columns.hide();
        self.preview.panel.show();
        self.body.layout();
        self.preview.table.set_rows(count);
        self.preview.table.set_row_height_all(40);
        self.preview.table.set_row_position(0);
        self.preview.selected = 0;
        fit(&mut self.preview.table);
        self.actions.show_confirm(true);
        self.refresh_preview();
        self.preview.focus_table();
    }

    fn refresh_preview(&mut self) {
        self.preview.refresh();
        let summary = {
            let state = self.preview.model.borrow();
            let Some(plan) = state.as_ref() else {
                return;
            };
            let ready = plan.pairs().count();
            let skipped = plan.skipped();
            let pending = plan.pending();
            let hint = if plan.has_season_numbers() {
                "    ·    指定集号和输出使用总集号"
            } else {
                ""
            };
            format!("可整理 {ready} 个    ·    待确认 {pending} 个    ·    跳过 {skipped} 个{hint}")
        };
        self.set_info(&summary);
    }

    pub(super) fn preview_message(&mut self, msg: Message) {
        if !self.preview.panel.visible() {
            return;
        }
        if matches!(
            msg,
            Message::SelectPair(_) | Message::PairBy(_) | Message::BackToFiles
        ) && let Err(error) = self.preview.check_edit()
        {
            self.set_info(error);
            let _ = self.preview.input.take_focus();
            return;
        }
        let index = self.preview.selected;
        let choice = match msg {
            Message::BackToFiles => {
                self.show_files();
                return;
            }
            Message::SelectPair(row) => {
                self.preview.select(row);
                return;
            }
            Message::PairBy(strategy) => {
                if let Some(plan) = self.preview.model.borrow_mut().as_mut() {
                    plan.set_strategy(strategy);
                }
                self.refresh_preview();
                return;
            }
            Message::AssignPair => {
                let Ok(n) = self.preview.input.value().trim().parse::<u64>() else {
                    self.set_info("请输入有效的正篇集号");
                    return;
                };
                Choice::Assign(n)
            }
            Message::SkipPair => Choice::Skip,
            Message::ResetPair => Choice::Auto,
            _ => return,
        };
        let result = {
            let mut state = self.preview.model.borrow_mut();
            let Some(plan) = state.as_mut() else { return };
            plan.edit(index, choice)
        };
        match result {
            Ok(()) => self.refresh_preview(),
            Err(error) => self.set_info(error),
        }
    }
}

#[test]
fn missing_numbers_are_grouped_without_inventing_gaps() {
    assert_eq!(
        missing_summary(&[2, 4, 6, 7, 8, 10]),
        "未配正篇 6 集：2、4、6–8、10"
    );
}

#[cfg(all(test, windows))]
mod tests;
