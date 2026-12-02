#![allow(dead_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod diagram;
mod drawio;
mod gdiplus;
mod gui;
mod icons;
mod loader;
mod model;
mod render;
mod vsdbin;
mod vsdmodel;
mod vsdxmodel;

use clap::Parser;

fn main() {
    let raw_args: Vec<String> = std::env::args().collect();
    if raw_args.len() == 1 {
        if let Err(e) = gui::run_gui(Vec::new()) {
            eprintln!("GUI launch error: {}", e);
        }
    } else {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(
                windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS,
            );
        }

        let cli_args = cli::CliArgs::parse();
        if cli_args.gui {
            if let Err(e) = gui::run_gui(cli_args.inputs) {
                eprintln!("GUI launch error: {}", e);
            }
        } else {
            if let Err(e) = cli::run_cli(cli_args) {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }
    }
}
