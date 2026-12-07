// hud.rs — Crisp native 1x pixel HUD for CPZ BT Keyboard (320x170 RGB888 buffer).
// Drawn AFTER 2x SSAA downsampling so every 5x7 glyph and border stays razor-sharp
// on the 1.9" ST7789 panel.

pub const W: usize = 320;
pub const H: usize = 170;

pub struct HudState {
    pub connected: bool,
    pub notify: bool,
    pub sent: u32,
    pub host: String,
    pub active_slot: u8,     // 1..=3
    pub slot_mask: u8,       // bit 0..2 => slots 1..3 have a paired host
    pub link_mode: String,   // "ready" | "conn" | "pair" | "adv" | "idle"
    pub passkey: Option<String>,
    pub passkey_until: f32,
    pub last_key_label: String,
    pub last_key_flash: f32, // 0..1 glow decay
    pub recent_chars: String,
    pub wpm: u32,
    pub typing_energy: f32,
    pub mood: &'static str,
    pub mode_3d: bool,
    pub skin_name: &'static str,
    pub headset_on: bool,
    pub muted: bool,
    pub exit_hold_pct: u8,   // 0 = inactive, 1..=100 = holding ESC countdown
    pub exit_hold_rem: u8,   // remaining whole seconds (3, 2, 1, 0)
    pub exit_hold_until: f32,
    pub toast: String,
    pub toast_until: f32,
    pub show_help: bool,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            connected: false,
            notify: false,
            sent: 0,
            host: "CPZ Cat".to_string(),
            active_slot: 1,
            slot_mask: 0,
            link_mode: "adv".to_string(),
            passkey: None,
            passkey_until: -10.0,
            last_key_label: String::new(),
            last_key_flash: 0.0,
            recent_chars: String::new(),
            wpm: 0,
            typing_energy: 0.0,
            mood: "IDLE",
            mode_3d: false,
            skin_name: "KURO",
            headset_on: false,
            muted: false,
            exit_hold_pct: 0,
            exit_hold_rem: 0,
            exit_hold_until: -10.0,
            toast: String::new(),
            toast_until: -10.0,
            show_help: false,
        }
    }
}

#[inline]
fn blend_px(buf: &mut [u8], x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
    if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 || a == 0 {
        return;
    }
    let idx = (y as usize * W + x as usize) * 3;
    if a == 255 {
        buf[idx] = r;
        buf[idx + 1] = g;
        buf[idx + 2] = b;
    } else {
        let af = a as u32;
        let ia = 255 - af;
        buf[idx] = ((r as u32 * af + buf[idx] as u32 * ia) / 255) as u8;
        buf[idx + 1] = ((g as u32 * af + buf[idx + 1] as u32 * ia) / 255) as u8;
        buf[idx + 2] = ((b as u32 * af + buf[idx + 2] as u32 * ia) / 255) as u8;
    }
}

fn fill_rect(buf: &mut [u8], x: i32, y: i32, w: i32, h: i32, col: (u8, u8, u8, u8)) {
    for yy in y..(y + h) {
        for xx in x..(x + w) {
            blend_px(buf, xx, yy, col.0, col.1, col.2, col.3);
        }
    }
}

fn fill_round_box(
    buf: &mut [u8],
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    fill: (u8, u8, u8, u8),
    border: (u8, u8, u8, u8),
) {
    if w < 4 || h < 4 {
        return;
    }
    for dy in 0..h {
        let inset = if dy == 0 || dy == h - 1 {
            2
        } else if dy == 1 || dy == h - 2 {
            1
        } else {
            0
        };
        for dx in inset..(w - inset) {
            let is_border = dy == 0 || dy == h - 1 || dx == inset || dx == w - inset - 1;
            let c = if is_border { border } else { fill };
            blend_px(buf, x + dx, y + dy, c.0, c.1, c.2, c.3);
        }
    }
}

fn fill_circle(buf: &mut [u8], cx: i32, cy: i32, r: i32, col: (u8, u8, u8, u8)) {
    let r2 = r * r;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r2 {
                blend_px(buf, cx + dx, cy + dy, col.0, col.1, col.2, col.3);
            }
        }
    }
}

fn glyph(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'B' => [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
        'C' => [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
        'D' => [0x1c, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1c],
        'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        'G' => [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f],
        'H' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'I' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0c],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'P' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        'Q' => [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d],
        'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        'S' => [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
        'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1b, 0x11],
        'X' => [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
        '0' => [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1f],
        '3' => [0x1e, 0x01, 0x01, 0x0e, 0x01, 0x01, 0x1e],
        '4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        '5' => [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
        '6' => [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        '7' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        '9' => [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c],
        ':' => [0x00, 0x0c, 0x0c, 0x00, 0x0c, 0x0c, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1f, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1f, 0x04, 0x04, 0x00],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '?' => [0x0e, 0x11, 0x01, 0x06, 0x04, 0x00, 0x04],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '\\' => [0x10, 0x10, 0x08, 0x04, 0x02, 0x01, 0x01],
        '^' => [0x04, 0x0a, 0x11, 0x00, 0x00, 0x00, 0x00],
        '[' => [0x0e, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0e],
        ']' => [0x0e, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0e],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        '\'' => [0x04, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00],
        '"' => [0x0a, 0x0a, 0x00, 0x00, 0x00, 0x00, 0x00],
        '=' => [0x00, 0x00, 0x1f, 0x00, 0x1f, 0x00, 0x00],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '@' => [0x0e, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0e],
        '#' => [0x0a, 0x0a, 0x1f, 0x0a, 0x1f, 0x0a, 0x0a],
        '$' => [0x04, 0x0f, 0x14, 0x0e, 0x05, 0x1e, 0x04],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '&' => [0x0c, 0x12, 0x14, 0x08, 0x15, 0x12, 0x0d],
        '*' => [0x00, 0x0a, 0x04, 0x1f, 0x04, 0x0a, 0x00],
        ';' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x08],
        '~' => [0x00, 0x00, 0x08, 0x15, 0x02, 0x00, 0x00],
        '`' => [0x08, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00],
        '{' => [0x02, 0x04, 0x04, 0x08, 0x04, 0x04, 0x02],
        '}' => [0x08, 0x04, 0x04, 0x02, 0x04, 0x04, 0x08],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        ' ' => [0x00; 7],
        _ => [0x0e, 0x11, 0x01, 0x06, 0x04, 0x00, 0x04],
    }
}

fn draw_text(buf: &mut [u8], x: i32, y: i32, text: &str, scale: i32, col: (u8, u8, u8, u8)) {
    let mut cx = x;
    for ch in text.chars() {
        let g = glyph(ch);
        for (ry, &row) in g.iter().enumerate() {
            for rx in 0..5 {
                if (row & (1 << (4 - rx))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            blend_px(
                                buf,
                                cx + rx * scale + sx,
                                y + ry as i32 * scale + sy,
                                col.0,
                                col.1,
                                col.2,
                                col.3,
                            );
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

fn draw_text_centered(buf: &mut [u8], cx: i32, y: i32, text: &str, scale: i32, col: (u8, u8, u8, u8)) {
    let w = (text.chars().count() as i32 * 6 - 1).max(0) * scale;
    draw_text(buf, cx - w / 2, y, text, scale, col);
}

fn truncate_ascii(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if out.len() >= max_chars {
            break;
        }
        if ch.is_ascii_graphic() || ch == ' ' {
            out.push(ch);
        }
    }
    if out.is_empty() {
        "-".to_string()
    } else {
        out
    }
}

/// Draw the sleek left-column BT Keyboard HUD onto the 320x170 RGB888 buffer.
pub fn draw(buf: &mut [u8], state: &HudState, t: f32) {
    let show_pair = state.passkey.is_some() && t < state.passkey_until;
    if state.show_help && !show_pair {
        draw_help_overlay(buf, state, t);
        return;
    }

    let card_x = 8;
    let card_w = 114;

    // 1) Top BT status + 3-slot multi-device switcher card
    fill_round_box(
        buf,
        card_x,
        6,
        card_w,
        35,
        (14, 24, 34, 155),
        (115, 195, 220, 88),
    );

    let pulse = 0.68 + 0.32 * (t * 3.8).sin();
    let hid_ready = state.connected && state.notify;
    let (dot_col, status_txt) = if hid_ready {
        ((82, 238, 146, 255), "BLE OK")
    } else if state.connected {
        ((250, 196, 68, (pulse * 255.0) as u8), "WAIT..")
    } else if state.link_mode == "pair" {
        ((68, 224, 255, (pulse * 255.0) as u8), "PAIR..")
    } else if state.link_mode == "conn" {
        ((250, 196, 68, (pulse * 255.0) as u8), "CONN..")
    } else {
        ((250, 196, 68, (pulse * 255.0) as u8), "ADV...")
    };
    fill_circle(buf, card_x + 9, 15, 3, dot_col);
    draw_text(buf, card_x + 16, 12, status_txt, 1, (242, 248, 252, 255));

    // Multi-host slot pills [1] [2] [3] on the top right of card 1
    let active_slot = state.active_slot.clamp(1, 3);
    for slot in 1u8..=3u8 {
        let sx = card_x + 63 + (slot as i32 - 1) * 16;
        let sy = 10;
        let is_active = slot == active_slot;
        let has_host = (state.slot_mask & (1 << (slot - 1))) != 0;
        let (pill_bg, pill_bd, digit_col) = if is_active && hid_ready {
            ((82, 238, 146, 240), (190, 255, 215, 255), (10, 24, 18, 255))
        } else if is_active && state.link_mode == "pair" {
            ((68, 218, 248, 235), (185, 248, 255, 255), (10, 22, 28, 255))
        } else if is_active {
            ((248, 196, 64, 235), (255, 236, 160, 255), (24, 18, 8, 255))
        } else if has_host {
            ((30, 52, 68, 210), (115, 195, 220, 165), (205, 234, 246, 235))
        } else {
            ((18, 30, 40, 175), (72, 108, 126, 95), (110, 142, 158, 165))
        };
        fill_round_box(buf, sx, sy, 14, 11, pill_bg, pill_bd);
        let lbl = match slot {
            1 => "1",
            2 => "2",
            _ => "3",
        };
        draw_text(buf, sx + 5, sy + 2, lbl, 1, digit_col);
    }

    let host_txt = truncate_ascii(&state.host, 16);
    draw_text(
        buf,
        card_x + 8,
        27,
        &host_txt,
        1,
        if state.connected {
            (212, 240, 68, 245)
        } else if state.link_mode == "pair" {
            (116, 232, 255, 245)
        } else {
            (188, 214, 226, 225)
        },
    );

    // 2) Middle card: PAIRING CODE overlay OR live keycap + typing stats
    if show_pair {
        let code = state.passkey.as_deref().unwrap_or("000000");
        fill_round_box(
            buf,
            card_x,
            45,
            card_w,
            74,
            (20, 26, 36, 225),
            (212, 240, 68, 230),
        );
        draw_text_centered(buf, card_x + card_w / 2, 54, "PAIRING CODE", 1, (212, 240, 68, 255));
        draw_text_centered(buf, card_x + card_w / 2, 72, code, 2, (255, 255, 255, 255));
        draw_text_centered(buf, card_x + card_w / 2, 99, "CONFIRM ON HOST", 1, (186, 214, 224, 225));
    } else {
        fill_round_box(
            buf,
            card_x,
            45,
            card_w,
            74,
            (14, 24, 34, 145),
            (115, 195, 220, 72),
        );

        // Mini tactile keycap preview
        let flash = state.last_key_flash.clamp(0.0, 1.0);
        let cap_fill = if flash > 0.15 { (210, 242, 68, 245) } else { (32, 46, 60, 220) };
        let cap_border = if flash > 0.15 { (250, 255, 185, 255) } else { (120, 165, 184, 140) };
        let cap_ink = if flash > 0.15 { (18, 20, 24, 255) } else { (225, 236, 244, 230) };
        let cap_y = 52 + if flash > 0.35 { 1 } else { 0 };
        fill_round_box(buf, card_x + 8, cap_y, 34, 21, cap_fill, cap_border);
        let key_lbl = if state.last_key_label.is_empty() { "---" } else { &state.last_key_label };
        draw_text_centered(buf, card_x + 25, cap_y + 7, key_lbl, 1, cap_ink);

        let keys_str = format!("KEY {:>4}", state.sent.min(9999));
        draw_text(buf, card_x + 48, 53, &keys_str, 1, (226, 238, 246, 240));
        let wpm_str = format!("WPM {:>4}", state.wpm.min(999));
        draw_text(
            buf,
            card_x + 48,
            65,
            &wpm_str,
            1,
            if state.wpm > 0 { (212, 240, 68, 250) } else { (160, 194, 208, 205) },
        );

        let bar_x = card_x + 8;
        let bar_y = 80;
        let bar_w = card_w - 16;
        fill_rect(buf, bar_x, bar_y, bar_w, 4, (12, 20, 28, 180));
        let fill_w = ((bar_w as f32) * state.typing_energy.clamp(0.0, 1.0)).round() as i32;
        if fill_w > 0 {
            let bar_col = if state.mood == "GRUMPY!" { (236, 92, 74, 255) } else { (212, 240, 68, 255) };
            fill_rect(buf, bar_x, bar_y, fill_w, 4, bar_col);
        }

        let recent = if state.recent_chars.is_empty() {
            "TYPE ON CPZ...".to_string()
        } else {
            truncate_ascii(&state.recent_chars, 16)
        };
        draw_text(buf, card_x + 8, 91, &recent, 1, (194, 220, 232, 220));

        let mood_col = match state.mood {
            "GRUMPY!" => (248, 120, 96, 255),
            "TYPING" => (212, 240, 68, 255),
            "ZZZ..." => (160, 208, 240, 235),
            _ => (182, 212, 224, 210),
        };
        let mood_line = format!("CAT: {}", state.mood);
        draw_text(buf, card_x + 8, 105, &mood_line, 1, mood_col);
    }

    // 3) Mode + Skin + Audio Mute + Headphone badge strip
    fill_round_box(
        buf,
        card_x,
        124,
        card_w,
        18,
        (14, 24, 34, 150),
        (115, 195, 220, 74),
    );
    let (m_bg, m_fg, m_txt) = if state.mode_3d {
        ((62, 218, 232, 235), (12, 20, 28, 255), "3D")
    } else {
        ((212, 240, 68, 235), (16, 20, 18, 255), "2D")
    };
    fill_round_box(buf, card_x + 4, 127, 19, 12, m_bg, m_bg);
    draw_text(buf, card_x + 8, 130, m_txt, 1, m_fg);
    draw_text(buf, card_x + 26, 130, state.skin_name, 1, (236, 244, 248, 240));

    // Compact 16x12 speaker / mute status pill on right side (shifts left when HP badge is active)
    let spk_x = if state.headset_on {
        card_x + card_w - 39
    } else {
        card_x + card_w - 20
    };
    let (spk_fill, spk_border, spk_fg) = if state.muted {
        ((216, 76, 68, 230), (255, 168, 158, 245), (255, 246, 244, 255))
    } else {
        ((28, 52, 64, 215), (120, 220, 210, 185), (212, 240, 68, 255))
    };
    fill_round_box(buf, spk_x, 127, 16, 12, spk_fill, spk_border);
    draw_speaker_icon(buf, spk_x + 3, 130, state.muted, spk_fg);

    if state.headset_on {
        fill_round_box(
            buf,
            card_x + card_w - 21,
            127,
            17,
            12,
            (52, 235, 208, 230),
            (140, 255, 238, 255),
        );
        draw_text(buf, card_x + card_w - 18, 130, "HP", 1, (10, 22, 26, 255));
    }

    // 4) Footer: Hold-ESC exit countdown bar > action toast > rotating hotkey hint
    let show_exit_hold = state.exit_hold_pct > 0 && t < state.exit_hold_until;
    let show_toast = !state.toast.is_empty() && t < state.toast_until;
    if show_exit_hold {
        fill_round_box(
            buf,
            card_x,
            146,
            card_w,
            17,
            (38, 18, 20, 235),
            (252, 118, 86, 255),
        );
        let inner_w = card_w - 4;
        let fill_w = ((inner_w as u32 * (state.exit_hold_pct.min(100) as u32)) / 100) as i32;
        if fill_w > 0 {
            fill_rect(buf, card_x + 2, 148, fill_w, 13, (224, 74, 58, 220));
        }
        let msg = if state.exit_hold_pct >= 100 || state.exit_hold_rem == 0 {
            "EXITING...".to_string()
        } else {
            format!("HOLD ESC {}S...", state.exit_hold_rem)
        };
        draw_text_centered(buf, card_x + card_w / 2, 151, &msg, 1, (255, 250, 245, 255));
    } else if show_toast {
        fill_round_box(
            buf,
            card_x,
            146,
            card_w,
            17,
            (24, 36, 46, 220),
            (212, 240, 68, 225),
        );
        draw_text_centered(buf, card_x + card_w / 2, 151, &state.toast, 1, (212, 240, 68, 255));
    } else {
        fill_round_box(
            buf,
            card_x,
            146,
            card_w,
            17,
            (12, 22, 30, 125),
            (115, 195, 220, 56),
        );
        let hint = match ((t as i32) / 4) % 5 {
            0 => "A+1-3:DEV A+P",
            1 => "A+D:3D  A+C:CAT",
            2 => "A+M:MUTE A+H:HP",
            3 => "A+/:HELP  S+A+H",
            _ => "HOLD ESC: EXIT",
        };
        draw_text_centered(buf, card_x + card_w / 2, 151, hint, 1, (186, 214, 226, 205));
    }
}

const HELP_ROWS: [(&str, &str); 10] = [
    ("A+1/2/3", "SWITCH HOST"),
    ("A+P", "PAIR NEW HOST"),
    ("A+BS", "UNBIND SLOT"),
    ("A+D", "2D / 3D MODE"),
    ("A+C", "COAT (+SHIFT)"),
    ("A+M", "MUTE SOUND"),
    ("A+H", "HEADSET"),
    ("A+Q/E/W", "3D CAM L/R/0"),
    ("ESC 3S", "QUIT (A+ESC)"),
    ("A+/", "HELP (S+A+H)"),
];

/// Draw the left-column on-screen shortcut cheat sheet (x=4..142, clear of 2D/3D cat & keyboard).
fn draw_help_overlay(buf: &mut [u8], state: &HudState, t: f32) {
    let card_x = 4;
    let card_y = 4;
    let card_w = 138;
    let card_h = 162;

    fill_round_box(
        buf,
        card_x,
        card_y,
        card_w,
        card_h,
        (12, 22, 32, 228),
        (115, 210, 235, 190),
    );
    fill_rect(buf, card_x + 2, card_y + 1, card_w - 4, 15, (24, 42, 58, 180));
    draw_text(buf, card_x + 6, card_y + 5, "HOTKEYS", 1, (212, 240, 68, 255));
    draw_text(buf, card_x + 84, card_y + 5, "A+/:HIDE", 1, (168, 214, 230, 230));
    fill_rect(buf, card_x + 3, card_y + 16, card_w - 6, 1, (115, 195, 220, 115));

    for (idx, &(key_col, desc_col)) in HELP_ROWS.iter().enumerate() {
        let ry = 24 + idx as i32 * 12;
        if idx % 2 == 1 {
            fill_rect(buf, card_x + 2, ry - 2, card_w - 4, 11, (22, 38, 52, 95));
        }
        draw_text(buf, card_x + 6, ry, key_col, 1, (212, 240, 68, 255));
        draw_text(buf, card_x + 54, ry, desc_col, 1, (236, 246, 252, 250));
    }

    fill_rect(buf, card_x + 3, 144, card_w - 6, 1, (115, 195, 220, 95));
    let show_exit_hold = state.exit_hold_pct > 0 && t < state.exit_hold_until;
    if show_exit_hold {
        let bx = card_x + 3;
        let bw = card_w - 6;
        fill_round_box(
            buf,
            bx,
            147,
            bw,
            15,
            (38, 18, 20, 235),
            (252, 118, 86, 255),
        );
        let inner_w = bw - 4;
        let fill_w = ((inner_w as u32 * (state.exit_hold_pct.min(100) as u32)) / 100) as i32;
        if fill_w > 0 {
            fill_rect(buf, bx + 2, 149, fill_w, 11, (224, 74, 58, 220));
        }
        let msg = if state.exit_hold_pct >= 100 || state.exit_hold_rem == 0 {
            "EXITING...".to_string()
        } else {
            format!("HOLD ESC {}S...", state.exit_hold_rem)
        };
        draw_text_centered(buf, card_x + card_w / 2, 151, &msg, 1, (255, 250, 245, 255));
    } else {
        draw_text_centered(
            buf,
            card_x + card_w / 2,
            151,
            "A+/ OR S+A+H: CLOSE",
            1,
            (168, 214, 230, 225),
        );
    }
}

/// Crisp 10x7 pixel speaker glyph: speaker cone + sound waves (ON) or cone + X (MUTED).
fn draw_speaker_icon(buf: &mut [u8], x: i32, y: i32, muted: bool, col: (u8, u8, u8, u8)) {
    // Speaker cone (5x7)
    let cone: [u8; 7] = [
        0b00001,
        0b00011,
        0b11111,
        0b11111,
        0b11111,
        0b00011,
        0b00001,
    ];
    for (ry, &row) in cone.iter().enumerate() {
        for rx in 0..5 {
            if (row & (1 << (4 - rx))) != 0 {
                blend_px(buf, x + rx, y + ry as i32, col.0, col.1, col.2, col.3);
            }
        }
    }
    // Right detail (4x7 starting at x+6): either wave arcs or crisp X
    let detail: [u8; 7] = if muted {
        [
            0b0000,
            0b1001,
            0b0110,
            0b0110,
            0b1001,
            0b0000,
            0b0000,
        ]
    } else {
        [
            0b0010,
            0b0001,
            0b1001,
            0b1001,
            0b1001,
            0b0001,
            0b0010,
        ]
    };
    for (ry, &row) in detail.iter().enumerate() {
        for rx in 0..4 {
            if (row & (1 << (3 - rx))) != 0 {
                blend_px(buf, x + 6 + rx, y + ry as i32, col.0, col.1, col.2, col.3);
            }
        }
    }
}
