//! Offline fixtures never selected by production code. The isolated lab
//! uses only its own hidden HWND and in-memory visual tree. No desktop
//! capture, permissions, network requests, or device changes.
#[path = "lab.rs"]
mod lab;
#[path = "label_tests.rs"]
mod label_tests;
#[path = "reference_preview.rs"]
mod reference_preview;
#[cfg(feature = "tray-lab")]
#[path = "tray_lab.rs"]
mod tray_lab;
#[path = "tray_tests.rs"]
mod tray_tests;
use super::super::{AccessoryReading, MenuBarWidgets, Status, Volume};
use super::*;
use crate::gfx::menu_canvas::{Rect, preview};
use muelle_shell::{
    accessories::Kind,
    audio_devices::Device,
    status::{Network, Privacy, TaskbarButtons},
};
use windows::Win32::{
    Foundation::RECT,
    System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    },
};

fn look(light: bool) -> Look {
    let mut music = crate::media::Track::test_fixture();
    music.title = "夜行列车".into();
    music.artist = "Late Night Radio".into();
    music.artwork = crate::media::artwork(&music).cloned().map(Arc::new);
    Look {
        quote: None,
        app_sessions: Vec::new(),
        volume_mixer_expanded: false,
        tray: crate::tray::Snapshot::sample(
            music
                .artwork
                .iter()
                .enumerate()
                .map(|(i, img)| (i as u64, "Studio".to_owned(), img.clone(), false, true))
                .collect(),
        ),
        accessories: [
            Some(AccessoryReading {
                last_known: false,
                charging: false,
                kind: Kind::Mouse,
                percent: Some(30),
            }),
            Some(AccessoryReading {
                last_known: false,
                charging: false,
                kind: Kind::Headset,
                percent: None,
            }),
            Some(AccessoryReading {
                last_known: false,
                charging: false,
                kind: Kind::Keyboard,
                percent: Some(40),
            }),
        ],
        monitor: None,
        weather: None,
        language: muelle_config::Language::Zh,
        screen: RECT {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 880,
        },
        scale: 1.,
        material: muelle_config::Material::Frosted,
        light,
        glass: muelle_config::Glass::Blurred,
        app_name: "Muelle".into(),
        global: None,
        global_marked: None,
        tint: None,
        contrast: None,
        dim_app: false,
        clock: "12月21日 周一 12:34".into(),
        input: Some("中".into()),
        battery: None,
        status: Status {
            bluetooth_on: true,
            network: Network::Ethernet,
            volume: Some(Volume {
                muted: false,
                level: 2,
                percent: 62,
            }),
            buttons: TaskbarButtons {
                search: true,
                task_view: true,
                widgets: true,
            },
            privacy: Privacy {
                microphone: true,
                camera: false,
            },
            battery_percentage: false,
            clock_seconds: false,
        },
        widgets: MenuBarWidgets::default(),
        usage: Default::default(),
        usage_enabled: false,
        active_providers: Default::default(),
        panel: Some(Island::Status),
        notice: None,
        usage_refreshing: false,
        track: Some(music),
        library: Default::default(),
        library_open: false,
        library_search: Default::default(),
        library_search_focused: false,
        library_selected: None,
        held: Some(Action::Network),
        picture: None,
        unread_notifications: false,
        notifications_silenced: false,
        shelf: Default::default(),
        shelf_dropping: false,
    }
}
#[test]
fn capture_notifications_cover_both_mic_pages_without_an_idle_timer()
-> std::result::Result<(), &'static str> {
    for page in [Page::Sound, Page::Privacy] {
        let mut f = fixture(page);
        assert!(f.page.sources().contains(&Source::Audio));
        assert_eq!(f.input_refresh_interval(), 0);
        f.bus
            .data
            .audio
            .as_mut()
            .ok_or("missing audio fixture")?
            .poll_input = true;
        assert_eq!(f.input_refresh_interval(), 750);
        f.page = Page::Network;
        assert_eq!(f.input_refresh_interval(), 0);
    }
    let mut mixer = fixture(Page::Sound);
    mixer.mixer = true;
    assert_eq!(mixer.input_refresh_interval(), 1600);
    Ok(())
}

fn fixture(page: Page) -> Flyout {
    let mut f = Flyout::new(0, Action::Network, page, Arc::new(Default::default()));
    f.high_contrast = false;
    if page == Page::Search {
        f.reset_query("15% of 800");
    }
    let data = &mut f.bus.data;
    data.network = Some(network::Network {
        profile: Some("Ethernet".into()),
        adapters: Ok(vec![network::Adapter {
            name: "以太网".into(),
            wired: true,
            up: true,
            addresses: vec!["192.0.2.4".into()],
            gateways: vec!["192.0.2.1".into()],
            dns: vec!["192.0.2.3".into()],
            metric: 2,
        }]),
        vpn: Ok(vec![]),
    });
    data.wifi = Some(wifi::Wifi {
        radio: native::RadioStatus::On,
        error: None,
        airplane: Some(false),
        networks: [
            ("Studio", true, 86),
            ("Guest", false, 54),
            ("Coffee House", false, 26),
        ]
        .into_iter()
        .map(|(name, known, quality)| wifi::Network {
            name: name.into(),
            target: wifi::Target {
                interface: windows::core::GUID::zeroed(),
                ssid: name.as_bytes().to_vec(),
                profile: if known { name.into() } else { String::new() },
                protected: name != "Guest",
            },
            connected: false,
            quality: Some(quality),
            connectable: true,
        })
        .collect(),
    });
    data.bluetooth = Some(bluetooth::Bluetooth {
        radio: native::RadioStatus::On,
        error: None,
        devices: [
            ("无线鼠标", Kind::Mouse, true, Some(30)),
            ("Studio Headphones", Kind::Headset, true, None),
            ("机械键盘", Kind::Keyboard, true, Some(40)),
            ("Travel Headset", Kind::Headset, false, None),
        ]
        .into_iter()
        .map(|(name, kind, on, percent)| bluetooth::Device {
            id: name.into(),
            container: name.into(),
            name: name.into(),
            kind: Some(kind),
            controller: false,
            paired: true,
            can_pair: false,
            connected: Some(on),
            percent,
            battery_status: None,
            audio_action: (kind == Kind::Headset).then_some(!on),
        })
        .collect(),
    });
    let dev = |name: &str, default| Device {
        id: name.into(),
        name: name.into(),
        default,
    };
    data.audio = Some(audio::Audio {
        outputs: vec![
            dev("扬声器 · USB Audio", true),
            dev("Studio Headphones", false),
            dev("Display Audio", false),
        ],
        inputs: vec![dev("麦克风 · USB Audio", true), dev("耳机麦克风", false)],
        input: Some(audio::Level {
            percent: 46,
            muted: false,
        }),
        sessions: None,
        spatial: false,
        poll_input: false,
    });
    data.inbox = Some(inbox::Inbox::Allowed(vec![inbox::Group {
        name: "日历".into(),
        id: "Calendar".into(),
        items: vec![inbox::Toast {
            key: inbox::Key {
                id: 1,
                app: "Calendar".into(),
                time: 0,
            },
            title: "日程提醒".into(),
            body: "下午 3 点 · 工作室".into(),
        }],
    }]));
    data.focus = Some(Some(false));
    data.power = Some(devices::Power {
        ac: Some(true),
        charging: None,
        percent: None,
        minutes: None,
        mode: Some(Some(muelle_shell::power_mode::PowerMode::Balanced)),
        saver: None,
    });
    data.privacy = Some(devices::Privacy {
        microphone: Some(vec!["Voice Recorder".to_string()]),
        camera: Some(vec![]),
    });
    data.inputs = Some(vec![
        devices::Choice {
            handle: 0,
            mode: Some(muelle_shell::keyboard::ImeMode::Native),
            name: "中文（简体） · 中".into(),
            active: true,
        },
        devices::Choice {
            handle: 1,
            mode: None,
            name: "English (United States)".into(),
            active: false,
        },
    ]);
    f.accessories = Arc::new(AccessorySnapshot {
        state: muelle_shell::accessories::State::Ready,
        received_at: None,
        paired: None,
        devices: vec![
            muelle_shell::accessories::Device {
                id: "无线鼠标".into(),
                name: "无线鼠标".into(),
                kind: Kind::Mouse,
                charging: false,
                usb: false,
                active_audio: false,
                percent: Some(30),
                conflicting: false,
                last_known: false,
            },
            muelle_shell::accessories::Device {
                id: "Studio Headphones".into(),
                name: "Studio Headphones".into(),
                kind: Kind::Headset,
                charging: false,
                usb: false,
                active_audio: true,
                percent: None,
                conflicting: false,
                last_known: false,
            },
            muelle_shell::accessories::Device {
                id: "机械键盘".into(),
                name: "机械键盘".into(),
                kind: Kind::Keyboard,
                charging: false,
                usb: true,
                active_audio: false,
                percent: Some(40),
                conflicting: false,
                last_known: false,
            },
        ],
    });
    data.displays = Some(vec![display::Display {
        id: "one".into(),
        name: "Studio Display".into(),
        screen: look(false).screen,
        hz: 120,
        internal: false,
        brightness: Some(74),
        hdr: Some(false),
        can_hdr: true,
    }]);
    f
}

#[test]
fn liquid_center_keeps_targets_and_accessibility_fallbacks() {
    let mut v = look(false);
    let mut menu = fixture(Page::Center);
    let original = menu.layout(&v, 338., 760., 0.);
    v.material = muelle_config::Material::LiquidGlass;
    for glass in muelle_config::Glass::ALL.into_iter().rev() {
        v.glass = glass;
        for strong in [true, false] {
            menu.high_contrast = strong;
            menu.frame = menu.layout(&v, 338., 760., 0.);
            assert_eq!(menu.frame.hits, original.hits);
            let active = !strong && glass != muelle_config::Glass::Solid;
            assert_eq!(menu.frame.palette.liquid, active);
            assert_eq!(menu.panel_radius(), if active { 27. } else { 15. });
            if active {
                assert!(menu.frame.palette.rim >> 24 < original.palette.rim >> 24);
            }
        }
    }
    let mut sliders = 0;
    for (i, hit) in menu.frame.hits.iter().enumerate() {
        let Some((rail, _)) = hit.slider else {
            continue;
        };
        sliders += 1;
        for level in [0u8, 1, 50, 99, 100] {
            let x = rail.x + rail.w * f32::from(level) / 100.;
            assert_eq!(hit.level(x, rail.y), Some(level));
            assert_eq!(menu.frame.at(x, rail.y), Some(i));
        }
    }
    assert_eq!(sliders, 2);
}

#[test]
fn liquid_motion_lands_without_stretch_or_overshoot() {
    for motion in [Motion::Open, Motion::Switch, Motion::Detail] {
        let keys = render::liquid_scale_keys(motion);
        assert_eq!(keys[0].0, 0.);
        assert_eq!(keys[12], (1., windows_numerics::Vector3::new(1., 1., 1.)));
        assert_eq!(keys[0].1.X == 1., motion == Motion::Detail);
        for (start, end) in keys.iter().zip(&keys[1..]) {
            assert!(start.0 < end.0 && start.1.X <= end.1.X && end.1.X <= 1.);
            assert_eq!(start.1.X, start.1.Y);
        }
    }
}

#[test]
fn liquid_center_native_preview() -> Result<()> {
    let _queue = lab::queue()?;
    let gfx = Gfx::new()?;
    let out = std::env::var_os("MUELLE_MENU_PREVIEW").map(std::path::PathBuf::from);
    for light in [false, true] {
        let mut view = look(light);
        view.material = muelle_config::Material::LiquidGlass;
        let mut menu = fixture(Page::Center);
        menu.frame = menu.layout(&view, 338., 760., 0.);
        let f = &menu.frame;
        let (track, _) = f
            .hits
            .iter()
            .find(|h| h.command == Command::Slide(Slider::Master))
            .and_then(|h| h.slider)
            .ok_or_else(|| anyhow::anyhow!("missing volume track"))?;
        for scale in [1., 1.25, 1.5, 2.] {
            let w = (f.w * scale).round() as u32;
            let h = (f.h * scale).round() as u32;
            let pixels = preview(&gfx, (w, h), scale, |c| {
                c.round(
                    Rect::new(0., 0., f.w, f.h),
                    menu.panel_radius(),
                    f.palette.base,
                );
                f.paint(c, &menu.ui)
            })?;
            // Check both the painted width and the clear margin around the thin rail.
            let sample = |t: f32, dy: f32| {
                let x = ((track.x + track.w * t) * scale).round() as u32;
                let y = ((track.y + dy) * scale).round() as u32;
                pixels[((y * w + x) * 4) as usize]
            };
            assert!(sample(0.25, 0.) > 240 && sample(0.85, 0.) < 225);
            assert!(sample(0.25, 5.) < 160 && sample(0.85, 5.) < 160);
            if let Some(dir) = &out
                && scale == 2.
            {
                std::fs::create_dir_all(dir)?;
                let tone = if light { "light" } else { "dark" };
                let file = std::fs::File::create(dir.join(format!("Center-liquid-{tone}.png")))?;
                let mut png = png::Encoder::new(file, w, h);
                png.set_color(png::ColorType::Rgba);
                png.set_depth(png::BitDepth::Eight);
                png.write_header()?.write_image_data(&pixels)?;
            }
        }
    }
    Ok(())
}

#[test]
fn hidden_control_center_modules_are_skipped_in_release_layout() {
    let mut look = look(false);
    let p = muelle_config::MenuBarLayout {
        center_hidden: vec!["sound".into(), "wifi".into(), "audio".into()],
        ..Default::default()
    };
    look.widgets.layout = (&p).into();
    let f = fixture(Page::Center);
    let frame = f.layout(&look, 338., 600., 0.);
    assert!(frame.hits.iter().all(|h| !matches!(
        h.command,
        Command::Push(Page::Sound | Page::Network) | Command::Slide(Slider::Master)
    )));
    assert!(
        frame
            .hits
            .iter()
            .any(|h| matches!(h.command, Command::Push(Page::Bluetooth)))
    );
}
#[test]
fn compact_overflow_can_be_reached_from_the_center_and_back()
-> std::result::Result<(), &'static str> {
    let mut view = look(false);
    view.widgets.layout = (&muelle_config::MenuBarLayout {
        hidden: vec!["overflow".into()],
        ..Default::default()
    })
        .into();
    view.status.network = Network::Ethernet;
    let mut f = fixture(Page::Center);
    f.bus
        .data
        .wifi
        .as_mut()
        .ok_or("missing Wi-Fi fixture")?
        .radio = native::RadioStatus::Missing;
    f.owner = Action::QuickSettings;
    f.set_collapsed(&[Action::Search, Action::Display]);
    let commands = |f: &Flyout| {
        f.layout(&view, 338., 600., 0.)
            .hits
            .into_iter()
            .map(|h| h.command)
            .collect::<Vec<_>>()
    };
    let center = commands(&f);
    assert!(center.contains(&Command::Push(Page::Network)));
    assert!(!center.iter().any(|c| matches!(
        c,
        Command::Change(Change::Radio(windows::Devices::Radios::RadioKind::WiFi, _))
    )));
    assert!(center.contains(&Command::Push(Page::Tray)));
    f.stack.push((Page::Center, 0.));
    f.page = Page::Tray;
    let tray = commands(&f);
    assert!(tray.contains(&Command::Push(Page::Search)) && tray.contains(&Command::Back));
    f.stack.push((Page::Tray, 0.));
    f.page = Page::Search;
    assert!(commands(&f).contains(&Command::Back));
    Ok(())
}

#[test]
fn menu_anchor_uses_local_dpi_and_clamps_at_both_edges() {
    for dpi in [1., 1.25, 1.5, 1.75, 2., 2.5] {
        for width in [280., 1024., 1920., 3440.] {
            for center in [0., 16., width * 0.5, width - 25., width] {
                let fit = render::fit((width, 760.), dpi, center, 33. * dpi, 338.);
                assert!(fit.left >= 0. && fit.left + fit.width <= width);
                assert!(fit.top >= 28. * dpi && fit.top + fit.height_limit <= 760.);
                if center == width * 0.5 {
                    assert!((fit.left + fit.width * 0.5 - center).abs() <= 1.);
                }
                let screen_left = -3840.;
                assert!(screen_left + fit.left + fit.width <= screen_left + width);
            }
        }
    }
}
#[test]
fn every_battery_opens_one_list_with_device_specific_actions() {
    for kind in [
        None,
        Some(Kind::Mouse),
        Some(Kind::Keyboard),
        Some(Kind::Headset),
    ] {
        assert_eq!(
            Page::from_button(Action::Accessory(kind)),
            Some(Page::Accessories)
        );
    }
    let mut f = fixture(Page::Accessories);
    let data = Arc::make_mut(&mut f.accessories);
    data.devices.retain(|device| device.kind != Kind::Headset);
    for d in &mut data.devices {
        d.name = "Logitech HID++".into();
        d.usb = true;
    }
    let frame = f.layout(&look(false), 324., 700., 0.);
    let actions: Vec<_> = frame.hits.iter().map(|h| &h.command).collect();
    for command in [
        Command::Open("ms-settings:mousetouchpad"),
        Command::Open("ms-settings:typing"),
        Command::Push(Page::Bluetooth),
    ] {
        assert_eq!(actions.iter().filter(|c| ***c == command).count(), 1);
    }
    assert!(!actions.contains(&&Command::Push(Page::Accessories)));
    assert!(frame.h < 210.);
}

#[test]
fn draw_combined_wireless_receiver_at_desktop_scale() -> Result<()> {
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut f = fixture(Page::Accessories);
    let data = Arc::make_mut(&mut f.accessories);
    data.devices.retain(|d| d.kind != Kind::Headset);
    for d in &mut data.devices {
        d.name = "Logitech HID++".into();
        d.usb = true;
        d.charging = d.kind == Kind::Mouse;
        d.percent = Some(if d.charging { 40 } else { 20 });
    }
    for light in [false, true] {
        let frame = f.layout(&look(light), 324., 700., 0.);
        let size = (648, (frame.h * 2.) as u32);
        let rgba = preview(&gfx, size, 2., |canvas| {
            canvas.round(Rect::new(0., 0., frame.w, frame.h), 15., frame.palette.base);
            frame.paint(canvas, &f.ui)
        })?;
        assert_eq!(rgba.len(), (size.0 * size.1 * 4) as usize);
        if let Some(path) = std::env::var_os("MUELLE_STACK_PREVIEW") {
            let path = std::path::PathBuf::from(path);
            std::fs::create_dir_all(&path)?;
            let name = if light {
                "Accessories-light.png"
            } else {
                "Accessories-dark.png"
            };
            let file = std::fs::File::create(path.join(name))?;
            let mut png = png::Encoder::new(file, size.0, size.1);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()?.write_image_data(&rgba)?;
        }
    }
    Ok(())
}

#[test]
fn offline_menu_actions_are_bound_to_real_controls() -> std::result::Result<(), &'static str> {
    assert_eq!(Page::from_button(Action::Network), Some(Page::Network));
    assert_eq!(Page::from_button(Action::Sound), Some(Page::Sound));
    assert_eq!(Page::from_button(Action::Bluetooth), Some(Page::Bluetooth));
    assert_eq!(Page::from_button(Action::QuickSettings), Some(Page::Center));
    let mut look = look(false);
    let mut f = fixture(Page::Sound);
    let frame = f.layout(&look, 324., 700., 0.);
    let slider = frame
        .hits
        .iter()
        .find(|h| h.command == Command::Slide(Slider::Master))
        .ok_or("horizontal master")?;
    assert!(slider.rect.w > slider.rect.h * 5.);
    assert_eq!(slider.level(-20., 0.), Some(0));
    assert_eq!(slider.level(440., 0.), Some(100));
    let r = slider.slider.ok_or("track")?.0;
    assert_eq!(slider.level(r.x + r.w / 2., 0.), Some(50));
    look.status.volume = None;
    let silent = f.layout(&look, 324., 700., 0.);
    assert!(
        !silent
            .hits
            .iter()
            .any(|h| matches!(h.command, Command::Slide(Slider::Master) | Command::Mute))
    );
    f.page = Page::Bluetooth;
    f.bus.data.bluetooth = Some(bluetooth::Bluetooth {
        radio: native::RadioStatus::Off,
        ..Default::default()
    });
    let off = f.layout(&look, 324., 700., 0.);
    assert!(
        off.hits
            .iter()
            .any(|h| matches!(h.command, Command::Change(Change::Radio(_, true))))
    );
    assert!(!off.hits.iter().any(|h| h.command == Command::Nearby));
    f.page = Page::Network;
    let compact = f.layout(&look, 308., 228., 0.);
    assert!(
        compact
            .hits
            .iter()
            .any(|h| h.command == Command::OtherNetworks)
    );
    assert!(!compact.hits.iter().any(|h| h.command == Command::Refresh));
    let (_, on, rail) = compact.visible_switch().ok_or("visible Wi-Fi switch")?;
    assert!(on);
    assert_eq!((rail.w, rail.h), (54., 24.));
    let thumb = frame::switch_thumb(rail, true);
    assert_eq!((thumb.w, thumb.h, thumb.x - rail.x), (32., 20., 20.));
    assert_eq!(frame::switch_thumb(rail, false).x, rail.x + 2.);
    f.other_networks = true;
    let wifi = f.layout(&look, 308., 228., 0.);
    assert!(wifi.hits.iter().any(|h| h.command == Command::Refresh));
    assert!(wifi.hits.iter().any(|h| matches!(
        h.command,
        Command::Change(Change::Wifi(wifi::Change::Connect(_)))
    )));
    assert!(wifi.max_scroll() > 0.);
    f.frame = wifi;
    f.step(-1);
    assert!(f.frame.scroll > 0.);
    let index = f.ui.focus.ok_or("focus")?;
    let row = f.frame.hits[index].rect;
    assert_eq!(
        f.frame.at(row.x + 5., row.y + 8. - f.frame.scroll),
        Some(index)
    );
    Ok(())
}

#[test]
fn default_endpoints_are_checked_and_only_alternatives_switch_devices() {
    use muelle_shell::audio_devices::Flow;
    let mut f = fixture(Page::Sound);
    let devices = |rows: &Frame| {
        rows.hits
            .iter()
            .filter_map(|h| match &h.command {
                Command::Change(Change::Audio(audio::Change::Default(flow, id))) => {
                    Some((*flow, id.clone()))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let outputs = f.layout(&look(false), 308., 760., 0.);
    assert_eq!(
        devices(&outputs),
        [
            (Flow::Output, "Studio Headphones".to_string()),
            (Flow::Output, "Display Audio".to_string()),
        ]
    );
    let mixer = outputs
        .hits
        .iter()
        .find(|h| h.command == Command::Mixer)
        .unwrap();
    let point = (mixer.rect.x + 5., mixer.rect.y + 5.);
    assert_eq!(
        outputs.hits[outputs.at(point.0, point.1).unwrap()].command,
        Command::Mixer
    );
    assert_eq!(
        outputs.hits[outputs.at(15., point.1).unwrap()].command,
        Command::Open("ms-settings:sound")
    );
    assert_eq!(outputs.h, 227.);
    f.mixer = true;
    let inputs = f.layout(&look(false), 308., 760., 0.);
    assert_eq!(devices(&inputs), [(Flow::Input, "耳机麦克风".to_string())]);
    assert!(inputs.hits.iter().any(|h| h.command == Command::Back));
    assert!(
        inputs
            .hits
            .iter()
            .any(|h| matches!(&h.command, Command::Slide(Slider::Input(_))))
    );
}

#[test]
fn power_menu_respects_the_active_scheme_and_saver_policy() -> std::result::Result<(), &'static str>
{
    use muelle_shell::power_mode::{PowerMode, SaverState};
    let mut f = fixture(Page::Power);
    let options = |f: &Flyout| {
        f.layout(&look(true), 324., 700., 0.)
            .hits
            .into_iter()
            .filter_map(|h| match h.command {
                Command::Change(Change::Power(op)) => Some(op),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        options(&f),
        [
            devices::Energy::Mode(PowerMode::Efficiency),
            devices::Energy::Mode(PowerMode::Performance)
        ]
    );
    let p = f.bus.data.power.as_mut().ok_or("missing power fixture")?;
    p.mode = None;
    p.saver = Some(SaverState {
        enabled: false,
        can_toggle: false,
    });
    assert_eq!(options(&f).len(), 0);
    let p = f.bus.data.power.as_mut().ok_or("missing power fixture")?;
    p.mode = Some(None);
    p.saver = Some(SaverState {
        enabled: true,
        can_toggle: true,
    });
    assert_eq!(options(&f).len(), 4);
    assert!(options(&f).contains(&devices::Energy::Saver(false)));
    Ok(())
}

#[test]
fn restricted_inbox_does_not_offer_actions_for_hidden_content() {
    let mut f = fixture(Page::Notifications);
    let manage = |f: &Flyout| {
        f.layout(&look(false), 324., 720., 0.)
            .hits
            .into_iter()
            .any(|h| {
                matches!(
                    h.command,
                    Command::Change(Change::Inbox(inbox::Action::Remove(_)))
                        | Command::NoticeApp(_)
                )
            })
    };
    assert!(manage(&f));
    for mode in [
        inbox::Inbox::Ask,
        inbox::Inbox::Unsupported,
        inbox::Inbox::Denied,
    ] {
        f.bus.data.inbox = Some(mode);
        assert!(!manage(&f));
        assert_eq!(f.notice_app("Calendar"), None);
    }
}

fn mixer_sample(n: usize) -> Vec<audio::Session> {
    ["音乐", "浏览器", "会议", "游戏", "系统声音", "播放器"]
        .iter()
        .take(n)
        .enumerate()
        .map(|(i, name)| audio::Session {
            ids: vec![format!("test-{i}")],
            name: (*name).to_owned(),
            active: i < 3,
            icon: None,
            level: audio::Level {
                percent: [73, 46, 30, 0, 20, 100][i],
                muted: i == 2,
            },
        })
        .collect()
}

#[test]
fn mixer_faders_wrap_and_bind_icons_to_their_own_session() -> Result<()> {
    check_mixer_layout(render::desired_width(Page::Sound));
    check_mixer_layout(324.);
    Ok(())
}

fn check_mixer_layout(width: f32) {
    let view = look(false);
    let mut f = fixture(Page::Sound);
    f.bus.data.audio.as_mut().unwrap().sessions = Some(mixer_sample(6));
    assert!(
        !f.layout(&view, width, 700., 0.)
            .hits
            .iter()
            .any(|hit| matches!(hit.command, Command::Slide(Slider::Session(_))))
    );
    f.mixer = true;
    let frame = f.layout(&view, width, 320., 0.);
    let mut top = 0.;
    for i in 0..6 {
        let ids = vec![format!("test-{i}")];
        let slide = frame
            .hits
            .iter()
            .find(|h| h.command == Command::Slide(Slider::Session(ids.clone())))
            .unwrap();
        let (r, _) = slide.slider.unwrap();
        if i == 0 {
            top = r.y;
        }
        if i < 5 {
            assert_eq!(r.y, top);
        } else {
            assert!(r.y > top);
        }
        assert_eq!(slide.level(-100., r.y - 30.), Some(100));
        assert_eq!(slide.level(400., r.y + r.h), Some(0));
        assert_eq!(slide.level(r.x, r.y + r.h * 0.5), Some(50));
        let cmd = Command::Change(Change::Audio(audio::Change::SessionMute(ids, i != 2)));
        let button = frame.hits.iter().find(|h| h.command == cmd).unwrap();
        assert!(button.rect.y + button.rect.h < slide.rect.y);
        if i < 5 {
            assert_eq!(
                frame.hits[frame.at(r.x, r.y + 4.).unwrap()].command,
                slide.command
            );
            assert_eq!(
                frame.hits[frame.at(r.x, button.rect.y + 8.).unwrap()].command,
                cmd
            );
        }
    }
}

/// Read only the audio lane. No system volume change, activation or input.
#[test]
fn mixer_passive_audio_worker() -> Result<()> {
    if std::env::var_os("MUELLE_MIXER_READBACK").is_none() {
        return Ok(());
    }
    let _queue = lab::queue()?;
    let gfx = Gfx::new()?;
    let bar = lab::hidden(&gfx, look(false))?;
    let mut bus = Bus::new(bar.hwnd.0 as isize);
    bus.read(Source::Audio, true);
    let start = std::time::Instant::now();
    while bus.loading(Source::Audio) {
        crate::gfx::visual_test::pump();
        for (_, change, error) in bus.drain() {
            assert!(change.is_none() && error.is_none());
        }
        anyhow::ensure!(start.elapsed().as_secs() < 30, "audio worker timeout");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let a = bus.data.audio.as_ref().unwrap();
    let rows = a.sessions.as_deref().unwrap();
    let mut unique = std::collections::HashSet::new();
    for row in rows {
        assert!(row.level.percent <= 100 && !row.ids.is_empty());
        assert!(row.ids.iter().all(|id| unique.insert(id)));
    }
    eprintln!(
        "AUDIO_READBACK apps={} sessions={} icons={} playing={}",
        rows.len(),
        unique.len(),
        rows.iter().filter(|s| s.icon.is_some()).count(),
        rows.iter().filter(|s| s.active).count()
    );
    Ok(())
}

#[test]
fn render_native_status_menus_in_both_themes() -> Result<()> {
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let out = std::env::var_os("MUELLE_MENU_PREVIEW").map(std::path::PathBuf::from);
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir)?;
    }
    for light in [true, false] {
        let look = look(light);
        for page in [
            Page::Network,
            Page::Bluetooth,
            Page::Sound,
            Page::Focus,
            Page::Center,
            Page::Display,
            Page::Details,
            Page::Privacy,
            Page::Input,
            Page::Accessories,
            Page::Power,
            Page::Calendar,
            Page::Notifications,
            Page::Tray,
            Page::Search,
        ] {
            let mut f = fixture(page);
            if page == Page::Sound {
                f.mixer = true;
                f.bus.data.audio.as_mut().unwrap().sessions = Some(mixer_sample(5));
            }
            let width = render::desired_width(page);
            f.frame = f.layout(&look, width, 760., 0.);
            for scale in [1., 1.25, 1.5, 2.] {
                let w = (f.frame.w * scale).round() as u32;
                let h = (f.frame.h * scale).round() as u32;
                f.scale = scale;
                f.draw(&gfx)?;
                let rgba = preview(&gfx, (w, h), scale, |canvas| {
                    canvas.round(
                        Rect::new(0., 0., f.frame.w, f.frame.h),
                        15.,
                        f.frame.palette.base,
                    );
                    f.frame.paint(canvas, &f.ui)
                })?;
                assert_eq!(rgba.len(), (w * h * 4) as usize);
                let foreground = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|pixel| {
                        pixel[3] > 230
                            && if light && page != Page::Center {
                                pixel[0] < 130
                            } else {
                                pixel[0] > 160
                            }
                    })
                    .count();
                assert!(foreground > 200, "{page:?} missing content");
                if let Some(dir) = &out
                    && scale == 2.
                {
                    let file = std::fs::File::create(dir.join(format!(
                        "{page:?}-{}.png",
                        if light { "light" } else { "dark" }
                    )))?;
                    let mut png = png::Encoder::new(file, w, h);
                    png.set_color(png::ColorType::Rgba);
                    png.set_depth(png::BitDepth::Eight);
                    png.write_header()?.write_image_data(&rgba)?;
                }
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "Hidden mirror with synthetic contents. No AppBar, keyboard or screen capture."]
fn global_menu_geometry_and_pixels() -> Result<()> {
    use crate::app::global_menu::{Model, OVERFLOW};
    use crate::gfx::visual_test;
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    let _queue = lab::queue()?;
    let gfx = Gfx::new()?;
    for light in [false, true] {
        let mut plan = look(light);
        plan.app_name = "文件资源管理器".into();
        plan.global = Some(Model::test_fixture(&plan.app_name));
        plan.widgets.circle = true;
        plan.widgets.circle_menu = true;
        plan.widgets.icon = muelle_config::MenuBarIcon::Windows;
        plan.material = muelle_config::Material::Frosted;
        plan.glass = muelle_config::Glass::Solid;
        plan.panel = None;
        plan.widgets.layout.animations = false;
        let mut bar = MenuBar::create_mirror(&gfx, plan.screen, true, plan.widgets)?;
        assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
        for (logical, dpi) in [(760, 1.25), (1280, 1.5), (1920, 2.), (1440, 1.)] {
            let width = (logical as f32 * dpi) as i32;
            plan.scale = dpi;
            plan.screen = RECT {
                left: -width,
                top: -210,
                right: 0,
                bottom: 1000,
            };
            plan.global_marked = Some(1);
            bar.build(&gfx, &plan)?;
            bar.look = Some(plan.clone());
            let mut prev = 0.;
            assert!(bar.heading_hits.len() >= 2, "missing headings on {logical}");
            for &(index, start, end) in &bar.heading_hits {
                assert!(start >= prev && end > start);
                prev = end;
                let center = (start + end) * 0.5;
                let req = bar
                    .global_at(center, 0.)
                    .ok_or_else(|| anyhow::anyhow!("heading is not clickable"))?;
                assert_eq!(req.hits[req.selected].index, index);
                assert_eq!(
                    req.hits[req.selected].rect.left,
                    -width + start.round() as i32
                );
                assert!(
                    !bar.zones
                        .iter()
                        .any(|(l, r, _)| center >= *l && center < *r)
                );
                assert!(bar.global_at(center, -1.).is_none());
            }
            if logical == 760 {
                assert!(bar.heading_hits.iter().any(|h| h.0 == OVERFLOW));
            }
            if logical >= 1440 {
                assert_eq!(bar.heading_hits.len(), 6);
            }
            if logical == 1920 {
                bar.surface.SetOpacity(1.)?;
                let (w, h, rgba) = visual_test::pixels(&gfx, &bar.surface)?;
                assert_eq!(w, width as u32);
                let shown = (prev.ceil() as u32 + 32).min(w);
                let clipped: Vec<u8> = rgba
                    .chunks_exact((w * 4) as usize)
                    .flat_map(|row| row[..(shown * 4) as usize].iter().copied())
                    .collect();
                assert!(clipped.chunks_exact(4).filter(|p| p[3] > 200).count() > 3000);
                if let Some(dir) = std::env::var_os("MAC_FLAVOR_FIXTURES") {
                    let output = std::path::Path::new(&dir).join(if light {
                        "menu-light.png"
                    } else {
                        "menu-dark.png"
                    });
                    let mut png = png::Encoder::new(std::fs::File::create(output)?, shown, h);
                    png.set_color(png::ColorType::Rgba);
                    png.set_depth(png::BitDepth::Eight);
                    png.write_header()?.write_image_data(&clipped)?;
                }
            }
            assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
        }
        plan.global = None;
        bar.build(&gfx, &plan)?;
        assert!(bar.heading_hits.is_empty());
    }
    Ok(())
}

#[test]
fn focus_menu_binds_only_actions_supported_by_current_state() {
    use super::focus::DurationChoice;
    let mut f = fixture(Page::Focus);
    let actions = |f: &Flyout| {
        f.layout(&look(true), 308., 500., 0.)
            .hits
            .into_iter()
            .filter_map(|h| match h.command {
                Command::Change(Change::Focus(op)) => Some(op),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    f.bus.data.focus = Some(None);
    assert!(actions(&f).is_empty());
    f.bus.data.focus = Some(Some(true));
    assert_eq!(actions(&f), vec![DurationChoice::Stop]);
    f.bus.data.focus = Some(Some(false));
    let off = actions(&f);
    assert!(off.contains(&DurationChoice::Hour) && off.contains(&DurationChoice::Start));
    assert!(!off.contains(&DurationChoice::Stop));
}

#[test]
fn five_outputs_remain_a_single_panel_at_menu_scale() {
    let mut f = fixture(Page::Sound);
    let devices = &mut f.bus.data.audio.as_mut().unwrap().outputs;
    for n in [4, 5] {
        devices.push(Device {
            id: n.to_string(),
            name: "Studio monitor".into(),
            default: false,
        });
    }
    let w = render::desired_width(Page::Sound);
    let frame = f.layout(&look(true), w, 360., 0.);
    assert_eq!((w, frame.h, frame.max_scroll()), (308., 291., 0.));
    let track = frame.hits.iter().find_map(|h| h.slider).unwrap().0;
    assert_eq!((track.x, track.w, track.h), (34., 230., 6.));
    let small = f.layout(&look(false), w, 156., 0.);
    assert!(small.max_scroll() > 0.);
}
