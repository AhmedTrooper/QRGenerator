use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::PathBuf;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

/// Strict RFC 3986 unreserved characters only (`A-Z a-z 0-9 - . _ ~`).
/// Everything else (spaces, Unicode, brackets, parentheses, `#`, `?`, `%`) is percent-encoded
/// so mobile QR scanners always recognize the generated HTTP URL cleanly.
const PATH_SEGMENT_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Discovers candidate local IPv4 addresses sorted with the primary LAN IP first.
pub fn discover_lan_ips() -> Vec<String> {
    let mut ordered = Vec::new();
    let mut seen = BTreeSet::new();

    if let Some(primary) = probe_primary_lan_ip() {
        let s = primary.to_string();
        if seen.insert(s.clone()) {
            ordered.push(s);
        }
    }

    let mut secondary = read_linux_interface_ipv4s();
    secondary.sort_by_key(|ip| (lan_ip_priority(*ip), ip.octets()));
    for ip in secondary {
        let s = ip.to_string();
        if seen.insert(s.clone()) {
            ordered.push(s);
        }
    }

    if !seen.contains("127.0.0.1") {
        ordered.push("127.0.0.1".to_string());
    }

    ordered
}

/// Returns the best single LAN IPv4 address for mobile devices on the same network.
pub fn primary_lan_ip() -> String {
    discover_lan_ips()
        .into_iter()
        .next()
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

/// Lower score = higher priority when picking a LAN address for mobile phones.
pub fn lan_ip_priority(ip: Ipv4Addr) -> u8 {
    let [a, b, c, d] = ip.octets();
    if ip.is_loopback() {
        return 250;
    }
    // Deprioritize common virtual bridge / libvirt / docker / WSL gateways.
    if (a == 192 && b == 168 && c == 122 && d == 1)
        || (a == 172 && (16..=31).contains(&b) && d == 1)
        || (a == 100 && (64..=127).contains(&b))
    {
        return 40;
    }
    if a == 192 && b == 168 {
        return 0;
    }
    if a == 10 {
        return 10;
    }
    if a == 172 && (16..=31).contains(&b) {
        return 20;
    }
    30
}

fn probe_primary_lan_ip() -> Option<Ipv4Addr> {
    for target in [
        "8.8.8.8:80",
        "1.1.1.1:80",
        "192.168.1.1:80",
        "192.168.0.1:80",
        "10.0.0.1:80",
    ] {
        let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else {
            continue;
        };
        if socket.connect(target).is_err() {
            continue;
        }
        if let Ok(local_addr) = socket.local_addr()
            && let IpAddr::V4(ipv4) = local_addr.ip()
            && !ipv4.is_loopback()
            && !ipv4.is_unspecified()
        {
            return Some(ipv4);
        }
    }
    None
}

fn read_linux_interface_ipv4s() -> Vec<Ipv4Addr> {
    let mut ips = Vec::new();
    let Ok(content) = std::fs::read_to_string("/proc/net/fib_trie") else {
        return ips;
    };

    let mut last_candidate: Option<Ipv4Addr> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("|-- ") {
            last_candidate = rest.parse::<Ipv4Addr>().ok();
        } else if trimmed.starts_with("/32 host LOCAL")
            && let Some(ip) = last_candidate.take()
            && !ip.is_loopback()
            && !ip.is_unspecified()
            && !ip.is_multicast()
            && !ip.is_link_local()
        {
            ips.push(ip);
        }
    }
    ips
}

/// Parses file paths or `file://` URIs pasted from a file manager clipboard.
pub fn parse_clipboard_paths(raw: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let unquoted = trimmed
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| {
                trimmed
                    .strip_prefix('\'')
                    .and_then(|s| s.strip_suffix('\''))
            })
            .unwrap_or(trimmed);

        let candidate = if let Some(uri_rest) = unquoted
            .strip_prefix("file://localhost")
            .or_else(|| unquoted.strip_prefix("file://"))
        {
            let decoded = percent_decode_str(uri_rest).decode_utf8_lossy();
            let normalized = normalize_file_uri_path(&decoded);
            PathBuf::from(normalized)
        } else if let Some(after_tilde) = unquoted.strip_prefix("~/") {
            let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
            else {
                continue;
            };
            PathBuf::from(home).join(after_tilde)
        } else {
            PathBuf::from(unquoted)
        };

        if candidate.exists() && seen.insert(candidate.clone()) {
            out.push(candidate);
        }
    }

    out
}

fn normalize_file_uri_path(decoded: &str) -> String {
    let bytes = decoded.as_bytes();
    // Convert `/C:/Users/...` (Windows file URI) to `C:/Users/...`.
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        decoded[1..].to_string()
    } else {
        decoded.to_string()
    }
}

/// Builds the base HTTP URL for the local Axum streaming server.
pub fn server_base_url(ip: &str, port: u16) -> String {
    format!("http://{ip}:{port}")
}

/// Builds a mobile-scannable HTTP stream/download URL for a shared file token.
pub fn file_stream_url(
    ip: &str,
    port: u16,
    token: &str,
    filename: &str,
    force_download: bool,
) -> String {
    let encoded_name = utf8_percent_encode(filename, PATH_SEGMENT_ENCODE_SET).to_string();
    let base = server_base_url(ip, port);
    if force_download {
        format!("{base}/f/{token}/{encoded_name}?download=1")
    } else {
        format!("{base}/f/{token}/{encoded_name}")
    }
}

/// Builds a mobile-scannable HTTP plain-text URL for a shared text token.
pub fn text_stream_url(ip: &str, port: u16, token: &str) -> String {
    format!("{}/t/{token}", server_base_url(ip, port))
}

/// Formats a byte count into a human-friendly unit string.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit_idx = 0;
    while value >= 1024.0 && unit_idx + 1 < UNITS.len() {
        value /= 1024.0;
        unit_idx += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit_idx])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit_idx])
    } else {
        format!("{value:.2} {}", UNITS[unit_idx])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes_cleanly() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.00 KB");
        assert_eq!(format_bytes(15 * 1024 * 1024), "15.0 MB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn builds_strict_ascii_encoded_file_and_text_urls() {
        let stream_url =
            file_stream_url("192.168.1.25", 7878, "tok123", "my movie [4k].mp4", false);
        assert_eq!(
            stream_url,
            "http://192.168.1.25:7878/f/tok123/my%20movie%20%5B4k%5D.mp4"
        );
        assert!(stream_url.is_ascii());

        let unicode_url = file_stream_url("192.168.1.25", 7878, "tok123", "বাংলা notes?.txt", true);
        assert!(unicode_url.is_ascii());
        assert!(unicode_url.ends_with(".txt?download=1"));

        assert_eq!(
            text_stream_url("192.168.1.25", 7878, "abc"),
            "http://192.168.1.25:7878/t/abc"
        );
    }

    #[test]
    fn ranks_real_lan_ips_ahead_of_virtual_bridges() {
        let wifi = Ipv4Addr::new(192, 168, 0, 191);
        let corp = Ipv4Addr::new(10, 0, 12, 4);
        let docker = Ipv4Addr::new(172, 17, 0, 1);
        let libvirt = Ipv4Addr::new(192, 168, 122, 1);
        let loopback = Ipv4Addr::new(127, 0, 0, 1);

        assert!(lan_ip_priority(wifi) < lan_ip_priority(corp));
        assert!(lan_ip_priority(corp) < lan_ip_priority(docker));
        assert!(lan_ip_priority(docker) == lan_ip_priority(libvirt));
        assert!(lan_ip_priority(libvirt) < lan_ip_priority(loopback));
    }

    #[test]
    fn parses_file_uris_and_plain_clipboard_paths() {
        let tmp_dir = std::env::temp_dir();
        let tmp_file = tmp_dir.join(format!("qrgenerator path test {}.txt", std::process::id()));
        std::fs::write(&tmp_file, b"ok").expect("create temp file");

        let tmp_str = tmp_file.to_string_lossy();
        let encoded = utf8_percent_encode(tmp_str.as_ref(), NON_ALPHANUMERIC).to_string();
        let raw = format!(
            "# comment\n\"{}\"\nfile:///{}\n/definitely/missing/file.bin\n",
            tmp_file.display(),
            encoded.trim_start_matches("%2F")
        );
        let parsed = parse_clipboard_paths(&raw);
        assert_eq!(parsed, vec![tmp_file.clone()]);

        let _ = std::fs::remove_file(&tmp_file);
    }

    #[test]
    fn discovers_at_least_one_ip() {
        let ips = discover_lan_ips();
        assert!(!ips.is_empty());
        assert!(ips.iter().any(|ip| ip == "127.0.0.1"));
    }
}
