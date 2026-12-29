//! Connecting headphones and speakers that are paired. Windows has no function for it, but the driver of Bluetooth sound
//! takes the same request that the *Connect* button in its settings makes.
use std::collections::BTreeSet;
use windows::core::*;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToGUID;
use windows::Win32::System::Com::*;

/// What belongs to one device has the same one of these, whichever part of Windows is asked.
const CONTAINER: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
const BT_AUDIO: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
const RECONNECT: u32 = 0;
const DISCONNECT: u32 = 1;

/// The drivers behind all that makes or takes sound, also while it is not connected.
fn drivers() -> Result<Vec<(GUID, IKsControl)>> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = e.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))?;
        let one = |i| -> Result<(GUID, IKsControl)> {
            let d = all.Item(i)?;
            let id = PropVariantToGUID(&d.OpenPropertyStore(STGM_READ)?.GetValue(&CONTAINER)?)?;
            let other = d.Activate::<IDeviceTopology>(CLSCTX_ALL, None)?.GetConnector(0)?.GetConnectedTo()?;
            let path = other.cast::<IPart>()?.GetTopologyObject()?.GetDeviceId()?;
            let driver = e.GetDevice(path);
            CoTaskMemFree(Some(path.0 as _));
            let c = driver?.Activate::<IKsControl>(CLSCTX_ALL, None)?;
            // Only the driver for Bluetooth knows this one.
            supports(&c)?;
            Ok((id, c))
        };
        Ok((0..all.GetCount()?).filter_map(|i| one(i).ok()).collect())
    }
}
fn property(id: u32, flags: u32) -> KSIDENTIFIER {
    KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: BT_AUDIO, Id: id, Flags: flags } } }
}
fn supports(c: &IKsControl) -> Result<()> {
    let (mut can, mut n) = (0u32, 0);
    unsafe { c.KsProperty(&property(RECONNECT, KSPROPERTY_TYPE_BASICSUPPORT), size_of::<KSIDENTIFIER>() as u32, &mut can as *mut _ as _, 4, &mut n) }
}

/// Everything that can be connected this way.
pub fn known() -> BTreeSet<String> {
    drivers().unwrap_or_default().into_iter().map(|(id, _)| format!("{id:?}")).collect()
}
/// Only asks: whether it works out shows a few seconds later.
pub fn connect(container: &str, on: bool) -> bool {
    let p = property(if on { RECONNECT } else { DISCONNECT }, KSPROPERTY_TYPE_GET);
    let mut any = false;
    for (id, c) in drivers().unwrap_or_default() {
        if format!("{id:?}") == container {
            let mut n = 0;
            any |= unsafe { c.KsProperty(&p, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut n) }.is_ok();
        }
    }
    any
}
