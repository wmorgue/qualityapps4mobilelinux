use calendar::app::Calendar;
use calendar::store::{self, Store};
use calendar::words::Words;
use calendar::{Assets, first_calendars, set_up};
use gpui::{Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use jiff::tz::TimeZone;

const ID: &str = "notboring.Calendar";
/// The width the screens are drawn for.
const WIDTH: f32 = 412.;

fn main() {
    let words = Words::from_system();
    let root = store::default_root();
    let store = match Store::open(root.clone(), TimeZone::system(), &first_calendars(words)) {
        Ok(store) => store,
        Err(error) => {
            eprintln!("calendar: {}: {error}", root.display());
            std::process::exit(1);
        }
    };
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx| {
            set_up(cx);
            let bounds = Bounds::centered(None, size(px(WIDTH), px(892.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(words.pick("Календарь", "Calendar").into()),
                    ..Default::default()
                }),
                app_id: Some(ID.into()),
                ..Default::default()
            };
            let window = cx.open_window(options, move |window, cx| {
                cx.new(|cx| Calendar::new(store, words, None, window, cx))
            });
            cx.spawn(async move |_| {
                if let Err(error) = window.await {
                    eprintln!("calendar: window: {error}");
                    std::process::exit(1);
                }
            })
            .detach();
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            cx.activate(true);
        });
}
