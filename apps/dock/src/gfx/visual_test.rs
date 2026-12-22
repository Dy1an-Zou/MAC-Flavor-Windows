//! Test-only snapshots of a supplied Composition visual. No display, picker,
//! foreground app or desktop window is ever passed to Graphics Capture.
use super::Gfx;
use anyhow::{Context, Result};
use std::time::{Duration, Instant};
use windows::{
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    UI::Composition::ContainerVisual,
    Win32::{
        Graphics::{Direct3D11::*, Dxgi::IDXGIDevice},
        System::WinRT::Direct3D11::{
            CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
        },
    },
    core::Interface,
};

/// Windows composition posts commit and release work to the owner STA.
/// This is a private test thread with only the fixture's hidden windows.
pub(crate) fn pump() {
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

pub(crate) fn pixels(gfx: &Gfx, visual: &ContainerVisual) -> Result<(u32, u32, Vec<u8>)> {
    let item = GraphicsCaptureItem::CreateFromVisual(visual)?;
    let size = item.Size()?;
    anyhow::ensure!(
        size.Width > 0 && size.Height > 0 && size.Width <= 8192 && size.Height <= 4096,
        "invalid visual size"
    );
    // SAFETY: the graphics device and COM interfaces are owned by this
    // test. The staging texture is mapped only while it is alive and copied
    // row by row respecting its returned pitch.
    unsafe {
        let dxgi: IDXGIDevice = gfx.d3d.cast()?;
        let dev: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &dev,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        session.StartCapture()?;
        let _commit = gfx.compositor.RequestCommitAsync()?;
        let result = (|| -> Result<_> {
            let deadline = Instant::now() + Duration::from_secs(3);
            let frame = loop {
                pump();
                if let Ok(frame) = pool.TryGetNextFrame() {
                    break frame;
                }
                anyhow::ensure!(
                    Instant::now() < deadline,
                    "timed out waiting for test visual"
                );
                std::thread::sleep(Duration::from_millis(8));
            };
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let source: ID3D11Texture2D = access.GetInterface()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            source.GetDesc(&mut desc);
            anyhow::ensure!(desc.Width == size.Width as u32 && desc.Height == size.Height as u32);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut staging = None;
            gfx.d3d.CreateTexture2D(&desc, None, Some(&mut staging))?;
            let staging = staging.context("test texture")?;
            let ctx = gfx.d3d.GetImmediateContext()?;
            ctx.CopyResource(&staging, &source);
            let mut mapping = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapping))?;
            let mut rgba = Vec::with_capacity((desc.Width * desc.Height * 4) as usize);
            for y in 0..desc.Height {
                let row = std::slice::from_raw_parts(
                    mapping
                        .pData
                        .cast::<u8>()
                        .add(y as usize * mapping.RowPitch as usize),
                    desc.Width as usize * 4,
                );
                for &[b, g, r, a] in row.as_chunks::<4>().0 {
                    let channel = |v: u8| {
                        ((u32::from(v) * 255 + u32::from(a / 2)) / u32::from(a.max(1))).min(255)
                            as u8
                    };
                    rgba.extend_from_slice(&[channel(r), channel(g), channel(b), a]);
                }
            }
            ctx.Unmap(&staging, 0);
            frame.Close()?;
            Ok((desc.Width, desc.Height, rgba))
        })();
        session.Close()?;
        pool.Close()?;
        result
    }
}
