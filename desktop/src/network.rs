use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};

use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};

/// Characters to percent-encode in URL path segments.
const PATH_SEGMENT_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}')
    .add(b'/')
    .add(b'\\')
    .add(b'&')
    .add(b'+');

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

    for ip in read_linux_interface_ipv4s() {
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

fn probe_primary_lan_ip() -> Option<Ipv4Addr> {
    for target in ["8.8.8.8:80", "1.1.1.1:80", "192.168.1.1:80", "10.0.0.1:80"] {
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
    fn builds_encoded_file_and_text_urls() {
        let stream_url =
            file_stream_url("192.168.1.25", 7878, "tok123", "my movie (4k).mp4", false);
        assert_eq!(
            stream_url,
            "http://192.168.1.25:7878/f/tok123/my%20movie%20(4k).mp4"
        );

        let dl_url = file_stream_url("192.168.1.25", 7878, "tok123", "notes?.txt", true);
        assert_eq!(
            dl_url,
            "http://192.168.1.25:7878/f/tok123/notes%3F.txt?download=1"
        );

        assert_eq!(
            text_stream_url("192.168.1.25", 7878, "abc"),
            "http://192.168.1.25:7878/t/abc"
        );
    }

    #[test]
    fn discovers_at_least_one_ip() {
        let ips = discover_lan_ips();
        assert!(!ips.is_empty());
        assert!(ips.iter().any(|ip| ip == "127.0.0.1"));
    }
}
