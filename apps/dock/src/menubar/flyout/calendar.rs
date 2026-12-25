//! An actual Gregorian month, with the user's clock left intact above.
//! Calendar arithmetic is local; optional lunar and time-zone conversions
//! belong to the open page's worker, never the bar's idle clock refresh.
use super::{Command as Cmd, Flyout, Frame, Look, Motion, Source, native::wide};
use crate::gfx::menu_canvas::{Font, Rect};
use chrono::{Datelike, Local, Months, NaiveDate, TimeZone, Timelike, Utc};
use windows::{
    Foundation::DateTime,
    Globalization::{Calendar, CalendarIdentifiers},
    Win32::{
        Foundation::SYSTEMTIME,
        System::Time::{
            DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation,
            SystemTimeToTzSpecificLocalTimeEx,
        },
    },
    core::HSTRING,
};

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Facts {
    pub day: NaiveDate,
    pub lunar: Option<String>,
    pub times: Vec<(usize, String)>,
}
const CITIES: [(&str, &str, &str); 4] = [
    ("China Standard Time", "北京", "Beijing"),
    ("Tokyo Standard Time", "东京", "Tokyo"),
    ("GMT Standard Time", "伦敦", "London"),
    ("Eastern Standard Time", "纽约", "New York"),
];
fn lunar(day: NaiveDate) -> Option<String> {
    let local = Local
        .from_local_datetime(&day.and_hms_opt(12, 0, 0)?)
        .earliest()?;
    let calendar = Calendar::CreateCalendarDefaultCalendarAndClock(
        &windows_collections::IIterable::<HSTRING>::from(vec![HSTRING::from("zh-CN")]),
    )
    .ok()?;
    calendar
        .ChangeCalendarSystem(&CalendarIdentifiers::ChineseLunar().ok()?)
        .ok()?;
    calendar
        .SetDateTime(DateTime {
            UniversalTime: local
                .timestamp()
                .checked_add(11_644_473_600)?
                .checked_mul(10_000_000)?,
        })
        .ok()?;
    let month = calendar.MonthAsFullString().ok()?.to_string();
    let day = calendar.Day().ok()?;
    let label = *[
        "", "初一", "初二", "初三", "初四", "初五", "初六", "初七", "初八", "初九", "初十", "十一",
        "十二", "十三", "十四", "十五", "十六", "十七", "十八", "十九", "二十", "廿一", "廿二",
        "廿三", "廿四", "廿五", "廿六", "廿七", "廿八", "廿九", "三十",
    ]
    .get(day as usize)?;
    let holiday = match (month.as_str(), day) {
        ("正月" | "一月", 1) => "  春节",
        ("正月" | "一月", 15) => "  元宵节",
        ("五月", 5) => "  端午节",
        ("八月", 15) => "  中秋节",
        ("九月", 9) => "  重阳节",
        _ => "",
    };
    Some(format!("农历{month}{label}{holiday}"))
}
fn world() -> Vec<(usize, String)> {
    let now = Utc::now();
    let utc = SYSTEMTIME {
        wYear: now.year() as u16,
        wMonth: now.month() as u16,
        wDay: now.day() as u16,
        wHour: now.hour() as u16,
        wMinute: now.minute() as u16,
        ..Default::default()
    };
    let mut values = Vec::new();
    for i in 0..512 {
        let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
        // SAFETY: each zone and result are stack values, with the system
        // applying historical or current daylight-saving rules itself.
        if unsafe { EnumDynamicTimeZoneInformation(i, &mut zone) } != 0 {
            break;
        }
        let id = wide(&zone.TimeZoneKeyName);
        if let Some(index) = CITIES.iter().position(|v| v.0 == id) {
            let mut t = SYSTEMTIME::default();
            if unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(&zone), &utc, &mut t) }.is_ok() {
                values.push((
                    index,
                    format!(
                        "{:02}/{:02}   {:02}:{:02}",
                        t.wMonth, t.wDay, t.wHour, t.wMinute
                    ),
                ));
            }
            if values.len() == CITIES.len() {
                break;
            }
        }
    }
    values.sort();
    values
}
#[derive(Default, Clone, Copy)]
pub(super) struct Options {
    pub selected: Option<NaiveDate>,
    pub world: bool,
    pub lunar: bool,
}
impl Options {
    pub fn read(self) -> Facts {
        let day = self.selected.unwrap_or_else(|| Local::now().date_naive());
        Facts {
            day,
            lunar: if self.lunar { lunar(day) } else { None },
            times: if self.world { world() } else { vec![] },
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Navigate {
    Today,
    Date(NaiveDate),
    Month(i8),
    World,
    Lunar,
}
fn shifted(day: NaiveDate, amount: i8) -> NaiveDate {
    let next = if amount > 0 {
        day.checked_add_months(Months::new(amount as u32))
    } else {
        day.checked_sub_months(Months::new(amount.unsigned_abs() as u32))
    };
    next.filter(|v| (1601..=9998).contains(&v.year()))
        .unwrap_or(day)
}
fn cells(day: NaiveDate, sunday: bool) -> Vec<NaiveDate> {
    let first = day.with_day(1).unwrap_or(day);
    let offset = if sunday {
        first.weekday().num_days_from_sunday()
    } else {
        first.weekday().num_days_from_monday()
    };
    let start = first - chrono::Duration::days(i64::from(offset));
    let days = (first.checked_add_months(Months::new(1)).unwrap_or(first) - first).num_days();
    let count = ((days + i64::from(offset) + 6) / 7).clamp(5, 6) * 7;
    (0..count)
        .map(|i| start + chrono::Duration::days(i))
        .collect()
}

impl Flyout {
    pub(super) fn navigate_calendar(&mut self, req: Navigate) {
        let options = &mut self.bus.dates;
        match req {
            Navigate::Today => options.selected = None,
            Navigate::Date(day) => options.selected = Some(day),
            Navigate::Month(step) => {
                let day = options
                    .selected
                    .unwrap_or_else(|| Local::now().date_naive());
                options.selected = Some(shifted(day, step));
            }
            Navigate::World => options.world = !options.world,
            Navigate::Lunar => options.lunar = !options.lunar,
        }
        if options.world || options.lunar {
            self.bus.read(Source::Calendar, true);
        }
        self.motion = Motion::Detail;
    }

    pub(super) fn calendar(&self, f: &mut Frame, look: &Look) {
        let options = self.bus.dates;
        let p = f.palette;
        let today = Local::now().date_naive();
        let day = options.selected.unwrap_or(today);
        let back = !self.stack.is_empty();
        if back {
            f.button(Rect::new(7., f.y, 28., 30.), '\u{e76b}', Cmd::Back, 15);
        }
        let label = if f.zh {
            format!("{} 年 {} 月", day.year(), day.month())
        } else {
            day.format("%B %Y").to_string()
        };
        let x = if back { 37. } else { 16. };
        f.label(
            Rect::new(x, f.y, f.w - x - 112., 30.),
            label,
            Font::strong(15),
            p.fg,
        );
        let nav = Cmd::Date;
        let r = Rect::new(f.w - 77., f.y, 39., 30.);
        f.hit(r, nav(Navigate::Today), 8.);
        f.label(r, f.t("今天", "Today"), Font::regular(12).center(), p.blue);
        f.button(
            Rect::new(f.w - 108., f.y, 30., 30.),
            '\u{e76b}',
            nav(Navigate::Month(-1)),
            13,
        );
        f.button(
            Rect::new(f.w - 38., f.y, 30., 30.),
            '\u{e76c}',
            nav(Navigate::Month(1)),
            13,
        );
        f.y += 30.;
        let time = Local::now();
        let now = if look.status.clock_seconds {
            time.format("%H:%M:%S")
        } else {
            time.format("%H:%M")
        };
        let days = if f.zh {
            ["一", "二", "三", "四", "五", "六", "日"]
        } else {
            ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
        };
        let idx = day.weekday().num_days_from_monday() as usize;
        let desc = if f.zh {
            format!("{}月{}日  星期{}", day.month(), day.day(), days[idx])
        } else {
            day.format("%a, %b %-d").to_string()
        };
        let holiday = if f.zh {
            match (day.month(), day.day()) {
                (1, 1) => "  元旦",
                (5, 1) => "  劳动节",
                (10, 1) => "  国庆节",
                _ => "",
            }
        } else {
            ""
        };
        f.label(
            Rect::new(17., f.y, f.w - 110., 24.),
            format!("{desc}{holiday}"),
            Font::regular(12),
            p.sub,
        );
        f.label(
            Rect::new(f.w - 98., f.y, 80., 24.),
            now.to_string(),
            Font::strong(13).end(),
            p.fg,
        );
        f.y += 28.;
        let dx = (f.w - 24.) / 7.;
        for i in 0..7 {
            let index = (i + if f.zh { 0 } else { 6 }) % 7;
            f.label(
                Rect::new(12. + dx * i as f32, f.y, dx, 23.),
                days[index],
                Font::regular(11).center(),
                if index > 4 { p.quiet } else { p.sub },
            );
        }
        f.y += 23.;
        let dates = cells(day, !f.zh);
        for (i, date) in dates.iter().enumerate() {
            let x = 12. + dx * (i % 7) as f32;
            let y = f.y + 30. * (i / 7) as f32;
            let area = Rect::new(x, y, dx, 30.);
            let disc = Rect::new(x + (dx - 27.) / 2., y + 1.5, 27., 27.);
            f.hit(area.inset(1.), nav(Navigate::Date(*date)), 9.);
            if *date == today {
                f.fill(disc, 13.5, if p.strong { p.on } else { 0xffe0383c });
            } else if *date == day {
                f.rim(disc, 13.5, p.blue);
            }
            let color = if *date == today {
                0xffffffff
            } else if date.month() != day.month() {
                p.quiet
            } else if date.weekday().num_days_from_monday() > 4 {
                p.sub
            } else {
                p.fg
            };
            f.label(
                area,
                date.day().to_string(),
                if *date == today || *date == day {
                    Font::strong(13)
                } else {
                    Font::regular(13)
                }
                .center(),
                color,
            );
        }
        f.y += 30. * (dates.len() / 7) as f32 + 4.;
        if f.zh {
            let text = self
                .bus
                .data
                .calendar
                .as_ref()
                .filter(|v| v.day == day)
                .and_then(|v| v.lunar.as_deref());
            let label = if !options.lunar {
                "显示农历"
            } else {
                text.unwrap_or(if self.bus.loading(Source::Calendar) {
                    "正在读取农历…"
                } else {
                    "系统不支持此日期的农历"
                })
            };
            f.row(
                '\u{e787}',
                label,
                "",
                Some(nav(Navigate::Lunar)),
                options.lunar,
            );
        }
        f.row(
            '\u{e774}',
            f.t("世界时钟", "World clocks"),
            "",
            Some(nav(Navigate::World)),
            options.world,
        );
        if options.world {
            if let Some(info) = &self.bus.data.calendar
                && !info.times.is_empty()
            {
                for (i, t) in &info.times {
                    let (_, zh, en) = CITIES[*i];
                    f.row(' ', f.t(zh, en), t, None, false);
                }
            } else {
                self.placeholder(f, Source::Calendar);
            }
        }
        f.divider();
        self.notification_section(f, false);
        f.settings(
            f.t("日期与时间设置…", "Date and time settings…"),
            "ms-settings:dateandtime",
        );
        f.row(
            ' ',
            f.t("通知与勿扰模式…", "Notifications and Do not disturb…"),
            "",
            Some(Cmd::Open("ms-settings:notifications")),
            false,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_months_have_complete_weeks_and_leap_days_survive_clamping() -> Result<(), &'static str> {
        let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).ok_or("invalid calendar date");
        assert_eq!(shifted(d(2024, 1, 31)?, 1), d(2024, 2, 29)?);
        assert_eq!(shifted(d(2025, 1, 31)?, 1), d(2025, 2, 28)?);
        assert_eq!(shifted(d(2025, 1, 1)?, -1), d(2024, 12, 1)?);
        for year in 2000..=2030 {
            for m in 1..=12 {
                for sunday in [true, false] {
                    let day = d(year, m, 1)?;
                    let dates = cells(day, sunday);
                    assert!(dates.len() == 35 || dates.len() == 42);
                    assert_eq!(
                        dates.iter().filter(|v| v.month() == m).count(),
                        (shifted(day, 1) - day).num_days() as usize
                    );
                    assert_eq!(
                        dates[0].weekday().num_days_from_sunday(),
                        u32::from(!sunday)
                    );
                }
            }
        }
        Ok(())
    }
}
