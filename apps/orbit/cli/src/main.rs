//! `orbit`: everyday system commands in Orbit's style. Each one runs the
//! system's own tool and redraws what it reports, so the facts stay the
//! system's and only the presentation is ours.

mod demo;
mod net;
mod snap;
mod ui;

use net::{Iface, Ping};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, ExitCode, Stdio},
    time::Instant,
};
use ui::{bar, sparkline, Ui};

const HELP: &[(&str, &str, &str)] = &[
    ("ip", "ipconfig, ifconfig", "Addresses, gateway and DNS"),
    ("dns <name>", "nslookup, dig", "Look a name up"),
    ("ping <host> [n]", "ping", "Latency as a live dot graph"),
    (
        "trace <host>",
        "tracert, traceroute",
        "The route, hop by hop",
    ),
    ("ports", "netstat, lsof", "What's listening, and who"),
    ("repair", "DISM, sfc", "Repair Windows system files"),
    (
        "snap -- <command>",
        "",
        "Run a command, save its output as an SVG",
    ),
    ("<folder>", "", "Open a folder in Orbit"),
];

fn main() -> ExitCode {
    // `orbit ports | head` closes the pipe early; that's a normal way to stop.
    std::panic::set_hook(Box::new(|info| {
        let text = info.to_string();
        if text.contains("failed printing to stdout") {
            std::process::exit(0);
        }
        eprintln!("{text}");
    }));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ui = Ui::new();
    let rest = args.get(1..).unwrap_or_default();
    let ok = match args.first().map(String::as_str) {
        Some("ip" | "ipconfig" | "ifconfig") => ip(&ui, rest),
        Some("dns" | "nslookup" | "dig") => dns(&ui, rest),
        Some("ping") => ping(&ui, rest),
        Some("trace" | "tracert" | "traceroute") => trace(&ui, rest),
        Some("ports" | "netstat") => ports(&ui),
        Some("repair" | "sfc" | "dism") => repair(&ui),
        Some("snap") => snap::run(rest),
        // For the tour: scripted output, nothing real runs.
        Some("demo") => demo::run(&ui, rest),
        None | Some("help" | "-h" | "--help") => {
            help(&ui);
            true
        }
        Some(other) if opens_in_app(other) => open_in_app(&args),
        Some(other) => {
            eprintln!("orbit: no command called “{other}”. Try orbit help.");
            false
        }
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `orbit .`, `orbit ~/src/x`, `orbit ssh://host`: things the app opens.
fn opens_in_app(arg: &str) -> bool {
    arg.starts_with("ssh://") || arg.starts_with("telnet://") || std::path::Path::new(arg).exists()
}

/// Hand folders and links to the Orbit app. The command lives in a `bin`
/// folder inside the install (or beside `orbit-app` in a cargo build).
fn open_in_app(args: &[String]) -> bool {
    let targets: Vec<String> = args
        .iter()
        .map(|a| match std::fs::canonicalize(a) {
            Ok(p) if !a.contains("://") => p.to_string_lossy().into_owned(),
            _ => a.clone(),
        })
        .collect();
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    else {
        return false;
    };
    // Orbit.app/Contents/MacOS/bin/orbit: let Launch Services route it to
    // the running app instead of starting a second one.
    #[cfg(target_os = "macos")]
    if let Some(bundle) = dir.ancestors().nth(3).filter(|b| {
        dir.ends_with("Contents/MacOS/bin") && b.extension().is_some_and(|x| x == "app")
    }) {
        return Command::new("open")
            .arg("-a")
            .arg(bundle)
            .args(&targets)
            .status()
            .is_ok_and(|s| s.success());
    }
    let ext = std::env::consts::EXE_SUFFIX;
    let candidates = [
        dir.parent().map(|p| p.join(format!("Orbit{ext}"))),
        Some(dir.join(format!("orbit-app{ext}"))),
    ];
    let Some(app) = candidates.into_iter().flatten().find(|p| p.is_file()) else {
        eprintln!("orbit: couldn't find the Orbit app next to this command.");
        return false;
    };
    Command::new(app)
        .args(&targets)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

fn help(ui: &Ui) {
    ui.head("orbit", "everyday commands, restyled");
    for (cmd, replaces, what) in HELP {
        println!(
            "  {}{what:<30}{}",
            ui.accent(&format!("{cmd:<18}")),
            ui.dim(replaces)
        );
    }
    println!();
}

/// Run a tool and return what it printed, whether or not it succeeded.
fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn missing(program: &str) -> bool {
    eprintln!("orbit: couldn't run {program}");
    false
}

fn interfaces() -> Option<Vec<Iface>> {
    if cfg!(windows) {
        return Some(net::parse_ipconfig(&output("ipconfig", &["/all"])?));
    }
    let mut list = net::parse_ifconfig(&output("ifconfig", &[])?);
    let names = net::parse_hardware_ports(
        &output("networksetup", &["-listallhardwareports"]).unwrap_or_default(),
    );
    let (gateway, device) =
        net::parse_route(&output("route", &["-n", "get", "default"]).unwrap_or_default());
    let dns = net::parse_scutil_dns(&output("scutil", &["--dns"]).unwrap_or_default());
    for i in &mut list {
        if let Some((_, label)) = names.iter().find(|(d, _)| *d == i.name) {
            i.label = label.clone();
        }
        if device.as_deref() == Some(i.name.as_str()) {
            i.gateway = gateway.clone();
            i.dns = dns.clone();
        }
    }
    Some(list)
}

/// Tunnels and system plumbing that nobody means by "my network".
fn plumbing(i: &Iface) -> bool {
    [
        "lo", "utun", "awdl", "llw", "bridge", "anpi", "gif", "stf", "ap",
    ]
    .iter()
    .any(|p| i.name.starts_with(p) && i.name[p.len()..].chars().all(|c| c.is_ascii_digit()))
}

fn ip(ui: &Ui, args: &[String]) -> bool {
    let all = args
        .iter()
        .any(|a| a == "--all" || a == "/all" || a == "-a");
    let Some(list) = interfaces() else {
        return missing(if cfg!(windows) {
            "ipconfig"
        } else {
            "ifconfig"
        });
    };
    if list.is_empty() {
        // An unfamiliar format (a translated ipconfig, say): don't hide it.
        if cfg!(windows) {
            if let Some(raw) = output("ipconfig", &["/all"]) {
                print!("{raw}");
            }
        }
        return true;
    }
    let host = output("hostname", &[]).unwrap_or_default();
    ui.head("orbit ip", host.trim());
    let mut shown: Vec<&Iface> = list
        .iter()
        .filter(|i| all || (i.connected() && !plumbing(i)))
        .collect();
    shown.sort_by_key(|i| i.gateway.is_none());
    if shown.is_empty() {
        println!("  {}", ui.warn("Not connected to a network"));
        println!();
    }
    for i in shown {
        let state = if i.connected() {
            ui.ok("● connected")
        } else {
            ui.dim("○ down")
        };
        let label = if i.label == i.name {
            String::new()
        } else {
            i.label.clone()
        };
        println!("{}  {}  {state}", ui.accent(&i.name), ui.bold(&label));
        for a in &i.ipv4 {
            ui.field("ipv4", a);
        }
        for a in i.ipv6.iter().take(if all { 8 } else { 1 }) {
            ui.field("ipv6", &ui.dim(a));
        }
        if let Some(g) = &i.gateway {
            ui.field("gateway", g);
        }
        if !i.dns.is_empty() {
            ui.field("dns", &i.dns.join(", "));
        }
        if let Some(m) = &i.mac {
            ui.field("mac", &ui.dim(m));
        }
        println!();
    }
    true
}

fn dns(ui: &Ui, args: &[String]) -> bool {
    let Some(name) = args.first() else {
        eprintln!("usage: orbit dns <name>");
        return false;
    };
    let lookup = {
        let _spin = ui.spin(&format!("Looking up {name}"));
        let start = Instant::now();
        output("nslookup", &[name]).map(|t| (net::parse_nslookup(&t), start.elapsed()))
    };
    let Some((l, took)) = lookup else {
        return missing("nslookup");
    };
    ui.head("orbit dns", name);
    if l.addresses.is_empty() && l.names.is_empty() {
        println!("  {}", ui.err("No answer"));
        println!();
        return false;
    }
    for a in &l.addresses {
        let kind = if a.contains(':') { "AAAA" } else { "A" };
        ui.field(kind, a);
    }
    for n in &l.names {
        ui.field("PTR", n);
    }
    for a in &l.aliases {
        ui.field("CNAME", &ui.dim(a));
    }
    println!();
    let server = l.server.unwrap_or_else(|| "?".into());
    ui.field("server", &ui.dim(&server));
    ui.field("took", &ui.dim(&format!("{} ms", took.as_millis())));
    println!();
    true
}

fn ping(ui: &Ui, args: &[String]) -> bool {
    let Some(host) = args.first() else {
        eprintln!("usage: orbit ping <host> [count]");
        return false;
    };
    let count: u32 = args.get(1).and_then(|c| c.parse().ok()).unwrap_or(20);
    let flag = if cfg!(windows) { "-n" } else { "-c" };
    let spawned = Command::new("ping")
        .args([flag, &count.to_string(), host.as_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return missing("ping");
    };
    ui.head("orbit ping", host);
    let mut samples: Vec<Option<f32>> = Vec::new();
    let summary = |samples: &[Option<f32>]| -> String {
        let got: Vec<f32> = samples.iter().flatten().copied().collect();
        let lost = samples.len() - got.len();
        let pct = lost * 100 / samples.len().max(1);
        let (min, max) = got
            .iter()
            .fold((f32::MAX, 0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        let avg = got.iter().sum::<f32>() / got.len().max(1) as f32;
        let loss = format!("{pct}% lost");
        let loss = if lost > 0 {
            ui.err(&loss)
        } else {
            ui.dim(&loss)
        };
        if got.is_empty() {
            return loss;
        }
        format!(
            "{}  {}",
            ui.dim(&format!("{min:.1} / {avg:.1} / {max:.1} ms")),
            loss
        )
    };
    let width = (count as usize).div_ceil(2).clamp(8, 32);
    let graph = |samples: &[Option<f32>]| {
        let top = samples.iter().flatten().fold(1f32, |a, v| a.max(*v));
        ui.accent(&sparkline(samples, width, top))
    };
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let Some(event) = net::parse_ping(&line) else {
                continue;
            };
            samples.push(match event {
                Ping::Reply(ms) => Some(ms),
                Ping::Lost => None,
            });
            if ui.live {
                let last = match samples.last().copied().flatten() {
                    Some(ms) => format!("{ms:>6.1} ms"),
                    None => ui.err("  lost   "),
                };
                print!(
                    "\r\x1b[K  {}  {last}  {}",
                    graph(&samples),
                    summary(&samples)
                );
                let _ = std::io::stdout().flush();
                ui.progress(Some(
                    (samples.len() as u32 * 100 / count.max(1)).min(100) as u8
                ));
            }
        }
    }
    let status = child.wait();
    ui.progress(None);
    if ui.live {
        println!();
    } else {
        println!("  {}  {}", graph(&samples), summary(&samples));
    }
    if samples.is_empty() {
        println!("  {}", ui.err("No replies: is that name right?"));
    }
    println!();
    status.is_ok_and(|s| s.success())
}

fn trace(ui: &Ui, args: &[String]) -> bool {
    let Some(host) = args.first() else {
        eprintln!("usage: orbit trace <host>");
        return false;
    };
    let mut c = if cfg!(windows) {
        let mut c = Command::new("tracert");
        c.args(["-d", "-w", "1500", host.as_str()]);
        c
    } else {
        let mut c = Command::new("traceroute");
        c.args(["-n", "-q", "1", "-w", "2", host.as_str()]);
        c
    };
    let spawned = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return missing(if cfg!(windows) {
            "tracert"
        } else {
            "traceroute"
        });
    };
    ui.head("orbit trace", host);
    let mut hops = 0;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let Some(hop) = net::parse_hop(&line) else {
                continue;
            };
            hops += 1;
            let number = ui.dim(&format!("{:>3}", hop.n));
            match (&hop.host, hop.ms) {
                (Some(h), Some(ms)) => {
                    let (on, off) = bar(ms / 150.0, 14);
                    println!(
                        "{number}  {h:<40}  {}{}  {ms:>6.1} ms",
                        ui.accent(&on),
                        ui.dim(&off)
                    );
                }
                _ => println!("{number}  {}", ui.dim("no reply")),
            }
        }
    }
    let status = child.wait();
    println!();
    println!("  {}", ui.dim(&format!("{hops} hops")));
    println!();
    status.is_ok_and(|s| s.success())
}

fn ports(ui: &Ui) -> bool {
    let list = if cfg!(windows) {
        let tasks = output("tasklist", &["/fo", "csv", "/nh"]).unwrap_or_default();
        output("netstat", &["-ano", "-p", "TCP"]).map(|t| net::parse_netstat(&t, &tasks))
    } else {
        output("lsof", &["-nP", "+c", "0", "-iTCP", "-sTCP:LISTEN"]).map(|t| net::parse_lsof(&t))
    };
    let Some(list) = list else {
        return missing(if cfg!(windows) { "netstat" } else { "lsof" });
    };
    ui.head("orbit ports", &format!("{} listening", list.len()));
    for p in &list {
        let public = !matches!(p.bind.as_str(), "127.0.0.1" | "[::1]" | "::1");
        let reach = if public {
            ui.warn("network")
        } else {
            ui.dim("local  ")
        };
        println!(
            "  {}  {reach}  {:<28}  {}",
            ui.accent(&format!("{:>5}", p.port)),
            p.process,
            ui.dim(&format!("pid {}", p.pid)),
        );
    }
    println!();
    true
}

/// Run a repair tool, turning its percentages into a dot bar and the
/// pane's hairline. Both tools redraw one line with carriage returns, and
/// sfc writes UTF-16, so this reads bytes rather than lines.
fn repair_step(ui: &Ui, title: &str, program: &str, args: &[&str]) -> bool {
    println!("{}", ui.bold(title));
    let spawned = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return missing(program);
    };
    let mut line = String::new();
    let mut last = None;
    let draw = |text: &str, last: &mut Option<u8>| {
        if let Some(p) = net::parse_percent(text) {
            if *last != Some(p) {
                *last = Some(p);
                let (on, off) = bar(p as f32 / 100.0, 28);
                if ui.live {
                    print!("\r\x1b[K  {}{}  {p:>3}%", ui.accent(&on), ui.dim(&off));
                    let _ = std::io::stdout().flush();
                    ui.progress(Some(p));
                }
            }
        } else if !text.trim().is_empty() && ui.live && last.is_some() {
            // Keep the bar; the verdict comes from the exit status.
        } else if !text.trim().is_empty() {
            println!("  {}", ui.dim(text.trim()));
        }
    };
    if let Some(mut out) = child.stdout.take() {
        let mut buf = [0u8; 4096];
        while let Ok(n) = out.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                match b {
                    0 => {}
                    b'\r' | b'\n' => {
                        draw(&line, &mut last);
                        line.clear();
                    }
                    _ => line.push(b as char),
                }
            }
        }
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    ui.progress(None);
    if ui.live && last.is_some() {
        println!();
    }
    println!(
        "  {}",
        if ok {
            ui.ok("✓ finished")
        } else {
            ui.err("✕ reported a problem")
        }
    );
    println!();
    ok
}

fn repair(ui: &Ui) -> bool {
    if !cfg!(windows) {
        eprintln!("orbit repair uses Windows' DISM and sfc; macOS has no equivalent.");
        return false;
    }
    ui.head("orbit repair", "Windows system files");
    let admin = Command::new("net")
        .arg("session")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !admin {
        println!("  {}", ui.warn("Needs an administrator terminal."));
        println!();
        return false;
    }
    // DISM first: sfc repairs from the store that DISM fixes.
    let store = repair_step(
        ui,
        "Component store",
        "DISM",
        &["/Online", "/Cleanup-Image", "/RestoreHealth"],
    );
    let files = repair_step(ui, "System files", "sfc", &["/scannow"]);
    store && files
}
