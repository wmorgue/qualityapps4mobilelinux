//! Drives the real screens with touches in an off-screen window. With
//! `SHOTS=<folder>` it leaves pictures of them there.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    mac::run();
}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::Arc;
    use std::time::Duration;
    use std::{env, fs, path::PathBuf};

    use calendar::app::Calendar;
    use calendar::components::field::Field;
    use calendar::data::dates::*;
    use calendar::data::recur::Freq;
    use calendar::data::store::{Draft, Repeat, Store};
    use calendar::device::browser::Browser;
    use calendar::device::denial::Denial;
    use calendar::device::prefs::{Language, Prefs, default_file};
    use calendar::screens::Sheet;
    use calendar::screens::link::Link;
    use calendar::words::Words;
    use calendar::{Assets, first_calendars, set_up};
    use gpui::{
        AnyWindowHandle, AppContext, Bounds, Entity, Focusable, Pixels, Point, TouchEvent, TouchId,
        TouchPhase, VisualTestAppContext, point, px, size,
    };
    use jiff::civil::{DateTime, date};
    use jiff::tz::TimeZone;

    const SIZE: (f32, f32) = (412., 892.);

    struct Hand {
        cx: VisualTestAppContext,
        window: AnyWindowHandle,
        view: Entity<Calendar>,
        shots: Option<PathBuf>,
        touch: u64,
    }

    impl Hand {
        fn read<R>(&mut self, f: impl FnOnce(&Calendar) -> R) -> R {
            self.cx.read_entity(&self.view, |view, _| f(view))
        }

        fn touch(&mut self, phase: TouchPhase, x: f32, y: f32) {
            let position = point(px(x), px(y));
            let event = TouchEvent {
                id: TouchId(self.touch),
                phase,
                position,
                ..Default::default()
            };
            self.cx.simulate_event(self.window, event);
        }

        fn draw(&mut self) {
            self.cx
                .update_window(self.window, |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
            self.cx.run_until_parked();
        }

        fn tap(&mut self, x: f32, y: f32) {
            self.draw();
            self.touch += 1;
            self.touch(TouchPhase::Started, x, y);
            self.touch(TouchPhase::Ended, x, y);
        }

        fn center(&mut self, id: &str) -> Point<Pixels> {
            self.draw();
            let found = self
                .cx
                .update_window(self.window, |_, window, _| window.debug_bounds(id))
                .unwrap();
            found
                .unwrap_or_else(|| panic!("nothing called {id} on screen"))
                .center()
        }

        fn press(&mut self, id: &str) {
            let at = self.center(id);
            self.tap(at.x.into(), at.y.into());
        }

        /// A finger that goes from one place to another and stops there.
        fn swipe(&mut self, from: (f32, f32), to: (f32, f32)) {
            self.draw();
            self.touch += 1;
            self.touch(TouchPhase::Started, from.0, from.1);
            self.glide(from, to);
            std::thread::sleep(Duration::from_millis(60));
            self.touch(TouchPhase::Moved, to.0, to.1);
            self.touch(TouchPhase::Ended, to.0, to.1);
        }

        fn glide(&mut self, from: (f32, f32), to: (f32, f32)) {
            for i in 1..=10 {
                let part = i as f32 / 10.;
                std::thread::sleep(Duration::from_millis(4));
                self.touch(
                    TouchPhase::Moved,
                    from.0 + (to.0 - from.0) * part,
                    from.1 + (to.1 - from.1) * part,
                );
            }
        }

        fn key(&mut self, key: &str) {
            self.draw();
            self.cx.simulate_keystrokes(self.window, key);
        }

        fn shot(&mut self, name: &str) {
            self.draw();
            let Some(folder) = self.shots.clone() else {
                return;
            };
            let image = self.cx.capture_screenshot(self.window).unwrap();
            let (w, h) = (image.size().width.0, image.size().height.0);
            // A BMP: a header before the pixels as they are.
            let mut out = b"BM".to_vec();
            for v in [
                54 + w * h * 4,
                0,
                54,
                40,
                w,
                -h,
                1 | 32 << 16,
                0,
                w * h * 4,
                2835,
                2835,
                0,
                0,
            ] {
                out.extend(v.to_le_bytes());
            }
            out.extend(image.as_bytes());
            fs::write(folder.join(format!("{name}.bmp")), out).unwrap();
        }

        fn editing(&mut self) -> bool {
            self.read(|c| matches!(c.sheet, Some(Sheet::Edit(_))))
        }

        fn titles(&mut self, n: i32) -> Vec<(String, DateTime)> {
            self.read(|c| {
                c.on_day(n)
                    .iter()
                    .map(|o| (o.event.title.clone(), o.start))
                    .collect()
            })
        }
    }

    const OWN: usize = 0;
    const WORK: usize = 1;
    const ROUTINE: usize = 2;

    fn sample(store: &mut Store) {
        let at = |d: i32, h: i64, m: i64| {
            let day = day_number(date(2026, 12, 1)) + d - 1;
            from_minutes(day as i64 * 1440 + h * 60 + m)
        };
        let mut add = |title: &str, place: &str, calendar, all_day, start, end, repeat| {
            let draft = Draft {
                title: title.into(),
                place: place.into(),
                link: String::new(),
                calendar,
                all_day,
                start,
                end,
                repeat,
            };
            store.create(&draft).unwrap();
        };
        let never = || Repeat::Never;
        let weekly = || Repeat::Every(Freq::Weekly, 1);
        let mut event = |title: &str, calendar, (d, h, m), (d2, h2, m2), repeat| {
            add(
                title,
                "",
                calendar,
                false,
                at(d, h, m),
                at(d2, h2, m2),
                repeat,
            )
        };
        event("Планёрка", WORK, (7, 10, 0), (7, 10, 30), weekly());
        event("Бассейн", OWN, (1, 19, 0), (1, 20, 0), weekly());
        event("Стоматолог", OWN, (17, 12, 0), (17, 13, 0), never());
        event("Подъём", ROUTINE, (31, 7, 0), (31, 7, 15), never());
        event("Зал", OWN, (31, 7, 30), (31, 8, 15), never());
        event("Завтрак с Денисом", OWN, (31, 8, 30), (31, 9, 30), never());
        event("Стендап", WORK, (31, 10, 0), (31, 10, 15), never());
        event("Разбор кода", WORK, (31, 11, 30), (31, 12, 15), never());
        event("Обед", ROUTINE, (31, 12, 30), (31, 13, 15), never());
        event("Отчёт за декабрь", WORK, (31, 14, 0), (31, 15, 30), never());
        event("Забрать торт", OWN, (31, 16, 0), (31, 16, 30), never());
        event("Звонок клиенту", WORK, (31, 17, 0), (31, 17, 30), never());
        event(
            "Купить мандарины",
            ROUTINE,
            (31, 18, 30),
            (31, 19, 0),
            never(),
        );
        event("Ужин у родителей", OWN, (31, 19, 30), (31, 21, 30), never());
        event("Новогодняя ночь", OWN, (31, 22, 0), (32, 3, 0), never());
        event(
            "Подвести итоги года",
            ROUTINE,
            (31, 23, 0),
            (31, 23, 30),
            never(),
        );
        let eve = at(31, 0, 0);
        add(
            "Канун Нового года",
            "",
            OWN,
            true,
            eve,
            eve,
            Repeat::Every(Freq::Yearly, 1),
        );
        add("Отпуск", "", OWN, true, at(21, 0, 0), at(23, 0, 0), never());
    }

    pub fn run() {
        let root = env::temp_dir().join(format!("calendar-screens-{}", std::process::id()));
        // Before any thread is there to read it.
        unsafe { env::set_var("NOTBORING_CALENDARS", &root) };
        unsafe { env::set_var("NOTBORING_CONFIG", root.join("settings/calendar.json")) };
        let prefs = Prefs {
            language: Some(Language::Russian),
            week_start: Some(0),
            twelve: Some(false),
            ..Default::default()
        };
        let words = Words::new(&prefs, &Denial::read());
        let mut store = Store::open(
            root.clone(),
            TimeZone::get("Europe/Moscow").unwrap(),
            &first_calendars(words),
        )
        .unwrap();
        sample(&mut store);
        let shots = env::var_os("SHOTS").map(PathBuf::from);
        let now = date(2026, 12, 31).at(14, 20, 0, 0);
        let mut cx = VisualTestAppContext::with_asset_source(
            gpui_platform::current_platform(false),
            Arc::new(Assets),
        );
        cx.update(set_up);
        let mut view = None;
        let window = cx
            .open_offscreen_window(size(px(SIZE.0), px(SIZE.1)), |window, cx| {
                let new = cx.new(|cx| Calendar::new(store, prefs, Some(now), window, cx));
                view = Some(new.clone());
                new
            })
            .unwrap();
        let mut hand = Hand {
            cx,
            window: window.into(),
            view: view.unwrap(),
            shots,
            touch: 0,
        };
        for (name, check) in CHECKS {
            check(&mut hand);
            assert!(
                hand.read(|c| c.trouble.is_none()),
                "no trouble after {name}"
            );
            println!("ok  {name}");
        }
        fs::remove_dir_all(root).unwrap();
        // The platform's own threads need not be waited for.
        std::process::exit(0);
    }

    const TODAY: (i16, i8, i8) = (2026, 12, 31);

    fn today() -> i32 {
        day_number(date(TODAY.0, TODAY.1, TODAY.2))
    }

    type Check = (&'static str, fn(&mut Hand));

    const CHECKS: [Check; 27] = [
        (
            "the day falls into its parts, neighbours hold together",
            parts,
        ),
        ("the strip rolls and stops on a day", strip),
        (
            "a sideways swipe turns the day, scrolling does not",
            swiping_days,
        ),
        ("the sheet comes down from the month and goes back", pulling),
        ("the month and the year lead to a day", month_and_year),
        ("a tap on a part of the day makes an event there", making),
        ("the dials set the time", dials),
        ("the end never comes before the start", end_after_start),
        ("a repeating event asks how far a change goes", repeats_ask),
        ("deleting asks first", deleting),
        ("Back does not lose what was typed", back_asks),
        ("a calendar can be switched off", calendars),
        ("the settings take hold at once and are kept", settings),
        ("everything is there in English", english),
        ("the cursor waits in the title without a keyboard", cursor),
        ("a dial clicks at each stop and only there", clicks),
        ("the repeat is chosen from a menu", repeat_menu),
        (
            "only a link is taken for one, and it asks first",
            event_link,
        ),
        ("a new calendar is made and used", new_calendar),
        ("the calendars stand in one line that rolls", calendar_line),
        ("a calendar is renamed everywhere as it is typed", renaming),
        ("a colour of one's own is taken once it is one", own_color),
        ("a link asks first, and says when nothing can open it", link),
        (
            "deleting a calendar asks, and takes its events",
            deleting_calendar,
        ),
        (
            "a question waits until the keyboard is gone",
            question_after_keyboard,
        ),
        ("what moves comes to rest", motion_ends),
        ("panels come up on a spring", springs),
    ];

    fn parts(h: &mut Hand) {
        h.shot("today");
        let plan = h.read(|c| c.plan(today()));
        assert_eq!(plan.all_day.len(), 1);
        let sizes: Vec<Vec<usize>> = plan
            .parts
            .iter()
            .map(|groups| groups.iter().map(|g| g.events.len()).collect())
            .collect();
        assert_eq!(sizes, [vec![1, 2, 2], vec![1, 1, 1, 1], vec![1, 2, 1]]);
        // An event that goes over midnight stands in the morning after.
        let after = h.read(|c| c.plan(today() + 1));
        assert_eq!(after.parts[0][0].events[0].event.title, "Новогодняя ночь");
        h.press("event-1");
        assert!(h.read(|c| matches!(c.sheet, Some(Sheet::Event { .. }))));
        h.shot("event");
        h.key("back");
        assert!(h.read(|c| c.sheet.is_none()));
    }

    fn strip(h: &mut Hand) {
        h.swipe((330., 60.), (206., 62.));
        // The first points of a swipe only tell where it goes.
        assert!([1, 2].contains(&(h.read(|c| c.day) - today())));
        assert_eq!(h.read(|c| c.strip.lean()), 0.);
        h.shot("later");
        h.press("today");
        assert_eq!(h.read(|c| c.day), today());
        h.press(&format!("strip-{}", today() + 2));
        assert_eq!(h.read(|c| c.day), today() + 2);
        h.press("today");
    }

    fn swiping_days(h: &mut Hand) {
        h.swipe((350., 500.), (80., 510.));
        assert_eq!(h.read(|c| c.day), today() + 1);
        h.shot("tomorrow");
        h.swipe((80., 180.), (350., 175.));
        assert_eq!(h.read(|c| c.day), today());
        h.swipe((200., 700.), (215., 500.));
        assert_eq!(h.read(|c| c.day), today());
        assert!(h.read(|c| c.events_scroll().offset().y) < px(0.));
        // Down again: the list scrolls first and the sheet stays.
        h.swipe((200., 400.), (200., 650.));
        assert!(!h.read(|c| c.wide));
        assert_eq!(h.read(|c| c.events_scroll().offset().y), px(0.));
    }

    fn pulling(h: &mut Hand) {
        h.swipe((200., 170.), (205., 380.));
        assert!(h.read(|c| c.wide && c.openness() == 1.));
        h.shot("month");
        h.swipe((200., 420.), (205., 220.));
        assert!(!h.read(|c| c.wide));
        // From the top of the list too.
        h.swipe((200., 400.), (200., 600.));
        assert!(h.read(|c| c.wide));
        h.key("back");
        assert!(!h.read(|c| c.wide));
        h.press("handle");
        assert!(h.read(|c| c.wide));
    }

    fn month_and_year(h: &mut Hand) {
        h.swipe((350., 200.), (80., 205.));
        assert_eq!(h.read(|c| c.month), 2027 * 12);
        assert_eq!(h.read(|c| c.day), today(), "looking does not choose");
        let day = day_number(date(2027, 1, 12));
        h.press(&format!("day-{day}"));
        assert_eq!(h.read(|c| c.day), day);
        h.press("year");
        h.shot("year");
        h.swipe((350., 200.), (80., 205.));
        h.press(&format!("month-{}", 2028 * 12 + 1));
        assert_eq!(h.read(|c| (c.month, c.years)), (2028 * 12 + 1, false));
        h.press("handle");
        h.press("today");
        assert_eq!(h.read(|c| (c.day, c.wide)), (today(), false));
    }

    fn making(h: &mut Hand) {
        h.key("right");
        h.press("part-1");
        assert!(h.editing());
        h.cx.simulate_input(h.window, "Прогулка");
        h.shot("editor-new");
        h.press("save");
        let made = h.titles(today() + 1);
        assert!(made.contains(&("Прогулка".into(), date(2027, 1, 1).at(13, 0, 0, 0))));
    }

    fn open(h: &mut Hand, day: i32, title: &str) {
        let view = h.view.clone();
        h.cx.update(|cx| {
            view.update(cx, |c, cx| {
                let found = c.on_day(day).into_iter().find(|o| o.event.title == title);
                c.open_event(found.expect("the event is there"), cx)
            })
        });
    }

    fn dials(h: &mut Hand) {
        let day = today() + 1;
        open(h, day, "Прогулка");
        h.press("Изменить");
        h.shot("editor");
        let start = date(2027, 1, 1).at(13, 0, 0, 0);
        let time = h.center("time-dial");
        // 57 points are half an hour; the finger's first few go to telling
        // a pan from a tap.
        h.swipe(
            (time.x.into(), time.y.into()),
            (f32::from(time.x) - 57., time.y.into()),
        );
        let date_dial = h.center("date-dial");
        h.tap(f32::from(date_dial.x) + 52., date_dial.y.into());
        h.press("save");
        let moved = h.titles(day + 1);
        let (_, now) = moved
            .iter()
            .find(|(t, _)| t == "Прогулка")
            .expect("a day later")
            .clone();
        let later = minutes(now) - minutes(start) - 1440;
        assert!(
            (15..=35).contains(&later) && later % 5 == 0,
            "{later} minutes later"
        );
        assert_eq!(h.read(|c| c.day), day + 1, "the day it went to is shown");
    }

    fn end_after_start(h: &mut Hand) {
        let day = today() + 2;
        open(h, day, "Прогулка");
        h.press("Изменить");
        h.press("end");
        let dial = h.center("date-dial");
        h.tap(f32::from(dial.x) - 104., dial.y.into());
        h.press("save");
        let (start, end) = h.read(|c| {
            let all = c.on_day(day);
            let o = all.iter().find(|o| o.event.title == "Прогулка").unwrap();
            (o.start, o.end)
        });
        assert_eq!(start, end);
    }

    fn repeats_ask(h: &mut Hand) {
        let monday = day_number(date(2027, 1, 4));
        open(h, monday, "Планёрка");
        h.shot("event-repeats");
        h.press("Изменить");
        h.press(&format!("in-{}", 0));
        h.press("save");
        assert!(h.editing(), "it asks first");
        h.shot("editor-span");
        h.press("Это и следующие");
        let calendar = |h: &mut Hand, n| {
            h.read(|c| {
                c.on_day(n)
                    .iter()
                    .find(|o| o.event.title == "Планёрка")
                    .unwrap()
                    .event
                    .calendar
            })
        };
        assert_eq!(calendar(h, monday - 7), 1);
        assert_eq!(calendar(h, monday), 0);
        assert_eq!(calendar(h, monday + 7), 0);
    }

    fn deleting(h: &mut Hand) {
        let monday = day_number(date(2027, 1, 4));
        open(h, monday, "Планёрка");
        h.press("Удалить");
        assert_eq!(h.titles(monday).len(), 1);
        h.press("Удалить только это");
        assert_eq!(h.titles(monday).len(), 0);
        assert_eq!(h.titles(monday + 7).len(), 1);
    }

    fn back_asks(h: &mut Hand) {
        h.press("add");
        h.key("back");
        assert!(!h.editing(), "an untouched editor just closes");
        h.press("add");
        h.cx.simulate_input(h.window, "Тест");
        h.key("back");
        assert!(h.editing());
        h.shot("editor-discard");
        h.press("Продолжить");
        h.key("back");
        h.press("Не сохранять");
        assert!(!h.editing());
    }

    fn motion_ends(h: &mut Hand) {
        let still = |h: &mut Hand, still| {
            let view = h.view.clone();
            h.cx.update(|cx| view.update(cx, |c, _| c.still = still));
        };
        h.key("t");
        still(h, false);
        h.press("handle");
        h.swipe((350., 600.), (80., 600.));
        h.swipe((330., 200.), (80., 200.));
        h.press("handle");
        h.swipe((330., 60.), (100., 60.));
        h.key("left");
        h.press("add");
        let moving = |h: &mut Hand| h.read(|c| c.in_motion());
        assert!(moving(h));
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(16));
            h.draw();
        }
        assert!(!moving(h));
        h.key("back");
        still(h, true);
    }

    fn calendars(h: &mut Hand) {
        let before = h.titles(today()).len();
        h.press("handle");
        h.press("settings");
        h.shot("settings");
        h.press("calendar-1");
        assert_eq!(h.titles(today()).len(), before - 4);
        h.press("calendar-1");
        assert_eq!(h.titles(today()).len(), before);
        h.key("back");
        assert!(h.read(|c| c.sheet.is_none() && c.wide));
        h.key("back");
    }

    fn kept() -> Prefs {
        Prefs::load(&default_file())
    }

    fn settings(h: &mut Hand) {
        h.press("handle");
        h.press("settings");
        h.press("hours-1");
        assert!(h.read(|c| c.words.twelve));
        assert_eq!(kept().twelve, Some(true));
        h.press("week-1");
        assert_eq!(h.read(|c| c.words.week_start), 6);
        h.press("hours-0");
        h.press("week-0");
        let felt = h.read(|c| c.feel.count.get());
        // These two stand below the edge.
        h.swipe((200., 700.), (200., 300.));
        h.shot("settings-end");
        h.press("vibration");
        h.press("clicks");
        assert_eq!((kept().vibration, kept().clicks), (false, false));
        h.press("vibration");
        h.press("clicks");
        assert_eq!((kept().vibration, kept().clicks), (true, true));
        assert_eq!(h.read(|c| c.feel.count.get()), felt + 4);
        h.press("done");
        assert!(h.read(|c| c.sheet.is_none()));
        h.press("handle");
    }

    fn english(h: &mut Hand) {
        h.press("handle");
        h.press("settings");
        h.press("language-1");
        assert_eq!(kept().language, Some(Language::English));
        let names = h.read(|c| [0, 1, 2].map(|i| c.calendar_name(i).to_string()));
        assert_eq!(names, ["Personal", "Work", "Routine"]);
        h.press("hours-1");
        h.shot("en-settings");
        h.press("done");
        h.shot("en-month");
        h.press("handle");
        h.shot("en-today");
        h.press("add");
        h.shot("en-editor");
        h.key("back");
        h.press("handle");
        h.press("settings");
        h.press("language-2");
        h.press("hours-0");
        let names = h.read(|c| [0, 1, 2].map(|i| c.calendar_name(i).to_string()));
        assert_eq!(names, ["Личное", "Работа", "Распорядок"]);
        h.press("done");
        h.press("handle");
    }

    fn names(h: &mut Hand) -> Vec<String> {
        h.read(|c| {
            let all = 0..c.store.calendars.len();
            all.map(|i| c.calendar_name(i).to_string()).collect()
        })
    }

    fn shows(h: &mut Hand, id: &str) -> bool {
        h.draw();
        h.cx.update_window(h.window, |_, window, _| window.debug_bounds(id))
            .unwrap()
            .is_some()
    }

    fn new_calendar(h: &mut Hand) {
        h.press("handle");
        h.press("settings");
        h.press("calendar-new");
        h.press("calendar-done");
        assert_eq!(names(h).len(), 3, "it needs a name");
        h.cx.simulate_input(h.window, "Спорт");
        h.press("color-4");
        h.shot("calendar-new");
        h.press("calendar-done");
        assert_eq!(names(h), ["Личное", "Работа", "Распорядок", "Спорт"]);
        h.shot("settings-four");
        assert!(h.read(|c| matches!(c.sheet, Some(Sheet::Settings))));
        h.press("done");
        h.press("handle");
        h.press("add");
        h.cx.simulate_input(h.window, "Йога");
        let edge = h.center("calendars").y.into();
        h.swipe((350., edge), (100., edge));
        h.press("in-3");
        h.press("save");
        assert!(h.titles(today()).iter().any(|(title, _)| title == "Йога"));
    }

    fn bounds(h: &mut Hand, id: &str) -> Bounds<Pixels> {
        h.draw();
        h.cx.update_window(h.window, |_, window, _| window.debug_bounds(id))
            .unwrap()
            .unwrap_or_else(|| panic!("nothing called {id} on screen"))
    }

    fn calendar_line(h: &mut Hand) {
        h.press("add");
        h.shot("editor-calendars");
        let all = [0, 1, 2, 3].map(|i| bounds(h, &format!("in-{i}")));
        assert!(all.iter().all(|one| one.top() == all[0].top()));
        assert!(all[3].right() > px(SIZE.0), "they do not all fit");
        let y = f32::from(all[0].center().y);
        // Up and down it is the form that moves, not the line.
        h.swipe((200., y), (204., y - 90.));
        assert_eq!(bounds(h, "in-0").left(), all[0].left());
        let y = f32::from(bounds(h, "in-0").center().y);
        h.swipe((350., y), (60., y));
        assert!(bounds(h, "in-3").right() <= px(SIZE.0));
        assert!(h.editing() && bounds(h, "in-0").center().y == px(y));
        h.shot("editor-calendars-end");
        h.key("back");
        assert!(!h.editing(), "rolling chose nothing");
        // A calendar further along is in sight from the start.
        open(h, today(), "Йога");
        h.press("Изменить");
        h.draw();
        assert!(bounds(h, "in-3").right() <= px(SIZE.0));
        h.key("back");
        assert!(!h.editing());
    }

    fn repeat_menu(h: &mut Hand) {
        let rule = |h: &mut Hand, n| {
            h.read(|c| {
                let all = c.on_day(n);
                let o = all.iter().find(|o| o.event.title == "Полить цветы");
                o.map(|o| o.event.rule_text.clone())
            })
        };
        h.press("today");
        h.press("add");
        h.cx.simulate_input(h.window, "Полить цветы");
        assert!(!shows(h, "repeat-0"), "the menu is closed");
        h.press("repeat");
        h.shot("editor-repeat");
        h.key("back");
        assert!(h.editing() && !shows(h, "repeat-0"));
        h.press("repeat");
        h.tap(200., 60.);
        assert!(h.editing() && !shows(h, "repeat-0"), "beside it is away");
        h.press("save");
        assert_eq!(rule(h, today()).as_deref(), Some(""), "never by default");
        open(h, today(), "Полить цветы");
        h.press("Изменить");
        h.press("repeat");
        h.press("repeat-1");
        assert!(h.editing() && !shows(h, "repeat-0"), "choosing closes it");
        h.shot("editor-repeat-chosen");
        h.press("save");
        assert_eq!(rule(h, today() + 1).as_deref(), Some("FREQ=DAILY"));
        open(h, today(), "Полить цветы");
        h.press("Удалить");
        h.press("Удалить это и следующие");
        assert_eq!(rule(h, today()), None);
    }

    fn event_link(h: &mut Hand) {
        let links = |h: &mut Hand| {
            h.read(|c| {
                let all = c.on_day(today());
                let o = all.iter().find(|o| o.event.title == "Созвон");
                o.map(|o| o.event.link.clone())
            })
        };
        h.press("add");
        h.cx.simulate_input(h.window, "Созвон");
        h.press("link-field");
        h.cx.simulate_input(h.window, "в зуме");
        h.press("save");
        assert!(h.editing(), "that is no link");
        h.shot("editor-link-wrong");
        for _ in 0..6 {
            h.key("backspace");
        }
        h.cx.simulate_input(h.window, "meet.example.com/abc-defg?pwd=42");
        h.shot("editor-link");
        h.press("save");
        assert!(!h.editing());
        let whole = "https://meet.example.com/abc-defg?pwd=42";
        assert_eq!(links(h).as_deref(), Some(whole));
        open(h, today(), "Созвон");
        h.shot("event-link");
        h.press("event-link");
        // As in the settings, "Открыть" is not pressed.
        assert!(shows(h, "Открыть"));
        assert_eq!(
            h.read(|c| c.link.as_ref().map(|l| l.address.clone()))
                .as_deref(),
            Some(whole)
        );
        h.shot("event-link-asks");
        h.key("back");
        assert!(h.read(|c| c.link.is_none() && c.sheet.is_some()));
        h.press("Изменить");
        h.key("back");
        assert!(!h.editing(), "nothing was changed");
        open(h, today(), "Созвон");
        h.press("Удалить");
        h.press("Удалить событие");
        assert_eq!(links(h), None);
    }

    /// Looks at where the top of `id` is until it rests, and says by how much
    /// it went past that and how long it took.
    fn watch(h: &mut Hand, id: &str) -> (f32, f32) {
        let start = std::time::Instant::now();
        let mut way = vec![f32::from(bounds(h, id).top())];
        while h.read(|c| c.in_motion()) {
            assert!(start.elapsed() < Duration::from_secs(3), "{id} never rests");
            std::thread::sleep(Duration::from_millis(8));
            way.push(f32::from(bounds(h, id).top()));
        }
        let (first, last) = (way[0], f32::from(bounds(h, id).top()));
        assert!(first > last + 100., "{id} comes from below: {first} {last}");
        let highest = way.iter().copied().fold(f32::MAX, f32::min);
        (last - highest, start.elapsed().as_secs_f32())
    }

    fn rest(h: &mut Hand) {
        h.draw();
        while h.read(|c| c.in_motion()) {
            h.draw();
        }
    }

    fn springs(h: &mut Hand) {
        let still = |h: &mut Hand, still| {
            let view = h.view.clone();
            h.cx.update(|cx| view.update(cx, |c, _| c.still = still));
        };
        still(h, false);
        let sprung = |h: &mut Hand, id: &str| {
            let (past, seconds) = watch(h, id);
            assert!(past > 1., "{id} went only {past} past its place");
            assert!(seconds < 1.5, "{id} took {seconds}");
        };
        open(h, today(), "Зал");
        sprung(h, "Изменить");
        h.press("Изменить");
        sprung(h, "title-field");
        h.press("repeat");
        sprung(h, "repeat-0");
        h.press("repeat-2");
        h.key("back");
        sprung(h, "Не сохранять");
        h.press("Не сохранять");
        h.press("handle");
        rest(h);
        h.press("settings");
        sprung(h, "done");
        h.press("calendar-page-2");
        rest(h);
        h.press("Удалить календарь");
        sprung(h, "Удалить");
        h.press("Отмена");
        h.press("calendar-back");
        h.press("done");
        still(h, true);
        h.press("handle");
    }

    fn renaming(h: &mut Hand) {
        let file = |h: &mut Hand| {
            let path = h.read(|c| c.store.calendars[1].path.clone());
            fs::read_to_string(path.join("displayname")).unwrap()
        };
        h.press("handle");
        h.press("settings");
        h.press("calendar-page-1");
        h.shot("calendar");
        h.press("calendar-name");
        h.cx.simulate_input(h.window, "!");
        assert_eq!(names(h)[1], "Работа!", "at once");
        assert_eq!(file(h), "Работа");
        h.cx.advance_clock(Duration::from_millis(450));
        assert_eq!(file(h), "Работа!", "and soon in the file");
        // A name that is only gone for now is not taken over.
        for _ in 0..7 {
            h.key("backspace");
        }
        assert_eq!(names(h)[1], "Р");
        // This is also what the app would call it in English.
        h.key("backspace");
        h.cx.simulate_input(h.window, "Work");
        h.press("calendar-back");
        assert_eq!((names(h)[1].as_str(), file(h).as_str()), ("Work", "Work"));
        assert!(h.read(|c| matches!(c.sheet, Some(Sheet::Settings))));
        h.press("done");
        h.press("handle");
    }

    fn own_color(h: &mut Hand) {
        let color = |h: &mut Hand| h.read(|c| c.store.calendars[3].color);
        h.press("handle");
        h.press("settings");
        h.press("calendar-page-3");
        assert!(!shows(h, "hex"));
        let before = color(h);
        h.press("color-own");
        h.cx.simulate_input(h.window, "#12F4G6");
        h.press("calendar-done");
        h.shot("calendar-hex-wrong");
        assert!(shows(h, "hex"), "it stays until it is a colour");
        assert_eq!(color(h), before);
        h.key("backspace");
        h.key("backspace");
        h.cx.simulate_input(h.window, "c");
        assert_eq!(color(h), before);
        h.cx.simulate_input(h.window, "9");
        assert_eq!(color(h), 0x12F4C9, "at once");
        h.shot("calendar-hex");
        h.press("calendar-done");
        assert!(h.read(|c| matches!(c.sheet, Some(Sheet::Settings))));
        let path = h.read(|c| c.store.calendars[3].path.clone());
        assert_eq!(fs::read_to_string(path.join("color")).unwrap(), "#12F4C9");
        // It is there again next time, and gone with a colour from the row.
        h.press("calendar-page-3");
        h.press("color-own");
        assert!(shows(h, "hex"));
        h.press("color-4");
        assert!(!shows(h, "hex"));
        assert_eq!(color(h), before);
        h.press("calendar-back");
        h.press("done");
        h.press("handle");
    }

    fn link(h: &mut Hand) {
        let asks = |h: &mut Hand| h.read(|c| c.link.is_some());
        let put = |h: &mut Hand, link| {
            let view = h.view.clone();
            h.cx.update(|cx| {
                view.update(cx, |c, cx| {
                    c.link = Some(link);
                    cx.notify();
                })
            });
        };
        h.press("handle");
        h.press("settings");
        h.swipe((200., 800.), (200., 100.));
        h.swipe((200., 800.), (200., 100.));
        h.shot("settings-about");
        h.press("source");
        // Pressing "Открыть" would open a browser on this computer, so that
        // it is there is all that is looked at.
        assert!(shows(h, "Открыть"));
        h.press("Отмена");
        assert!(!asks(h));
        h.press("source");
        h.key("escape");
        assert!(!asks(h) && h.read(|c| matches!(c.sheet, Some(Sheet::Settings))));

        let name = Some("Vector5 Beta".into());
        let to = |browser| Link {
            address: "https://github.com/wmorgue/qualityapps4mobilelinux".into(),
            browser,
        };
        put(h, to(Some(Browser { name })));
        h.shot("link");
        // Beside the panel is as good as "Отмена".
        h.tap(200., 200.);
        assert!(!asks(h));
        let mut long = to(None);
        long.address += &"/a-very-long-way".repeat(60);
        put(h, long);
        h.shot("link-long");
        let ok = bounds(h, "Понятно");
        assert!(ok.top() > px(SIZE.1 / 2.) && ok.bottom() < px(SIZE.1));
        h.press("Понятно");
        put(h, to(None));
        assert!(!shows(h, "Открыть"));
        h.shot("link-no-browser");
        h.press("Понятно");
        assert!(!asks(h));
        h.press("done");
        h.press("handle");
    }

    fn deleting_calendar(h: &mut Hand) {
        let folder = h.read(|c| c.store.calendars[3].path.clone());
        h.press("handle");
        h.press("settings");
        h.press("calendar-page-3");
        h.press("Удалить календарь");
        h.shot("calendar-delete");
        h.press("Отмена");
        assert_eq!(names(h).len(), 4);
        h.press("Удалить календарь");
        h.press("Удалить");
        assert_eq!(names(h), ["Личное", "Work", "Распорядок"]);
        assert!(!folder.exists());
        assert!(h.titles(today()).iter().all(|(title, _)| title != "Йога"));
        h.press("done");
        h.press("handle");
    }

    fn question_after_keyboard(h: &mut Hand) {
        let keyboard = |h: &mut Hand, height| {
            let view = h.view.clone();
            h.cx.update(|cx| view.update(cx, |c, _| c.keyboard = height));
        };
        let cursor_in = |h: &mut Hand, field: &Entity<Field>| {
            let field = field.clone();
            let found = h.cx.update_window(h.window, |_, window, cx| {
                field.focus_handle(cx).is_focused(window)
            });
            found.unwrap()
        };
        h.press("add");
        let title = title(h);
        h.press("title-field");
        h.cx.simulate_input(h.window, "Тест");
        keyboard(h, 300.);
        h.press("cancel");
        assert!(!cursor_in(h, &title), "nothing holds the keyboard");
        assert!(!shows(h, "Не сохранять"), "and nothing is asked over it");
        keyboard(h, 0.);
        assert!(shows(h, "Не сохранять"));
        h.press("Продолжить");
        assert!(cursor_in(h, &title));
        assert!(!h.cx.read_entity(&title, |f, _| f.typing));
        // A keyboard that does not go must not hide the question for ever.
        keyboard(h, 300.);
        h.press("cancel");
        std::thread::sleep(Duration::from_millis(520));
        assert!(shows(h, "Не сохранять"));
        keyboard(h, 0.);
        h.press("Не сохранять");
        assert!(!h.editing());
    }

    fn title(h: &mut Hand) -> Entity<Field> {
        h.read(|c| match &c.sheet {
            Some(Sheet::Edit(editor)) => editor.title.clone(),
            _ => panic!("no editor"),
        })
    }

    fn cursor(h: &mut Hand) {
        h.press("add");
        let title = title(h);
        h.draw();
        let state = |h: &mut Hand| h.cx.read_entity(&title, |f, _| (f.typing, f.lit));
        let view = title.clone();
        let focused =
            h.cx.update_window(h.window, |_, window, cx| {
                view.focus_handle(cx).is_focused(window)
            })
            .unwrap();
        assert!(focused, "the cursor is in the title");
        assert_eq!(state(h), (false, true), "and asks for no keyboard");
        let half = Duration::from_millis(540);
        // The first tap on it does.
        h.press("title-field");
        assert_eq!(state(h), (true, true));
        h.cx.advance_clock(half);
        assert!(!state(h).1, "the cursor blinks");
        h.shot("editor-cursor-off");
        h.cx.advance_clock(half);
        assert!(state(h).1);
        h.cx.advance_clock(half);
        h.cx.simulate_input(h.window, "а");
        assert!(state(h).1, "typing shows it again");
        h.key("backspace");
        h.key("back");
        assert!(!h.editing());
    }

    fn clicks(h: &mut Hand) {
        h.press("add");
        let count = |h: &mut Hand| h.read(|c| c.feel.count.get());
        let before = count(h);
        let time = h.center("time-dial");
        let (x, y) = (f32::from(time.x), f32::from(time.y));
        // Four points are not half way to the next mark.
        h.tap(x + 4., y);
        assert_eq!(count(h), before);
        h.tap(x + 57., y);
        assert_eq!(count(h), before + 1, "a tap runs there with one click");
        h.swipe((x, y), (x - 57., y));
        let turned = count(h) - before - 1;
        assert!((3..=6).contains(&turned), "{turned} clicks for six marks");
        let date = h.center("date-dial");
        h.tap(f32::from(date.x) + 52., date.y.into());
        assert_eq!(count(h), before + turned + 2);
        // The end cannot go before the start, so there is nothing to click.
        h.press("end");
        h.tap(f32::from(date.x) - 156., date.y.into());
        let stopped = count(h);
        h.tap(f32::from(date.x) - 156., date.y.into());
        assert_eq!(count(h), stopped);
        h.key("back");
        assert!(h.editing(), "the time was changed");
        h.press("Не сохранять");
    }
}
