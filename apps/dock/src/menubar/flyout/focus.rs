//! The menu reflects Windows Focus sessions, not the user's notification policy.
use super::{
    Command as Cmd, Flyout, Frame,
    native::{Change, Fault, Source},
};
use crate::gfx::menu_canvas::{Font, Rect};
use chrono::{DateTime, Local, Timelike};
use windows::{Foundation::DateTime as WinTime, UI::Shell::FocusSessionManager};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DurationChoice {
    Start,
    Stop,
    Hour,
    Evening,
    Morning,
}

impl DurationChoice {
    fn end(self, now: DateTime<Local>) -> Option<WinTime> {
        let end = match self {
            Self::Hour => now.checked_add_signed(chrono::Duration::hours(1))?,
            Self::Evening | Self::Morning => {
                let hour = if self == Self::Evening { 18 } else { 8 };
                let day = if self == Self::Morning {
                    now.date_naive().succ_opt()?
                } else {
                    now.date_naive()
                };
                let target = day
                    .and_hms_opt(hour, 0, 0)?
                    .and_local_timezone(Local)
                    .earliest()?;
                if target <= now {
                    return None;
                }
                target
            }
            Self::Start | Self::Stop => return None,
        };
        Some(WinTime {
            UniversalTime: (end.timestamp_millis() + 11_644_473_600_000) * 10_000,
        })
    }

    // Called only from the existing MTA worker after a deliberate user action.
    pub(super) fn apply(self) -> Result<(), Fault> {
        let manager = FocusSessionManager::GetDefault()?;
        if manager.IsFocusActive()? != (self == Self::Stop) {
            return Err(Fault::Changed);
        }
        match self {
            Self::Start => {
                manager.TryStartFocusSession()?;
            }
            Self::Stop => manager.DeactivateFocus()?,
            _ => {
                manager.TryStartFocusSession2(self.end(Local::now()).ok_or(Fault::Changed)?)?;
            }
        }
        Ok(())
    }
}

impl Flyout {
    pub(super) fn focus_page(&self, f: &mut Frame) {
        let p = f.palette;
        let y = f.y;
        let state = self.bus.data.focus.flatten();
        let available = state.is_some() && !self.bus.busy(Source::Focus);
        let active = state == Some(true);
        if !self.stack.is_empty() {
            f.button(Rect::new(5., y, 26., 31.), '\u{e76b}', Cmd::Back, 14);
        }
        let x = if self.stack.is_empty() { 14. } else { 36. };
        f.label(
            Rect::new(x, y, f.w - x - 12., 17.),
            f.t("专注模式", "Focus"),
            Font::strong(13),
            p.fg,
        );
        let detail = match state {
            Some(true) => f.t("打开", "On"),
            Some(false) => f.t("关闭", "Off"),
            None if self.bus.loading(Source::Focus) => f.t("正在读取…", "Loading…"),
            None => f.t("在系统设置中管理", "Manage in Settings"),
        };
        f.label(
            Rect::new(x, y + 17., f.w - x - 12., 15.),
            detail,
            Font::regular(11),
            p.sub,
        );
        f.y += 31.;
        f.divider();
        let r = Rect::new(6., f.y, f.w - 12., 40.);
        if available {
            let op = if active {
                DurationChoice::Stop
            } else {
                DurationChoice::Start
            };
            f.hit(r, Cmd::Change(Change::Focus(op)), 9.);
        } else if state.is_none() {
            f.hit(r, Cmd::Open("ms-settings:quiethours"), 9.);
        }
        let disc = Rect::new(14., f.y + 7., 26., 26.);
        let accent = if p.strong { p.on } else { 0xff635bff };
        f.fill(disc, 13., if active { accent } else { p.hover });
        f.icon(
            disc,
            '\u{e708}',
            15,
            if active {
                if p.strong { p.base } else { 0xffffffff }
            } else {
                p.sub
            },
        );
        f.label(
            Rect::new(48., f.y, f.w - 62., 40.),
            f.t("专注会话", "Focus session"),
            Font::regular(13),
            p.fg,
        );
        f.y += 40.;
        if let Some(on) = state {
            let evening = Local::now().hour() < 18;
            let later = if evening {
                (
                    f.t("直至今晚", "Until this evening"),
                    DurationChoice::Evening,
                )
            } else {
                (
                    f.t("直至明早", "Until tomorrow morning"),
                    DurationChoice::Morning,
                )
            };
            let start = f.y;
            let choices = [(f.t("1 小时", "For 1 hour"), DurationChoice::Hour), later];
            let count = if on { 1 } else { 2 };
            let height = 10. + 22. * count as f32;
            f.fill(Rect::new(0., start, f.w, height), 0., p.hover);
            f.fill(Rect::new(0., start, f.w, 0.7), 0., p.line);
            f.y += 5.;
            if on {
                // Don't replace someone else's active Windows session with a new timer.
                f.label(
                    Rect::new(48., f.y, f.w - 62., 22.),
                    f.t("点按上方结束专注", "Click above to end focus"),
                    Font::regular(12),
                    p.sub,
                );
                f.y += 22.;
            } else {
                for (text, op) in choices {
                    if available {
                        f.hit(
                            Rect::new(7., f.y, f.w - 14., 22.),
                            Cmd::Change(Change::Focus(op)),
                            6.,
                        );
                    }
                    f.label(
                        Rect::new(48., f.y, f.w - 62., 22.),
                        text,
                        Font::regular(13),
                        if available { p.fg } else { p.sub },
                    );
                    f.y += 22.;
                }
            }
            f.y += 5.;
            f.fill(Rect::new(0., f.y, f.w, 0.7), 0., p.line);
        }
        f.y += 3.;
        f.row(
            ' ',
            f.t("专注模式设置…", "Focus settings…"),
            "",
            Some(Cmd::Open("ms-settings:quiethours")),
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    #[test]
    fn focus_deadlines_use_local_wall_time_and_windows_ticks() {
        let start = Local
            .with_ymd_and_hms(2026, 4, 8, 17, 0, 0)
            .earliest()
            .unwrap();
        let hour = DurationChoice::Hour.end(start).unwrap().UniversalTime;
        assert_eq!(
            hour,
            DurationChoice::Evening.end(start).unwrap().UniversalTime
        );
        assert_eq!(
            hour / 10_000 - 11_644_473_600_000 - start.timestamp_millis(),
            3_600_000
        );
        let late = start + chrono::Duration::hours(2);
        assert!(DurationChoice::Evening.end(late).is_none());
        assert!(DurationChoice::Morning.end(late).unwrap().UniversalTime > hour);
    }
}
