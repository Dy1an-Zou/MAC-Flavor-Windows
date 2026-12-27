//! Real off-screen Composition surfaces. Only controlled fixtures cross into
//! the image writer. Never query the user's Downloads or Recycle Bin.
use super::*;
use crate::gfx::visual_test;
use windows::{
    UI::Composition::Visual,
    Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    },
};

fn write(gfx: &Gfx, root: &ContainerVisual, stem: &str) -> Result<Vec<u8>> {
    let (w, h, rgba) = visual_test::pixels(gfx, root)?;
    if let Some(dir) = std::env::var_os("MUELLE_STACK_PREVIEW") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        let file = std::fs::File::create(dir.join(format!("{stem}.png")))?;
        let mut png = png::Encoder::new(file, w, h);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()?.write_image_data(&rgba)?;
    }
    Ok(rgba)
}

fn fixture() -> Result<Arc<Snapshot>> {
    let dir = std::env::temp_dir().join(format!("muelle-dock-lab-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let mut sample = Snapshot::default();
    for name in [
        "海岸线 02.png",
        "配色方案.pdf",
        "Studio Session.wav",
        "图标素材.zip",
        "排练时间.txt",
        "一个很长的文件名用来检查斜着的标签在边缘会不会被裁掉.jpg",
        "Instrument.dmg",
        "旧日时光.mp4",
        "更新日志.md",
        "手稿.docx",
        "混音.flac",
        "冷色调.webp",
        "封面草图.psd",
        "Strings.zip",
        "Demo.mp3",
    ] {
        let path = dir.join(name);
        std::fs::write(&path, b"fixture")?;
        let path = path.to_string_lossy().into_owned();
        sample
            .images
            .push(folder::load_stack_icon(&path, 128).map(sources::stack_pixels));
        sample.entries.push(StackEntry {
            name: name.into(),
            is_folder: false,
            kind: String::new(),
            created: 0,
            modified: 0,
            path,
        });
    }
    std::fs::remove_dir_all(dir)?;
    Ok(Arc::new(sample))
}

#[test]
fn compositor_draws_current_dpi_pile_and_fan() -> Result<()> {
    // The application sets its language on startup. Keep this test process
    // separate so testing a Chinese UI never changes the other tests' locale.
    const CHILD: &str = "MUELLE_STACK_FIXTURE_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "folder_stack_view::lab::compositor_draws_current_dpi_pile_and_fan",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        anyhow::ensure!(
            output.status.success() && stdout.contains("1 passed"),
            "{} {}",
            stdout,
            String::from_utf8_lossy(&output.stderr)
        );
        return Ok(());
    }
    crate::strings::set_language(muelle_config::Language::Zh);
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let c = &gfx.compositor;
    let mut data = fixture()?;
    Arc::make_mut(&mut data).missing.push(0);
    let strip = c.CreateContainerVisual()?;
    strip.SetSize(v2(208., 56.))?;
    for (idx, ink) in [crate::gfx::Ink::Light, crate::gfx::Ink::Dark]
        .into_iter()
        .enumerate()
    {
        for (column, glyph) in [
            crate::menubar::glyph::MOUSE,
            crate::menubar::glyph::KEYBOARD,
        ]
        .into_iter()
        .enumerate()
        {
            let badge = gfx.charge_brush(glyph, 2.4, ink)?;
            let plain = gfx.glyph_brush(&[(glyph, 1.)], 2.4, ink)?;
            assert_eq!((badge.width, badge.height), (plain.width, plain.height));
            let sprite = c.CreateSpriteVisual()?;
            sprite.SetBrush(&badge.brush)?;
            sprite.SetSize(v2(badge.width, badge.height))?;
            sprite.SetOffset(v3(4. + (idx * 2 + column) as f32 * 52., 6.))?;
            strip.Children()?.InsertAtTop(&sprite)?;
        }
    }
    let marks = write(&gfx, &strip, "Charging-icons")?;
    assert!(
        marks
            .chunks_exact(4)
            .filter(|p| p[3] > 128 && p[1] > p[0].saturating_add(40))
            .count()
            > 50
    );
    let p = StackPlacement {
        anchor: RECT {
            left: -29356,
            top: -30016,
            right: -29204,
            bottom: -29864,
        },
        screen: RECT {
            left: -32000,
            top: -32000,
            right: -28160,
            bottom: -29840,
        },
        edge: DockEdge::Bottom,
        scale: 2.,
        icon: 112.,
        theme: Theme::new(crate::appearance::current()),
        dock: Default::default(),
    };
    let closed = c.CreateContainerVisual()?;
    closed.SetSize(v2(168., 168.))?;
    let icon = c.CreateSpriteVisual()?;
    icon.SetSize(v2(152., 152.))?;
    icon.SetOffset(v3(8., 8.))?;
    icon.SetBrush(&data.pile(&gfx, 152).expect("download icons"))?;
    let original = icon.Brush()?;
    closed.Children()?.InsertAtTop(&icon)?;
    let pile = write(&gfx, &closed, "Downloads-closed")?;
    assert!(pile.chunks_exact(4).filter(|p| p[3] > 150).count() > 1000);
    let mut view = FolderStackView::downloads(&gfx, "fixture".into(), &p, Some(data.clone()))?;
    let bounds = view.layout.bounds();
    let (width, height) = (
        (bounds.right - bounds.left) as f32,
        (bounds.bottom - bounds.top) as f32,
    );
    let target = view.target.as_ref().unwrap();
    let tree = target.Root()?.cast::<ContainerVisual>()?;
    target.SetRoot(None::<&Visual>)?;
    tree.SetSize(v2(width, height))?;
    let scene = c.CreateContainerVisual()?;
    scene.SetSize(v2(width, height))?;
    let bg = c.CreateSpriteVisual()?;
    bg.SetSize(scene.Size()?)?;
    bg.SetBrush(&c.CreateColorBrushWithColor(rgba(44, 51, 65, 255))?)?;
    scene.Children()?.InsertAtTop(&bg)?;
    view.mark_slot(&gfx, Some(&icon))?;
    assert_ne!(icon.Brush()?, original);
    closed.Children()?.Remove(&icon)?;
    icon.SetOffset(v3(
        (p.anchor.left - bounds.left) as f32,
        (p.anchor.top - bounds.top) as f32,
    ))?;
    scene.Children()?.InsertAtTop(&icon)?;
    scene.Children()?.InsertAtTop(&tree)?;
    view.animated = true;
    view.start_motion(&gfx)?;
    let _commit = c.RequestCommitAsync()?;
    let start = Instant::now();
    while start.elapsed().as_millis() < 360 {
        visual_test::pump();
        std::thread::sleep(std::time::Duration::from_millis(6));
    }
    view.update(&gfx)?;
    // A completed thumbnail may arrive while the row is pressed and the
    // underlying folder has already reordered. Only replace the original image.
    let mut updated = (*data).clone();
    updated.missing.clear();
    updated.images[0] = Some(Arc::new(muelle_shell::icons::IconImage {
        width: 128,
        height: 128,
        bgra: [166, 240, 140, 255].repeat(128 * 128),
    }));
    updated.entries.swap(0, 1);
    updated.images.swap(0, 1);
    let arrow = view.loaded_cells[&(view.loaded_cells.len() - 1)]
        .picture
        .Brush()?;
    let pressed = Pressed {
        target: HitTarget::Item(0),
        at: POINT { x: 0, y: 0 },
        async_observable: false,
    };
    view.pressed = Some(pressed);
    view.supply_downloads(&gfx, Arc::new(updated))?;
    assert_eq!(view.entries, data.entries);
    assert_eq!(view.pressed.take(), Some(pressed));
    assert_eq!(
        view.loaded_cells[&(view.loaded_cells.len() - 1)]
            .picture
            .Brush()?,
        arrow
    );
    let image = write(&gfx, &scene, "Downloads-fan")?;
    assert!(
        image
            .chunks_exact(4)
            .filter(|p| { p[1] > 210 && (130..185).contains(&p[0]) && (130..185).contains(&p[2]) })
            .count()
            > 2000
    );
    assert!(
        image
            .chunks_exact(4)
            .filter(|p| p[0] > 160 && p[1] > 160 && p[2] > 160)
            .count()
            > 500
    );
    if let StackLayout::Fan(fan) = &view.layout {
        assert_eq!(view.loaded_cells.len(), fan.count);
        assert!((12..=16).contains(&fan.count));
        assert_eq!(view.hit(POINT { x: 3, y: 3 }), None);
        // Verify visual ink reaches the top and bottom of the actual fan.
        for row in [0, fan.count - 1] {
            let center = fan.center(row);
            let count = image
                .chunks_exact(width as usize * 4)
                .skip((center.y - 50).max(0) as usize)
                .take(100)
                .flat_map(|line| {
                    line.chunks_exact(4)
                        .skip((center.x - 50) as usize)
                        .take(100)
                })
                .filter(|p| p[0] > 120 && p[1] > 120 && p[2] > 120)
                .count();
            assert!(count > 60, "missing rendered item {row}, ink={count}");
            assert_eq!(
                view.hit(center),
                Some(if row == 0 {
                    HitTarget::Item(0)
                } else {
                    HitTarget::OpenExplorer
                })
            );
        }
    } else {
        panic!("Downloads must use a fan");
    }
    // Exercise the actual transfer path with local message coordinates.
    // No system mouse event, no capture and no file launch.
    let point = match &view.layout {
        StackLayout::Fan(fan) => fan.center(2),
        _ => unreachable!(),
    };
    let target = view.hit(point).unwrap();
    assert_eq!(target, HitTarget::Item(2));
    let screen = POINT {
        x: bounds.left + point.x,
        y: bounds.top + point.y,
    };
    assert!(view.accepts_press(view.hwnd, screen));
    assert!(!view.accepts_press(HWND::default(), screen));
    assert!(!view.accepts_press(
        view.hwnd,
        POINT {
            x: bounds.left - 1,
            y: bounds.top - 1
        }
    ));
    let explorer = match &view.layout {
        StackLayout::Fan(fan) => fan.center(fan.count - 1),
        _ => unreachable!(),
    };
    assert!(!view.accepts_press(
        view.hwnd,
        POINT {
            x: bounds.left + explorer.x,
            y: bounds.top + explorer.y,
        }
    ));
    let press = Pressed {
        target,
        at: point,
        async_observable: false,
    };
    let destination = POINT { x: -200, y: 20 };
    view.pressed = Some(press);
    assert_eq!(view.drag_started(true, point), None);
    assert_eq!(view.drag_started(false, destination), None);
    let expected = view.entries[2].path.clone();
    assert_eq!(view.drag_started(true, destination), Some(expected.clone()));
    assert!(!view.has_pressed());
    assert!(matches!(view.release(&gfx, point)?, StackAction::Nothing));
    view.pressed = Some(press);
    assert!(matches!(view.release(&gfx, point)?, StackAction::Open(path) if path == expected));
    view.pressed = Some(press);
    view.cancel_press();
    assert!(matches!(view.release(&gfx, point)?, StackAction::Nothing));
    // Validate the production handoff without generating desktop input.
    // The original HWND must still exist, but cannot obscure a drop target.
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindow};
    let hwnd = view.hwnd;
    let mut callback = false;
    view.with_drag_source(|owner| {
        callback = true;
        assert_eq!(owner, hwnd);
        let mut r = RECT::default();
        // SAFETY: Query the offscreen window owned by this test.
        unsafe {
            assert!(IsWindow(Some(owner)).as_bool());
            GetWindowRect(owner, &mut r)?;
        }
        assert_eq!((r.right - r.left, r.bottom - r.top), (0, 0));
        assert_eq!(icon.Brush()?, original);
        Ok(())
    })?;
    assert!(callback);
    drop(view);
    // SAFETY: A read-only check that the detached owner was released.
    assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    assert_eq!(icon.Brush()?, original);
    Ok(())
}
