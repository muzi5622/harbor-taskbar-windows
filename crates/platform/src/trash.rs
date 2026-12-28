//! The Recycle Bin.
use crate::apps::{wait_loop, Source};
use crate::image::{self, Pixels};
use crate::Post;
use windows::core::*;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

/// How many things are in it, on all drives. Slow with many of them.
pub fn count() -> Option<u64> {
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(None, &mut i).ok()? };
    Some(i.i64NumItems.max(0) as u64)
}
pub fn open() -> bool {
    crate::util::run("shell:RecycleBinFolder", "", false)
}
/// Windows asks first, and shows how far it is.
pub fn empty() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // Also an error when the answer was no.
        let _ = SHEmptyRecycleBinW(None, None, 0);
        CoUninitialize();
    }
}
/// Put files into it, on a thread of its own. Windows asks before anything that cannot go there is deleted for good.
pub fn throw(files: Vec<String>) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = recycle(&files);
        CoUninitialize();
    });
}
fn recycle(files: &[String]) -> Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD)?;
        for f in files {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(f.as_str()), None)?;
            op.DeleteItem(&item, None)?;
        }
        op.PerformOperations()
    }
}
pub fn icon(full: bool, px: i32) -> Option<Pixels> {
    unsafe {
        let mut i = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
        SHGetStockIconInfo(if full { SIID_RECYCLERFULL } else { SIID_RECYCLER }, SHGSI_ICONLOCATION, &mut i).ok()?;
        let (path, index) = (i.szPath, i.iIcon);
        let mut h = HICON::default();
        SHDefExtractIconW(PCWSTR(path.as_ptr()), index, 0, Some(&mut h), None, px as u32).ok().ok()?;
        let p = image::from_hicon(h);
        let _ = DestroyIcon(h);
        p.map(image::trim)
    }
}
/// Reports whenever something is thrown away or taken out; sleeps in between.
pub fn watch(post: Post<()>) {
    const FIXED: u32 = 3;
    crate::util::thread("trash-watch", move || {
        let drives = ('A'..='Z').map(|d| format!("{d}:\\")).filter(|d| unsafe { GetDriveTypeW(&HSTRING::from(d.as_str())) } == FIXED);
        let sources = drives.filter_map(|d| Source::dir(std::path::Path::new(&format!("{d}$Recycle.Bin")), true)).collect();
        wait_loop(sources, None, post);
    });
}

#[cfg(test)]
mod tests {
    /// Leaves its own file in the Recycle Bin.
    #[test]
    #[ignore]
    fn a_file_goes_into_it() {
        let f = std::env::temp_dir().join("harbor-trash-test.txt");
        std::fs::write(&f, "a test of Harbor").unwrap();
        let before = super::count().unwrap();
        unsafe {
            let _ = super::CoInitializeEx(None, super::COINIT_APARTMENTTHREADED);
        }
        super::recycle(&[f.to_string_lossy().into_owned()]).unwrap();
        assert!(!f.exists());
        assert_eq!(super::count().unwrap(), before + 1);
    }
    #[test]
    fn it_can_be_counted_and_drawn() {
        assert!(super::count().is_some());
        assert!(super::icon(false, 64).is_some() && super::icon(true, 64).is_some());
    }
}
