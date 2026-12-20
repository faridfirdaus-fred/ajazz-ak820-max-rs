use ajazz_ak820_max::device::{list_hidraw, Device, ProtocolKind};
use ajazz_ak820_max::keyboard::{
    hex, parse_assignments, unhex, EffectFields, Keyboard, COLORSETS,
};
use ajazz_ak820_max::layout::{frame_from, parse_color, KEYS, MAP_SIZE, PANEL_HEIGHT, PANEL_WIDTH};
use ajazz_ak820_max::modes::MODES;
use ajazz_ak820_max::sino::{resolve_sino_mode, sino_mode_name, SINO_MODES};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead};

const HELP: &str = "\
AJAZZ AK820 Max Linux RGB configurator (Rust)

Usage: ajazz-ak820 [GLOBAL] <command> [options]

Commands:
  devices [--all]                list hidraw devices (read-only sysfs scan)
  effects                        list lighting modes
  keys                           list key names, LED slots and GUI geometry
  info                           read current device state
  effect [MODE] [options]        apply a persistent lighting effect
  custom show|set|fill|apply     per-key RGB (EVision protocol)
  backup FILE.json               save a verified JSON backup (EVision)
  restore FILE.json              restore config/custom areas (EVision)
  keymap                         read firmware key map (EVision, read-only)
  stream                         stream live frames from stdin (EVision)
  gui                            start the GTK4 graphical configurator

Global options:
  --path /dev/hidrawN            open this node directly
  --vid HEX --pid HEX            override USB IDs for discovery
  --verbose, -v                  print raw packet hex to stderr
  --json                         machine-readable JSON output
";

struct Globals {
    path: Option<String>,
    vid: Option<u16>,
    pid: Option<u16>,
    verbose: bool,
    json: bool,
    help: bool,
}

fn parse_hex_id(text: &str) -> Result<u16, String> {
    let t = text.trim().trim_start_matches("0x").trim_start_matches("0X");
    u16::from_str_radix(t, 16).map_err(|_| format!("invalid hex USB ID {text:?} (example: 0c45)"))
}

fn take_globals(args: &[String]) -> Result<(Globals, Vec<String>), String> {
    let mut g = Globals { path: None, vid: None, pid: None, verbose: false, json: false, help: false };
    let mut rest = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        let next = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            args.get(*i).cloned().ok_or_else(|| format!("missing value for {a}"))
        };
        match a {
            "--path" => g.path = Some(next(&mut i)?),
            "--vid" => g.vid = Some(parse_hex_id(&next(&mut i)?)?),
            "--pid" => g.pid = Some(parse_hex_id(&next(&mut i)?)?),
            "--verbose" | "-v" => g.verbose = true,
            "--json" => g.json = true,
            "-h" | "--help" => g.help = true,
            _ => rest.push(args[i].clone()),
        }
        i += 1;
    }
    if (g.vid.is_some()) != (g.pid.is_some()) {
        return Err("--vid and --pid must be given together".into());
    }
    Ok((g, rest))
}

struct Opts {
    flags: HashSet<String>,
    values: HashMap<String, String>,
    positional: Vec<String>,
}

fn parse_sub(tokens: &[String], value_opts: &[&str]) -> Result<Opts, String> {
    let mut out = Opts { flags: HashSet::new(), values: HashMap::new(), positional: Vec::new() };
    let mut i = 0usize;
    while i < tokens.len() {
        let tok = &tokens[i];
        if tok == "--" {
            out.positional.extend(tokens[i + 1..].iter().cloned());
            break;
        }
        if tok.starts_with('-') && tok.len() > 1 && !tok[1..].chars().all(|c| c.is_ascii_digit()) {
            let (name, inline) = match tok.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (tok.clone(), None),
            };
            if value_opts.contains(&name.as_str()) {
                let value = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        tokens.get(i).cloned().ok_or_else(|| format!("missing value for {name}"))?
                    }
                };
                out.values.insert(name, value);
            } else {
                out.flags.insert(name);
            }
        } else {
            out.positional.push(tok.clone());
        }
        i += 1;
    }
    Ok(out)
}

fn open(g: &Globals, allow_writes: bool) -> Result<Device, String> {
    Device::open(g.path.as_deref(), g.vid, g.pid, allow_writes, g.verbose)
}

fn evision_or_err(dev: Device) -> Result<Keyboard, String> {
    match dev {
        Device::EVision(kb) => Ok(kb),
        Device::Sino(_) => Err("this command is only supported by the EVision V2 protocol (not 258a:013b)".into()),
    }
}

fn print_json(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string()));
}

fn cmd_devices(g: &Globals, opts: &Opts) {
    let all = opts.flags.contains("--all");
    let devices = list_hidraw();
    let selected: Vec<_> = if all { devices.clone() } else { devices.iter().filter(|d| d.supported()).cloned().collect() };
    if g.json {
        let payload: Vec<Value> = selected
            .iter()
            .map(|d| {
                json!({
                    "path": d.path,
                    "hidraw": d.hidraw,
                    "bus": d.bus,
                    "vid": format!("{:04x}", d.vid),
                    "pid": format!("{:04x}", d.pid),
                    "id": d.id_text(),
                    "name": d.name,
                    "phys": d.phys,
                    "supported": d.supported(),
                    "protocol": d.protocol().map(|p| match p { ProtocolKind::EVision => "evisison", ProtocolKind::Sino => "sino" }),
                    "score": d.score(),
                    "vendor_marker": d.descriptor.vendor_marker,
                    "report_ids": d.descriptor.report_ids,
                })
            })
            .collect();
        print_json(&Value::Array(payload));
        return;
    }
    println!("  {:<14} {:<9} {:>5}  {:<8} name", "path", "USB ID", "score", "proto");
    for d in &selected {
        let proto = match d.protocol() {
            Some(ProtocolKind::EVision) => "EVision",
            Some(ProtocolKind::Sino) => "Sino",
            None => "-",
        };
        println!(
            "{} {:<14} {:<9} {:>5}  {:<8} {}",
            if d.supported() { "*" } else { " " },
            d.path,
            d.id_text(),
            d.score(),
            proto,
            d.name
        );
    }
    if selected.is_empty() {
        if devices.is_empty() {
            println!("No hidraw devices found under /sys/class/hidraw.");
        } else {
            println!("No supported keyboard found; use 'devices --all' to list all hidraw nodes.");
        }
    } else if !all {
        println!("(* = supported; use 'devices --all' to show every hidraw node)");
    }
}

fn cmd_effects(g: &Globals) {
    if g.json {
        let arr: Vec<Value> = MODES
            .iter()
            .map(|m| json!({"id": m.id, "name": m.name, "label": m.label, "aliases": m.aliases, "note": m.note}))
            .collect();
        print_json(&Value::Array(arr));
        return;
    }
    println!("{:>4}  {:<14} {:<20} aliases", "ID", "name", "label");
    for m in MODES {
        let note = if m.note.is_empty() { String::new() } else { format!("  # {}", m.note) };
        println!("{:>4}  {:<14} {:<20} {}{}", m.id, m.name, m.label, m.aliases.join(", "), note);
    }
    println!();
    println!("Sino Wealth 258a:013b modes:");
    println!("  {}", SINO_MODES.iter().map(|(id, n)| format!("{id}={n}")).collect::<Vec<_>>().join("  "));
}

fn cmd_keys(g: &Globals) {
    if g.json {
        let arr: Vec<Value> = KEYS
            .iter()
            .map(|k| json!({"name": k.name, "slot": k.slot, "display": k.display, "x": k.x, "y": k.y, "w": k.w, "h": k.h}))
            .collect();
        print_json(&Value::Array(arr));
        return;
    }
    println!("Panel {PANEL_WIDTH}x{PANEL_HEIGHT}; {} lit keys; {MAP_SIZE} LED slots", KEYS.len());
    println!("{:<10} {:>4}  {:>4} {:>4} {:>3} {:>3}  label", "key", "slot", "x", "y", "w", "h");
    for k in KEYS {
        println!("{:<10} {:>4}  {:>4} {:>4} {:>3} {:>3}  {}", k.name, k.slot, k.x, k.y, k.w, k.h, k.display);
    }
}

fn cmd_info(g: &Globals) -> Result<(), String> {
    let dev = open(g, false)?;
    match dev {
        Device::EVision(kb) => {
            let info = kb.info()?;
            if g.json {
                print_json(&info);
            } else {
                let get = |k: &str| info.get(k).cloned().unwrap_or(Value::Null);
                println!("Device:        {}", info["device"].as_str().unwrap_or("?"));
                println!("Protocol:      EVision V2");
                println!("Capabilities:  {}", info["caps_hex"].as_str().unwrap_or(""));
                println!(
                    "Mode:          {:02x} {} — {}",
                    get("mode_id").as_u64().unwrap_or(0),
                    get("mode").as_str().unwrap_or("?"),
                    get("mode_label").as_str().unwrap_or("?")
                );
                println!("Brightness:    {} / 4", get("brightness"));
                println!("Speed:         {} / 4", get("speed"));
                println!("Direction:     {}", get("direction"));
                println!("Random colour: {}", if info["random"].as_bool().unwrap_or(false) { "yes" } else { "no" });
                println!("Colour:        #{}", info["color"].as_str().unwrap_or("000000"));
                println!("Variant (18):  {}", get("variant"));
                println!("Custom group:  {}", get("custom_group"));
                println!("Config (0x1D): {}", info["config_hex"].as_str().unwrap_or(""));
            }
        }
        Device::Sino(kb) => {
            let st = kb.status()?;
            let payload = json!({
                "device": kb.path(),
                "protocol": "Sino Wealth (258a:013b)",
                "mode_id": st.mode,
                "mode": sino_mode_name(st.mode),
                "speed": st.speed,
                "brightness": st.brightness,
            });
            if g.json {
                print_json(&payload);
            } else {
                println!("Device:        {}", kb.path());
                println!("Protocol:      Sino Wealth 258a:013b");
                println!("Mode:          {} {}", st.mode, sino_mode_name(st.mode));
                println!("Speed:         {} / 5", st.speed);
                println!("Brightness:    {} / 5", st.brightness);
            }
        }
    }
    Ok(())
}

fn opt_i64(opts: &Opts, names: &[&str]) -> Result<Option<i64>, String> {
    for n in names {
        if let Some(v) = opts.values.get(*n) {
            return v.parse::<i64>().map(Some).map_err(|_| format!("{n} must be an integer, got {v:?}"));
        }
    }
    Ok(None)
}

fn opt_str(opts: &Opts, names: &[&str]) -> Option<String> {
    names.iter().find_map(|n| opts.values.get(*n).cloned())
}

fn cmd_effect(g: &Globals, opts: &Opts) -> Result<(), String> {
    let mode = opts.positional.first().cloned();
    let positional_speed = opts
        .positional
        .get(1)
        .map(|v| v.parse::<i64>().map_err(|_| format!("speed must be an integer, got {v:?}")))
        .transpose()?;
    let positional_brightness = opts
        .positional
        .get(2)
        .map(|v| v.parse::<i64>().map_err(|_| format!("brightness must be an integer, got {v:?}")))
        .transpose()?;
    let brightness = opt_i64(opts, &["--brightness", "-b"])?.or(positional_brightness);
    let speed = opt_i64(opts, &["--speed", "-s"])?.or(positional_speed);
    let color = opt_str(opts, &["--color", "-c"]);
    let direction = opt_i64(opts, &["--direction", "-d"])?;
    let variant = opt_i64(opts, &["--variant"])?;
    let random = if opts.flags.contains("--random") {
        Some(true)
    } else if opts.flags.contains("--no-random") {
        Some(false)
    } else {
        None
    };
    if mode.is_none() && brightness.is_none() && speed.is_none() && color.is_none()
        && direction.is_none() && variant.is_none() && random.is_none()
    {
        return Err("give a mode and/or at least one effect option".into());
    }
    let dev = open(g, true)?;
    match dev {
        Device::EVision(kb) => {
            let fields = EffectFields {
                mode,
                brightness,
                speed,
                color,
                direction,
                random,
                variant,
                custom_group: None,
            };
            let result = kb.set_effect(&fields, None, 0)?;
            if g.json {
                print_json(&result);
            } else {
                println!("Applied and verified hardware effect:");
                println!("Mode:          {:02x} {} — {}", result["mode_id"].as_u64().unwrap_or(0), result["mode"].as_str().unwrap_or("?"), result["mode_label"].as_str().unwrap_or("?"));
                println!("Brightness:    {} / 4", result["brightness"]);
                println!("Speed:         {} / 4", result["speed"]);
                println!("Direction:     {}", result["direction"]);
                println!("Random colour: {}", if result["random"].as_bool().unwrap_or(false) { "yes" } else { "no" });
                println!("Colour:        #{}", result["color"].as_str().unwrap_or("000000"));
                println!("Variant (18):  {}", result["variant"]);
            }
        }
        Device::Sino(kb) => {
            if color.is_some() || direction.is_some() || random.is_some() || variant.is_some() {
                return Err("258a:013b supports only mode, speed (1-5) and brightness (1-5)".into());
            }
            let current = kb.status()?;
            let mode_id = match mode {
                Some(m) => resolve_sino_mode(&m)?,
                None => current.mode,
            };
            let st = kb.set_lighting(mode_id, speed.map(|v| v as u8), brightness.map(|v| v as u8))?;
            let payload = json!({
                "protocol": "Sino Wealth (258a:013b)",
                "mode_id": st.mode,
                "mode": sino_mode_name(st.mode),
                "speed": st.speed,
                "brightness": st.brightness,
            });
            if g.json {
                print_json(&payload);
            } else {
                println!("Applied and verified hardware effect:");
                println!("Mode:          {} {}", st.mode, sino_mode_name(st.mode));
                println!("Speed:         {} / 5", st.speed);
                println!("Brightness:    {} / 5", st.brightness);
            }
        }
    }
    Ok(())
}

fn cmd_custom(g: &Globals, sub: &[String]) -> Result<(), String> {
    let Some(cmd) = sub.first().map(|s| s.as_str()) else {
        return Err("usage: custom show|set|fill|apply ...".into());
    };
    let tokens = &sub[1..];
    match cmd {
        "show" => {
            let o = parse_sub(tokens, &["--group", "-g"])?;
            let group = opt_i64(&o, &["--group", "-g"])?.unwrap_or(0);
            let kb = evision_or_err(open(g, false)?)?;
            let colors = kb.get_custom(group as usize)?;
            let nonzero = o.flags.contains("--nonzero");
            let filtered: Vec<(String, String)> = colors
                .into_iter()
                .filter(|(_, c)| !nonzero || c != "000000")
                .collect();
            if g.json {
                let map: serde_json::Map<String, Value> = filtered
                    .iter()
                    .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                    .collect();
                print_json(&Value::Object(map));
            } else {
                println!("Custom group {group}:");
                for (name, color) in filtered {
                    println!("{:<10} {}", name, if color == "000000" { "000000 (off)".to_string() } else { color });
                }
            }
        }
        "set" => {
            let o = parse_sub(tokens, &["--group", "-g", "--default"])?;
            let group = opt_i64(&o, &["--group", "-g"])?.unwrap_or(0);
            let reset = o.flags.contains("--reset");
            if o.positional.is_empty() && !reset {
                return Err("give KEY=RRGGBB assignments or --reset".into());
            }
            let updates = parse_assignments(&o.positional)?;
            let default = parse_color(o.values.get("--default").map(String::as_str).unwrap_or("000000"))?;
            let frame = if reset {
                frame_from(&updates, default)
            } else {
                let kb = evision_or_err(open(g, false)?)?;
                let mut base = kb.read_custom(group as usize)?;
                for (slot, rgb) in &updates {
                    let off = *slot as usize * 3;
                    base[off..off + 3].copy_from_slice(rgb);
                }
                base
            };
            let kb = evision_or_err(open(g, true)?)?;
            let activate = !o.flags.contains("--no-activate");
            let result = kb.set_custom(&frame, group as usize, activate)?;
            if g.json {
                let mut payload = json!({"activated": activate, "colorset": group, "frame_hex": hex(&frame), "updated_keys": updates.len()});
                if let (Some(dst), Some(src)) = (payload.as_object_mut(), result.as_object()) {
                    for (k, v) in src { dst.insert(k.clone(), v.clone()); }
                }
                print_json(&payload);
            } else if activate {
                let lit = frame.chunks_exact(3).filter(|c| *c != [0, 0, 0]).count();
                println!("Applied and verified custom colours: {lit} lit key slot(s) in active area 0{}", if group != 0 { format!(" (mirrored to group {group})") } else { String::new() });
                println!("Updated {} key(s).", updates.len());
            } else {
                println!("Stored and verified colours in custom group {group} without switching mode.");
                println!("Updated {} key(s).", updates.len());
            }
        }
        "fill" => {
            let o = parse_sub(tokens, &["--group", "-g"])?;
            let color = o.positional.first().ok_or("usage: custom fill RRGGBB [--group N] [--no-activate]")?;
            let rgb = parse_color(color)?;
            let group = opt_i64(&o, &["--group", "-g"])?.unwrap_or(0);
            let frame = frame_from(&[], rgb);
            let kb = evision_or_err(open(g, true)?)?;
            let activate = !o.flags.contains("--no-activate");
            let result = kb.set_custom(&frame, group as usize, activate)?;
            if g.json {
                let mut payload = json!({"activated": activate, "colorset": group, "frame_hex": hex(&frame)});
                if let (Some(dst), Some(src)) = (payload.as_object_mut(), result.as_object()) {
                    for (k, v) in src { dst.insert(k.clone(), v.clone()); }
                }
                print_json(&payload);
            } else if activate {
                println!("Applied and verified custom colours: {MAP_SIZE} lit key slot(s) in active area 0{}", if group != 0 { format!(" (mirrored to group {group})") } else { String::new() });
            } else {
                println!("Stored and verified colours in custom group {group} without switching mode.");
            }
        }
        "apply" => {
            let o = parse_sub(tokens, &["--group", "-g"])?;
            let group = opt_i64(&o, &["--group", "-g"])?.unwrap_or(0);
            let kb = evision_or_err(open(g, true)?)?;
            let frame = kb.read_custom(group as usize)?;
            let result = kb.set_custom(&frame, 0, true)?;
            if g.json {
                let mut payload = json!({"activated": true, "colorset": 0, "source_group": group});
                if let (Some(dst), Some(src)) = (payload.as_object_mut(), result.as_object()) {
                    for (k, v) in src { dst.insert(k.clone(), v.clone()); }
                }
                print_json(&payload);
            } else {
                println!("Applied custom group {group} to the active layout (area 0) in custom mode.");
            }
        }
        _ => return Err(format!("unknown custom subcommand {cmd:?}")),
    }
    Ok(())
}

fn cmd_backup(g: &Globals, opts: &Opts) -> Result<(), String> {
    let file = opts.positional.first().ok_or("usage: backup FILE.json")?;
    let kb = evision_or_err(open(g, false)?)?;
    let doc = kb.backup(file)?;
    if g.json {
        print_json(&doc);
    } else {
        let mut counts = Vec::new();
        for gidx in 0..COLORSETS {
            let raw = unhex(doc["custom"][gidx.to_string()].as_str().unwrap_or(""))?;
            let lit = raw.chunks_exact(3).filter(|c| *c != [0, 0, 0]).count();
            counts.push(format!("group {gidx}={lit}"));
        }
        println!("Backup written: {file}");
        println!("  config (0x1D): {}", doc["config_hex"].as_str().unwrap_or(""));
        println!("  custom lit slots: {}", counts.join(", "));
        println!("  capabilities: {}", doc["caps_hex"].as_str().unwrap_or(""));
    }
    Ok(())
}

fn cmd_restore(g: &Globals, opts: &Opts) -> Result<(), String> {
    let file = opts.positional.first().ok_or("usage: restore FILE.json [--config-only|--custom-only]")?;
    let config = !opts.flags.contains("--custom-only");
    let custom = !opts.flags.contains("--config-only");
    let kb = evision_or_err(open(g, true)?)?;
    let result = kb.restore(file, config, custom)?;
    if g.json {
        print_json(&result);
    } else {
        let mut parts = Vec::new();
        if result["config"].as_bool().unwrap_or(false) { parts.push("config block"); }
        if result["custom"].as_bool().unwrap_or(false) { parts.push("custom colour areas"); }
        println!("Restored and verified {} from {file}", parts.join(" and "));
    }
    Ok(())
}

fn cmd_keymap(g: &Globals) -> Result<(), String> {
    let kb = evision_or_err(open(g, false)?)?;
    let info = kb.keymap_info()?;
    if g.json {
        print_json(&info);
    } else {
        let raw = info["raw_hex"].as_str().unwrap_or("");
        println!("Key map raw ({} bytes): {raw}", raw.len() / 2);
        if let Some(keys) = info["keys"].as_object() {
            for k in KEYS {
                if let Some(v) = keys.get(k.name) {
                    println!("{:<10} slot={:>3}  {}", k.name, k.slot, v.as_str().unwrap_or(""));
                }
            }
        }
    }
    Ok(())
}

fn cmd_stream(g: &Globals, opts: &Opts) -> Result<(), String> {
    let keepalive = match opt_str(opts, &["--keepalive"]) {
        Some(v) => v.parse::<f64>().map_err(|_| "--keepalive must be a number".to_string())?,
        None => 0.15,
    };
    if keepalive <= 0.0 {
        return Err("--keepalive must be positive".into());
    }
    let kb = evision_or_err(open(g, true)?)?;
    let stream = kb.stream(keepalive)?;
    if let Some(fill) = opt_str(opts, &["--fill"]) {
        stream.fill(parse_color(&fill)?);
    }
    stream.show();
    eprintln!("Streaming live frames (not saved). Commands: KEY=COLOR ..., fill COLOR, clear, quit (or EOF).");
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if matches!(line, "quit" | "exit" | "q") {
            break;
        }
        let res: Result<(), String> = (|| {
            if matches!(line, "clear" | "off") {
                stream.fill([0, 0, 0]);
                stream.show();
            } else if let Some(rest) = line.strip_prefix("fill ") {
                stream.fill(parse_color(rest.trim())?);
                stream.show();
            } else if line.contains('=') {
                let body = line.strip_prefix("set ").unwrap_or(line);
                let tokens: Vec<String> = body.split_whitespace().map(|s| s.to_string()).collect();
                let updates = parse_assignments(&tokens)?;
                stream.set_many(&updates);
                stream.show();
            } else {
                return Err("unknown stream command".into());
            }
            Ok(())
        })();
        if let Err(e) = res {
            eprintln!("stream: {e}");
        }
    }
    if let Some(e) = stream.error() {
        stream.close();
        return Err(format!("stream error: {e}"));
    }
    stream.close();
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (g, rest) = take_globals(&args)?;
    if g.help || rest.is_empty() {
        print!("{HELP}");
        return Ok(());
    }
    let cmd = rest[0].as_str();
    let tokens = &rest[1..];
    match cmd {
        "devices" => {
            let o = parse_sub(tokens, &[])?;
            cmd_devices(&g, &o);
            Ok(())
        }
        "effects" => {
            cmd_effects(&g);
            Ok(())
        }
        "keys" => {
            cmd_keys(&g);
            Ok(())
        }
        "info" => cmd_info(&g),
        "effect" => {
            let o = parse_sub(
                tokens,
                &["--brightness", "-b", "--speed", "-s", "--color", "-c", "--direction", "-d", "--variant"],
            )?;
            cmd_effect(&g, &o)
        }
        "custom" => cmd_custom(&g, tokens),
        "backup" => {
            let o = parse_sub(tokens, &[])?;
            cmd_backup(&g, &o)
        }
        "restore" => {
            let o = parse_sub(tokens, &[])?;
            cmd_restore(&g, &o)
        }
        "keymap" => cmd_keymap(&g),
        "stream" => {
            let o = parse_sub(tokens, &["--fill", "--keepalive"])?;
            cmd_stream(&g, &o)
        }
        "gui" => {
            ajazz_ak820_max::gui::run(g.path.as_deref(), g.vid, g.pid);
            Ok(())
        }
        other => Err(format!("unknown command {other:?}; run with --help")),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
