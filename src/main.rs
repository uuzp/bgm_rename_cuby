#![windows_subsystem = "windows"]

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
