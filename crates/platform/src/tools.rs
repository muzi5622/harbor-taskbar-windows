//! The addresses of this computer, and what files amount to.
use std::io::Read;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows::Win32::Security::Cryptography::*;

/// The IPv4 addresses of what is connected, each with the name of its connection.
pub fn addresses() -> Vec<(String, String)> {
    let mut size = 16 * 1024u32;
    let mut out = vec![];
    for _ in 0..3 {
        // In words of eight bytes, because the entries want to be aligned.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let first = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        match unsafe { GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(first), &mut size) } {
            0 => {}
            // ERROR_BUFFER_OVERFLOW: `size` says now how much it takes.
            111 => continue,
            _ => return out,
        }
        let mut at = first as *const IP_ADAPTER_ADDRESSES_LH;
        while let Some(a) = unsafe { at.as_ref() } {
            at = a.Next;
            if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let name = unsafe { a.FriendlyName.to_string() }.unwrap_or_default();
            let mut unicast = a.FirstUnicastAddress as *const IP_ADAPTER_UNICAST_ADDRESS_LH;
            while let Some(u) = unsafe { unicast.as_ref() } {
                unicast = u.Next;
                let s = u.Address.lpSockaddr as *const SOCKADDR_IN;
                if !s.is_null() && u.Address.iSockaddrLength as usize >= size_of::<SOCKADDR_IN>() {
                    let ip = std::net::Ipv4Addr::from(unsafe { std::ptr::read_unaligned(s).sin_addr.S_un.S_addr }.to_ne_bytes());
                    out.push((name.clone(), ip.to_string()));
                }
            }
        }
        break;
    }
    // Those Windows makes up when nobody gives it one are of no use.
    out.retain(|x| !x.1.starts_with("169.254."));
    out
}

struct Sum(BCRYPT_HASH_HANDLE);
impl Drop for Sum {
    fn drop(&mut self) {
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}
/// SHA-256 of a file of any size, a piece at a time.
pub fn hash_file(path: &str) -> std::io::Result<String> {
    let fail = || std::io::Error::other("BCrypt");
    let mut f = std::fs::File::open(path)?;
    let mut h = BCRYPT_HASH_HANDLE::default();
    unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0) }.ok().map_err(|_| fail())?;
    let h = Sum(h);
    let mut buf = vec![0u8; 1 << 18];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        unsafe { BCryptHashData(h.0, &buf[..n], 0) }.ok().map_err(|_| fail())?;
    }
    let mut sum = [0u8; 32];
    unsafe { BCryptFinishHash(h.0, &mut sum, 0) }.ok().map_err(|_| fail())?;
    Ok(sum.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_amounts_to_the_same_as_its_bytes() {
        let p = std::env::temp_dir().join(format!("harbor-hash-{}", std::process::id()));
        let b = vec![7u8; (1 << 18) + 5];
        std::fs::write(&p, &b).unwrap();
        let sum = super::hash_file(&p.to_string_lossy());
        std::fs::remove_file(&p).unwrap();
        assert_eq!(sum.unwrap(), crate::util::sha256(&b));
        assert!(super::hash_file("Z:\\not\\there").is_err());
    }
    #[test]
    fn addresses_are_addresses() {
        assert!(super::addresses().iter().all(|a| a.1.parse::<std::net::Ipv4Addr>().is_ok_and(|i| !i.is_loopback())));
    }
}
