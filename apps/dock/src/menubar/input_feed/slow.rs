//! Measure dispatch on a real test-owned hidden window, not physical input.
//! The slow HWND has no IME and recognizes only a private scalar message.
use super::{InputReading, Latest, Reader};
use anyhow::{Context, Result};
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
            PM_REMOVE, PeekMessageW, PostMessageW, RegisterClassW, SMTO_ABORTIFHUNG,
            SendMessageTimeoutW, UnregisterClassW, WM_APP, WNDCLASSW, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
    core::w,
};

const READ: u32 = WM_APP + 478;
const STOP: u32 = WM_APP + 479;
const MARKER: u32 = WM_APP + 480;

unsafe extern "system" fn slow_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == READ {
        std::thread::sleep(Duration::from_millis(40));
        return LRESULT(1);
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

struct Target(isize, Option<std::thread::JoinHandle<Result<()>>>);
impl Target {
    fn start() -> Result<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let handle = std::thread::spawn(move || -> Result<()> {
            // SAFETY: Only this private thread creates, services and destroys
            // the invisible window. No HWND from the desktop is consulted.
            unsafe {
                let module = GetModuleHandleW(None)?;
                let class = w!("MFW4.SlowInputFixture");
                anyhow::ensure!(
                    RegisterClassW(&WNDCLASSW {
                        hInstance: module.into(),
                        lpszClassName: class,
                        lpfnWndProc: Some(slow_proc),
                        ..Default::default()
                    }) != 0
                );
                let hwnd = CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    class,
                    class,
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    Some(module.into()),
                    None,
                )?;
                if tx.send(hwnd.0 as isize).is_ok() {
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).0 > 0 && msg.message != STOP {
                        DispatchMessageW(&msg);
                    }
                }
                DestroyWindow(hwnd)?;
                UnregisterClassW(class, Some(module.into()))?;
            }
            Ok(())
        });
        Ok(Self(rx.recv_timeout(Duration::from_secs(3))?, Some(handle)))
    }
}
impl Drop for Target {
    fn drop(&mut self) {
        if unsafe { PostMessageW(Some(HWND(self.0 as *mut _)), STOP, WPARAM(0), LPARAM(0)) }.is_ok()
            && let Some(t) = self.1.take()
        {
            let _ = t.join();
        }
    }
}

fn probe(window: isize) -> InputReading {
    let mut value = 0;
    let sent = unsafe {
        SendMessageTimeoutW(
            HWND(window as *mut _),
            READ,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            100,
            Some(&mut value),
        )
    };
    if sent.0 != 0 && value == 1 {
        InputReading::Ready(Some("ZH:A".into()))
    } else {
        InputReading::Unavailable
    }
}

fn p95(samples: &[u128]) -> u128 {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    sorted[(sorted.len() * 95).div_ceil(100) - 1]
}

pub(in crate::menubar) fn compare(
    hwnd: HWND,
    mut hit: impl FnMut() -> Result<()>,
    mut paint: impl FnMut(Option<String>) -> Result<()>,
) -> Result<()> {
    let target = Target::start()?;
    let owner = Arc::new(());
    let worker = Reader::start(&owner, probe, || {})?;
    let mut waits = [vec![], vec![]];
    let mut complete = [vec![], vec![]];
    for pair in 0..24 {
        for slot in [pair % 2, 1 - pair % 2] {
            let mut latest = Latest::default();
            // Start both runs with the same reserved, unverified slot.
            paint(Some(super::UNKNOWN.into()))?;
            let start = Instant::now();
            // A private posted marker, never a synthesized input event.
            unsafe {
                PostMessageW(Some(hwnd), MARKER, WPARAM(0), LPARAM(0))?;
            }
            if slot == 0 {
                let InputReading::Ready(value) = probe(target.0) else {
                    anyhow::bail!("slow baseline unavailable")
                };
                paint(value)?;
            } else {
                latest.observe(Some(target.0), true);
                let ticket = latest.take(start).context("missing probe ticket")?;
                worker
                    .submit
                    .try_send(ticket)
                    .map_err(|_| anyhow::anyhow!("probe reader busy"))?;
                paint(latest.label(Instant::now()))?;
            }
            let mut event = MSG::default();
            anyhow::ensure!(
                unsafe { PeekMessageW(&mut event, Some(hwnd), MARKER, MARKER, PM_REMOVE) }
                    .as_bool()
            );
            hit()?;
            waits[slot].push(start.elapsed().as_micros());
            if slot == 1 {
                let reply = worker.done.recv_timeout(Duration::from_millis(500))?;
                anyhow::ensure!(latest.finish(reply, Instant::now()), "late or failed read");
                paint(latest.label(Instant::now()))?;
            }
            complete[slot].push(start.elapsed().as_micros());
        }
    }
    let latency = waits.each_ref().map(|v| p95(v));
    let ready = complete.each_ref().map(|v| p95(v));
    eprintln!(
        "MFW4 synthetic_hidden_queue_us sync_async={waits:?} sample_ready_us={complete:?} marker_hit_p95={latency:?} sample_ready_p95={ready:?}"
    );
    anyhow::ensure!(
        latency[1] * 100 <= latency[0] * 70,
        "marker-to-hit P95 did not improve by 30%"
    );
    anyhow::ensure!(
        ready[1] * 100 <= ready[0] * 105,
        "sample-to-label P95 regressed over 5%"
    );
    Ok(())
}
