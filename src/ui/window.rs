// The window: the page zoomed with it, kept its shape on Windows, and placed in the middle of the screen at first.
use dioxus::desktop::tao::dpi::PhysicalPosition;
use dioxus::desktop::tao::event::{Event, WindowEvent};
use dioxus::desktop::{use_wry_event_handler, window, DesktopContext};
use dioxus::prelude::*;

/// The size the page is laid out for. A bigger or smaller window shows the same layout, zoomed.
pub const DESIGN: (f64, f64) = (794.0, 444.0);

pub fn use_fit() {
    use_hook(|| {
        let desktop = window();
        #[cfg(windows)]
        {
            use dioxus::desktop::tao::platform::windows::WindowExtWindows;
            crate::shape::keep(desktop.window.hwnd(), DESIGN.0 / DESIGN.1);
        }
        if let Some(screen) = desktop.window.current_monitor() {
            let (area, at, size) = (screen.size(), screen.position(), desktop.window.outer_size());
            let x = at.x + (area.width.saturating_sub(size.width) / 2) as i32;
            let y = at.y + (area.height.saturating_sub(size.height) / 2) as i32;
            desktop.window.set_outer_position(PhysicalPosition::new(x, y));
        }
        fit(&desktop);
    });
    use_wry_event_handler(|event, _| {
        if let Event::WindowEvent { event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }, .. } = event {
            fit(&window());
        }
    });
}

/// Zooms the page with the window, by its smaller side so nothing is cut off; the layout fills the rest.
fn fit(desktop: &DesktopContext) {
    let size = desktop.window.inner_size().to_logical::<f64>(desktop.window.scale_factor());
    if size.width > 0.0 && size.height > 0.0 {
        let _ = desktop.webview.zoom((size.width / DESIGN.0).min(size.height / DESIGN.1));
    }
}
