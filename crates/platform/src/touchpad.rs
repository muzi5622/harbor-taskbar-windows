//! Swipes with three fingers. Windows has a switcher of its own for them, and no program can take its place. So we read
//! the touchpad ourselves, and Windows is told to leave these swipes alone for as long as we do.
use crate::keys::{Key, SWITCHING};
use crate::util::{data_dir, reg_delete, reg_set_u32, reg_u32};
use crate::Post;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// One finger: its number, and where it is. Both ways in widths of the touchpad.
type Finger = (u32, f32, f32);

const GENERIC: u16 = 1;
const DIGITIZER: u16 = 0x0D;
const TOUCHPAD: u16 = 5;
const TIP: u16 = 0x42;
const CONTACT: u16 = 0x51;
const COUNT: u16 = 0x54;

/// So far until it counts as a swipe, and so far from one window to the next.
const BEGIN: f32 = 0.05;
const STEP: f32 = 0.085;

#[derive(Default, PartialEq, Debug)]
enum Stage {
    #[default]
    Waiting,
    /// Three fingers are down, but have not said where they want to go.
    Down,
    /// Choosing a window. Where the last step was made.
    Side(f32),
    /// Nothing more until all fingers are up.
    Done,
}
/// Makes swipes of fingers. No system calls, so it can be tested.
#[derive(Default)]
struct Swipe {
    stage: Stage,
    ids: Vec<u32>,
    from: (f32, f32),
}
impl Swipe {
    fn feed(&mut self, fingers: &[Finger]) -> Vec<Key> {
        let mut out = vec![];
        let n = fingers.len();
        if n != 3 {
            // Fingers never come up at the same moment, and what the others do in between is not meant.
            let side = matches!(self.stage, Stage::Side(_));
            if side && n < 3 {
                out.push(Key::SwitchDone);
                self.stage = Stage::Done;
            } else if n > 3 && !side {
                self.stage = Stage::Done;
            }
            if n == 0 || self.stage == Stage::Down {
                self.stage = Stage::Waiting;
            }
            return out;
        }
        let mid = (fingers.iter().map(|f| f.1).sum::<f32>() / 3.0, fingers.iter().map(|f| f.2).sum::<f32>() / 3.0);
        let mut ids: Vec<u32> = fingers.iter().map(|f| f.0).collect();
        ids.sort_unstable();
        if ids != self.ids || self.stage == Stage::Waiting {
            // Another finger is somewhere else, which is no movement.
            (self.ids, self.from) = (ids, mid);
            match &mut self.stage {
                Stage::Side(at) => *at = mid.0,
                s @ Stage::Waiting => *s = Stage::Down,
                _ => {}
            }
            return out;
        }
        let (dx, dy) = (mid.0 - self.from.0, mid.1 - self.from.1);
        match &mut self.stage {
            Stage::Down if dx.abs() >= BEGIN && dx.abs() > dy.abs() * 1.2 => {
                out.push(Key::Switch(dx < 0.0));
                self.stage = Stage::Side(mid.0);
            }
            Stage::Down if dy.abs() >= BEGIN && dy.abs() > dx.abs() * 1.2 => {
                // Up and down mean nothing, and what follows is not meant to switch either.
                self.stage = Stage::Done;
            }
            Stage::Side(at) => {
                while (mid.0 - *at).abs() >= STEP {
                    let back = mid.0 < *at;
                    *at += if back { -STEP } else { STEP };
                    out.push(Key::Switch(back));
                }
            }
            _ => {}
        }
        out
    }
}

/// How a touchpad says where the fingers are.
struct Pad {
    /// What Windows needs to read its reports; aligned as it wants it.
    about: Vec<u64>,
    /// The part of a report that each finger has, with the smallest and largest x and y.
    slots: Vec<(u16, [f32; 4])>,
    count: u16,
    /// Height by width.
    shape: f32,
    /// A pad may need several reports for all fingers. How many are still to come, and those that are there.
    left: usize,
    part: Vec<Finger>,
}
impl Pad {
    fn handle(&self) -> PHIDP_PREPARSED_DATA {
        PHIDP_PREPARSED_DATA(self.about.as_ptr() as isize)
    }
    fn open(device: HANDLE) -> Option<Pad> {
        unsafe {
            let mut n = 0u32;
            GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, None, &mut n);
            let mut about = vec![0u64; (n as usize).div_ceil(8)];
            if n == 0 || GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, Some(about.as_mut_ptr() as _), &mut n) as i32 <= 0 {
                return None;
            }
            let mut pad = Pad { about, slots: vec![], count: 0, shape: 0.6, left: 0, part: vec![] };
            let mut caps = HIDP_CAPS::default();
            HidP_GetCaps(pad.handle(), &mut caps).ok().ok()?;
            let mut len = caps.NumberInputValueCaps;
            let mut values = vec![HIDP_VALUE_CAPS::default(); len as usize];
            HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut len, pad.handle()).ok().ok()?;
            values.truncate(len as usize);
            let is = |v: &HIDP_VALUE_CAPS, page, usage| v.UsagePage == page && !v.IsRange && v.Anonymous.NotRange.Usage == usage;
            pad.count = values.iter().find(|v| is(v, DIGITIZER, COUNT))?.LinkCollection;
            for x in values.iter().filter(|v| is(v, GENERIC, 0x30)) {
                let Some(y) = values.iter().find(|v| is(v, GENERIC, 0x31) && v.LinkCollection == x.LinkCollection) else { continue };
                if x.LogicalMax > x.LogicalMin && y.LogicalMax > y.LogicalMin {
                    let size = |v: &HIDP_VALUE_CAPS| (v.PhysicalMax - v.PhysicalMin) as f32;
                    if size(x) > 0.0 && size(y) > 0.0 && x.Units == y.Units && x.UnitsExp == y.UnitsExp {
                        pad.shape = (size(y) / size(x)).clamp(0.3, 1.5);
                    }
                    pad.slots.push((x.LinkCollection, [x.LogicalMin, x.LogicalMax, y.LogicalMin, y.LogicalMax].map(|v| v as f32)));
                }
            }
            (!pad.slots.is_empty()).then_some(pad)
        }
    }
    /// All fingers, once a report completes them.
    fn read(&mut self, report: &mut [u8]) -> Option<Vec<Finger>> {
        let value = |page, slot, usage| {
            let mut v = 0u32;
            unsafe { HidP_GetUsageValue(HidP_Input, page, Some(slot), usage, &mut v, self.handle(), report) }.is_ok().then_some(v as f32)
        };
        let count = value(DIGITIZER, self.count, COUNT)? as usize;
        let found: Vec<_> = self.slots.iter().map(|(s, r)| Some((*s, value(DIGITIZER, *s, CONTACT)? as u32, value(GENERIC, *s, 0x30)?, value(GENERIC, *s, 0x31)?, *r))).collect();
        // Those that follow the first say 0.
        if count > 0 || self.left == 0 {
            (self.left, self.part) = (count, vec![]);
        }
        let here = self.left.min(self.slots.len());
        for (slot, id, x, y, r) in found.into_iter().take(here).flatten() {
            let (mut on, mut n) = ([0u16; 8], 8u32);
            let ok = unsafe { HidP_GetUsages(HidP_Input, DIGITIZER, Some(slot), on.as_mut_ptr(), &mut n, self.handle(), report) }.is_ok();
            // The last report of a finger says that it has gone.
            if ok && on[..n as usize].contains(&TIP) {
                self.part.push((id, (x - r[0]) / (r[1] - r[0]), (y - r[2]) / (r[3] - r[2]) * self.shape));
            }
        }
        self.left -= here;
        (self.left == 0).then(|| std::mem::take(&mut self.part))
    }
}

#[derive(Default)]
struct Reader {
    pads: HashMap<isize, Option<Pad>>,
    swipe: Swipe,
    post: Option<Post<Key>>,
}
impl Reader {
    fn fingers(&mut self, f: &[Finger]) {
        // A key may have ended it.
        if matches!(self.swipe.stage, Stage::Side(_)) && !SWITCHING.load(Relaxed) {
            self.swipe.stage = Stage::Done;
        }
        for k in self.swipe.feed(f) {
            match k {
                Key::Switch(_) => SWITCHING.store(true, Relaxed),
                Key::SwitchDone => SWITCHING.store(false, Relaxed),
                _ => {}
            }
            if let Some(p) = &self.post {
                p(k);
            }
        }
    }
    fn input(&mut self, l: LPARAM) {
        unsafe {
            let head = size_of::<RAWINPUTHEADER>();
            let mut n = 0u32;
            GetRawInputData(HRAWINPUT(l.0 as _), RID_INPUT, None, &mut n, head as u32);
            let mut data = vec![0u64; (n as usize).div_ceil(8)];
            if n == 0 || GetRawInputData(HRAWINPUT(l.0 as _), RID_INPUT, Some(data.as_mut_ptr() as _), &mut n, head as u32) != n {
                return;
            }
            let h = &*(data.as_ptr() as *const RAWINPUTHEADER);
            if h.dwType != RIM_TYPEHID.0 {
                return;
            }
            let device = h.hDevice;
            let bytes = std::slice::from_raw_parts_mut(data.as_mut_ptr() as *mut u8, n as usize);
            let Some((sizes, rest)) = bytes.get_mut(head..).and_then(|b| b.split_first_chunk_mut::<8>()) else { return };
            let size = u32::from_ne_bytes([sizes[0], sizes[1], sizes[2], sizes[3]]) as usize;
            if size == 0 {
                return;
            }
            for report in rest.chunks_exact_mut(size) {
                let pad = self.pads.entry(device.0 as isize).or_insert_with(|| Pad::open(device));
                if let Some(f) = pad.as_mut().and_then(|p| p.read(report)) {
                    self.fingers(&f);
                }
            }
        }
    }
}

thread_local! {
    static READER: RefCell<Reader> = RefCell::default();
}
static THREAD: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_INPUT => {
                READER.with_borrow_mut(|r| r.input(l));
                // A touchpad speaks as long as it is touched. When it falls silent, nobody is choosing any more.
                SetTimer(Some(h), 1, 1500, None);
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), 1);
                READER.with_borrow_mut(|r| r.fingers(&[]));
            }
            _ => {}
        }
        DefWindowProcW(h, m, w, l)
    }
}
fn listen(h: HWND) -> Result<()> {
    unsafe { RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: DIGITIZER, usUsage: TOUCHPAD, dwFlags: RIDEV_INPUTSINK, hwndTarget: h }], size_of::<RAWINPUTDEVICE>() as u32) }
}

/// Is there a touchpad that says where each finger is?
pub fn there() -> bool {
    unsafe {
        let one = size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0;
        GetRawInputDeviceList(None, &mut n, one);
        let mut all = vec![RAWINPUTDEVICELIST::default(); n as usize];
        let got = GetRawInputDeviceList(Some(all.as_mut_ptr()), &mut n, one);
        all.iter().take(if got == u32::MAX { 0 } else { got as usize }).any(|d| {
            let mut i = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
            let mut size = i.cbSize;
            d.dwType == RIM_TYPEHID
                && GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICEINFO, Some(&mut i as *mut _ as _), &mut size) as i32 > 0
                && (i.Anonymous.hid.usUsagePage, i.Anonymous.hid.usUsage) == (DIGITIZER, TOUCHPAD)
        })
    }
}
/// Listen for swipes, and have Windows ignore them. Does nothing if it is already listening.
pub fn start(post: Post<Key>) {
    listen_in(post);
    if THREAD.load(Relaxed) != 0 {
        quiet(true);
    }
}
fn listen_in(post: Post<Key>) {
    if THREAD.load(Relaxed) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("touchpad", move || unsafe {
        READER.with_borrow_mut(|r| r.post = Some(post));
        let class = w!("HarborTouchpad");
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class, ..Default::default() };
        // Registered already when it is switched on for the second time.
        RegisterClassW(&wc);
        let h = CreateWindowExW(Default::default(), class, w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None);
        if let Ok(h) = h {
            if listen(h).is_ok() {
                THREAD.store(GetCurrentThreadId(), Relaxed);
                let _ = tx.send(());
                let mut m = MSG::default();
                while GetMessageW(&mut m, None, 0, 0).as_bool() {
                    DispatchMessageW(&m);
                }
            }
            // Destroying the window ends the listening as well.
            let _ = DestroyWindow(h);
        }
        THREAD.store(0, Relaxed);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(1));
}
/// The other way round.
pub fn stop() {
    quiet(false);
    let t = THREAD.load(Relaxed);
    if t != 0 {
        let _ = unsafe { PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0)) };
        for _ in 0..50 {
            if THREAD.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

// The swipes of Windows itself. Explorer remembers the settings of the touchpad, and looks again only when somebody says that
// one has changed. That is how the Settings app does it, too. Microsoft does not document any of this.
const PLACE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\PrecisionTouchPad";
const SLIDE: &str = "ThreeFingerSlideEnabled";
const NOTHING: u32 = 0;
/// The number Explorer has for this setting.
const SLIDE_ID: i32 = 17;
const SHELL: GUID = GUID::from_u128(0xc2f03a33_21f5_47fa_b4bb_156362a2f239);
const SETTINGS: GUID = GUID::from_u128(0x53660488_8855_460b_a9ab_5cfc6b5012ca);

#[interface("4214f6fa-eb36-4e2f-9ca2-23fdc1832df7")]
unsafe trait ISettings: IUnknown {
    fn changed(&self, id: i32) -> HRESULT;
    fn bool(&self, id: i32, value: *mut i32) -> HRESULT;
    fn number(&self, id: i32, value: *mut u32) -> HRESULT;
}
/// Have Explorer look at the setting again. Is it now what it should be?
fn tell(value: u32) -> bool {
    let ask = || unsafe {
        let shell: IServiceProvider = CoCreateInstance(&SHELL, None, CLSCTX_LOCAL_SERVER)?;
        let s: ISettings = shell.QueryService(&SETTINGS)?;
        s.changed(SLIDE_ID).ok()?;
        let mut v = u32::MAX;
        s.number(SLIDE_ID, &mut v).ok()?;
        Ok::<_, Error>(v)
    };
    ask().is_ok_and(|v| v == value)
}

/// Should the swipes of Windows be off?
static QUIET: AtomicBool = AtomicBool::new(false);
/// Windows did not listen, so the user has to do it.
static DEAF: AtomicBool = AtomicBool::new(false);
static ONE: Mutex<()> = Mutex::new(());

/// What was set before; empty for nothing. There only while Harbor has the swipes.
fn note() -> std::path::PathBuf {
    data_dir().join("touchpad.txt")
}
fn take() -> bool {
    let was = reg_u32(HKEY_CURRENT_USER, PLACE, SLIDE);
    if was == Some(NOTHING) {
        return true;
    }
    // Without the note nobody could undo it.
    if std::fs::write(note(), was.map(|v| v.to_string()).unwrap_or_default()).is_err() {
        return false;
    }
    if reg_set_u32(HKEY_CURRENT_USER, PLACE, SLIDE, NOTHING).is_ok() && tell(NOTHING) {
        return true;
    }
    give_back();
    false
}
fn give_back() {
    let Ok(t) = std::fs::read_to_string(note()) else { return };
    // Whoever has chosen something else in the meantime meant it.
    if reg_u32(HKEY_CURRENT_USER, PLACE, SLIDE) == Some(NOTHING) {
        // Without a value Windows switches apps, which is 1.
        let was = t.trim().parse().ok();
        match was {
            Some(v) => drop(reg_set_u32(HKEY_CURRENT_USER, PLACE, SLIDE, v)),
            None => reg_delete(HKEY_CURRENT_USER, PLACE, SLIDE),
        }
        // If Explorer is not there to hear it, it will read it when it starts.
        tell(was.unwrap_or(1));
    }
    let _ = std::fs::remove_file(note());
}
/// Switch the swipes of Windows off, or back on. Explorer may take its time, so this does not wait.
fn quiet(on: bool) {
    if QUIET.swap(on, Relaxed) == on && (on || !note().exists()) {
        return;
    }
    crate::util::thread("swipes", || {
        // Right after signing in, Explorer may not be ready.
        for _ in 0..10 {
            {
                let _one = ONE.lock();
                if !QUIET.load(Relaxed) {
                    return give_back();
                }
                if take() {
                    return DEAF.store(false, Relaxed);
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        DEAF.store(QUIET.load(Relaxed), Relaxed);
    });
}
/// Give Windows its swipes back, and wait for it, but not for long. Safe to call at any time, from any process.
pub fn restore() {
    QUIET.store(false, Relaxed);
    if !note().exists() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("swipes", move || {
        let _one = ONE.lock();
        give_back();
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(3));
}
/// Do both answer, because Windows could not be told to leave the swipes to us?
pub fn both() -> bool {
    DEAF.load(Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Vec<Finger> {
        vec![(1, x - 0.1, y), (2, x, y), (3, x + 0.1, y)]
    }
    fn go(s: &mut Swipe, to: &[(f32, f32)]) -> Vec<Key> {
        to.iter().flat_map(|p| s.feed(&at(p.0, p.1))).collect()
    }

    #[test]
    fn a_flick_changes_to_the_window_before() {
        let mut s = Swipe::default();
        assert_eq!(go(&mut s, &[(0.4, 0.3), (0.42, 0.3), (0.46, 0.31)]), [Key::Switch(false)]);
        // One finger after the other comes up, and the rest slips.
        assert_eq!(s.feed(&at(0.46, 0.31)[..2]), [Key::SwitchDone]);
        assert_eq!(s.feed(&[(1, 0.9, 0.3)]), []);
        assert_eq!(s.feed(&[]), []);
        assert_eq!(go(&mut s, &[(0.5, 0.3), (0.4, 0.3)]), [Key::Switch(true)]);
    }
    #[test]
    fn further_goes_on_and_back_returns() {
        let mut s = Swipe::default();
        let k = go(&mut s, &[(0.2, 0.3), (0.26, 0.3), (0.35, 0.3), (0.44, 0.3), (0.34, 0.3)]);
        assert_eq!(k, [Key::Switch(false), Key::Switch(false), Key::Switch(false), Key::Switch(true)]);
    }
    #[test]
    fn up_and_down_mean_nothing() {
        for y in [0.1, 0.5] {
            let mut s = Swipe::default();
            assert_eq!(go(&mut s, &[(0.5, 0.3), (0.51, y), (0.9, y)]), []);
            assert_eq!(s.feed(&[]), []);
            assert_eq!(go(&mut s, &[(0.4, 0.3), (0.5, 0.3)]), [Key::Switch(false)]);
        }
    }
    /// Changes the setting of this computer for a moment. Not while Harbor is running with swipes.
    #[test]
    #[ignore]
    fn windows_lets_go_and_takes_back() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let now = || reg_u32(HKEY_CURRENT_USER, PLACE, SLIDE);
        let was = now();
        assert!(!note().exists(), "Harbor has them");
        for start in [None, Some(1), Some(3)] {
            match start {
                Some(v) => reg_set_u32(HKEY_CURRENT_USER, PLACE, SLIDE, v).unwrap(),
                None => reg_delete(HKEY_CURRENT_USER, PLACE, SLIDE),
            }
            let (taken, off, noted) = (take(), now(), note().exists());
            // As if Harbor had crashed and started again.
            let again = take();
            give_back();
            let back = (now(), note().exists(), tell(start.unwrap_or(1)));
            match was {
                Some(v) => reg_set_u32(HKEY_CURRENT_USER, PLACE, SLIDE, v).unwrap(),
                None => reg_delete(HKEY_CURRENT_USER, PLACE, SLIDE),
            }
            let end = tell(was.unwrap_or(1));
            assert_eq!((taken, off, noted, again, back, end), (true, Some(0), true, true, (start, false, true), true), "from {start:?}");
        }
    }
    #[test]
    fn two_or_four_fingers_are_for_windows() {
        let mut s = Swipe::default();
        for x in [0.2, 0.4, 0.6] {
            assert_eq!(s.feed(&at(x, 0.3)[..2]), []);
        }
        let four = |x| [at(x, 0.3), vec![(4, x + 0.2, 0.3)]].concat();
        assert_eq!([s.feed(&four(0.2)), s.feed(&four(0.5))].concat(), []);
        // Three of them stay a little longer.
        assert_eq!(go(&mut s, &[(0.5, 0.3), (0.7, 0.3)]), []);
    }
    #[test]
    fn a_finger_put_elsewhere_is_no_movement() {
        let mut s = Swipe::default();
        assert_eq!(go(&mut s, &[(0.3, 0.3)]), []);
        assert_eq!(s.feed(&[(1, 0.2, 0.3), (2, 0.3, 0.3), (9, 0.9, 0.3)]), []);
    }
    /// Prints what the touchpad of this computer is like.
    #[test]
    #[ignore]
    fn what_is_there() {
        println!("there: {}", there());
        unsafe {
            let one = size_of::<RAWINPUTDEVICELIST>() as u32;
            let mut n = 0;
            GetRawInputDeviceList(None, &mut n, one);
            let mut all = vec![RAWINPUTDEVICELIST::default(); n as usize];
            GetRawInputDeviceList(Some(all.as_mut_ptr()), &mut n, one);
            for p in all.iter().filter_map(|d| Pad::open(d.hDevice)) {
                println!("fingers in a report: {}, shape {:.2}, ranges {:?}", p.slots.len(), p.shape, p.slots[0].1);
            }
        }
        let heard = std::sync::Arc::new(AtomicU32::new(0));
        let h = heard.clone();
        listen_in(std::sync::Arc::new(move |k| {
            h.fetch_add(1, Relaxed);
            println!("{k:?}");
        }));
        println!("listening: {}", THREAD.load(Relaxed) != 0);
        std::thread::sleep(std::time::Duration::from_secs(2));
        stop();
        println!("stopped: {}", THREAD.load(Relaxed) == 0);
    }
}
