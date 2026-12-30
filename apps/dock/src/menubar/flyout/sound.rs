//! Keep the output picker independent of expanded mixer/recording controls.
use super::super::glyph;
use super::{
    Command as Cmd, Flyout, Look, Slider,
    frame::{Frame, speaker},
    native::Source,
};
use crate::gfx::menu_canvas::{Font, Rect};
use muelle_shell::audio_devices::Flow;

impl Flyout {
    pub(super) fn sound(&self, f: &mut Frame, look: &Look) {
        if self.mixer {
            self.sound_details(f);
            return;
        }
        if let Some(v) = look.status.volume {
            let value = self.preview(&Slider::Master, v.percent);
            f.slider(
                Slider::Master,
                value,
                v.muted,
                speaker(value, v.muted),
                Some(Cmd::Mute),
            );
        } else {
            f.hint(f.t("没有可用的输出设备", "No active audio output"));
        }
        f.divider();
        f.compact_section(f.t("输出", crate::strings::text().sound_output));
        if let Some(a) = self.bus.data.audio.as_ref() {
            for d in &a.outputs {
                let name = d.name.to_ascii_lowercase();
                let symbol = if ["head", "pods", "buds", "耳"]
                    .iter()
                    .any(|s| name.contains(*s))
                {
                    glyph::HEADSET
                } else if ["monitor", "display", "hdmi", "显示器", "屏幕", "电视"]
                    .iter()
                    .any(|s| name.contains(*s))
                {
                    '\u{e7f4}'
                } else if name.contains("内置") || name.contains("realtek") {
                    '\u{e950}'
                } else {
                    '\u{e767}'
                };
                f.row(symbol, &d.name, "", self.route(Flow::Output, d), d.default);
            }
            if a.outputs.is_empty() {
                f.hint(f.t("未找到扬声器或耳机", "No speakers or headphones found"));
            }
        } else {
            self.placeholder(f, Source::Audio);
            f.row(
                '\u{e72c}',
                f.t("刷新", "Refresh"),
                "",
                Some(Cmd::Refresh),
                false,
            );
        }

        // Separate sibling hit regions keep the settings link and the
        // application mixer keyboard-accessible without nesting buttons.
        let y = f.y + 4.;
        f.fill(Rect::new(5., y, f.w - 10., 0.8), 0., f.palette.line);
        let more = Rect::new(f.w - 40., y + 1., 32., 28.);
        f.hit(
            Rect::new(6., y + 1., (more.x - 7.).max(1.), 28.),
            Cmd::Open("ms-settings:sound"),
            8.,
        );
        f.label(
            Rect::new(14., y + 1., (more.x - 17.).max(1.), 28.),
            f.t("声音设置…", crate::strings::text().sound_settings),
            Font::regular(13),
            f.palette.fg,
        );
        f.hit(more, Cmd::Mixer, 10.);
        f.icon(more, '\u{e712}', 14, f.palette.sub);
        f.y = y + 25.;
    }

    fn sound_details(&self, f: &mut Frame) {
        if let Some(a) = self.bus.data.audio.as_ref() {
            match &a.sessions {
                Some(rows) if rows.is_empty() => {
                    f.hint(f.t("暂无活动音频会话", "No active audio sessions"))
                }
                Some(rows) => {
                    f.compact_section(f.t("点图标静音", "Click an icon to mute"));
                    self.app_faders(f, rows);
                }
                None if self.bus.loading(Source::Audio) => self.placeholder(f, Source::Audio),
                None => f.more(
                    '\u{e9e9}',
                    f.t("打开系统音量合成器…", "Open system mixer…"),
                    Cmd::Open("ms-settings:apps-volume"),
                ),
            }
            f.divider();
            self.inputs(f, a);
            if a.spatial {
                f.more(
                    '\u{e8d6}',
                    f.t("空间音频设置…", "Spatial sound settings…"),
                    Cmd::Open("ms-settings:sound"),
                );
            }
        } else {
            self.placeholder(f, Source::Audio);
        }
        f.row(
            '\u{e72c}',
            f.t("刷新", "Refresh"),
            "",
            Some(Cmd::Refresh),
            false,
        );
        f.settings(
            f.t("声音设置…", crate::strings::text().sound_settings),
            "ms-settings:sound",
        );
    }
}
