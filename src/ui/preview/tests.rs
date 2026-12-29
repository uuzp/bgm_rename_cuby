use super::*;
use crate::{
    bangumi_api::{Episode, Episodes, Subject},
    queue,
    test_dir::TestDir,
};
use std::{
    fs,
    time::{Duration, Instant},
};

#[test]
#[ignore = "需要 Windows 交互桌面；仅使用临时目录和离线剧集数据"]
fn preview_to_queue() {
    let dir = TestDir::new();
    let source = dir.join("样本");
    let target = dir.join("番剧库");
    fs::create_dir(&source).unwrap();
    for name in ["E01", "E03", "E04 [720p]", "E04 [1080p]", "NCOP", "未编号"] {
        for ext in ["mkv", "sc.ass", "tc.ass"] {
            let file = format!("{name}.{ext}");
            fs::write(source.join(&file), file.as_bytes()).unwrap();
        }
    }
    let subject = Subject {
        id: 123,
        name: "Test".into(),
        name_cn: "样本".into(),
        air_date: Some("2025-01-01".into()),
    };
    let episodes = Episodes {
        items: (1..=4)
            .map(|sort| Episode {
                sort,
                ep: None,
                name: format!("标题{sort}"),
                name_cn: String::new(),
            })
            .collect(),
    };
    let mut ui = Cuby::new();
    app::check();
    let bounds = |b: &Button| (b.x(), b.y(), b.w(), b.h());
    let original = bounds(&ui.actions.start);
    assert!(original.2 > 0 && original.3 > 0);
    ui.load_paths(crate::cli::CliArgs {
        base_path: Some(source.display().to_string()),
        anime_path: Some(dir.join("原目标").display().to_string()),
    });
    ui.show_episodes(subject.clone(), Ok(episodes.clone()));
    app::check();
    assert!(ui.preview.panel.visible());
    assert!(ui.actions.confirm.visible_r());
    assert_eq!(bounds(&ui.actions.confirm), original);
    assert_eq!(ui.preview.model.borrow().as_ref().unwrap().missing, [2, 4]);
    assert!(!target.exists());

    // 跳过一个重复版本，再给未编号文件指定第 2 集。
    let select = |ui: &mut Cuby, name: &str| {
        let index = ui
            .preview
            .model
            .borrow()
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .position(|r| r.video == name)
            .unwrap();
        ui.handle(Message::SelectPair(index));
    };
    select(&mut ui, "E04 [720p].mkv");
    ui.handle(Message::SkipPair);
    select(&mut ui, "未编号.mkv");
    ui.preview.input.set_value("2");
    assert!(ui.build_task().is_err(), "未应用的输入不得直接提交");
    let editing = ui.preview.selected;
    for msg in [
        Message::SelectPair(0),
        Message::PairBy(Strategy::Order),
        Message::BackToFiles,
    ] {
        ui.handle(msg);
        assert!(ui.preview.panel.visible());
        assert_eq!(ui.preview.selected, editing);
        assert_eq!(ui.preview.input.value(), "2");
        assert!(ui.build_task().is_err());
    }
    ui.handle(Message::AssignPair);
    // 仅改目标目录不能丢掉刚才的跳过和手动指定。
    ui.load_paths(crate::cli::CliArgs {
        base_path: None,
        anime_path: Some(target.display().to_string()),
    });
    assert_eq!(ui.build_task().unwrap().pairs.len(), 4);
    ui.handle(Message::BackToFiles);
    assert!(ui.build_task().is_err());
    assert!(ui.actions.start.visible_r());
    assert_eq!(bounds(&ui.actions.start), original);
    ui.handle(Message::Confirm);
    assert!(!ui.queue.busy());
    ui.files.browser.move_item(1, 6);
    ui.handle(Message::OpenPreview);
    assert!(!ui.queue.busy());
    assert!(!target.exists());
    let task = ui.build_task().unwrap();
    assert_eq!(task.pairs.len(), 4);
    assert_eq!(task.pairs[0].target_name(), "ep2 - 标题2.mkv");

    ui.handle(Message::OpenPreview);
    assert!(!ui.queue.busy(), "过期的预览回调不能触发整理");
    ui.handle(Message::Confirm);
    let stale = ui.request_id;
    ui.load_paths(crate::cli::CliArgs {
        base_path: Some(source.display().to_string()),
        anime_path: None,
    });
    ui.handle(Message::EpisodesCompleted {
        request: stale,
        subject,
        result: Ok(episodes),
    });
    assert!(!ui.preview.panel.visible());
    assert!(ui.build_task().is_err());
    ui.show_page(super::super::PageKind::Task);
    let start = Instant::now();
    while ui.queue.busy() && start.elapsed() < Duration::from_secs(8) {
        app::check();
        while let Some(message) = ui.receiver.recv() {
            ui.handle(message);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(ui.queue.entries()[0].status, queue::Status::Completed);
    assert!(!dir.join("原目标").exists());
    let outputs = target.join("样本(2025)");
    assert_eq!(fs::read_dir(&outputs).unwrap().count(), 12);
    for (n, stem) in [(1, "E01"), (2, "未编号"), (3, "E03"), (4, "E04 [1080p]")] {
        for ext in ["mkv", "sc.ass", "tc.ass"] {
            let file = outputs.join(format!("ep{n} - 标题{n}.{ext}"));
            assert_eq!(fs::read_to_string(file).unwrap(), format!("{stem}.{ext}"));
        }
    }
    ui.wind.hide();
}

#[test]
#[ignore = "需要 Windows 交互桌面；使用离线季内编号"]
fn seasonal_preview() {
    let dir = TestDir::new();
    for name in ["S02E01.mkv", "S02E13.mkv", "Z [13].mkv"] {
        fs::write(dir.join(name), []).unwrap();
    }
    let subject = Subject {
        id: 441795,
        name: "第二季".into(),
        name_cn: String::new(),
        air_date: Some("2024-01-01".into()),
    };
    let episodes = Episodes {
        items: (1..=13)
            .map(|ep| Episode {
                ep: Some(ep),
                sort: ep + 12,
                name: format!("第{ep}集"),
                name_cn: String::new(),
            })
            .collect(),
    };
    let mut ui = Cuby::new();
    ui.load_paths(crate::cli::CliArgs {
        base_path: Some(dir.display().to_string()),
        anime_path: Some(dir.join("output").display().to_string()),
    });
    ui.show_episodes(subject, Ok(episodes));
    app::check();
    assert!(ui.preview.by_season.visible());
    assert!(ui.preview.by_total.visible());
    assert_eq!(ui.preview.model.borrow().as_ref().unwrap().pending(), 1);
    ui.handle(Message::SelectPair(2));
    ui.handle(Message::SkipPair);
    let task = ui.build_task().unwrap();
    assert_eq!(task.pairs[1].target_name(), "ep25 - 第13集.mkv");
    ui.handle(Message::PairBy(Strategy::Total));
    assert_eq!(ui.preview.model.borrow().as_ref().unwrap().pending(), 1);
    ui.handle(Message::PairBy(Strategy::Season));
    assert_eq!(ui.build_task().unwrap().pairs, task.pairs);
    assert!(!task.target.exists());
    ui.wind.hide();
}
