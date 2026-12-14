//! Which addresses a read-later fetch may connect to, and the DNS step that
//! produces the one it will connect to.
//!
//! The URL is typed by the user (or pasted from anywhere), so its host is
//! attacker-influenced: `http://169.254.169.254/`, `http://localhost:11434/`
//! and a public name whose A record says `10.0.0.1` all point the host's
//! network stack at something that is not "the web". Every hop resolves its
//! host here, refuses a non-public answer, and the client is then told to
//! connect to **that** address only, so a second lookup cannot answer
//! differently (DNS rebinding).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::mpsc;
use std::time::Duration;

use reqwest::Url;

/// What a fetch is allowed to reach.
#[derive(Debug, Clone, Copy)]
pub(super) struct FetchPolicy {
    /// Test servers listen on loopback, so the tests need one door. It admits
    /// loopback **only** (never RFC 1918, link-local, ...), which keeps a
    /// "redirect to a private address is refused" test meaningful.
    #[cfg_attr(not(test), allow(dead_code))]
    allow_private: bool,
}

impl FetchPolicy {
    /// The only policy production code uses.
    pub(super) const STRICT: Self = Self {
        allow_private: false,
    };

    /// Admits loopback. Exists only in test builds: there is no runtime
    /// switch, config key or environment variable that reaches it.
    #[cfg(test)]
    pub(super) const fn permissive() -> Self {
        Self {
            allow_private: true,
        }
    }

    fn permits(self, ip: IpAddr) -> bool {
        #[cfg(test)]
        if self.allow_private && canonical(ip).is_loopback() {
            return true;
        }
        is_public(ip)
    }
}

/// Whether `ip` is an address on the public internet.
///
/// Hand-rolled because `IpAddr::is_global` is still unstable. An IPv6 address
/// that wraps an IPv4 one (`::ffff:127.0.0.1`, `64:ff9b::/96`, `2002::/16`) is
/// judged as the IPv4 address it carries, so the wrapper cannot launder it.
pub(super) fn is_public(ip: IpAddr) -> bool {
    match canonical(ip) {
        IpAddr::V4(v4) => v4_is_public(v4),
        IpAddr::V6(v6) => v6_is_public(v6),
    }
}

/// Unwrap an IPv6 address that embeds an IPv4 one.
fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => embedded_v4(v6).map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

fn embedded_v4(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    if let Some(v4) = v6.to_ipv4_mapped() {
        return Some(v4);
    }
    let s = v6.segments();
    let v4_of = |hi: u16, lo: u16| {
        let [a, b] = hi.to_be_bytes();
        let [c, d] = lo.to_be_bytes();
        Ipv4Addr::new(a, b, c, d)
    };
    // IPv4-compatible `::a.b.c.d` (deprecated, but still parsed). `::` and
    // `::1` are left to the IPv6 rules.
    if s[..6].iter().all(|&x| x == 0) && !v6.is_unspecified() && !v6.is_loopback() {
        return Some(v4_of(s[6], s[7]));
    }
    // NAT64 well-known prefix `64:ff9b::/96`.
    if s[0] == 0x64 && s[1] == 0xff9b && s[2..6].iter().all(|&x| x == 0) {
        return Some(v4_of(s[6], s[7]));
    }
    // 6to4 `2002::/16` carries the IPv4 address in the next 32 bits.
    if s[0] == 0x2002 {
        return Some(v4_of(s[1], s[2]));
    }
    None
}

fn v4_is_public(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    let cgnat = o[0] == 100 && (o[1] & 0xc0) == 64; // 100.64.0.0/10
    let this_network = o[0] == 0; // 0.0.0.0/8
    let ietf_protocol = o[0] == 192 && o[1] == 0 && o[2] == 0; // 192.0.0.0/24
    let benchmarking = o[0] == 198 && (o[1] & 0xfe) == 18; // 198.18.0.0/15
    let reserved = o[0] >= 240; // 240.0.0.0/4, includes broadcast
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || cgnat
        || this_network
        || ietf_protocol
        || benchmarking
        || reserved)
}

fn v6_is_public(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    let unique_local = (s[0] & 0xfe00) == 0xfc00; // fc00::/7
    let link_local = (s[0] & 0xffc0) == 0xfe80; // fe80::/10
    let documentation = s[0] == 0x2001 && s[1] == 0x0db8; // 2001:db8::/32
    let site_local = (s[0] & 0xffc0) == 0xfec0; // fec0::/10, deprecated but still routable on some stacks
    let teredo = s[0] == 0x2001 && s[1] == 0; // 2001::/32, tunnels to an IPv4 the host never vetted
    let discard = s[0] == 0x0100 && s[1..4] == [0, 0, 0]; // 100::/64
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        || unique_local
        || link_local
        || documentation
        || site_local
        || teredo
        || discard)
}

/// Check the host of `url` and return what the client must be pinned to.
///
/// `Ok(None)`: the host is an IP literal, vetted here, and the client connects
/// to it directly. `Ok(Some((host, addr)))`: a name, resolved here, and the
/// client must be built with `resolve(host, addr)` so it never asks DNS again.
pub(super) fn vet(
    url: &Url,
    policy: FetchPolicy,
    budget: Duration,
) -> Result<Option<(String, SocketAddr)>, String> {
    let host = url
        .host_str()
        .ok_or_else(|| "url has no host".to_string())?;
    // `host_str` keeps the brackets of an IPv6 literal.
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return if policy.permits(ip) {
            Ok(None)
        } else {
            Err(format!("address `{ip}` blocked (not a public address)"))
        };
    }

    let port = url
        .port_or_known_default()
        .ok_or_else(|| "url has no port".to_string())?;
    let addrs = resolve(host, port, budget)?;
    if let Some(bad) = addrs.iter().find(|a| !policy.permits(a.ip())) {
        // One non-public answer refuses the host: a name that is half
        // internal is not one to talk to.
        return Err(format!(
            "host `{host}` blocked (resolves to non-public address {})",
            bad.ip()
        ));
    }
    let first = addrs
        .first()
        .ok_or_else(|| format!("host `{host}` did not resolve"))?;
    Ok(Some((host.to_string(), *first)))
}

/// `ToSocketAddrs` has no timeout, so it runs on its own thread and the
/// caller waits only as long as the fetch has left. A resolver that never
/// answers strands that one thread, not the fetch.
fn resolve(host: &str, port: u16, budget: Duration) -> Result<Vec<SocketAddr>, String> {
    let (tx, rx) = mpsc::channel();
    let name = host.to_string();
    std::thread::spawn(move || {
        let _ = tx.send(
            (name.as_str(), port)
                .to_socket_addrs()
                .map(Iterator::collect),
        );
    });
    match rx.recv_timeout(budget) {
        Ok(Ok(addrs)) => Ok(addrs),
        Ok(Err(e)) => Err(format!("could not resolve `{host}`: {e}")),
        Err(_) => Err("request timed out".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(raw: &str) -> IpAddr {
        raw.parse().expect("valid test address")
    }

    #[test]
    fn non_public_addresses_are_refused() {
        for raw in [
            "127.0.0.1",
            "127.1.2.3",
            "10.0.0.1",
            "10.255.255.255",
            "192.168.1.1",
            "172.16.0.1",
            "172.31.255.255",
            "169.254.169.254",
            "100.64.0.1",
            "100.127.255.255",
            "0.0.0.0",
            "0.1.2.3",
            "255.255.255.255",
            "224.0.0.1",
            "192.0.0.8",
            "198.18.0.1",
            "::",
            "::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "ff02::1",
            "fec0::1",
            "feff::1",
            "2001::1",
            "2001:0:4136:e378::1",
            "100::1",
            "100::ffff:1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
            "::127.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::1",
        ] {
            assert!(!is_public(ip(raw)), "{raw} must be refused");
        }
    }

    #[test]
    fn public_addresses_are_allowed() {
        for raw in [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "172.15.0.1",
            "172.32.0.1",
            "100.63.255.255",
            "100.128.0.1",
            "2606:4700:4700::1111",
            "2001:4860::8888",
            "100:0:0:1::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(is_public(ip(raw)), "{raw} must be allowed");
        }
    }

    #[test]
    fn the_strict_policy_has_no_loopback_exemption() {
        assert!(!FetchPolicy::STRICT.permits(ip("127.0.0.1")));
        assert!(!FetchPolicy::STRICT.permits(ip("::ffff:127.0.0.1")));
    }

    #[test]
    fn the_test_policy_admits_loopback_and_nothing_else_private() {
        let p = FetchPolicy::permissive();
        assert!(p.permits(ip("127.0.0.1")));
        assert!(!p.permits(ip("10.0.0.1")));
        assert!(!p.permits(ip("169.254.169.254")));
    }

    #[test]
    fn an_ip_literal_host_is_vetted_without_dns() {
        let strict = FetchPolicy::STRICT;
        let t = Duration::from_secs(1);
        for raw in [
            "http://127.0.0.1/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://2130706433/", // decimal form of 127.0.0.1
            "http://0x7f.1/",
            "http://169.254.169.254/latest/meta-data",
        ] {
            let url = Url::parse(raw).expect("valid url");
            assert!(vet(&url, strict, t).is_err(), "{raw} must be refused");
        }
        let public = Url::parse("http://1.1.1.1/").expect("valid url");
        assert_eq!(vet(&public, strict, t), Ok(None));
    }

    #[test]
    fn a_name_that_resolves_to_loopback_is_refused() {
        let url = Url::parse("http://localhost:8080/").expect("valid url");
        let err = vet(&url, FetchPolicy::STRICT, Duration::from_secs(5))
            .expect_err("localhost is loopback");
        assert!(err.contains("blocked"), "got: {err}");
    }
}
