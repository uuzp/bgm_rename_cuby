// --- 命令行参数定义 ---
#[derive(Debug, Clone, Default)]
pub struct CliArgs {
    /// 源文件路径（包含视频文件的文件夹）
    pub base_path: Option<String>,

    /// 目标文件路径（重命名后文件存放的文件夹）
    pub anime_path: Option<String>,
}

fn print_help() {
    println!(
        "{name} {ver}\n\n用法:\n  {name}.exe -b <源文件夹> -a <目标文件夹>\n\n选项:\n  -b, --base-path, --base_path   源文件夹路径\n  -a, --anime-path, --anime_path 目标文件夹路径\n  -h, --help                    显示帮助\n  -V, --version                 显示版本\n",
        name = env!("CARGO_PKG_NAME"),
        ver = env!("CARGO_PKG_VERSION")
    );
}

pub fn parse_cli_args() -> CliArgs {
    let mut args_iter = std::env::args().skip(1);
    let mut parsed = CliArgs::default();

    while let Some(arg) = args_iter.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("{}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "-b" | "--base-path" | "--base_path" => {
                let Some(value) = args_iter.next() else {
                    eprintln!("缺少 -b/--base-path 参数值\n");
                    print_help();
                    std::process::exit(2);
                };
                parsed.base_path = Some(value);
            }
            "-a" | "--anime-path" | "--anime_path" => {
                let Some(value) = args_iter.next() else {
                    eprintln!("缺少 -a/--anime-path 参数值\n");
                    print_help();
                    std::process::exit(2);
                };
                parsed.anime_path = Some(value);
            }
            _ => {
                eprintln!("未知参数: {arg}\n");
                print_help();
                std::process::exit(2);
            }
        }
    }

    parsed
}
