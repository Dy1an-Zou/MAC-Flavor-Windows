//! Opt-in readback. No desktop capture or invocation of another app.
use super::*;

#[test]
fn live_tray_buttons_have_distinct_targets_and_real_artwork() -> Result<()> {
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let watch = crate::tray::Watch::new(0, 0).ok_or_else(|| anyhow::anyhow!("tray worker"))?;
    let start = std::time::Instant::now();
    let snapshot = loop {
        let current = watch.snapshot();
        if current.all().iter().any(|v| !v.on_bar) {
            break current;
        }
        anyhow::ensure!(
            start.elapsed().as_secs() < 10,
            "no accessible overflow controls"
        );
        crate::gfx::visual_test::pump();
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let total = snapshot.all().len();
    let named = snapshot
        .all()
        .iter()
        .filter(|v| !v.name.is_empty() && v.actionable)
        .count();
    let native = snapshot.native_artwork();
    let pinned = snapshot.icons().len();
    eprintln!(
        "MUELLE_TRAY live={total} overflow={} bar={pinned} named_actions={named} native_png={native}",
        total - pinned
    );
    assert_eq!(total, named);
    assert!(native > 0);
    for light in [false, true] {
        let mut config = look(light);
        config.tray = snapshot.clone();
        let mut f = fixture(Page::Tray);
        f.collapsed.clear();
        f.scale = 2.;
        f.frame = f.layout(&config, 324., 1020., 0.);
        for icon in snapshot.all() {
            assert_eq!(
                f.frame
                    .hits
                    .iter()
                    .filter(|h| h.command == Command::Tray(icon.id))
                    .count(),
                1
            );
        }
        f.draw(&gfx)?;
        let w = (f.frame.w * f.scale).round() as u32;
        let h = (f.frame.h * f.scale).round() as u32;
        let rgba = preview(&gfx, (w, h), f.scale, |canvas| {
            canvas.round(
                Rect::new(0., 0., f.frame.w, f.frame.h),
                15.,
                f.frame.palette.base,
            );
            f.frame.paint(canvas, &f.ui)
        })?;
        if let Some(dir) = std::env::var_os("MUELLE_MENU_PREVIEW") {
            let name = if light {
                "Tray-live-light.png"
            } else {
                "Tray-live-dark.png"
            };
            let file = std::fs::File::create(std::path::PathBuf::from(dir).join(name))?;
            let mut enc = png::Encoder::new(file, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()?.write_image_data(&rgba)?;
        }
        f.arrange = true;
        f.frame = f.layout(&config, 324., 1020., 0.);
        assert!(
            f.frame
                .hits
                .iter()
                .any(|h| h.command == Command::SyncOverflow)
        );
        for icon in snapshot.all() {
            let op = if icon.on_bar {
                crate::tray::Arrange::Hide(icon.id)
            } else {
                crate::tray::Arrange::Pin(icon.id)
            };
            assert!(
                f.frame
                    .hits
                    .iter()
                    .any(|h| h.command == Command::Arrange(op))
            );
            assert!(
                !f.frame
                    .hits
                    .iter()
                    .any(|h| h.command == Command::Tray(icon.id))
            );
        }
    }
    Ok(())
}
