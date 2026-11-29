//! Parsers for what the system's own tools print. They're plain functions
//! of text, so both platforms' formats are tested everywhere.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Iface {
    pub name: String,
    pub label: String,
    pub up: bool,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub mac: Option<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
}

impl Iface {
    /// Has somewhere to go: a link-local IPv6 address alone doesn't count.
    pub fn connected(&self) -> bool {
        self.up && (!self.ipv4.is_empty() || self.gateway.is_some())
    }
}

/// A hex netmask (`0xffffff00`) as a prefix length.
fn prefix(mask: &str) -> Option<u32> {
    let hex = mask.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(u32::count_ones)
}

/// A dotted netmask (`255.255.255.0`) as a prefix length.
fn prefix_dotted(mask: &str) -> Option<u32> {
    let mut n = 0;
    for part in mask.split('.') {
        n += part.parse::<u8>().ok()?.count_ones();
    }
    Some(n)
}

/// macOS / BSD `ifconfig`.
pub fn parse_ifconfig(text: &str) -> Vec<Iface> {
    let mut out: Vec<Iface> = Vec::new();
    for line in text.lines() {
        if !line.starts_with(['\t', ' ']) {
            if let Some((name, rest)) = line.split_once(':') {
                out.push(Iface {
                    name: name.to_string(),
                    label: name.to_string(),
                    up: rest.contains("<UP") || rest.contains(",UP"),
                    ..Iface::default()
                });
            }
            continue;
        }
        let Some(i) = out.last_mut() else { continue };
        let mut words = line.split_whitespace();
        match words.next() {
            Some("ether") => i.mac = words.next().map(str::to_string),
            Some("inet") => {
                let ip = words.next().unwrap_or("");
                let mask = words.nth(1).and_then(prefix);
                i.ipv4.push(match mask {
                    Some(p) => format!("{ip}/{p}"),
                    None => ip.to_string(),
                });
            }
            Some("inet6") => {
                let ip = words.next().unwrap_or("");
                i.ipv6.push(ip.split('%').next().unwrap_or(ip).to_string());
            }
            Some("status:") if words.next() == Some("inactive") => i.up = false,
            _ => {}
        }
    }
    out
}

/// `networksetup -listallhardwareports`: device → friendly name.
pub fn parse_hardware_ports(text: &str) -> Vec<(String, String)> {
    let mut port = None;
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(p) = line.strip_prefix("Hardware Port: ") {
            port = Some(p.to_string());
        } else if let Some(d) = line.strip_prefix("Device: ") {
            if let Some(p) = port.take() {
                out.push((d.to_string(), p));
            }
        }
    }
    out
}

/// `route -n get default`: (gateway, interface).
pub fn parse_route(text: &str) -> (Option<String>, Option<String>) {
    let find = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key))
            .map(|v| v.trim().to_string())
    };
    (find("gateway:"), find("interface:"))
}

/// `scutil --dns`: resolvers in order, without repeats.
pub fn parse_scutil_dns(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("nameserver[") {
            if let Some((_, ip)) = line.split_once(':') {
                let ip = ip.trim().to_string();
                if !out.contains(&ip) {
                    out.push(ip);
                }
            }
        }
    }
    out
}

/// Windows `ipconfig /all`. English labels; other languages parse to
/// nothing and orbit shows the original output instead.
pub fn parse_ipconfig(text: &str) -> Vec<Iface> {
    let mut out: Vec<Iface> = Vec::new();
    let mut key = String::new();
    let mut mask_for: Option<usize> = None;
    for raw in text.lines() {
        let line = raw.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            key.clear();
            if let Some((_, name)) = line.trim_end_matches(':').split_once(" adapter ") {
                out.push(Iface {
                    name: name.to_string(),
                    label: name.to_string(),
                    up: true,
                    ..Iface::default()
                });
            }
            continue;
        }
        let Some(i) = out.last_mut() else { continue };
        let (k, value) = match line.split_once(" : ") {
            Some((k, v)) => {
                key = k.replace(". ", "").replace('.', "").trim().to_string();
                (key.as_str(), v.trim())
            }
            // Further DNS servers sit on their own lines.
            None => (key.as_str(), line.trim()),
        };
        // Addresses carry a tag: 192.168.1.24(Preferred).
        let clean = value.split('(').next().unwrap_or(value).trim();
        match k {
            "Media State" => i.up = false,
            "Description" => i.label = value.to_string(),
            "Physical Address" => i.mac = Some(clean.replace('-', ":").to_lowercase()),
            "IPv4 Address" => {
                i.ipv4.push(clean.to_string());
                mask_for = Some(i.ipv4.len() - 1);
            }
            "Subnet Mask" => {
                if let (Some(ix), Some(p)) = (mask_for.take(), prefix_dotted(clean)) {
                    i.ipv4[ix] = format!("{}/{p}", i.ipv4[ix]);
                }
            }
            "IPv6 Address" | "Link-local IPv6 Address" | "Temporary IPv6 Address" => i
                .ipv6
                .push(clean.split('%').next().unwrap_or(clean).to_string()),
            "Default Gateway" if !clean.is_empty() => {
                // IPv4 is what people are after when both are listed.
                if i.gateway.as_deref().is_none_or(|g| g.contains(':')) {
                    i.gateway = Some(clean.to_string());
                }
            }
            "DNS Servers" if !clean.is_empty() => i.dns.push(clean.to_string()),
            _ => {}
        }
    }
    out
}

/// A line from `ping`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ping {
    Reply(f32),
    Lost,
}

pub fn parse_ping(line: &str) -> Option<Ping> {
    let lower = line.to_lowercase();
    if lower.contains("timed out") || lower.contains("timeout") || lower.contains("unreachable") {
        return Some(Ping::Lost);
    }
    let at = lower.find("time")?;
    let rest = lower[at + 4..].trim_start_matches(['=', '<']);
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(rest.len());
    rest[..end].parse().ok().map(Ping::Reply)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hop {
    pub n: u32,
    pub host: Option<String>,
    pub ms: Option<f32>,
}

/// A hop from `traceroute` or `tracert`.
pub fn parse_hop(line: &str) -> Option<Hop> {
    let mut words = line.split_whitespace().peekable();
    let n: u32 = words.next()?.parse().ok()?;
    let (mut host, mut times) = (None, Vec::new());
    let rest: Vec<&str> = words.collect();
    for (i, w) in rest.iter().enumerate() {
        let time = rest.get(i + 1).is_some_and(|u| *u == "ms");
        if time {
            if let Ok(v) = w.trim_start_matches('<').parse::<f32>() {
                times.push(v);
            }
        } else if *w != "ms" && *w != "*" && host.is_none() && looks_like_host(w) {
            host = Some(w.trim_matches(['[', ']', '(', ')']).to_string());
        }
    }
    let ms = (!times.is_empty()).then(|| times.iter().sum::<f32>() / times.len() as f32);
    Some(Hop { n, host, ms })
}

/// tracert's "Request timed out." has a dot in it too.
fn looks_like_host(w: &str) -> bool {
    (w.contains('.') || w.contains(':')) && !w.ends_with('.')
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lookup {
    pub server: Option<String>,
    pub addresses: Vec<String>,
    pub names: Vec<String>,
    pub aliases: Vec<String>,
}

/// `nslookup <name>`, either platform's flavour.
pub fn parse_nslookup(text: &str) -> Lookup {
    let mut l = Lookup::default();
    let mut answer = false;
    let mut in_list = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            in_list = false;
            continue;
        }
        if line.starts_with("Non-authoritative") {
            answer = true;
            continue;
        }
        if let Some((_, canon)) = line.split_once("canonical name = ") {
            l.aliases.push(canon.trim_end_matches('.').to_string());
            continue;
        }
        if let Some((_, name)) = line.split_once("name = ") {
            l.names.push(name.trim_end_matches('.').to_string());
            continue;
        }
        let (key, value) = line.split_once(':').unwrap_or(("", line));
        let value = value.trim();
        match key.trim() {
            "Server" if !answer => {
                l.server = Some(value.to_string());
            }
            "Name" => answer = true,
            "Address" | "Addresses" if answer => {
                in_list = key.trim() == "Addresses";
                if !value.is_empty() {
                    l.addresses.push(value.to_string());
                }
            }
            "Aliases" => {
                in_list = false;
                l.aliases.push(value.to_string());
            }
            "" if in_list => l.addresses.push(line.to_string()),
            _ => {}
        }
    }
    l
}

#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub port: u16,
    pub bind: String,
    pub process: String,
    pub pid: u32,
}

fn split_addr(addr: &str) -> Option<(String, u16)> {
    let (bind, port) = addr.rsplit_once(':')?;
    Some((bind.to_string(), port.parse().ok()?))
}

/// `lsof -nP -iTCP -sTCP:LISTEN`.
pub fn parse_lsof(text: &str) -> Vec<Port> {
    let mut out: Vec<Port> = text
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let name = f.iter().rev().find(|w| w.contains(':'))?;
            let (bind, port) = split_addr(name)?;
            Some(Port {
                port,
                bind,
                process: f.first()?.replace("\\x20", " "),
                pid: f.get(1)?.parse().ok()?,
            })
        })
        .collect();
    tidy(&mut out);
    out
}

/// `netstat -ano -p TCP`, with `tasklist /fo csv /nh` for process names.
pub fn parse_netstat(text: &str, tasks: &str) -> Vec<Port> {
    let name_of = |pid: u32| {
        tasks.lines().find_map(|l| {
            let mut cols = l.split("\",\"");
            let name = cols.next()?.trim_matches('"');
            (cols.next()?.parse::<u32>().ok()? == pid).then(|| name.to_string())
        })
    };
    let mut out: Vec<Port> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 5 || f[3] != "LISTENING" {
                return None;
            }
            let (bind, port) = split_addr(f[1])?;
            let pid = f[4].parse().ok()?;
            Some(Port {
                port,
                bind,
                process: name_of(pid).unwrap_or_else(|| "?".into()),
                pid,
            })
        })
        .collect();
    tidy(&mut out);
    out
}

fn tidy(ports: &mut Vec<Port>) {
    ports.sort_by(|a, b| (a.port, &a.bind).cmp(&(b.port, &b.bind)));
    // The same socket on IPv4 and IPv6 is one line to a reader.
    ports.dedup_by(|a, b| a.port == b.port && a.pid == b.pid);
}

/// A percentage in a line of `sfc` or `DISM` output.
pub fn parse_percent(line: &str) -> Option<u8> {
    let at = line.find('%')?;
    let head = &line[..at];
    let start = head
        .rfind(|c: char| !c.is_ascii_digit() && c != '.')
        .map_or(0, |i| i + 1);
    head[start..]
        .parse::<f32>()
        .ok()
        .map(|p| p.min(100.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IFCONFIG: &str = "\
lo0: flags=8049<UP,LOOPBACK,RUNNING,MULTICAST> mtu 16384
\tinet 127.0.0.1 netmask 0xff000000
en0: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500
\tether a4:83:e7:12:34:56
\tinet6 fe80::1c2d:3e4f:5a6b:7c8d%en0 prefixlen 64 secured scopeid 0xb
\tinet 192.168.1.24 netmask 0xffffff00 broadcast 192.168.1.255
\tstatus: active
en1: flags=8822<BROADCAST,SMART,SIMPLEX,MULTICAST> mtu 1500
\tether a4:83:e7:00:00:01
\tstatus: inactive
";

    #[test]
    fn ifconfig() {
        let v = parse_ifconfig(IFCONFIG);
        assert_eq!(v.len(), 3);
        let en0 = &v[1];
        assert_eq!(en0.ipv4, ["192.168.1.24/24"]);
        assert_eq!(en0.ipv6, ["fe80::1c2d:3e4f:5a6b:7c8d"]);
        assert_eq!(en0.mac.as_deref(), Some("a4:83:e7:12:34:56"));
        assert!(en0.connected());
        assert!(!v[2].connected());
    }

    const IPCONFIG: &str = "\
Windows IP Configuration

   Host Name . . . . . . . . . . . . : DESK

Ethernet adapter Ethernet:

   Connection-specific DNS Suffix  . : lan
   Description . . . . . . . . . . . : Intel(R) Ethernet I219-V
   Physical Address. . . . . . . . . : A4-83-E7-12-34-56
   DHCP Enabled. . . . . . . . . . . : Yes
   Link-local IPv6 Address . . . . . : fe80::1c2d:3e4f:5a6b:7c8d%12(Preferred)
   IPv4 Address. . . . . . . . . . . : 192.168.1.24(Preferred)
   Subnet Mask . . . . . . . . . . . : 255.255.255.0
   Default Gateway . . . . . . . . . : 192.168.1.1
   DNS Servers . . . . . . . . . . . : 1.1.1.1
                                       8.8.8.8

Wireless LAN adapter Wi-Fi:

   Media State . . . . . . . . . . . : Media disconnected
   Description . . . . . . . . . . . : Intel(R) Wi-Fi 6
";

    #[test]
    fn ipconfig() {
        let v = parse_ipconfig(IPCONFIG);
        assert_eq!(v.len(), 2);
        let e = &v[0];
        assert_eq!(e.name, "Ethernet");
        assert_eq!(e.label, "Intel(R) Ethernet I219-V");
        assert_eq!(e.ipv4, ["192.168.1.24/24"]);
        assert_eq!(e.ipv6, ["fe80::1c2d:3e4f:5a6b:7c8d"]);
        assert_eq!(e.gateway.as_deref(), Some("192.168.1.1"));
        assert_eq!(e.dns, ["1.1.1.1", "8.8.8.8"]);
        assert_eq!(e.mac.as_deref(), Some("a4:83:e7:12:34:56"));
        assert!(e.connected());
        assert!(!v[1].connected());
    }

    #[test]
    fn hardware_ports_and_routes() {
        let p = parse_hardware_ports("\nHardware Port: Wi-Fi\nDevice: en0\nEthernet Address: x\n");
        assert_eq!(p, [("en0".to_string(), "Wi-Fi".to_string())]);
        let r = parse_route("   route to: default\n    gateway: 192.168.1.1\n  interface: en0\n");
        assert_eq!(r, (Some("192.168.1.1".into()), Some("en0".into())));
    }

    #[test]
    fn resolvers_without_repeats() {
        let t = "resolver #1\n  nameserver[0] : 1.1.1.1\n  nameserver[1] : 8.8.8.8\nresolver #2\n  nameserver[0] : 1.1.1.1\n";
        assert_eq!(parse_scutil_dns(t), ["1.1.1.1", "8.8.8.8"]);
    }

    #[test]
    fn pings() {
        assert_eq!(
            parse_ping("64 bytes from 1.1.1.1: icmp_seq=0 ttl=57 time=12.3 ms"),
            Some(Ping::Reply(12.3))
        );
        assert_eq!(
            parse_ping("Reply from 1.1.1.1: bytes=32 time=12ms TTL=57"),
            Some(Ping::Reply(12.0))
        );
        assert_eq!(
            parse_ping("Reply from 192.168.1.1: bytes=32 time<1ms TTL=64"),
            Some(Ping::Reply(1.0))
        );
        assert_eq!(
            parse_ping("Request timeout for icmp_seq 1"),
            Some(Ping::Lost)
        );
        assert_eq!(parse_ping("Request timed out."), Some(Ping::Lost));
        assert_eq!(parse_ping("PING 1.1.1.1 (1.1.1.1): 56 data bytes"), None);
        // The summary's "min/avg/max" and "round-trip" lines aren't replies.
        assert_eq!(parse_ping("--- 1.1.1.1 ping statistics ---"), None);
    }

    #[test]
    fn hops() {
        assert_eq!(
            parse_hop(" 1  192.168.1.1  3.5 ms"),
            Some(Hop {
                n: 1,
                host: Some("192.168.1.1".into()),
                ms: Some(3.5)
            })
        );
        assert_eq!(
            parse_hop(" 2  * * *"),
            Some(Hop {
                n: 2,
                host: None,
                ms: None
            })
        );
        assert_eq!(
            parse_hop("  3     <1 ms     2 ms     3 ms  10.0.0.1"),
            Some(Hop {
                n: 3,
                host: Some("10.0.0.1".into()),
                ms: Some(2.0)
            })
        );
        assert_eq!(
            parse_hop("  4     *        *        *     Request timed out."),
            Some(Hop {
                n: 4,
                host: None,
                ms: None
            })
        );
        assert_eq!(
            parse_hop("traceroute to 1.1.1.1 (1.1.1.1), 64 hops max"),
            None
        );
        assert_eq!(
            parse_hop("Tracing route to one.one.one.one [1.1.1.1]"),
            None
        );
    }

    #[test]
    fn nslookup_mac() {
        let t = "Server:\t\t1.1.1.1\nAddress:\t1.1.1.1#53\n\nNon-authoritative answer:\nwww.example.com\tcanonical name = example.com.\nName:\texample.com\nAddress: 93.184.216.34\nName:\texample.com\nAddress: 2606:2800:220:1::1\n\n";
        let l = parse_nslookup(t);
        assert_eq!(l.server.as_deref(), Some("1.1.1.1"));
        assert_eq!(l.addresses, ["93.184.216.34", "2606:2800:220:1::1"]);
        assert_eq!(l.aliases, ["example.com"]);
        assert!(l.names.is_empty());
    }

    #[test]
    fn nslookup_windows() {
        let t = "Server:  one.one.one.one\nAddress:  1.1.1.1\n\nNon-authoritative answer:\nName:    example.com\nAddresses:  2606:2800:220:1::1\n          93.184.216.34\n\n";
        let l = parse_nslookup(t);
        assert_eq!(l.server.as_deref(), Some("one.one.one.one"));
        assert_eq!(l.addresses, ["2606:2800:220:1::1", "93.184.216.34"]);
    }

    #[test]
    fn listening_ports() {
        let t = "COMMAND   PID USER   FD   TYPE DEVICE SIZE/OFF NODE NAME\n\
                 node    123  me   20u  IPv4 0x1 0t0 TCP 127.0.0.1:3000 (LISTEN)\n\
                 node    123  me   21u  IPv6 0x2 0t0 TCP [::1]:3000 (LISTEN)\n\
                 ssh\\x20d 9 root 3u IPv4 0x3 0t0 TCP *:22 (LISTEN)\n";
        let v = parse_lsof(t);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].port, v[0].process.as_str()), (22, "ssh d"));
        assert_eq!((v[1].port, v[1].pid), (3000, 123));
    }

    #[test]
    fn netstat_ports() {
        let t = "  Proto  Local Address  Foreign Address  State  PID\n  TCP    0.0.0.0:135    0.0.0.0:0   LISTENING   1044\n  TCP    10.0.0.2:5000  1.2.3.4:443 ESTABLISHED 77\n";
        let tasks = "\"svchost.exe\",\"1044\",\"Services\",\"0\",\"9,000 K\"\n";
        let v = parse_netstat(t, tasks);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].port, v[0].process.as_str()), (135, "svchost.exe"));
    }

    #[test]
    fn repair_progress() {
        assert_eq!(parse_percent("Verification 42% complete."), Some(42));
        assert_eq!(parse_percent("[=====    42.5%     ]"), Some(42));
        assert_eq!(parse_percent("Beginning system scan."), None);
    }
}
