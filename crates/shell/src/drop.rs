//! Files and text dragged onto the bar from other programs.
use crate::win::{push, Ev};
use harbor_platform::clipboard;
use harbor_platform::util::hwnd;
use std::cell::Cell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;

/// Whether what is dragged is over the Recycle Bin.
pub static OVER_BIN: AtomicBool = AtomicBool::new(false);
/// Whether it is where files are kept for a while.
pub static OVER_BAR: AtomicBool = AtomicBool::new(false);
/// Nobody drags more than that on purpose, and everything waits while it is read.
const MOST: usize = 256 << 20;

#[implement(IDropTarget)]
struct Target {
    win: isize,
    /// Whether there is anything we can keep in what is being dragged.
    good: Cell<bool>,
    /// Draws the dragged picture under the pointer, as Explorer does.
    helper: Option<IDropTargetHelper>,
}

fn format(cf: CLIPBOARD_FORMAT) -> FORMATETC {
    FORMATETC { cfFormat: cf.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}
fn files(d: &IDataObject) -> Vec<String> {
    unsafe {
        let Ok(mut m) = d.GetData(&format(CF_HDROP)) else { return vec![] };
        let v = if m.tymed == TYMED_HGLOBAL.0 as u32 { clipboard::dropped(HDROP(m.u.hGlobal.0)) } else { vec![] };
        ReleaseStgMedium(&mut m);
        v
    }
}
fn named(name: PCWSTR) -> CLIPBOARD_FORMAT {
    CLIPBOARD_FORMAT(unsafe { RegisterClipboardFormatW(name) } as u16)
}
/// Where files are kept that were none before, such as a picture from a web page. Emptied at every start.
fn place() -> PathBuf {
    harbor_platform::util::data_dir().join("shelf")
}
pub fn clean() {
    let _ = std::fs::remove_dir_all(place());
}
unsafe fn memory(g: HGLOBAL) -> Option<Vec<u8>> {
    unsafe {
        let n = GlobalSize(g);
        let p = GlobalLock(g) as *const u8;
        if p.is_null() || n > MOST {
            return None;
        }
        let v = std::slice::from_raw_parts(p, n).to_vec();
        let _ = GlobalUnlock(g);
        Some(v)
    }
}
unsafe fn stream(s: &IStream) -> Option<Vec<u8>> {
    unsafe {
        let _ = s.Seek(0, STREAM_SEEK_SET, None);
        let (mut all, mut part) = (vec![], vec![0u8; 1 << 16]);
        loop {
            let mut n = 0;
            s.Read(part.as_mut_ptr() as _, part.len() as u32, Some(&mut n)).ok().ok()?;
            if n == 0 {
                return Some(all);
            }
            all.extend_from_slice(&part[..n as usize]);
            if all.len() > MOST {
                return None;
            }
        }
    }
}
/// Files that exist only in what is dragged: browsers hand over pictures like that, and mail programs attachments.
fn loose(d: &IDataObject, to: &Path) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let Ok(mut m) = d.GetData(&format(named(CFSTR_FILEDESCRIPTORW))) else { return out };
        let list = if m.tymed == TYMED_HGLOBAL.0 as u32 { memory(m.u.hGlobal) } else { None }.unwrap_or_default();
        ReleaseStgMedium(&mut m);
        let Some((count, list)) = list.split_first_chunk::<4>() else { return out };
        for (i, e) in list.as_chunks::<{ size_of::<FILEDESCRIPTORW>() }>().0.iter().take((u32::from_le_bytes(*count) as usize).min(50)).enumerate() {
            let e = std::ptr::read_unaligned(e.as_ptr() as *const FILEDESCRIPTORW);
            let name = e.cFileName;
            let name = harbor_core::tools::file_name(&harbor_platform::util::text(&name));
            // A link comes as a file as well, but is wanted as text.
            if e.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 && e.dwFlags & FD_ATTRIBUTES.0 as u32 != 0 || name.to_lowercase().ends_with(".url") {
                continue;
            }
            let want = FORMATETC { lindex: i as i32, tymed: (TYMED_HGLOBAL.0 | TYMED_ISTREAM.0) as u32, ..format(named(CFSTR_FILECONTENTS)) };
            let Ok(mut m) = d.GetData(&want) else { continue };
            let bytes = match m.tymed as i32 {
                t if t == TYMED_HGLOBAL.0 => memory(m.u.hGlobal).map(|mut b| {
                    // Memory comes in larger pieces than was asked for.
                    if e.dwFlags & FD_FILESIZE.0 as u32 != 0 && e.nFileSizeHigh == 0 {
                        b.truncate(e.nFileSizeLow as usize);
                    }
                    b
                }),
                t if t == TYMED_ISTREAM.0 => m.u.pstm.as_ref().and_then(|s| stream(s)),
                _ => None,
            };
            ReleaseStgMedium(&mut m);
            out.extend(bytes.filter(|b| !b.is_empty()).and_then(|b| store(to, &name, &b)));
        }
    }
    out
}
/// Never over another one of the same name.
fn store(dir: &Path, name: &str, bytes: &[u8]) -> Option<String> {
    std::fs::create_dir_all(dir).ok()?;
    let (stem, end) = name.rsplit_once('.').map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    for n in 1..1000 {
        let p = dir.join(if n == 1 { name.to_string() } else { format!("{stem} ({n}){end}") });
        match std::fs::File::create_new(&p) {
            Ok(mut f) => {
                if f.write_all(bytes).is_err() {
                    drop(f);
                    let _ = std::fs::remove_file(&p);
                    return None;
                }
                let p = p.to_string_lossy().into_owned();
                // From elsewhere, so Windows is to be as careful with it as with a download.
                let _ = std::fs::write(format!("{p}:Zone.Identifier"), "[ZoneTransfer]\r\nZoneId=3\r\n");
                return Some(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return None,
        }
    }
    None
}
fn text(d: &IDataObject) -> Option<String> {
    unsafe {
        let mut m = d.GetData(&format(CF_UNICODETEXT)).ok()?;
        let s = if m.tymed == TYMED_HGLOBAL.0 as u32 { clipboard::text_in(m.u.hGlobal) } else { None };
        ReleaseStgMedium(&mut m);
        s
    }
}

impl Target {
    fn effect(&self) -> DROPEFFECT {
        if self.good.get() {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    }
}
impl Target {
    /// What the pointer says. Not every program lets its files be moved.
    fn hint(&self, allowed: DROPEFFECT) -> DROPEFFECT {
        if self.good.get() && OVER_BIN.load(Relaxed) && allowed.contains(DROPEFFECT_MOVE) {
            DROPEFFECT_MOVE
        } else {
            self.effect()
        }
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            let ok = !crate::take::OURS.load(Relaxed) && d.as_ref().is_some_and(|d| [CF_HDROP, CF_UNICODETEXT, named(CFSTR_FILEDESCRIPTORW)].iter().any(|f| d.QueryGetData(&format(*f)).is_ok()));
            self.good.set(ok);
            *out = self.effect();
            if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
                let _ = h.DragEnter(hwnd(self.win), d, &POINT { x: pt.x, y: pt.y }, self.effect());
            }
        }
        if self.good.get() {
            push(Ev::Drag(self.win, Some((pt.x, pt.y))));
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            let hint = self.hint(*out);
            *out = hint;
            if let Some(h) = &self.helper {
                let _ = h.DragOver(&POINT { x: pt.x, y: pt.y }, hint);
            }
        }
        if self.good.get() {
            push(Ev::Drag(self.win, Some((pt.x, pt.y))));
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if let Some(h) = &self.helper {
            unsafe {
                let _ = h.DragLeave();
            }
        }
        if self.good.get() {
            push(Ev::Drag(self.win, None));
        }
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        unsafe { *out = self.effect() };
        if let Some(d) = d.as_ref().filter(|_| self.good.get()) {
            if let Some(h) = &self.helper {
                unsafe {
                    let _ = h.Drop(d, &POINT { x: pt.x, y: pt.y }, self.effect());
                }
            }
            let mut f = files(d);
            if f.is_empty() && OVER_BAR.load(Relaxed) {
                f = loose(d, &place());
            }
            let t = if f.is_empty() { text(d) } else { None };
            push(Ev::Drop(self.win, f, t, (pt.x, pt.y)));
        }
        Ok(())
    }
}

/// Let things be dropped on a window.
pub fn accept(win: isize) {
    unsafe {
        let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let t: IDropTarget = Target { win, good: Cell::new(false), helper }.into();
        let _ = RegisterDragDrop(hwnd(win), &t);
    }
}
pub fn refuse(win: isize) {
    unsafe {
        let _ = RevokeDragDrop(hwnd(win));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Memory::{GlobalAlloc, GMEM_MOVEABLE};
    unsafe fn put(d: &IDataObject, f: FORMATETC, bytes: &[u8]) {
        unsafe {
            let g = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(g) as *mut u8, bytes.len());
            let _ = GlobalUnlock(g);
            d.SetData(&f, &STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: g }, ..Default::default() }, true).unwrap();
        }
    }
    /// As a browser hands over a picture.
    #[test]
    fn a_picture_from_a_page_becomes_a_file() {
        let dir = std::env::temp_dir().join(format!("harbor-shelf-{}", std::process::id()));
        for (name, kept) in [(r"..\..\cat.png", true), ("Page.url", false)] {
            unsafe {
                let _ = OleInitialize(None);
                let d: IDataObject = SHCreateDataObject(None, None, None).unwrap();
                let mut e = FILEDESCRIPTORW { dwFlags: FD_FILESIZE.0 as u32, nFileSizeLow: 5, ..Default::default() };
                let mut wide = [0u16; 260];
                name.encode_utf16().enumerate().for_each(|(i, c)| wide[i] = c);
                e.cFileName = wide;
                let raw = std::slice::from_raw_parts(&e as *const _ as *const u8, size_of::<FILEDESCRIPTORW>());
                put(&d, format(named(CFSTR_FILEDESCRIPTORW)), &[&1u32.to_le_bytes()[..], raw].concat());
                put(&d, FORMATETC { lindex: 0, ..format(named(CFSTR_FILECONTENTS)) }, b"meows");
                for want in ["cat.png", "cat (2).png"].iter().filter(|_| kept) {
                    let v = loose(&d, &dir);
                    assert_eq!(v, [dir.join(want).to_string_lossy()]);
                    assert_eq!(std::fs::read(&v[0]).unwrap(), b"meows");
                }
                assert!(kept || loose(&d, &dir).is_empty());
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
