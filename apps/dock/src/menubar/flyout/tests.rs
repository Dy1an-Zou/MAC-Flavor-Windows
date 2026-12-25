//! Offline fixtures never selected by production code. The isolated lab
//! uses only its own hidden HWND and in-memory visual tree. No desktop
//! capture, permissions, network requests, or device changes.
#[path = "lab.rs"]
mod lab;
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
                charging: false,
                kind: Kind::Mouse,
                percent: Some(30),
            }),
            Some(AccessoryReading {
                charging: false,
                kind: Kind::Headset,
                percent: None,
            }),
            Some(AccessoryReading {
                charging: false,
                kind: Kind::Keyboard,
                percent: Some(40),
            }),
        ],
        monitor: None,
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
    assert_eq!(slider.level(-20.), Some(0));
    assert_eq!(slider.level(440.), Some(100));
    let r = slider.slider.ok_or("track")?.0;
    assert_eq!(slider.level(r.x + r.w / 2.), Some(50));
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
    let wifi = f.layout(&look, 324., 228., 0.);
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
    let f = fixture(Page::Sound);
    let rows = f.layout(&look(false), 324., 760., 0.);
    let switches = rows
        .hits
        .iter()
        .filter_map(|h| match &h.command {
            Command::Change(Change::Audio(audio::Change::Default(flow, name))) => {
                Some((*flow, name.as_str()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        switches,
        [
            (Flow::Output, "Studio Headphones"),
            (Flow::Output, "Display Audio"),
            (Flow::Input, "耳机麦克风")
        ]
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
            let width = if page == Page::Search {
                400.
            } else if page == Page::Center {
                338.
            } else {
                324.
            };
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
                            && if light {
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
