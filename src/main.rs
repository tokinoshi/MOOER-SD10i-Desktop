// The SD10i control app: a window with the page (ui/), the amp over Bluetooth Low Energy (amp.rs), the tones saved
// on the computer (library.rs), and on Windows one copy at a time with the window kept the page's shape (shape.rs).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod amp;
mod library;
mod protocol;
#[cfg(windows)]
mod shape;
mod ui;

use dioxus::desktop::{Config, LogicalSize, WindowBuilder};

const TITLE: &str = "MOOER SD10i";

fn main() {
    #[cfg(windows)]
    if !shape::first_instance(TITLE) {
        return;
    }

    let (width, height) = ui::window::DESIGN;
    let window = WindowBuilder::new()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(width, height))
        .with_min_inner_size(LogicalSize::new(width * 0.6, height * 0.6))
        .with_window_icon(icon());
    let index = format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="UTF-8"><title>{TITLE}</title><style>{}</style></head><body><div id="main"></div></body></html>"#,
        include_str!("style.css")
    );
    let config = Config::new()
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        // Without this, WebView2 keeps the page's own drag and drop (moving the modules) from working.
        .with_disable_drag_drop_handler(true)
        .with_background_color((0x16, 0x18, 0x1c, 0xff))
        .with_custom_index(index);
    dioxus::LaunchBuilder::desktop().with_cfg(config).launch(ui::App);
}

/// The icon built into the program (build.rs).
#[cfg(windows)]
fn icon() -> Option<dioxus::desktop::tao::window::Icon> {
    use dioxus::desktop::tao::platform::windows::IconExtWindows;
    dioxus::desktop::tao::window::Icon::from_resource(1, None).ok()
}

#[cfg(not(windows))]
fn icon() -> Option<dioxus::desktop::tao::window::Icon> {
    None
}
