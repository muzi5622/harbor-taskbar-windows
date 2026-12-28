//! Small conversions for working with files and text between Windows and Linux. Nothing leaves the computer.
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    ToWsl,
    ToWindows,
    Base64,
    FromBase64,
    Url,
    FromUrl,
    Hex,
    FromHex,
    Defang,
    Refang,
    Jwt,
    Sha256,
}

impl Tool {
    /// `None`: this text is not what the tool is for. `Sha256` is left to Windows.
    pub fn apply(self, text: &str) -> Option<String> {
        let t = text.trim();
        if t.is_empty() {
            return None;
        }
        match self {
            Tool::ToWsl => {
                let all: Option<Vec<_>> = t.lines().map(|l| to_wsl(l.trim().trim_matches('"')).map(|p| quote(&p))).collect();
                all.map(|v| v.join(" "))
            }
            Tool::ToWindows => to_windows(t.trim_matches(['\'', '"'])),
            Tool::Base64 => Some(base64(text.as_bytes())),
            Tool::FromBase64 => String::from_utf8(from_base64(t)?).ok(),
            Tool::Url => Some(text.bytes().fold(String::new(), |mut s, b| {
                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    s.push(b as char);
                } else {
                    let _ = write!(s, "%{b:02X}");
                }
                s
            })),
            Tool::FromUrl => from_url(t),
            Tool::Hex => Some(text.bytes().map(|b| format!("{b:02x}")).collect()),
            Tool::FromHex => from_hex(t),
            Tool::Defang => Some(t.replace("http", "hxxp").replace('.', "[.]").replace("://", "[://]")),
            Tool::Refang => Some(t.replace("hxxp", "http").replace("[.]", ".").replace("(.)", ".").replace("[://]", "://").replace("[:]", ":")),
            Tool::Jwt => jwt(t),
            Tool::Sha256 => None,
        }
    }
}

/// `C:\Users\me` is `/mnt/c/Users/me` in WSL, and what is inside of WSL has its own path there.
pub fn to_wsl(path: &str) -> Option<String> {
    let p = path.strip_prefix(r"\\?\").unwrap_or(path).replace('\\', "/");
    let b = p.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/' {
        let rest = p[3..].trim_end_matches('/');
        let drive = (b[0] as char).to_ascii_lowercase();
        return Some(if rest.is_empty() { format!("/mnt/{drive}") } else { format!("/mnt/{drive}/{rest}") });
    }
    let (host, rest) = p.strip_prefix("//")?.split_once('/')?;
    if !["wsl.localhost", "wsl$"].iter().any(|h| host.eq_ignore_ascii_case(h)) {
        return None;
    }
    let inside = rest.split_once('/').map_or("", |(_, r)| r).trim_end_matches('/');
    Some(format!("/{inside}"))
}
pub fn to_windows(path: &str) -> Option<String> {
    let mut rest = path.strip_prefix("/mnt/")?.chars();
    let drive = rest.next().filter(char::is_ascii_alphabetic)?.to_ascii_uppercase();
    let rest = rest.as_str();
    (rest.is_empty() || rest.starts_with('/')).then(|| format!("{drive}:\\{}", rest.trim_start_matches('/').replace('/', "\\")))
}
/// For a shell: as it is where nothing in it means anything there, otherwise between quotes.
pub fn quote(path: &str) -> String {
    if path.chars().all(|c| c.is_alphanumeric() || "/._-+,:@%=".contains(c)) {
        path.into()
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}
/// What dropped files are called in WSL, ready to be pasted after a command. `None` if one of them cannot be reached there.
pub fn wsl_line(files: &[String]) -> Option<String> {
    let all: Option<Vec<_>> = files.iter().map(|f| to_wsl(f).map(|p| quote(&p))).collect();
    all.filter(|v| !v.is_empty()).map(|v| v.join(" "))
}

/// A name another program gave a file, made fit for a file of ours: no folders, and nothing Windows would trip over.
pub fn file_name(s: &str) -> String {
    let last = s.rsplit(['\\', '/']).next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).take(120).collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let stem = clean.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit());
    match clean {
        "" => "file".into(),
        c if device => format!("_{c}"),
        c => c.into(),
    }
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn base64(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            s.push(if i <= c.len() { DIGITS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}
/// Both alphabets, with or without the end filled up, and over several lines.
fn from_base64(s: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let end = clean.iter().rposition(|b| *b != b'=').map_or(0, |i| i + 1);
    if end == 0 || clean.len() - end > 2 || end % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(end * 3 / 4);
    for c in clean[..end].chunks(4) {
        let mut n = 0u32;
        for b in c {
            let b = match b {
                b'-' => b'+',
                b'_' => b'/',
                b => *b,
            };
            n = n << 6 | DIGITS.iter().position(|d| *d == b)? as u32;
        }
        n <<= 6 * (4 - c.len());
        out.extend_from_slice(&n.to_be_bytes()[1..c.len()]);
    }
    Some(out)
}
fn nibbles(a: u8, b: u8) -> Option<u8> {
    Some(((a as char).to_digit(16)? << 4 | (b as char).to_digit(16)?) as u8)
}
fn from_url(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        match b[i] {
            b'%' => {
                out.push(nibbles(*b.get(i + 1)?, *b.get(i + 2)?)?);
                i += 2;
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}
fn from_hex(s: &str) -> Option<String> {
    let clean: Vec<u8> = s.replace("0x", "").replace("\\x", "").bytes().filter(|b| !b.is_ascii_whitespace() && !b":,-".contains(b)).collect();
    if clean.is_empty() || clean.len() % 2 == 1 {
        return None;
    }
    String::from_utf8(clean.chunks(2).map(|c| nibbles(c[0], c[1])).collect::<Option<Vec<_>>>()?).ok()
}
/// What a token says. Whether its signature is right is not looked at.
fn jwt(s: &str) -> Option<String> {
    let s = s.strip_prefix("Bearer ").unwrap_or(s);
    let mut parts = s.split('.');
    let mut part = || serde_json::from_slice::<serde_json::Value>(&from_base64(parts.next()?)?).ok().filter(|v| v.is_object());
    let (head, body) = (part()?, part()?);
    Some(format!("{head:#}\n{body:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_go_both_ways() {
        for (win, wsl) in [(r"C:\Users\me\a.txt", "/mnt/c/Users/me/a.txt"), (r"D:\", "/mnt/d"), (r"\\?\C:\x", "/mnt/c/x")] {
            assert_eq!(to_wsl(win).as_deref(), Some(wsl));
        }
        assert_eq!(to_wsl(r"\\wsl.localhost\kali-linux\home\kali\a").as_deref(), Some("/home/kali/a"));
        assert_eq!(to_wsl(r"\\wsl$\kali-linux").as_deref(), Some("/"));
        assert_eq!((to_wsl(r"\\server\share\a"), to_wsl("notes.txt"), to_wsl("C:a")), (None, None, None));
        assert_eq!(to_windows("/mnt/c/Users/me").as_deref(), Some(r"C:\Users\me"));
        assert_eq!((to_windows("/mnt/d").as_deref(), to_windows("/mnt/wsl/x"), to_windows("/home")), (Some(r"D:\"), None, None));
    }
    #[test]
    fn a_shell_takes_the_line_as_it_is() {
        let files = [r"C:\My Files\it's.txt".to_string(), r"C:\a.txt".into(), r"C:\$(id).txt".into()];
        assert_eq!(wsl_line(&files).unwrap(), r"'/mnt/c/My Files/it'\''s.txt' /mnt/c/a.txt '/mnt/c/$(id).txt'");
        assert_eq!(wsl_line(&[]), None);
        assert_eq!(wsl_line(&[r"C:\a".into(), r"\\server\b".into()]), None);
        assert_eq!(Tool::ToWsl.apply("\"C:\\a b\"").unwrap(), "'/mnt/c/a b'");
    }
    #[test]
    fn names_stay_in_their_folder() {
        for (from, to) in [
            ("cat.png", "cat.png"),
            (r"..\..\evil.exe", "evil.exe"),
            ("a/b/c.jpg", "c.jpg"),
            ("..", "file"),
            ("", "file"),
            ("a.png:x", "a.pngx"),
            ("nul.txt", "_nul.txt"),
            ("com1", "_com1"),
            ("x. .", "x"),
        ] {
            assert_eq!(file_name(from), to, "{from}");
        }
    }
    #[test]
    fn encodings_come_back() {
        for t in ["a", "ab", "abc", "zażółć 🔑 a+b&c=d"] {
            for (there, back) in [(Tool::Base64, Tool::FromBase64), (Tool::Url, Tool::FromUrl), (Tool::Hex, Tool::FromHex)] {
                assert_eq!(back.apply(&there.apply(t).unwrap()).as_deref(), Some(t), "{there:?}");
            }
        }
        assert_eq!(Tool::Base64.apply("ab").unwrap(), "YWI=");
        assert_eq!(Tool::FromHex.apply("68:69").unwrap(), "hi");
        for (tool, bad) in [
            (Tool::FromBase64, "a"),
            (Tool::FromBase64, "====="),
            (Tool::FromBase64, "/w=="),
            (Tool::FromUrl, "%é"),
            (Tool::FromUrl, "%4"),
            (Tool::FromHex, "abc"),
            (Tool::FromHex, "zz"),
            (Tool::Jwt, "a.b.c"),
            (Tool::Base64, " "),
        ] {
            assert_eq!(tool.apply(bad), None, "{tool:?} {bad}");
        }
    }
    #[test]
    fn tokens_and_links() {
        let said = Tool::Jwt.apply("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjMifQ.x").unwrap();
        assert!(said.contains(r#""alg": "HS256""#) && said.contains(r#""sub": "123""#));
        let bad = "http://evil.example/a";
        assert_eq!(Tool::Defang.apply(bad).unwrap(), "hxxp[://]evil[.]example/a");
        assert_eq!(Tool::Refang.apply("hxxp[://]evil[.]example/a").unwrap(), bad);
    }
}
