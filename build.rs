use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    let assets_dir = Path::new("assets");
    let resources_dir = Path::new("resources");
    let _ = fs::create_dir_all(assets_dir);
    let _ = fs::create_dir_all(resources_dir);

    // Generate brand app.ico (16, 32, 48, 256 PNG-in-ICO) + logo_256.png for in-app & tray rendering
    let ico_path = assets_dir.join("app.ico");
    let logo_png_path = assets_dir.join("logo_256.png");
    generate_app_ico(&ico_path, &logo_png_path).expect("failed to generate app.ico");

    // Generate crisp copy tick WAV (25ms subtle ping)
    let wav_path = assets_dir.join("copy_tick.wav");
    generate_copy_wav(&wav_path).expect("failed to generate copy_tick.wav");

    // Write RC file with app icon + Windows VS_VERSION_INFO metadata
    // (FileDescription controls the display name in Task Manager Processes & Startup tabs,
    //  so Windows displays "SnapPaste" instead of "SnapPaste.exe").
    let rc_path = resources_dir.join("app.rc");
    let pkg_ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.1".to_string());
    let mut parts = pkg_ver
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u16>().ok());
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(1);
    let patch = parts.next().unwrap_or(0);
    let build = parts.next().unwrap_or(0);
    let file_ver_csv = format!("{major},{minor},{patch},{build}");
    let file_ver_dot = format!("{major}.{minor}.{patch}.{build}");

    let rc_content = format!(
        r#"1 ICON "../assets/app.ico"

1 VERSIONINFO
FILEVERSION {file_ver_csv}
PRODUCTVERSION {file_ver_csv}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "SnapPaste"
            VALUE "FileDescription", "SnapPaste"
            VALUE "FileVersion", "{file_ver_dot}"
            VALUE "InternalName", "SnapPaste"
            VALUE "OriginalFilename", "SnapPaste.exe"
            VALUE "ProductName", "SnapPaste"
            VALUE "ProductVersion", "{pkg_ver}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );
    fs::write(&rc_path, rc_content).expect("failed to write app.rc");

    #[cfg(target_os = "windows")]
    {
        embed_resource::compile(&rc_path, embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}

fn generate_copy_wav(path: &Path) -> std::io::Result<()> {
    let sample_rate: u32 = 44100;
    let duration_ms: u32 = 38;
    let num_samples = (sample_rate * duration_ms) / 1000;
    let data_size = num_samples * 2;
    let file_size = 36 + data_size;

    let mut buf = Vec::with_capacity((file_size + 8) as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&file_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());

    for i in 0..num_samples {
        let t = i as f32 / sample_rate as f32;
        let progress = i as f32 / num_samples as f32;
        let env = (1.0 - progress).powf(2.2) * (progress * 20.0).min(1.0);
        let freq = 980.0 + 420.0 * (1.0 - progress);
        let sample = (2.0 * std::f32::consts::PI * freq * t).sin() * env * 0.28;
        let pcm = (sample * i16::MAX as f32) as i16;
        buf.extend_from_slice(&pcm.to_le_bytes());
    }

    fs::write(path, buf)
}

fn generate_app_ico(path: &Path, logo_png_path: &Path) -> std::io::Result<()> {
    let sizes: [u32; 4] = [16, 32, 48, 256];
    let mut png_blobs = Vec::with_capacity(sizes.len());
    for &s in &sizes {
        let rgba = render_icon_rgba(s);
        let blob = encode_png(s, s, &rgba);
        if s == 256 {
            fs::write(logo_png_path, &blob)?;
        }
        png_blobs.push(blob);
    }

    let mut file = File::create(path)?;
    // ICONDIR
    file.write_all(&0u16.to_le_bytes())?; // reserved
    file.write_all(&1u16.to_le_bytes())?; // type = ICO
    file.write_all(&(sizes.len() as u16).to_le_bytes())?;

    let mut offset: u32 = 6 + (sizes.len() as u32) * 16;
    for (&s, blob) in sizes.iter().zip(&png_blobs) {
        let dim = if s >= 256 { 0u8 } else { s as u8 };
        file.write_all(&[dim, dim, 0, 0])?; // w, h, color count, reserved
        file.write_all(&1u16.to_le_bytes())?; // planes
        file.write_all(&32u16.to_le_bytes())?; // bpp
        file.write_all(&(blob.len() as u32).to_le_bytes())?;
        file.write_all(&offset.to_le_bytes())?;
        offset += blob.len() as u32;
    }

    for blob in png_blobs {
        file.write_all(&blob)?;
    }
    Ok(())
}

/// Renders SnapPaste Plan A icon: luminous sky-to-cobalt superellipse squircle
/// with translucent frosted back sheet, crisp white foreground card, blue accent bars,
/// and a circular #1677FF lightning snap badge at bottom-right.
fn render_icon_rgba(size: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let inv = 1.0 / s;

    // 4x4 supersampling for crisp anti-aliased edges at small icon sizes, 2x2 at 256px
    let samples = if size <= 64 { 4 } else { 2 };
    let sample_inv = 1.0 / (samples * samples) as f32;

    for y in 0..size {
        for x in 0..size {
            let mut r_acc = 0.0f32;
            let mut g_acc = 0.0f32;
            let mut b_acc = 0.0f32;
            let mut a_acc = 0.0f32;

            for sy in 0..samples {
                for sx in 0..samples {
                    let u = (x as f32 + (sx as f32 + 0.5) / samples as f32) * inv;
                    let v = (y as f32 + (sy as f32 + 0.5) / samples as f32) * inv;

                    // Apple/Win11 continuous superellipse squircle (n = 4.6)
                    let squircle = squircle_dist(u - 0.5, v - 0.5, 0.478, 4.6);
                    if squircle > 1.0 {
                        continue;
                    }

                    // 1. 3-stop luminous gradient: #38BDF8 -> #1677FF -> #1D4ED8
                    let t = (0.52 * u + 0.48 * v).clamp(0.0, 1.0);
                    let (mut r, mut g, mut b) = if t < 0.5 {
                        let k = t * 2.0;
                        (lerp(56.0, 22.0, k), lerp(189.0, 119.0, k), lerp(248.0, 255.0, k))
                    } else {
                        let k = (t - 0.5) * 2.0;
                        (lerp(22.0, 29.0, k), lerp(119.0, 78.0, k), lerp(255.0, 216.0, k))
                    };

                    // Soft top-left sky glow
                    let gd2 = ((u - 0.22) * (u - 0.22) + (v - 0.18) * (v - 0.18)) / (0.55 * 0.55);
                    let gw = (-gd2 * 2.4).exp() * 0.35;
                    r = lerp(r, 147.0, gw);
                    g = lerp(g, 197.0, gw);
                    b = lerp(b, 253.0, gw);

                    // Top subtle specular rim sheen
                    let sheen = (-((v - 0.04) / 0.14).powi(2)).exp()
                        * 0.12
                        * (1.0 - (u - 0.5).abs() * 1.1).max(0.0);
                    if sheen > 0.0 {
                        r = (r + 255.0 * sheen).min(255.0);
                        g = (g + 255.0 * sheen).min(255.0);
                        b = (b + 255.0 * sheen).min(255.0);
                    }

                    // Subtle inner white glass rim
                    if squircle > 0.965 {
                        (r, g, b) = blend_rgb(r, g, b, 255.0, 255.0, 255.0, 0.22);
                    }

                    // 2. Back translucent frosted glass card + soft ambient shadow
                    let back_sh_sdf = rounded_rect_sdf(u - 0.445, v - 0.494, 0.227, 0.256, 0.082);
                    if back_sh_sdf > 0.0 && back_sh_sdf < 0.085 {
                        let sh = (-((back_sh_sdf / 0.042).powi(2))).exp() * 0.26;
                        (r, g, b) = blend_rgb(r, g, b, 8.0, 35.0, 110.0, sh);
                    } else if back_sh_sdf <= 0.0 {
                        (r, g, b) = blend_rgb(r, g, b, 8.0, 35.0, 110.0, 0.26);
                    }

                    let back_sdf = rounded_rect_sdf(u - 0.445, v - 0.467, 0.227, 0.256, 0.082);
                    if back_sdf <= 0.0 {
                        (r, g, b) = blend_rgb(r, g, b, 255.0, 255.0, 255.0, 0.45);
                        if back_sdf > -0.011 {
                            (r, g, b) = blend_rgb(r, g, b, 255.0, 255.0, 255.0, 0.42);
                        }
                    }

                    // 3. Front crisp white card + soft elevation drop shadow
                    let front_sh_sdf = rounded_rect_sdf(u - 0.555, v - 0.582, 0.234, 0.258, 0.086);
                    if front_sh_sdf > 0.0 && front_sh_sdf < 0.11 {
                        let sh = (-((front_sh_sdf / 0.052).powi(2))).exp() * 0.36;
                        (r, g, b) = blend_rgb(r, g, b, 8.0, 30.0, 100.0, sh);
                    } else if front_sh_sdf <= 0.0 {
                        (r, g, b) = blend_rgb(r, g, b, 8.0, 30.0, 100.0, 0.36);
                    }

                    let front_sdf = rounded_rect_sdf(u - 0.555, v - 0.547, 0.234, 0.258, 0.086);
                    if front_sdf <= 0.0 {
                        (r, g, b) = blend_rgb(r, g, b, 255.0, 255.0, 255.0, 0.975);

                        // Blue accent bar + two soft sky-blue preview lines
                        if rounded_rect_sdf(u - 0.498, v - 0.408, 0.092, 0.022, 0.021) <= 0.0 {
                            (r, g, b) = blend_rgb(r, g, b, 22.0, 119.0, 255.0, 0.85);
                        } else if rounded_rect_sdf(u - 0.551, v - 0.490, 0.145, 0.018, 0.017) <= 0.0 {
                            (r, g, b) = blend_rgb(r, g, b, 191.0, 219.0, 254.0, 0.95);
                        } else if rounded_rect_sdf(u - 0.522, v - 0.564, 0.115, 0.018, 0.017) <= 0.0 {
                            (r, g, b) = blend_rgb(r, g, b, 219.0, 234.0, 254.0, 0.95);
                        }

                        // Circular #1677FF snap lightning badge at bottom-right of front card
                        let bdx = u - 0.676;
                        let bdy = v - 0.691;
                        let badge_dist = (bdx * bdx + bdy * bdy).sqrt();
                        if badge_dist <= 0.078 {
                            r = 22.0;
                            g = 119.0;
                            b = 255.0;
                            if inside_snap_bolt(u, v) {
                                r = 255.0;
                                g = 255.0;
                                b = 255.0;
                            }
                        }
                    }

                    r_acc += r;
                    g_acc += g;
                    b_acc += b;
                    a_acc += 255.0;
                }
            }

            let idx = ((y * size + x) * 4) as usize;
            let a = (a_acc * sample_inv).round().clamp(0.0, 255.0) as u8;
            if a > 0 {
                let norm = 1.0 / (a_acc / 255.0);
                pixels[idx] = (r_acc * norm).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 1] = (g_acc * norm).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 2] = (b_acc * norm).round().clamp(0.0, 255.0) as u8;
                pixels[idx + 3] = a;
            }
        }
    }
    pixels
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn blend_rgb(br: f32, bg: f32, bb: f32, fr: f32, fg: f32, fb: f32, alpha: f32) -> (f32, f32, f32) {
    let a = alpha.clamp(0.0, 1.0);
    (br * (1.0 - a) + fr * a, bg * (1.0 - a) + fg * a, bb * (1.0 - a) + fb * a)
}

fn squircle_dist(px: f32, py: f32, r: f32, n: f32) -> f32 {
    let dx = (px.abs() / r).powf(n);
    let dy = (py.abs() / r).powf(n);
    (dx + dy).powf(1.0 / n)
}

fn rounded_rect_sdf(px: f32, py: f32, hx: f32, hy: f32, radius: f32) -> f32 {
    let qx = px.abs() - (hx - radius);
    let qy = py.abs() - (hy - radius);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - radius
}

fn inside_snap_bolt(u: f32, v: f32) -> bool {
    const POLY: [(f32, f32); 6] = [
        (0.6875, 0.6406),
        (0.6406, 0.6992),
        (0.6758, 0.6992),
        (0.6602, 0.7461),
        (0.7148, 0.6836),
        (0.6797, 0.6836),
    ];
    let mut inside = false;
    let mut j = POLY.len() - 1;
    for i in 0..POLY.len() {
        let (xi, yi) = POLY[i];
        let (xj, yj) = POLY[j];
        let intersect = ((yi > v) != (yj > v))
            && (u < (xj - xi) * (v - yi) / (yj - yi + 1e-6) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Minimal uncompressed-deflate PNG encoder (zero external build-dep needed).
fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut out, b"IHDR", &ihdr);

    let row_bytes = (width * 4) as usize;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0); // filter type None
        let start = y * row_bytes;
        raw.extend_from_slice(&rgba[start..start + row_bytes]);
    }
    let zlib = zlib_stored(&raw);
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 64);
    out.push(0x78);
    out.push(0x01);

    let max_block = 65535usize;
    let mut pos = 0;
    while pos < data.len() {
        let end = (pos + max_block).min(data.len());
        let is_last = if end == data.len() { 1u8 } else { 0u8 };
        let len = (end - pos) as u16;
        let nlen = !len;
        out.push(is_last);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&nlen.to_le_bytes());
        out.extend_from_slice(&data[pos..end]);
        pos = end;
    }

    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}
