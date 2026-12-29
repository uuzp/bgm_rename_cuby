#![windows_subsystem = "windows"]

// 部分预编译 FLTK 仍引用 GDI+。
#[cfg(windows)]
#[link(name = "gdiplus")]
unsafe extern "system" {}

mod bangumi_api;
mod cli;
mod episode_number;
mod files;
mod pairing;
mod platform;
mod queue;
mod task;
mod transfer;
mod ui;

#[cfg(test)]
mod test_dir;

fn main() {
    ui::run(cli::parse_cli_args());
}
