//! Synthetic menu content only. The real compositor backdrop, desktop and
//! popup window are deliberately absent from this offscreen D2D render.
use super::*;
use anyhow::Context;

#[test]
#[ignore = "Opt-in menu preview; set MUELLE_MENU_PREVIEW to a fresh directory"]
fn sound() -> Result<()> {
    export(Page::Sound, Action::Sound, 308.)
}

#[test]
#[ignore = "Opt-in menu preview; set MUELLE_MENU_PREVIEW to a fresh directory"]
fn network() -> Result<()> {
    export(Page::Network, Action::Network, 308.)
}

#[test]
#[ignore = "Opt-in menu preview; set MUELLE_MENU_PREVIEW to a fresh directory"]
fn focus() -> Result<()> {
    export(Page::Focus, Action::QuickSettings, 308.)
}

#[test]
#[ignore = "Opt-in menu preview; set MUELLE_MENU_PREVIEW to a fresh directory"]
fn center() -> Result<()> {
    export(Page::Center, Action::QuickSettings, 312.)
}

fn export(page: Page, owner: Action, width: f32) -> Result<()> {
    const SCALE: f32 = 2.;
    let root = std::env::var_os("MUELLE_MENU_PREVIEW")
        .filter(|path| !path.is_empty())
        .context("Set MUELLE_MENU_PREVIEW to a fresh preview directory")?;
    let dir = std::path::PathBuf::from(root).join("reference");
    std::fs::create_dir_all(&dir)?;
    let _queue = lab::queue()?;
    let gfx = Gfx::new()?;
    let mut menu = fixture(page);
    menu.owner = owner;
    menu.scale = SCALE;
    let data = &mut menu.bus.data;
    // Five synthetic outputs with the fourth selected, matching the reference
    // layout without copying any hardware identifiers or network addresses.
    data.audio.as_mut().context("audio fixture")?.outputs = [
        "内置扬声器",
        "Studio Display",
        "USB 耳机",
        "Studio Audio",
        "家庭影院 HDMI",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| Device {
        id: format!("sample-{i}"),
        name: name.into(),
        default: i == 3,
    })
    .collect();
    let wifi = data.wifi.as_mut().context("Wi-Fi fixture")?;
    let connected = wifi.networks.first_mut().context("sample SSID")?;
    connected.connected = true;
    let network = data.network.as_mut().context("network fixture")?;
    network.profile = Some(connected.name.clone());
    let adapters = network.adapters.as_mut().ok().context("sample adapters")?;
    for adapter in adapters {
        adapter.name = "USB Ethernet".into();
        adapter.wired = true;
    }

    for light in [true, false] {
        let mut view = look(light);
        assert_eq!(width, render::desired_width(page));
        view.held = Some(owner);
        view.scale = SCALE;
        view.material = muelle_config::Material::LiquidGlass;
        view.status.network = Network::Wifi {
            bars: 4,
            has_internet: true,
        };
        menu.layout = view.widgets.layout;
        menu.frame = menu.layout(&view, width, 760., 0.);
        let frame = &menu.frame;
        let w = (frame.w * SCALE).round() as u32;
        let h = (frame.h * SCALE).round() as u32;
        let rgba = preview(&gfx, (w, h), SCALE, |canvas| {
            if page == Page::Center {
                for &(r, radius) in &frame.islands {
                    canvas.round(r, radius, frame.palette.base);
                }
            } else {
                canvas.round(
                    Rect::new(0., 0., frame.w, frame.h),
                    menu.panel_radius(),
                    frame.palette.base,
                );
            }
            frame.paint(canvas, &menu.ui)
        })?;
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        let tone = if light { "light" } else { "dark" };
        let path = dir.join(format!("{page:?}-{tone}.png"));
        let file = std::fs::File::create_new(&path).with_context(|| path.display().to_string())?;
        let mut encoder = png::Encoder::new(file, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&rgba)?;
        writer.finish()?;
        eprintln!("{} ({w}x{h})", path.display());
    }
    Ok(())
}
