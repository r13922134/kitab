// SPDX-License-Identifier: AGPL-3.0-or-later

//! Fetch a picture a Markdown file shows from the web, when the reader has
//! allowed it (GitHub #241). Asked for with the system's curl, as the update
//! check is; it is handed back in memory and never written to disk.

use std::io::Read;

/// The largest picture fetched.
const MAX_BYTES: u64 = 20 << 20;

const AGENT: &str = concat!(
    "User-Agent: KitabReader/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/t21dev/kitab)"
);

/// The address a picture is asked for at: always https (an `http://` one is
/// asked for over https too), with spaces and other unsafe characters
/// escaped. `None` for anything that isn't a web address.
pub fn address(src: &str) -> Option<String> {
    let src = src.trim();
    let at = src.find("://")?;
    let scheme = &src[..at];
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    // A page's fragment is never sent.
    let rest = src[at + 3..].split('#').next().unwrap_or_default();
    if rest.is_empty() || rest.starts_with('/') {
        return None;
    }
    let mut out = String::from("https://");
    for b in rest.bytes() {
        if b.is_ascii_graphic() && !matches!(b, b'"' | b'<' | b'>' | b'\\' | b'^' | b'`') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    Some(out)
}

/// The picture at `src`. Blocks for up to 30 s: call it off the UI thread.
pub fn fetch(src: &str) -> Option<Vec<u8>> {
    let url = address(src)?;
    let mut cmd = std::process::Command::new(crate::update::curl());
    // First, so a .curlrc can't add cookies or logins to the request.
    cmd.arg("--disable")
        .args([
            "--silent",
            "--fail",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            // The address as it is: no [1-9] or {a,b} ranges.
            "--globoff",
            "--connect-timeout",
            "10",
            "--max-time",
            "30",
            "--max-filesize",
        ])
        .arg(MAX_BYTES.to_string())
        .args(["-H", AGENT, "--url", &url])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    let mut bytes = Vec::new();
    // Older curls only know a file is too large when its server says so.
    let read = child
        .stdout
        .take()
        .map(|out| out.take(MAX_BYTES + 1).read_to_end(&mut bytes));
    if bytes.len() as u64 > MAX_BYTES {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let done = child.wait().ok()?.success();
    (done && matches!(read, Some(Ok(_))) && !bytes.is_empty()).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_asked_for_over_https() {
        let is = |src: &str, want: Option<&str>| assert_eq!(address(src).as_deref(), want, "{src}");
        is("https://a.org/b.png?x=1", Some("https://a.org/b.png?x=1"));
        is("HTTP://a.org/b.png#top", Some("https://a.org/b.png"));
        is(
            "https://a.org/my picture é.png",
            Some("https://a.org/my%20picture%20%C3%A9.png"),
        );
        // One argument, whatever is in it.
        is(
            "https://a.org/\n--output x",
            Some("https://a.org/%0A--output%20x"),
        );
        for not_web in [
            "file:///c:/a.png",
            "ftp://a.org/a.png",
            "a.png",
            "https://",
            "",
        ] {
            is(not_web, None);
        }
        assert!(address("https:///etc/passwd").is_none());
    }
}
