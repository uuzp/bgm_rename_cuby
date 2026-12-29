//! 启动参数只预填目录，不会直接开始整理。
#[derive(Debug, Clone, Default)]
pub struct CliArgs {
    /// 源文件路径（包含视频文件的文件夹）
    pub base_path: Option<String>,

    /// 目标文件路径（重命名后文件存放的文件夹）
    pub anime_path: Option<String>,
}

#[derive(Debug)]
enum Command {
    Open(CliArgs),
    Help,
    Version,
}

fn print_help() {
    println!(
        r#"{name} {ver}

用法（两种形式任选其一，含空格的路径请加双引号）：
  {name} [源目录 [目标目录]]
  {name} [-b <源目录>] [-a <目标目录>]

选项：
  -b, --base-path, --base_path     源目录
  -a, --anime-path, --anime_path   目标目录
  -h, --help                       显示帮助
  -V, --version                    显示版本"#,
        name = env!("CARGO_PKG_NAME"),
        ver = env!("CARGO_PKG_VERSION")
    );
}

fn parse(args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut args = args.peekable();
    let positional = args.peek().is_some_and(|s| !s.starts_with('-'));
    let mut paths = CliArgs::default();
    while let Some(arg) = args.next() {
        if positional {
            if arg.starts_with('-') || arg.trim().is_empty() {
                return Err("请按顺序提供源目录和目标目录，不要混用选项".into());
            }
            if paths.base_path.is_none() {
                paths.base_path = Some(arg);
            } else if paths.anime_path.is_none() {
                paths.anime_path = Some(arg);
            } else {
                return Err("最多只能提供两个目录".into());
            }
            continue;
        }

        let slot = match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "-b" | "--base-path" | "--base_path" => &mut paths.base_path,
            "-a" | "--anime-path" | "--anime_path" => &mut paths.anime_path,
            _ => return Err(format!("未知参数或多余路径：{arg}")),
        };
        if slot.is_some() {
            return Err(format!("重复指定目录：{arg}"));
        }
        *slot = Some(
            args.next()
                .filter(|s| !s.starts_with('-') && !s.trim().is_empty())
                .ok_or_else(|| format!("缺少 {arg} 的目录路径"))?,
        );
    }
    Ok(Command::Open(paths))
}

pub fn parse_cli_args() -> CliArgs {
    match parse(std::env::args().skip(1)) {
        Ok(Command::Open(paths)) => return paths,
        Ok(Command::Help) => print_help(),
        Ok(Command::Version) => println!("{}", env!("CARGO_PKG_VERSION")),
        Err(error) => {
            eprintln!("{error}\n");
            print_help();
            std::process::exit(2);
        }
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Result<Command, String> {
        parse(values.iter().map(|s| s.to_string()))
    }

    #[test]
    fn startup_paths_keep_order_and_unicode() {
        let source = r"\\nas\动画\별의 아이";
        let target = r"D:\";
        for values in [
            &[source, target][..],
            &["-b", source, "-a", target],
            &["--anime-path", target, "--base-path", source],
            &["--base_path", source, "--anime_path", target],
        ] {
            let Command::Open(paths) = args(values).unwrap() else {
                panic!()
            };
            assert_eq!(paths.base_path.as_deref(), Some(source));
            assert_eq!(paths.anime_path.as_deref(), Some(target));
        }
    }

    #[test]
    fn either_directory_can_be_omitted() {
        for (values, source, target) in [
            (&[][..], None, None),
            (&["下载"], Some("下载"), None),
            (&["-b", "下载"], Some("下载"), None),
            (&["-a", "动画库"], None, Some("动画库")),
        ] {
            let Command::Open(paths) = args(values).unwrap() else {
                panic!()
            };
            assert_eq!(paths.base_path.as_deref(), source);
            assert_eq!(paths.anime_path.as_deref(), target);
        }
    }

    #[test]
    fn rejects_missing_mixed_duplicate_or_extra_paths() {
        for values in [
            &["-a"][..],
            &["-b", "-a", "target"],
            &["-b", "--help"],
            &["--bad"],
            &["src", "-a", "dst"],
            &["-b", "src", "dst"],
            &["-b", "src", "--base-path", "other"],
            &["src", "dst", "extra"],
            &["-a", ""],
            &[" "],
        ] {
            assert!(args(values).is_err(), "{values:?}");
        }
    }

    #[test]
    fn keeps_help_and_version_options() {
        assert!(matches!(args(&["--help"]), Ok(Command::Help)));
        assert!(matches!(args(&["-V"]), Ok(Command::Version)));
    }
}
