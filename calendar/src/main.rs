use calendar::app::Calendar;
use calendar::data::store::{self, Store};
use calendar::device::denial::Denial;
use calendar::device::icon;
use calendar::device::prefs::{self, Prefs};
use calendar::words::Words;
use calendar::{Assets, NAME, first_calendars, set_up};
use gpui::{Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use jiff::tz::TimeZone;

const ID: &str = "notboring.Calendar";
/// The width the screens are drawn for.
const WIDTH: f32 = 412.;

fn main() {
    // What the timer on the phone calls after midnight.
    if std::env::args().nth(1).as_deref() == Some("--icon") {
        return icon::show_day(store::now().day());
    }
    let prefs = Prefs::load(&prefs::default_file());
    let words = Words::new(&prefs, &Denial::read());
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
                    title: Some(NAME.into()),
                    ..Default::default()
                }),
                app_id: Some(ID.into()),
                ..Default::default()
            };
            let window = cx.open_window(options, move |window, cx| {
                cx.new(|cx| Calendar::new(store, prefs, None, window, cx))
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
