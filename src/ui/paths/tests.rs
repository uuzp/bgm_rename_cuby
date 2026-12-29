use super::*;
use crate::test_dir::TestDir;
use std::fs;

#[test]
fn pasted_paths_keep_spaces_and_unc_prefix() {
    let unc = r"\\nas\番剧 下载\星空\";
    assert_eq!(path_text(&format!("  \"{unc}\"\r\n")), unc);
    let relative = "下载 目录";
    assert_eq!(path_text("动画　"), "动画　");
    assert_eq!(path_text("  \"动画　\"\r\n"), "动画　");
    #[cfg(unix)]
    assert_eq!(path_text(" 目录 "), " 目录 ");
    assert_eq!(
        absolute(&format!("\"{relative}\""), Directory::Source).unwrap(),
        std::path::absolute(relative).unwrap()
    );
    for invalid in ["  ", "\"\"", "A\nB", "A\0B"] {
        assert!(absolute(invalid, Directory::Target).is_err());
    }
    #[cfg(windows)]
    assert!(absolute(r#""C:\A" "D:\B""#, Directory::Source).is_err());
}

#[test]
fn target_validation_never_creates_directories() {
    let dir = TestDir::new();
    let file = dir.join("file.mkv");
    fs::write(&file, []).unwrap();
    assert!(target_dir(file.to_str().unwrap()).is_err());
    assert!(target_dir(file.join("child").to_str().unwrap()).is_err());
    let target = dir.join("新目录").join("番剧 库");
    assert_eq!(target_dir(target.to_str().unwrap()).unwrap(), target);
    assert!(!dir.join("新目录").exists());
}

#[cfg(windows)]
#[test]
#[ignore = "需要 Windows 交互桌面；仅使用临时目录"]
fn editable_directories() {
    use crate::bangumi_api::{Episode, Episodes, Subject};
    let dir = TestDir::new();
    let source = dir.join("源 目录");
    let video = source.join("EP01.mkv");
    let target = dir.join("新的目标");
    fs::create_dir(&source).unwrap();
    fs::write(&video, []).unwrap();
    let mut ui = Cuby::new();
    ui.load_paths(CliArgs {
        base_path: None,
        anime_path: Some(dir.display().to_string()),
    });
    assert!(ui.paths.source.value().is_empty());
    assert_eq!(ui.paths.target_dir().unwrap(), dir.to_path_buf());

    ui.paths
        .source
        .set_value(&format!("\"{}\"", source.display()));
    ui.handle(Message::ApplyPath(Directory::Source));
    assert_eq!(ui.paths.source.value(), source.to_str().unwrap());
    assert_eq!(ui.files.browser.size(), 1);
    let subject = Subject {
        id: 123,
        name: "Test".into(),
        name_cn: "样本".into(),
        air_date: Some("2025-01-01".into()),
    };
    let episodes = Episodes {
        items: vec![Episode {
            sort: 1,
            ep: None,
            name: "第一集".into(),
            name_cn: String::new(),
        }],
    };
    ui.show_episodes(subject, Ok(episodes));
    let request = ui.request_id;
    ui.paths.target.set_value(video.to_str().unwrap());
    ui.handle(Message::ApplyPath(Directory::Target));
    assert!(ui.build_task().is_err());
    ui.paths.target.set_value(target.to_str().unwrap());
    ui.handle(Message::ApplyPath(Directory::Target));
    assert_eq!(ui.info_frame.label(), "已设置目标目录");
    assert_eq!(ui.request_id, request);
    assert_eq!(ui.build_task().unwrap().target, target.join("样本(2025)"));
    assert!(!target.exists());

    // 即使切换焦点的消息还未到达，也不能把旧配对应用到另一个源目录。
    ui.paths.source.set_value(dir.to_str().unwrap());
    assert!(ui.build_task().is_err());
    ui.paths.source.set_value(target.to_str().unwrap());
    ui.handle(Message::ApplyPath(Directory::Source));
    assert!(ui.request_id > request);
    assert!(!ui.preview.panel.visible());
    assert_eq!(ui.files.browser.size(), 0);
    assert!(ui.search_input.value().is_empty());
    assert!(ui.paths.source_dir().is_err());
    ui.paths.source.set_value(source.to_str().unwrap());
    ui.handle(Message::ApplyPath(Directory::Source));
    assert_eq!(ui.files.browser.size(), 1);
    ui.paths.source.set_value("");
    ui.handle(Message::ApplyPath(Directory::Source));
    assert_eq!(ui.files.browser.size(), 0);
    assert_eq!(ui.paths.target_dir().unwrap(), target);
    ui.wind.hide();
}
