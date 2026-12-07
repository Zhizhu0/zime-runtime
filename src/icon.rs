/// Pure-Rust procedural high-DPI antialiased BGRA squircle icon renderer with a geometric "Z"
/// in Indigo->Violet gradient (active) or Slate (passthrough).
pub fn render_zime_rgba(size: u32, passthrough: bool) -> Vec<u8> {
    let s = size as usize;
    let mut buf = vec![0u8; s * s * 4];
    let fsize = size as f32;
    let radius = fsize * 0.24;
    let pad = fsize * 0.04;

    let samples = 4;
    let inv_samples = 1.0 / (samples * samples) as f32;

    for y in 0..s {
        for x in 0..s {
            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;
            let mut acc_a = 0.0f32;

            for sy in 0..samples {
                for sx in 0..samples {
                    let px = x as f32 + (sx as f32 + 0.5) / samples as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / samples as f32;

                    let cx = fsize * 0.5;
                    let cy = fsize * 0.5;
                    let half = fsize * 0.5 - pad - radius;
                    let dx = (px - cx).abs() - half;
                    let dy = (py - cy).abs() - half;
                    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()
                        + dx.max(dy).min(0.0)
                        - radius;

                    if outside > 0.5 {
                        continue;
                    }
                    let bg_alpha = (0.5 - outside).clamp(0.0, 1.0);

                    let u = px / fsize;
                    let v = py / fsize;
                    let t = (u * 0.65 + v * 0.75).clamp(0.0, 1.0);

                    let (mut r, mut g, mut b) = if passthrough {
                        (
                            lerp(100.0, 71.0, t),
                            lerp(116.0, 85.0, t),
                            lerp(139.0, 105.0, t),
                        )
                    } else {
                        (
                            lerp(59.0, 124.0, t),
                            lerp(130.0, 58.0, t),
                            lerp(246.0, 237.0, t),
                        )
                    };

                    let gloss = (1.0 - ((u - 0.25).powi(2) + (v - 0.15).powi(2)).sqrt() * 1.4)
                        .clamp(0.0, 1.0)
                        * 0.18;
                    r = (r + 255.0 * gloss).min(255.0);
                    g = (g + 255.0 * gloss).min(255.0);
                    b = (b + 255.0 * gloss).min(255.0);

                    if point_in_z_glyph(u, v) {
                        r = 255.0;
                        g = 255.0;
                        b = 255.0;
                    }

                    if !passthrough {
                        let dot_d = ((u - 0.76).powi(2) + (v - 0.25).powi(2)).sqrt();
                        if dot_d < 0.065 {
                            r = 56.0;
                            g = 228.0;
                            b = 255.0;
                        }
                    }

                    acc_r += r * bg_alpha;
                    acc_g += g * bg_alpha;
                    acc_b += b * bg_alpha;
                    acc_a += bg_alpha;
                }
            }

            let a = (acc_a * inv_samples).clamp(0.0, 1.0);
            let idx = (y * s + x) * 4;
            if a > 1e-4 {
                let r = (acc_r * inv_samples / a).clamp(0.0, 255.0) as u8;
                let g = (acc_g * inv_samples / a).clamp(0.0, 255.0) as u8;
                let b = (acc_b * inv_samples / a).clamp(0.0, 255.0) as u8;
                buf[idx] = b;
                buf[idx + 1] = g;
                buf[idx + 2] = r;
                buf[idx + 3] = (a * 255.0).round() as u8;
            }
        }
    }
    buf
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn dist_to_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq > 1e-8 {
        (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cx = x1 + t * dx;
    let cy = y1 + t * dy;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

fn point_in_z_glyph(u: f32, v: f32) -> bool {
    let stroke = 0.068;
    let d1 = dist_to_segment(u, v, 0.28, 0.30, 0.72, 0.30);
    let d2 = dist_to_segment(u, v, 0.70, 0.31, 0.30, 0.70);
    let d3 = dist_to_segment(u, v, 0.28, 0.71, 0.72, 0.71);
    d1 <= stroke || d2 <= stroke * 0.95 || d3 <= stroke
}

/// Render a valid multi-size (16, 32, 48, 64) `.ico` byte buffer for either active (`false`) or
/// passthrough (`true`) mode.
pub fn render_zime_ico_bytes(passthrough: bool) -> Vec<u8> {
    let sizes = [16u32, 32u32, 48u32, 64u32];
    let mut images: Vec<(u32, Vec<u8>)> = Vec::new();

    for &sz in &sizes {
        let bgra = render_zime_rgba(sz, passthrough);
        let row_bytes = (sz * 4) as usize;
        let and_stride = (((sz + 31) / 32) * 4) as usize;
        let and_size = and_stride * sz as usize;

        let mut dib = Vec::with_capacity(40 + bgra.len() + and_size);
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&(sz as i32).to_le_bytes());
        dib.extend_from_slice(&((sz * 2) as i32).to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&((bgra.len() + and_size) as u32).to_le_bytes());
        dib.extend_from_slice(&0i32.to_le_bytes());
        dib.extend_from_slice(&0i32.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());

        for y in (0..sz as usize).rev() {
            let start = y * row_bytes;
            dib.extend_from_slice(&bgra[start..start + row_bytes]);
        }
        dib.resize(dib.len() + and_size, 0);
        images.push((sz, dib));
    }

    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());

    let mut offset = 6u32 + 16u32 * images.len() as u32;
    for (sz, dib) in &images {
        out.push(if *sz >= 256 { 0 } else { *sz as u8 });
        out.push(if *sz >= 256 { 0 } else { *sz as u8 });
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += dib.len() as u32;
    }
    for (_, dib) in &images {
        out.extend_from_slice(dib);
    }

    out
}

/// Crisp vector SVG representation of the ZIME squircle icon (for browser tabs & web UI).
pub fn render_zime_svg(passthrough: bool) -> &'static str {
    if passthrough {
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="bg" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#64748b"/>
      <stop offset="100%" stop-color="#475569"/>
    </linearGradient>
  </defs>
  <rect x="2.5" y="2.5" width="59" height="59" rx="15" fill="url(#bg)"/>
  <path d="M18 19 H46 L19 45 H46" fill="none" stroke="#ffffff" stroke-width="8.5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##
    } else {
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="bg" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#3b82f6"/>
      <stop offset="100%" stop-color="#7c3aed"/>
    </linearGradient>
    <radialGradient id="gloss" cx="25%" cy="15%" r="70%">
      <stop offset="0%" stop-color="#ffffff" stop-opacity="0.22"/>
      <stop offset="100%" stop-color="#ffffff" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect x="2.5" y="2.5" width="59" height="59" rx="15" fill="url(#bg)"/>
  <rect x="2.5" y="2.5" width="59" height="59" rx="15" fill="url(#gloss)"/>
  <path d="M18 19 H46 L19 45 H46" fill="none" stroke="#ffffff" stroke-width="8.5" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="48.5" cy="16" r="4.2" fill="#38e4ff"/>
</svg>"##
    }
}

/// Write a valid multi-size (16, 32, 48, 64) `.ico` file for active mode (`false`).
pub fn write_ico_file(path: &std::path::Path) -> std::io::Result<()> {
    write_ico_file_mode(path, false)
}

/// Write a valid multi-size (16, 32, 48, 64) `.ico` file for either active (`false`) or passthrough (`true`) mode.
pub fn write_ico_file_mode(path: &std::path::Path, passthrough: bool) -> std::io::Result<()> {
    let out = render_zime_ico_bytes(passthrough);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(path, out)
}
