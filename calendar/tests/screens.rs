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
    use calendar::dates::*;
    use calendar::recur::Freq;
    use calendar::sheet::Sheet;
    use calendar::store::{Draft, Repeat, Store};
    use calendar::words::Words;
    use calendar::{Assets, first_calendars, set_up};
    use gpui::{
        AnyWindowHandle, AppContext, Entity, Pixels, Point, TouchEvent, TouchId, TouchPhase,
        VisualTestAppContext, point, px, size,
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
        let words = Words {
            russian: env::var_os("ENGLISH").is_none(),
            week_start: 0,
            twelve: env::var_os("ENGLISH").is_some(),
        };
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
                let new = cx.new(|cx| Calendar::new(store, words, Some(now), window, cx));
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

    const CHECKS: [Check; 13] = [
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
        ("what moves comes to rest", motion_ends),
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
        h.press("today");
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
        h.press("calendars");
        h.shot("calendars");
        h.press("calendar-1");
        assert_eq!(h.titles(today()).len(), before - 4);
        h.press("calendar-1");
        assert_eq!(h.titles(today()).len(), before);
        h.key("back");
        assert!(h.read(|c| c.sheet.is_none() && c.wide));
        h.key("back");
    }
}
