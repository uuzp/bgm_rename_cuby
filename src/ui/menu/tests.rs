use super::*;

#[test]
fn task_menu_stays_inside_even_at_window_edges() {
    let (width, height) = (
        super::super::chrome::MIN_WIDTH,
        super::super::chrome::MIN_HEIGHT,
    );
    for (px, py) in [
        (1, 1),
        (width - 1, 1),
        (1, height - 1),
        (width - 1, height - 1),
    ] {
        let anchor = Anchor::Pointer(px, py);
        let (x, y, w, h) = anchor.bounds(width, height, 3);
        assert!(x >= 8 && y >= 4 && x + w + 8 <= width && y + h + 12 <= height);
        assert_eq!(anchor.row_top(2) + ROW + PAD, h);
        if px == width - 1 {
            assert!(x + w <= px);
        }
        if py == height - 1 {
            assert!(y + h <= py);
        }
    }
}

#[cfg(windows)]
#[test]
#[ignore = "需要 Windows 交互桌面；不执行注册表操作或文件任务"]
fn popup_navigation() {
    use super::super::PageKind;
    use crate::{task::Task, transfer::Mode};
    let mut ui = Cuby::new();
    app::check();
    ui.handle(Message::ShowMenu { keyboard: true });
    assert!(ui.menu.layer.has_focus());
    {
        let mut current = ui.menu.current.borrow_mut();
        let panel = current.as_mut().unwrap();
        assert_eq!(panel.hot, Some(0));
        assert!(matches!(panel.items[0].action, Message::Register));
        assert!(matches!(panel.items[1].action, Message::Logout));
        assert!(matches!(panel.items[2].action, Message::About));
        assert!(matches!(panel.items[3].action, Message::Exit));
        panel.step(true);
        assert_eq!(panel.hot, Some(3));
        panel.step(false);
        assert_eq!(panel.hot, Some(0));
        let (x, _, w, h) = panel
            .anchor
            .bounds(ui.wind.w(), ui.wind.h(), panel.items.len());
        assert_eq!(x + w, ui.header.menu.x() + ui.header.menu.w());
        assert_eq!(panel.anchor.row_top(3) + ROW + PAD, h);
    }
    ui.handle(Message::DismissMenu);
    assert!(ui.header.menu.has_focus() && !ui.menu.layer.visible());
    ui.show_page(PageKind::Task);
    ui.focused_task_id = Some(ui.queue.add(Task {
        title: "模拟任务".into(),
        source: "src".into(),
        target: "dst".into(),
        pairs: Vec::new(),
        mode: Mode::HardLink,
    }));
    ui.refresh_tasks();
    ui.handle(Message::TaskBrowserRightClick { x: 120, y: 160 });
    {
        let mut current = ui.menu.current.borrow_mut();
        let panel = current.as_mut().unwrap();
        panel.step(true);
        assert_eq!(panel.hot, Some(1), "排队中不能重试");
    }
    let (id, _, history) = ui.queue.start_next().unwrap();
    ui.queue.finish(id, history, Err("模拟失败".into()));
    ui.refresh_tasks();
    {
        let mut current = ui.menu.current.borrow_mut();
        let panel = current.as_mut().unwrap();
        assert!(!panel.items[1].enabled());
        panel.step(false);
        assert_eq!(panel.hot, Some(2), "失败后允许重试");
        panel.step(true);
        assert_eq!(panel.hot, Some(0), "键盘跳过禁用的移除项");
    }
    ui.handle(Message::DismissMenu);
    assert!(ui.tasks.list.browser.has_focus());
    ui.wind.hide();
}
