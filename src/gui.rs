//! GTK4 / libadwaita graphical configurator.

use adw::prelude::*;
use gtk4 as gtk;
use gtk::glib;
use libadwaita as adw;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::device::Device;
use crate::keyboard::{EffectFields, Stream};
use crate::layout::{frame_from, parse_color, KEYS, PANEL_HEIGHT, PANEL_WIDTH};
use crate::modes::{mode_by_id, MODES};
use crate::sino::SINO_MODES;

struct UiState {
    device: Option<Device>,
    is_sino: bool,
    mode_ids: Vec<u8>,
    draft: HashMap<String, [u8; 3]>,
    live: Option<Stream>,
}

#[derive(Clone)]
struct Widgets {
    lbl_device: gtk::Label,
    lbl_status: gtk::Label,
    row_mode: adw::ComboRow,
    spin_brightness: gtk::SpinButton,
    spin_speed: gtk::SpinButton,
    spin_direction: gtk::SpinButton,
    spin_variant: gtk::SpinButton,
    entry_color: gtk::Entry,
    chk_random: gtk::CheckButton,
    btn_apply: gtk::Button,
    extra_rows: Vec<adw::ActionRow>,
    grp_custom: adw::PreferencesGroup,
    grp_preview: adw::PreferencesGroup,
    entry_paint: gtk::Entry,
    combo_group: adw::ComboRow,
    chk_activate: gtk::CheckButton,
    btn_apply_custom: gtk::Button,
    btn_load_group: gtk::Button,
    btn_fill: gtk::Button,
    btn_clear: gtk::Button,
    entry_backup: gtk::Entry,
    btn_backup: gtk::Button,
    btn_restore: gtk::Button,
    chk_live: gtk::CheckButton,
    canvas: gtk::DrawingArea,
    lbl_sino_note: gtk::Label,
}

fn panel_transform(w: f64, h: f64) -> (f64, f64, f64) {
    let scale = (w / PANEL_WIDTH as f64).min(h / PANEL_HEIGHT as f64) * 0.96;
    let ox = (w - PANEL_WIDTH as f64 * scale) / 2.0;
    let oy = (h - PANEL_HEIGHT as f64 * scale) / 2.0;
    (scale, ox, oy)
}

fn contrast_text(rgb: [u8; 3]) -> (f64, f64, f64) {
    let lum = 0.299 * rgb[0] as f64 + 0.587 * rgb[1] as f64 + 0.114 * rgb[2] as f64;
    if lum > 140.0 { (0.06, 0.06, 0.06) } else { (0.96, 0.96, 0.96) }
}

fn draft_frame(draft: &HashMap<String, [u8; 3]>) -> Vec<u8> {
    let updates: Vec<(u8, [u8; 3])> = KEYS
        .iter()
        .map(|k| (k.slot, draft.get(k.name).copied().unwrap_or([0, 0, 0])))
        .collect();
    frame_from(&updates, [0, 0, 0])
}

fn stop_live(st: &mut UiState, syncing: &Rc<Cell<bool>>, chk: &gtk::CheckButton) {
    if let Some(s) = st.live.take() {
        s.close();
    }
    if chk.is_active() {
        syncing.set(true);
        chk.set_active(false);
        syncing.set(false);
    }
}

fn set_status(w: &Widgets, text: &str) {
    w.lbl_status.set_label(text);
}

fn refresh(ui: &Rc<RefCell<UiState>>, w: &Widgets, syncing: &Rc<Cell<bool>>, path: Option<&str>, vid: Option<u16>, pid: Option<u16>) {
    {
        let mut st = ui.borrow_mut();
        stop_live(&mut st, syncing, &w.chk_live);
        st.device = None;
        st.mode_ids.clear();
    }
    let opened = Device::open(path, vid, pid, true, false);
    let dev = match opened {
        Ok(d) => d,
        Err(e) => {
            w.lbl_device.set_label("No device");
            set_status(w, &format!("Not connected: {e}"));
            return;
        }
    };
    let is_sino = matches!(dev, Device::Sino(_));
    let info_res = match &dev {
        Device::EVision(kb) => kb.info(),
        Device::Sino(kb) => kb.status().map(|st| {
            serde_json::json!({
                "mode_id": st.mode,
                "speed": st.speed,
                "brightness": st.brightness,
            })
        }),
    };
    let info = match info_res {
        Ok(v) => v,
        Err(e) => {
            w.lbl_device.set_label("Device error");
            set_status(w, &format!("Read failed: {e}"));
            return;
        }
    };

    if is_sino {
        let labels: Vec<String> = SINO_MODES.iter().map(|(id, n)| format!("{id} {n}")).collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let sl = gtk::StringList::new(&refs);
        w.row_mode.set_model(Some(&sl));
        w.spin_brightness.set_range(1.0, 5.0);
        w.spin_brightness.set_increments(1.0, 1.0);
        w.spin_brightness.set_value(info["brightness"].as_f64().unwrap_or(3.0));
        w.spin_speed.set_range(1.0, 5.0);
        w.spin_speed.set_increments(1.0, 1.0);
        w.spin_speed.set_value(info["speed"].as_f64().unwrap_or(3.0));
        let mode_id = info["mode_id"].as_u64().unwrap_or(0) as u8;
        let idx = SINO_MODES.iter().position(|(m, _)| *m == mode_id).unwrap_or(0) as u32;
        w.row_mode.set_selected(idx);
        for r in &w.extra_rows {
            r.set_visible(false);
        }
        w.grp_custom.set_visible(false);
        w.grp_preview.set_visible(false);
        w.canvas.set_visible(false);
        w.lbl_sino_note.set_visible(true);
        w.lbl_device.set_label(&format!("Sino Wealth 258a:013b — {}", dev.path()));
        set_status(w, "Connected (Sino Wealth protocol: mode, speed, brightness).");
        let mut st = ui.borrow_mut();
        st.device = Some(dev);
        st.is_sino = true;
        st.mode_ids = SINO_MODES.iter().map(|(m, _)| *m).collect();
        return;
    }

    let labels: Vec<String> = MODES.iter().map(|m| format!("{:02x} {} — {}", m.id, m.name, m.label)).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let sl = gtk::StringList::new(&refs);
    w.row_mode.set_model(Some(&sl));
    w.spin_brightness.set_range(0.0, 4.0);
    w.spin_brightness.set_increments(1.0, 1.0);
    w.spin_brightness.set_value(info["brightness"].as_f64().unwrap_or(3.0));
    w.spin_speed.set_range(0.0, 4.0);
    w.spin_speed.set_increments(1.0, 1.0);
    w.spin_speed.set_value(info["speed"].as_f64().unwrap_or(0.0));
    w.spin_direction.set_range(0.0, 1.0);
    w.spin_direction.set_increments(1.0, 1.0);
    w.spin_direction.set_value(info["direction"].as_f64().unwrap_or(0.0));
    w.spin_variant.set_range(0.0, 3.0);
    w.spin_variant.set_increments(1.0, 1.0);
    w.spin_variant.set_value(info["variant"].as_f64().unwrap_or(0.0));
    w.chk_random.set_active(info["random"].as_bool().unwrap_or(false));
    w.entry_color.set_text(info["color"].as_str().unwrap_or("ffffff"));
    let mode_id = info["mode_id"].as_u64().unwrap_or(6) as u8;
    let idx = MODES.iter().position(|m| m.id == mode_id).unwrap_or(0) as u32;
    w.row_mode.set_selected(idx);
    for r in &w.extra_rows {
        r.set_visible(true);
    }
    w.grp_custom.set_visible(true);
    w.grp_preview.set_visible(true);
    w.canvas.set_visible(true);
    w.lbl_sino_note.set_visible(false);

    let mut draft: HashMap<String, [u8; 3]> = HashMap::new();
    if let Device::EVision(kb) = &dev {
        if let Ok(colors) = kb.get_custom(0) {
            for (name, hexstr) in colors {
                if let Ok(rgb) = parse_color(&hexstr) {
                    draft.insert(name, rgb);
                }
            }
        }
    }
    let label = match &dev {
        Device::EVision(kb) => kb.label().to_string(),
        Device::Sino(kb) => kb.path().to_string(),
    };
    w.lbl_device.set_label(&format!("EVision V2 — {label}"));
    set_status(w, "Connected. Changes are verified by readback.");
    {
        let mut st = ui.borrow_mut();
        st.device = Some(dev);
        st.is_sino = false;
        st.mode_ids = MODES.iter().map(|m| m.id).collect();
        st.draft = draft;
    }
    w.canvas.queue_draw();
}

fn build_ui(app: &adw::Application, path: Option<String>, vid: Option<u16>, pid: Option<u16>) {
    let win = adw::ApplicationWindow::builder()
        .application(app)
        .title("AJAZZ AK820 Max — Linux RGB configurator")
        .default_width(1120)
        .default_height(650)
        .build();

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new("AJAZZ AK820 Max", "Linux RGB configurator")));
    let btn_refresh = gtk::Button::with_label("Refresh");
    header.pack_end(&btn_refresh);

    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(16)
        .margin_top(12)
        .margin_bottom(8)
        .margin_start(16)
        .margin_end(16)
        .vexpand(true)
        .build();

    // ---- Left controls ----
    let left = gtk::Box::new(gtk::Orientation::Vertical, 12);
    left.set_size_request(390, -1);
    let lbl_device = gtk::Label::builder().label("Connecting…").xalign(0.0).wrap(true).build();
    lbl_device.add_css_class("heading");
    left.append(&lbl_device);

    let grp_effect = adw::PreferencesGroup::builder()
        .title("Hardware effect")
        .description("Stored on the keyboard and verified by readback.")
        .build();
    let row_mode = adw::ComboRow::builder().title("Mode").build();
    grp_effect.add(&row_mode);

    let spin_brightness = gtk::SpinButton::with_range(0.0, 4.0, 1.0);
    let row_bright = adw::ActionRow::builder().title("Brightness").build();
    row_bright.add_suffix(&spin_brightness);
    grp_effect.add(&row_bright);

    let spin_speed = gtk::SpinButton::with_range(0.0, 4.0, 1.0);
    let row_speed = adw::ActionRow::builder().title("Speed").build();
    row_speed.add_suffix(&spin_speed);
    grp_effect.add(&row_speed);

    let spin_direction = gtk::SpinButton::with_range(0.0, 1.0, 1.0);
    let row_direction = adw::ActionRow::builder().title("Direction").build();
    row_direction.add_suffix(&spin_direction);
    grp_effect.add(&row_direction);

    let chk_random = gtk::CheckButton::new();
    let row_random = adw::ActionRow::builder().title("Random colour").build();
    row_random.add_suffix(&chk_random);
    grp_effect.add(&row_random);

    let entry_color = gtk::Entry::builder().text("ffffff").width_chars(9).build();
    let row_color = adw::ActionRow::builder().title("Colour (RRGGBB)").build();
    row_color.add_suffix(&entry_color);
    grp_effect.add(&row_color);

    let spin_variant = gtk::SpinButton::with_range(0.0, 3.0, 1.0);
    let row_variant = adw::ActionRow::builder().title("Variant (0-3)").build();
    row_variant.add_suffix(&spin_variant);
    grp_effect.add(&row_variant);

    let btn_apply = gtk::Button::with_label("Apply effect");
    btn_apply.add_css_class("suggested-action");
    grp_effect.add(&btn_apply);
    left.append(&grp_effect);

    let grp_custom = adw::PreferencesGroup::builder()
        .title("Custom per-key colours")
        .description("Click keys on the right to paint, then Apply custom.")
        .build();
    let entry_paint = gtk::Entry::builder().text("ff0000").width_chars(9).build();
    let row_paint = adw::ActionRow::builder().title("Paint colour").build();
    row_paint.add_suffix(&entry_paint);
    grp_custom.add(&row_paint);

    let combo_group = adw::ComboRow::builder()
        .title("Custom group")
        .model(&gtk::StringList::new(&["0", "1", "2"]))
        .build();
    grp_custom.add(&combo_group);

    let chk_activate = gtk::CheckButton::new();
    chk_activate.set_active(true);
    let row_activate = adw::ActionRow::builder().title("Activate custom mode").build();
    row_activate.add_suffix(&chk_activate);
    grp_custom.add(&row_activate);

    let custom_btns = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let btn_apply_custom = gtk::Button::with_label("Apply custom");
    let btn_load_group = gtk::Button::with_label("Load group");
    let btn_fill = gtk::Button::with_label("Fill all");
    let btn_clear = gtk::Button::with_label("Clear all");
    custom_btns.append(&btn_apply_custom);
    custom_btns.append(&btn_load_group);
    custom_btns.append(&btn_fill);
    custom_btns.append(&btn_clear);
    grp_custom.add(&custom_btns);
    left.append(&grp_custom);

    let grp_preview = adw::PreferencesGroup::builder().title("Preview and backup").build();
    let chk_live = gtk::CheckButton::new();
    let row_live = adw::ActionRow::builder()
        .title("Live preview")
        .subtitle("Streams the painted layout without saving")
        .build();
    row_live.add_suffix(&chk_live);
    grp_preview.add(&row_live);

    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let entry_backup = gtk::Entry::builder()
        .text(format!("{home}/ajazz-ak820-backup.json"))
        .hexpand(true)
        .build();
    let row_backup = adw::ActionRow::builder().title("Backup file").build();
    row_backup.add_suffix(&entry_backup);
    grp_preview.add(&row_backup);

    let backup_btns = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let btn_backup = gtk::Button::with_label("Backup");
    let btn_restore = gtk::Button::with_label("Restore");
    backup_btns.append(&btn_backup);
    backup_btns.append(&btn_restore);
    grp_preview.add(&backup_btns);
    left.append(&grp_preview);

    let left_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .width_request(410)
        .child(&left)
        .build();

    // ---- Right: keyboard canvas ----
    let right = gtk::Box::new(gtk::Orientation::Vertical, 8);
    right.set_hexpand(true);
    let canvas = gtk::DrawingArea::builder()
        .content_width(700)
        .content_height(260)
        .hexpand(true)
        .vexpand(true)
        .build();
    canvas.set_cursor_from_name(Some("crosshair"));
    let lbl_sino_note = gtk::Label::builder()
        .label("Sino Wealth 258a:013b: lighting modes, speed and brightness are available.\nPer-key RGB, live streaming, backup and keymap require the EVision V2 protocol.")
        .wrap(true)
        .visible(false)
        .vexpand(true)
        .build();
    right.append(&canvas);
    right.append(&lbl_sino_note);

    content.append(&left_scroll);
    content.append(&right);

    let lbl_status = gtk::Label::builder().label("Starting…").xalign(0.0).wrap(true).margin_start(16).margin_end(16).margin_bottom(10).build();
    outer.append(&content);
    outer.append(&lbl_status);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&outer));
    win.set_content(Some(&toolbar));

    let widgets = Widgets {
        lbl_device,
        lbl_status,
        row_mode,
        spin_brightness,
        spin_speed,
        spin_direction,
        spin_variant,
        entry_color,
        chk_random,
        btn_apply,
        extra_rows: vec![row_direction, row_random, row_color, row_variant],
        grp_custom,
        grp_preview,
        entry_paint,
        combo_group,
        chk_activate,
        btn_apply_custom,
        btn_load_group,
        btn_fill,
        btn_clear,
        entry_backup,
        btn_backup,
        btn_restore,
        chk_live,
        canvas,
        lbl_sino_note,
    };

    let ui = Rc::new(RefCell::new(UiState {
        device: None,
        is_sino: false,
        mode_ids: Vec::new(),
        draft: HashMap::new(),
        live: None,
    }));
    let syncing = Rc::new(Cell::new(false));

    // ---- Draw keyboard ----
    {
        let ui_draw = ui.clone();
        widgets.canvas.set_draw_func(move |_, cr, w, h| {
            let draft = ui_draw.borrow().draft.clone();
            let (scale, ox, oy) = panel_transform(w as f64, h as f64);
            cr.set_source_rgb(0.09, 0.10, 0.12);
            cr.paint().ok();
            for k in KEYS {
                let x0 = ox + k.x as f64 * scale;
                let y0 = oy + k.y as f64 * scale;
                let ww = k.w as f64 * scale;
                let hh = k.h as f64 * scale;
                let rgb = draft.get(k.name).copied().unwrap_or([0, 0, 0]);
                cr.set_source_rgb(rgb[0] as f64 / 255.0, rgb[1] as f64 / 255.0, rgb[2] as f64 / 255.0);
                cr.rectangle(x0, y0, ww, hh);
                cr.fill_preserve().ok();
                cr.set_source_rgb(0.33, 0.35, 0.42);
                cr.set_line_width(1.0);
                cr.stroke().ok();
                let (tr, tg, tb) = contrast_text(rgb);
                cr.set_source_rgb(tr, tg, tb);
                cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
                cr.set_font_size((8.0 * scale).clamp(6.0, 12.0));
                if let Ok(ext) = cr.text_extents(k.display) {
                    cr.move_to(x0 + (ww - ext.width()) / 2.0 - ext.x_bearing(), y0 + (hh - ext.height()) / 2.0 - ext.y_bearing());
                    cr.show_text(k.display).ok();
                }
            }
        });
    }

    // ---- Canvas click to paint ----
    {
        let ui_c = ui.clone();
        let w_paint = widgets.entry_paint.clone();
        let w_canvas = widgets.canvas.clone();
        let w_status = widgets.lbl_status.clone();
        let click = gtk::GestureClick::new();
        click.connect_pressed(move |_, _, x, y| {
            let color = match parse_color(w_paint.text().as_str()) {
                Ok(c) => c,
                Err(e) => {
                    w_status.set_label(&format!("Bad paint colour: {e}"));
                    return;
                }
            };
            let (scale, ox, oy) = panel_transform(w_canvas.width() as f64, w_canvas.height() as f64);
            let px = (x - ox) / scale;
            let py = (y - oy) / scale;
            let hit = KEYS.iter().find(|k| {
                px >= k.x as f64 && px <= (k.x + k.w) as f64 && py >= k.y as f64 && py <= (k.y + k.h) as f64
            });
            let Some(k) = hit else { return; };
            let mut st = ui_c.borrow_mut();
            st.draft.insert(k.name.to_string(), color);
            if let Some(s) = &st.live {
                s.set(k.slot, color);
                s.show();
            }
            drop(st);
            w_canvas.queue_draw();
        });
        widgets.canvas.add_controller(click);
    }

    // ---- Apply effect ----
    {
        let ui_a = ui.clone();
        let w = widgets.clone();
        let sync = syncing.clone();
        widgets.btn_apply.connect_clicked(move |_| {
            let mut st = ui_a.borrow_mut();
            stop_live(&mut st, &sync, &w.chk_live);
            let idx = w.row_mode.selected() as usize;
            let mode_id = match st.mode_ids.get(idx).copied() {
                Some(m) => m,
                None => {
                    set_status(&w, "Select a mode first.");
                    return;
                }
            };
            let brightness = w.spin_brightness.value() as i64;
            let speed = w.spin_speed.value() as i64;
            let res: Result<String, String> = match st.device.as_ref() {
                Some(Device::EVision(kb)) => {
                    let mode = mode_by_id(mode_id).map(|m| m.name.to_string()).unwrap_or_else(|| format!("{mode_id:#04x}"));
                    let fields = EffectFields {
                        mode: Some(mode),
                        brightness: Some(brightness),
                        speed: Some(speed),
                        color: Some(w.entry_color.text().to_string()),
                        direction: Some(w.spin_direction.value() as i64),
                        random: Some(w.chk_random.is_active()),
                        variant: Some(w.spin_variant.value() as i64),
                        custom_group: None,
                    };
                    kb.set_effect(&fields, None, 0).map(|v| {
                        format!(
                            "Applied and verified: {} — brightness {} / 4, speed {} / 4",
                            v["mode_label"].as_str().unwrap_or("?"),
                            v["brightness"],
                            v["speed"]
                        )
                    })
                }
                Some(Device::Sino(kb)) => kb
                    .set_lighting(mode_id, Some(speed as u8), Some(brightness as u8))
                    .map(|s| format!("Applied and verified: {} — speed {} / 5, brightness {} / 5", crate::sino::sino_mode_name(s.mode), s.speed, s.brightness)),
                None => Err("Not connected".into()),
            };
            drop(st);
            match res {
                Ok(msg) => set_status(&w, &msg),
                Err(e) => set_status(&w, &format!("Apply failed: {e}")),
            }
        });
    }

    // ---- Custom buttons ----
    {
        let ui_b = ui.clone();
        let w = widgets.clone();
        let sync = syncing.clone();
        widgets.btn_apply_custom.connect_clicked(move |_| {
            let mut st = ui_b.borrow_mut();
            stop_live(&mut st, &sync, &w.chk_live);
            let frame = draft_frame(&st.draft);
            let group = w.combo_group.selected() as usize;
            let activate = w.chk_activate.is_active();
            let res = match st.device.as_ref() {
                Some(Device::EVision(kb)) => kb.set_custom(&frame, group, activate).map(|_| {
                    let lit = frame.chunks_exact(3).filter(|c| *c != [0, 0, 0]).count();
                    format!("Applied and verified {lit} lit key slot(s){}", if group != 0 { format!(" (mirrored to group {group})") } else { String::new() })
                }),
                _ => Err("Custom colours require an EVision V2 keyboard".into()),
            };
            drop(st);
            match res {
                Ok(msg) => set_status(&w, &msg),
                Err(e) => set_status(&w, &format!("Apply custom failed: {e}")),
            }
        });
    }
    {
        let ui_l = ui.clone();
        let w = widgets.clone();
        widgets.btn_load_group.connect_clicked(move |_| {
            let group = w.combo_group.selected() as usize;
            let res = {
                let st = ui_l.borrow();
                match st.device.as_ref() {
                    Some(Device::EVision(kb)) => kb.get_custom(group),
                    _ => Err("Custom colours require an EVision V2 keyboard".into()),
                }
            };
            match res {
                Ok(colors) => {
                    let mut st = ui_l.borrow_mut();
                    for (name, hexstr) in colors {
                        if let Ok(rgb) = parse_color(&hexstr) {
                            st.draft.insert(name, rgb);
                        }
                    }
                    drop(st);
                    w.canvas.queue_draw();
                    set_status(&w, &format!("Loaded custom group {group} into the canvas."));
                }
                Err(e) => set_status(&w, &format!("Load group failed: {e}")),
            }
        });
    }
    {
        let ui_f = ui.clone();
        let w = widgets.clone();
        widgets.btn_fill.connect_clicked(move |_| {
            let color = match parse_color(w.entry_paint.text().as_str()) {
                Ok(c) => c,
                Err(e) => {
                    set_status(&w, &format!("Bad paint colour: {e}"));
                    return;
                }
            };
            let mut st = ui_f.borrow_mut();
            for k in KEYS {
                st.draft.insert(k.name.to_string(), color);
            }
            if let Some(s) = &st.live {
                s.fill(color);
                s.show();
            }
            drop(st);
            w.canvas.queue_draw();
        });
    }
    {
        let ui_c = ui.clone();
        let w = widgets.clone();
        widgets.btn_clear.connect_clicked(move |_| {
            let mut st = ui_c.borrow_mut();
            for k in KEYS {
                st.draft.insert(k.name.to_string(), [0, 0, 0]);
            }
            if let Some(s) = &st.live {
                s.fill([0, 0, 0]);
                s.show();
            }
            drop(st);
            w.canvas.queue_draw();
        });
    }

    // ---- Live preview ----
    {
        let ui_live = ui.clone();
        let w = widgets.clone();
        let sync = syncing.clone();
        widgets.chk_live.connect_toggled(move |chk| {
            if sync.get() {
                return;
            }
            let mut st = ui_live.borrow_mut();
            if chk.is_active() {
                let frame = draft_frame(&st.draft);
                let stream_res = match st.device.as_ref() {
                    Some(Device::EVision(kb)) => Some(kb.stream(0.15)),
                    _ => None,
                };
                match stream_res {
                    Some(Ok(s)) => {
                        let _ = s.set_frame(&frame);
                        s.show();
                        st.live = Some(s);
                        drop(st);
                        set_status(&w, "Live preview on (not saved).");
                    }
                    Some(Err(e)) => {
                        drop(st);
                        sync.set(true);
                        chk.set_active(false);
                        sync.set(false);
                        set_status(&w, &format!("Live preview failed: {e}"));
                    }
                    None => {
                        drop(st);
                        sync.set(true);
                        chk.set_active(false);
                        sync.set(false);
                        set_status(&w, "Live preview requires an EVision V2 keyboard.");
                    }
                }
            } else {
                if let Some(s) = st.live.take() {
                    s.close();
                }
                drop(st);
                set_status(&w, "Live preview off.");
            }
        });
    }

    // ---- Backup / restore ----
    {
        let ui_b = ui.clone();
        let w = widgets.clone();
        let sync = syncing.clone();
        widgets.btn_backup.connect_clicked(move |_| {
            let path = w.entry_backup.text().to_string();
            let res = {
                let mut st = ui_b.borrow_mut();
                stop_live(&mut st, &sync, &w.chk_live);
                match st.device.as_ref() {
                    Some(Device::EVision(kb)) => kb.backup(&path),
                    _ => Err("Backup requires an EVision V2 keyboard".into()),
                }
            };
            match res {
                Ok(_) => set_status(&w, &format!("Backup written: {path}")),
                Err(e) => set_status(&w, &format!("Backup failed: {e}")),
            }
        });
    }
    {
        let ui_r = ui.clone();
        let w = widgets.clone();
        let sync = syncing.clone();
        widgets.btn_restore.connect_clicked(move |_| {
            let path = w.entry_backup.text().to_string();
            let res = {
                let mut st = ui_r.borrow_mut();
                stop_live(&mut st, &sync, &w.chk_live);
                match st.device.as_ref() {
                    Some(Device::EVision(kb)) => kb.restore(&path, true, true),
                    _ => Err("Restore requires an EVision V2 keyboard".into()),
                }
            };
            match res {
                Ok(_) => {
                    set_status(&w, &format!("Restored and verified from {path}"));
                    refresh(&ui_r, &w, &sync, None, None, None);
                }
                Err(e) => set_status(&w, &format!("Restore failed: {e}")),
            }
        });
    }

    // ---- Refresh ----
    {
        let ui_ref = ui.clone();
        let w = widgets.clone();
        let sync = syncing.clone();
        let p = path.clone();
        btn_refresh.connect_clicked(move |_| {
            refresh(&ui_ref, &w, &sync, p.as_deref(), vid, pid);
        });
    }

    // ---- Window close ----
    {
        let ui_close = ui.clone();
        win.connect_close_request(move |_| {
            if let Some(s) = ui_close.borrow_mut().live.take() {
                s.close();
            }
            glib::Propagation::Proceed
        });
    }

    win.present();
    refresh(&ui, &widgets, &syncing, path.as_deref(), vid, pid);
}

pub fn run(path: Option<&str>, vid: Option<u16>, pid: Option<u16>) {
    let path = path.map(|s| s.to_string());
    let app = adw::Application::builder()
        .application_id("com.ajazz.Ak820Max")
        .build();
    app.connect_activate(move |app| build_ui(app, path.clone(), vid, pid));
    let _ = app.run();
}
