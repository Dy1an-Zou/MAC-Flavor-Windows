//! Exercise the Windows UIA call path even if Explorer has not published a
//! new notification icon. This is an owned, never-shown control, not a Shell
//! test. The opt-in live icon fixture separately exercises Explorer's provider.
use super::super::{Command, Gesture, IconImage, Snapshot, Watch};
use super::*;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{E_NOINTERFACE, LRESULT, WPARAM},
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            LibraryLoader::GetModuleHandleW,
            Variant::VARIANT,
        },
        UI::WindowsAndMessaging::*,
    },
    core::{IUnknown, Result as WinResult},
};
const NAME: &str = "Muelle owned control";
static PRESS: AtomicU32 = AtomicU32::new(0);
static MENU: AtomicU32 = AtomicU32::new(0);

#[implement(IRawElementProviderSimple2)]
struct Control(isize);
impl IRawElementProviderSimple_Impl for Control_Impl {
    fn ProviderOptions(&self) -> WinResult<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> WinResult<IUnknown> {
        if id == UIA_InvokePatternId {
            IInvokeProvider::from(Press).cast()
        } else {
            Err(windows::core::Error::from_hresult(E_NOINTERFACE))
        }
    }
    #[allow(non_upper_case_globals)]
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> WinResult<VARIANT> {
        Ok(match id {
            UIA_NamePropertyId => NAME.into(),
            UIA_ControlTypePropertyId => UIA_ButtonControlTypeId.0.into(),
            UIA_IsEnabledPropertyId => true.into(),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> WinResult<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(HWND(self.0 as _)) }
    }
}
impl IRawElementProviderSimple2_Impl for Control_Impl {
    fn ShowContextMenu(&self) -> WinResult<()> {
        MENU.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}
#[implement(IInvokeProvider)]
struct Press;
impl IInvokeProvider_Impl for Press_Impl {
    fn Invoke(&self) -> WinResult<()> {
        PRESS.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}
unsafe extern "system" fn window_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_GETOBJECT && l.0 as i32 == UiaRootObjectId {
            let provider: IRawElementProviderSimple2 = Control(h.0 as isize).into();
            return UiaReturnRawElementProvider(h, w, l, &provider);
        }
        if msg == WM_NCDESTROY {
            UiaReturnRawElementProvider(
                h,
                WPARAM(0),
                LPARAM(0),
                None::<&IRawElementProviderSimple>,
            );
        }
        DefWindowProcW(h, msg, w, l)
    }
}

fn dispatch(handle: isize) -> anyhow::Result<()> {
    let (sender, queue) = std::sync::mpsc::sync_channel(8);
    let signal = Signal {
        sender,
        pending: Default::default(),
        hidden: Default::default(),
    };
    let client = Client::new(signal.clone())?;
    let element = unsafe { client.automation.ElementFromHandle(HWND(handle as _))? };
    let image = Arc::new(IconImage {
        width: 1,
        height: 1,
        bgra: vec![0; 4],
    });
    let snapshot = Snapshot::sample(vec![(31, NAME.to_string(), image, false, true)]);
    let watch = Watch {
        signal,
        failed: Default::default(),
        snapshot: Arc::new(Mutex::new(snapshot)),
        target: Default::default(),
        stopped: Default::default(),
        last: Default::default(),
    };
    let mut button = Button {
        element,
        name: NAME.into(),
        overflow: true,
        rect: RECT::default(),
    };
    assert!(!watch.invoke(32, false));
    assert!(matches!(queue.try_recv(), Ok(Command::Refresh)));
    // Queue the two gestures together to exercise actual double click timing.
    for context in [false, false, true] {
        assert!(watch.invoke(31, context));
    }
    for expected in [Gesture::Activate, Gesture::DefaultAction, Gesture::Context] {
        let Command::Invoke(31, gesture, caption) = queue.try_recv()? else {
            anyhow::bail!("unexpected action for the hidden test control");
        };
        assert_eq!((gesture, caption.as_str()), (expected, NAME));
        Client::invoke(&button, gesture)?;
    }
    button.name = "A different control".into();
    for gesture in [Gesture::Activate, Gesture::DefaultAction, Gesture::Context] {
        assert!(Client::invoke(&button, gesture).is_err());
    }
    Ok(())
}

#[test]
fn hidden_owned_control_receives_two_activations_and_context_and_rejects_replacement()
-> anyhow::Result<()> {
    PRESS.store(0, Ordering::SeqCst);
    MENU.store(0, Ordering::SeqCst);
    let hwnd = unsafe {
        let cls = WNDCLASSW {
            hInstance: GetModuleHandleW(None)?.into(),
            lpfnWndProc: Some(window_proc),
            lpszClassName: w!("MuelleOwnedActionTest"),
            ..Default::default()
        };
        RegisterClassW(&cls);
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            cls.lpszClassName,
            w!("Muelle owned control"),
            WS_OVERLAPPED,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(cls.hInstance),
            None,
        )?
    };
    struct Window(HWND);
    impl Drop for Window {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
    let _window = Window(hwnd);
    let handle = hwnd.0 as isize;
    let worker = std::thread::spawn(move || -> anyhow::Result<()> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        let result = dispatch(handle);
        unsafe {
            CoUninitialize();
        }
        result
    });
    let start = Instant::now();
    while !worker.is_finished() {
        anyhow::ensure!(
            start.elapsed() < Duration::from_secs(8),
            "owned UIA control timed out"
        );
        crate::gfx::visual_test::pump();
        std::thread::sleep(Duration::from_millis(5));
    }
    worker.join().expect("UIA worker stopped")?;
    assert_eq!(PRESS.load(Ordering::SeqCst), 2);
    assert_eq!(MENU.load(Ordering::SeqCst), 1);
    assert!(!unsafe { IsWindowVisible(hwnd) }.as_bool());
    eprintln!(
        "MUELLE_OWNED_CONTROL primary=received repeat=received context=received stale=rejected"
    );
    Ok(())
}
