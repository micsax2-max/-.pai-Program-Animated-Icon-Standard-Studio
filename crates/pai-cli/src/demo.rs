use std::f32::consts::TAU;

use image::{Rgba, RgbaImage};

/// Procedurally render a translucent glass "Video & Audio Studio" animated icon:
/// - Rounded glass squircle container with subtle specular highlight
/// - Rotating camera aperture ring in the upper-center
/// - Glowing animated cyan/violet audio waveform in the lower-middle
/// - Moving timeline scrub bar along the bottom
pub fn generate_demo_frames(size: u32, frame_count: usize) -> Vec<RgbaImage> {
    let mut frames = Vec::with_capacity(frame_count);
    let s = size as f32;

    for f in 0..frame_count {
        let phase = (f as f32) / (frame_count as f32);
        let mut img = RgbaImage::new(size, size);

        for y in 0..size {
            for x in 0..size {
                let nx = (x as f32 + 0.5) / s; // 0..1
                let ny = (y as f32 + 0.5) / s; // 0..1

                // Squircle SDF (superellipse p = 4.2)
                let sx = (nx - 0.5) * 2.0;
                let sy = (ny - 0.5) * 2.0;
                let dist = (sx.abs().powf(4.2) + sy.abs().powf(4.2)).powf(1.0 / 4.2);

                if dist > 0.96 {
                    img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                    continue;
                }

                // Soft anti-aliased edge
                let edge_alpha = ((0.96 - dist) / 0.03).clamp(0.0, 1.0);

                // Base dark translucent glass gradient
                let mut r = 14.0 + (1.0 - ny) * 24.0 + nx * 12.0;
                let mut g = 18.0 + (1.0 - ny) * 28.0 + (1.0 - nx) * 14.0;
                let mut b = 34.0 + (1.0 - ny) * 44.0 + nx * 24.0;
                let mut a = 228.0 * edge_alpha;

                // Glass rim highlight
                if dist > 0.87 {
                    let rim = ((dist - 0.87) / 0.08).clamp(0.0, 1.0);
                    let top_light = (1.0 - ny).clamp(0.0, 1.0) * 0.7 + 0.3;
                    r += rim * 125.0 * top_light;
                    g += rim * 155.0 * top_light;
                    b += rim * 210.0 * top_light;
                    a = (a + rim * 25.0).min(255.0);
                }

                // 1. Rotating camera aperture at (0.5, 0.38)
                let dx = nx - 0.5;
                let dy = ny - 0.38;
                let rad = (dx * dx + dy * dy).sqrt();
                let ang = dy.atan2(dx) - phase * TAU;

                // Outer aperture ring
                let ring_d = (rad - 0.21).abs();
                if ring_d < 0.025 {
                    let intensity = (1.0 - ring_d / 0.025).powf(1.5);
                    r += intensity * 90.0;
                    g += intensity * 195.0;
                    b += intensity * 255.0;
                }

                // 6 rotating aperture blades inside the lens
                if rad > 0.075 && rad < 0.195 {
                    let sector = (ang.rem_euclid(TAU) / (TAU / 6.0)).fract();
                    let blade_edge = (sector - 0.5).abs();
                    let blade = if blade_edge > 0.42 { 1.0 } else { 0.25 };
                    let glow = (1.0 - ((rad - 0.13).abs() / 0.07)).clamp(0.0, 1.0);
                    r += blade * glow * 130.0;
                    g += blade * glow * 170.0;
                    b += blade * glow * 255.0;
                }

                // Center lens iris pulse
                let pulse = 0.055 + 0.012 * (phase * TAU).sin();
                if rad < pulse {
                    let core = 1.0 - (rad / pulse);
                    r += core * 140.0;
                    g += core * 230.0;
                    b += core * 255.0;
                }

                // 2. Glowing animated audio waveform around y = 0.69
                if nx > 0.14 && nx < 0.86 {
                    let wave_env = ((nx - 0.14) / 0.72 * std::f32::consts::PI).sin();
                    let w1 = ((nx * 18.0 - phase * TAU * 2.0).sin()) * 0.045;
                    let w2 = ((nx * 31.0 + phase * TAU).cos()) * 0.022;
                    let wave_y = 0.69 + (w1 + w2) * wave_env;
                    let dy_wave = (ny - wave_y).abs();
                    if dy_wave < 0.045 {
                        let glow = (1.0 - dy_wave / 0.045).powf(2.2);
                        r += glow * (60.0 + nx * 180.0);
                        g += glow * (220.0 - nx * 80.0);
                        b += glow * 255.0;
                    }
                }

                // 3. Timeline scrub bar along y = 0.83
                if nx > 0.16 && nx < 0.84 && (ny - 0.83).abs() < 0.016 {
                    r += 45.0;
                    g += 60.0;
                    b += 95.0;
                }
                let scrub_x = 0.18 + 0.64 * (0.5 - 0.5 * (phase * TAU).cos());
                if (nx - scrub_x).abs() < 0.022 && (ny - 0.83).abs() < 0.042 {
                    let hd = 1.0 - ((nx - scrub_x).abs() / 0.022);
                    r += hd * 255.0;
                    g += hd * 120.0;
                    b += hd * 180.0;
                }

                img.put_pixel(
                    x,
                    y,
                    Rgba([
                        r.round().clamp(0.0, 255.0) as u8,
                        g.round().clamp(0.0, 255.0) as u8,
                        b.round().clamp(0.0, 255.0) as u8,
                        a.round().clamp(0.0, 255.0) as u8,
                    ]),
                );
            }
        }

        frames.push(img);
    }

    frames
}

/// Convert HSV (h in 0..1, s in 0..1, v in 0..1) to RGB (0..255).
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let i = h6.floor() as i32;
    let f = h6 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    (r * 255.0, g * 255.0, b * 255.0)
}

/// Distance from point `p` to line segment `a..b`.
fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > 1e-6 {
        ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cx = ax + vx * t;
    let cy = ay + vy * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

/// Evaluate a cubic Bezier curve at `t in 0..=1`.
fn cubic_bezier(
    t: f32,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
) -> (f32, f32) {
    let u = 1.0 - t;
    let tt = t * t;
    let uu = u * u;
    let uuu = uu * u;
    let ttt = tt * t;
    let x = uuu * p0.0 + 3.0 * uu * t * p1.0 + 3.0 * u * tt * p2.0 + ttt * p3.0;
    let y = uuu * p0.1 + 3.0 * uu * t * p1.1 + 3.0 * u * tt * p2.1 + ttt * p3.1;
    (x, y)
}

/// Procedurally render a translucent glass "Graphic Editor" animated icon:
/// - Rounded dark-glass squircle container with specular rim
/// - Rotating chromatic color wheel ring
/// - Animated cubic Bezier curve with moving control handles & anchor points
/// - Luminous stylus / brush cursor tracing along the Bezier path
/// - Floating stacked layer badge at the bottom-right
pub fn generate_graphic_editor_frames(size: u32, frame_count: usize) -> Vec<RgbaImage> {
    let mut frames = Vec::with_capacity(frame_count);
    let s = size as f32;

    for f in 0..frame_count {
        let phase = (f as f32) / (frame_count as f32);
        let theta = phase * TAU;

        // Animated Bezier control points
        let p0 = (0.20, 0.70);
        let p3 = (0.80, 0.30);
        let p1 = (0.30 + 0.08 * theta.cos(), 0.24 + 0.08 * theta.sin());
        let p2 = (0.70 - 0.08 * theta.cos(), 0.76 - 0.08 * theta.sin());

        // Pre-sample the Bezier polyline for fast distance checks
        const SAMPLES: usize = 24;
        let mut curve_pts = [(0.0f32, 0.0f32); SAMPLES + 1];
        for (i, pt) in curve_pts.iter_mut().enumerate() {
            let t = i as f32 / SAMPLES as f32;
            *pt = cubic_bezier(t, p0, p1, p2, p3);
        }

        // Brush head gliding smoothly back and forth along the curve
        let brush_t = 0.5 - 0.5 * theta.cos();
        let brush_pos = cubic_bezier(brush_t, p0, p1, p2, p3);
        let (br_r, br_g, br_b) = hsv_to_rgb((phase + 0.15).fract(), 0.85, 1.0);

        let mut img = RgbaImage::new(size, size);

        for y in 0..size {
            for x in 0..size {
                let nx = (x as f32 + 0.5) / s;
                let ny = (y as f32 + 0.5) / s;

                // Squircle SDF
                let sx = (nx - 0.5) * 2.0;
                let sy = (ny - 0.5) * 2.0;
                let dist = (sx.abs().powf(4.2) + sy.abs().powf(4.2)).powf(1.0 / 4.2);

                if dist > 0.96 {
                    img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                    continue;
                }

                let edge_alpha = ((0.96 - dist) / 0.03).clamp(0.0, 1.0);

                // Deep plum-indigo translucent glass backdrop
                let mut r = 20.0 + (1.0 - ny) * 24.0 + nx * 18.0;
                let mut g = 14.0 + (1.0 - ny) * 20.0 + (1.0 - nx) * 10.0;
                let mut b = 36.0 + (1.0 - ny) * 44.0 + nx * 24.0;
                let mut a = 232.0 * edge_alpha;

                // Glass rim highlight
                if dist > 0.87 {
                    let rim = ((dist - 0.87) / 0.08).clamp(0.0, 1.0);
                    let top_light = (1.0 - ny).clamp(0.0, 1.0) * 0.7 + 0.3;
                    r += rim * 160.0 * top_light;
                    g += rim * 135.0 * top_light;
                    b += rim * 220.0 * top_light;
                    a = (a + rim * 23.0).min(255.0);
                }

                // 1. Subtle rotating chromatic color wheel ring centered at (0.5, 0.5)
                let dx = nx - 0.5;
                let dy = ny - 0.5;
                let rad = (dx * dx + dy * dy).sqrt();
                let ring_d = (rad - 0.32).abs();
                if ring_d < 0.042 {
                    let intensity = (1.0 - ring_d / 0.042).powf(1.6) * 0.65;
                    let hue = (dy.atan2(dx) / TAU + phase).rem_euclid(1.0);
                    let (cr, cg, cb) = hsv_to_rgb(hue, 0.88, 1.0);
                    r += cr * intensity;
                    g += cg * intensity;
                    b += cb * intensity;
                }

                // 2. Bezier handle tangent lines (p0->p1 and p3->p2)
                let h1_d = dist_to_segment(nx, ny, p0.0, p0.1, p1.0, p1.1);
                let h2_d = dist_to_segment(nx, ny, p3.0, p3.1, p2.0, p2.1);
                let handle_d = h1_d.min(h2_d);
                if handle_d < 0.010 {
                    let line = (1.0 - handle_d / 0.010) * 0.6;
                    r += 160.0 * line;
                    g += 200.0 * line;
                    b += 255.0 * line;
                }

                // 3. Glowing cubic Bezier stroke
                let mut min_curve_d = 1.0f32;
                let mut best_t = 0.0f32;
                for i in 0..SAMPLES {
                    let a_pt = curve_pts[i];
                    let b_pt = curve_pts[i + 1];
                    let d = dist_to_segment(nx, ny, a_pt.0, a_pt.1, b_pt.0, b_pt.1);
                    if d < min_curve_d {
                        min_curve_d = d;
                        best_t = (i as f32 + 0.5) / SAMPLES as f32;
                    }
                }
                if min_curve_d < 0.045 {
                    let glow = (1.0 - min_curve_d / 0.045).powf(2.0);
                    let (cr, cg, cb) = hsv_to_rgb((best_t * 0.45 + phase).fract(), 0.78, 1.0);
                    r += cr * glow * 0.95;
                    g += cg * glow * 0.95;
                    b += cb * glow * 0.95;
                    if min_curve_d < 0.012 {
                        let core = 1.0 - min_curve_d / 0.012;
                        r += 180.0 * core;
                        g += 180.0 * core;
                        b += 180.0 * core;
                    }
                }

                // 4. Control handle circles (p1, p2) & square anchor nodes (p0, p3)
                for (hx, hy) in [p1, p2] {
                    let hd = ((nx - hx).powi(2) + (ny - hy).powi(2)).sqrt();
                    if hd < 0.032 {
                        let c = 1.0 - hd / 0.032;
                        r += 255.0 * c;
                        g += 190.0 * c;
                        b += 80.0 * c;
                    }
                }
                for (ax, ay) in [p0, p3] {
                    let ad = (nx - ax).abs().max((ny - ay).abs());
                    if ad < 0.028 {
                        let c = 1.0 - ad / 0.028;
                        r += 235.0 * c;
                        g += 245.0 * c;
                        b += 255.0 * c;
                    }
                }

                // 5. Glowing brush/stylus orb gliding along the Bezier path
                let bd = ((nx - brush_pos.0).powi(2) + (ny - brush_pos.1).powi(2)).sqrt();
                if bd < 0.075 {
                    let halo = (1.0 - bd / 0.075).powf(2.0);
                    r += br_r * halo * 0.9;
                    g += br_g * halo * 0.9;
                    b += br_b * halo * 0.9;
                    if bd < 0.026 {
                        let tip = 1.0 - bd / 0.026;
                        r += 255.0 * tip;
                        g += 255.0 * tip;
                        b += 255.0 * tip;
                    }
                }

                // 6. Subtle floating layer stack diamonds in bottom-right corner
                for layer_idx in 0..3 {
                    let ly = 0.79 - (layer_idx as f32) * 0.032 + 0.006 * (theta + layer_idx as f32).sin();
                    let lx = 0.75;
                    let ld = (nx - lx).abs() / 0.085 + (ny - ly).abs() / 0.032;
                    if ld < 1.0 {
                        let fill = (1.0 - ld).clamp(0.0, 1.0) * 0.55 + 0.25;
                        r += (90.0 + layer_idx as f32 * 50.0) * fill;
                        g += (140.0 + layer_idx as f32 * 35.0) * fill;
                        b += 235.0 * fill;
                    }
                }

                img.put_pixel(
                    x,
                    y,
                    Rgba([
                        r.round().clamp(0.0, 255.0) as u8,
                        g.round().clamp(0.0, 255.0) as u8,
                        b.round().clamp(0.0, 255.0) as u8,
                        a.round().clamp(0.0, 255.0) as u8,
                    ]),
                );
            }
        }

        frames.push(img);
    }

    frames
}

/// Procedurally render a translucent glass "Word Processor" animated icon:
/// - Deep sapphire-blue translucent glass squircle with specular rim
/// - Frosted white document sheet with a folded top-right corner
/// - Animated lines of text typing out smoothly with a blinking cyan caret
/// - Soft moving selection highlight and subtle floating pen nib gliding near the active line
pub fn generate_word_processor_frames(size: u32, frame_count: usize) -> Vec<RgbaImage> {
    let mut frames = Vec::with_capacity(frame_count);
    let s = size as f32;

    // Document line definitions: (y_center, full_width, is_heading)
    let lines: [(f32, f32, bool); 6] = [
        (0.28, 0.34, true),
        (0.39, 0.44, false),
        (0.48, 0.40, false),
        (0.57, 0.44, false),
        (0.66, 0.36, false),
        (0.75, 0.28, false),
    ];

    for f in 0..frame_count {
        let phase = (f as f32) / (frame_count as f32);
        let theta = phase * TAU;

        // Smooth typing progress across the 6 lines (0.0 .. 6.0) with a brief hold at the end
        let typing_progress = if phase < 0.80 {
            (phase / 0.80) * (lines.len() as f32)
        } else {
            lines.len() as f32
        };

        // Determine active line and caret position
        let active_idx = (typing_progress.floor() as usize).min(lines.len() - 1);
        let active_frac = (typing_progress - active_idx as f32).clamp(0.0, 1.0);
        let page_left = 0.27f32;
        let caret_x = page_left + lines[active_idx].1 * active_frac + 0.012;
        let caret_y = lines[active_idx].0;
        let caret_blink = 0.45 + 0.55 * (theta * 3.0).sin().abs();

        // Pen nib hovers gracefully just below/right of the caret
        let nib_x = caret_x + 0.035;
        let nib_y = caret_y + 0.018 + 0.008 * (theta * 2.0).sin();

        let mut img = RgbaImage::new(size, size);

        for y in 0..size {
            for x in 0..size {
                let nx = (x as f32 + 0.5) / s;
                let ny = (y as f32 + 0.5) / s;

                // Squircle SDF
                let sx = (nx - 0.5) * 2.0;
                let sy = (ny - 0.5) * 2.0;
                let dist = (sx.abs().powf(4.2) + sy.abs().powf(4.2)).powf(1.0 / 4.2);

                if dist > 0.96 {
                    img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                    continue;
                }

                let edge_alpha = ((0.96 - dist) / 0.03).clamp(0.0, 1.0);

                // Deep sapphire translucent glass background
                let mut r = 12.0 + (1.0 - ny) * 18.0 + nx * 10.0;
                let mut g = 24.0 + (1.0 - ny) * 34.0 + (1.0 - nx) * 14.0;
                let mut b = 52.0 + (1.0 - ny) * 58.0 + nx * 24.0;
                let mut a = 232.0 * edge_alpha;

                // Glass rim highlight
                if dist > 0.87 {
                    let rim = ((dist - 0.87) / 0.08).clamp(0.0, 1.0);
                    let top_light = (1.0 - ny).clamp(0.0, 1.0) * 0.7 + 0.3;
                    r += rim * 115.0 * top_light;
                    g += rim * 175.0 * top_light;
                    b += rim * 240.0 * top_light;
                    a = (a + rim * 23.0).min(255.0);
                }

                // Document sheet bounds: x in [0.20, 0.78], y in [0.15, 0.85]
                // with folded top-right dog-ear corner (nx + (1 - ny) > 1.48 => nx - ny > 0.48)
                let in_page_rect = nx >= 0.20 && nx <= 0.78 && ny >= 0.15 && ny <= 0.85;
                let cut_diag = (nx - 0.63) + (0.30 - ny); // > 0 in top-right triangle
                let in_page = in_page_rect && cut_diag <= 0.0;

                // Soft drop shadow behind page
                if !in_page && nx >= 0.22 && nx <= 0.81 && ny >= 0.18 && ny <= 0.88 {
                    let shadow_cut = (nx - 0.65) + (0.32 - ny);
                    if shadow_cut <= 0.0 {
                        r *= 0.65;
                        g *= 0.65;
                        b *= 0.65;
                    }
                }

                if in_page {
                    // Frosted crisp paper gradient
                    let paper_grad = 1.0 - (ny - 0.15) * 0.12;
                    r = 228.0 * paper_grad;
                    g = 238.0 * paper_grad;
                    b = 252.0 * paper_grad;

                    // Folded corner triangle shading (x in [0.63, 0.78], y in [0.15, 0.30], cut_diag <= 0)
                    if nx >= 0.63 && ny <= 0.30 {
                        r = 178.0;
                        g = 204.0;
                        b = 238.0;
                    }

                    // Render typing lines
                    for (idx, &(ly, full_w, is_heading)) in lines.iter().enumerate() {
                        let line_prog = (typing_progress - idx as f32).clamp(0.0, 1.0);
                        if line_prog <= 0.0 {
                            continue;
                        }
                        let drawn_w = full_w * line_prog;
                        let half_h = if is_heading { 0.022 } else { 0.013 };
                        let dy = (ny - ly).abs();

                        // Subtle highlight band behind the active line
                        if idx == active_idx && dy < 0.030 && nx >= 0.24 && nx <= 0.74 {
                            r = r * 0.86 + 56.0 * 0.14;
                            g = g * 0.86 + 189.0 * 0.14;
                            b = b * 0.86 + 248.0 * 0.14;
                        }

                        if dy < half_h && nx >= page_left && nx <= page_left + drawn_w {
                            let aa = ((half_h - dy) / 0.005).clamp(0.0, 1.0);
                            if is_heading {
                                // Vibrant blue heading bar
                                r = r * (1.0 - aa) + 37.0 * aa;
                                g = g * (1.0 - aa) + 99.0 * aa;
                                b = b * (1.0 - aa) + 235.0 * aa;
                            } else {
                                // Crisp slate-navy body text line
                                r = r * (1.0 - aa) + 46.0 * aa;
                                g = g * (1.0 - aa) + 64.0 * aa;
                                b = b * (1.0 - aa) + 98.0 * aa;
                            }
                        }
                    }

                    // Blinking cyan text cursor caret
                    let dx_c = (nx - caret_x).abs();
                    let dy_c = (ny - caret_y).abs();
                    if dx_c < 0.009 && dy_c < 0.032 {
                        let c = (1.0 - dx_c / 0.009) * caret_blink;
                        r = r * (1.0 - c) + 14.0 * c;
                        g = g * (1.0 - c) + 165.0 * c;
                        b = b * (1.0 - c) + 233.0 * c;
                    }
                }

                // Stylized glowing pen / stylus body angled diagonally from (nib_x, nib_y) up-right
                let pen_end = (nib_x + 0.16, nib_y - 0.16);
                let pen_d = dist_to_segment(nx, ny, nib_x, nib_y, pen_end.0, pen_end.1);
                if pen_d < 0.024 {
                    let t_pen = ((nx - nib_x) + (nib_y - ny)) / 0.32;
                    let core = (1.0 - pen_d / 0.024).powf(0.8);
                    let (pr, pg, pb) = if t_pen < 0.22 {
                        // Metallic silver-gold nib tip
                        (245.0, 224.0, 145.0)
                    } else {
                        // Sleek electric-cyan pen barrel
                        (38.0, 168.0, 250.0)
                    };
                    r = r * (1.0 - core) + pr * core;
                    g = g * (1.0 - core) + pg * core;
                    b = b * (1.0 - core) + pb * core;
                }

                img.put_pixel(
                    x,
                    y,
                    Rgba([
                        r.round().clamp(0.0, 255.0) as u8,
                        g.round().clamp(0.0, 255.0) as u8,
                        b.round().clamp(0.0, 255.0) as u8,
                        a.round().clamp(0.0, 255.0) as u8,
                    ]),
                );
            }
        }

        frames.push(img);
    }

    frames
}

/// Evaluate signed distance-like mask for a machined cog wheel centered at `(cx, cy)`.
/// Returns `(in_gear, is_rim_or_hub, radial_frac)`.
fn eval_cog(
    nx: f32,
    ny: f32,
    cx: f32,
    cy: f32,
    base_r: f32,
    tooth_h: f32,
    hole_r: f32,
    teeth: f32,
    angle: f32,
) -> (f32, f32) {
    let dx = nx - cx;
    let dy = ny - cy;
    let rad = (dx * dx + dy * dy).sqrt();
    let ang = dy.atan2(dx) - angle;

    // Flat-topped gear tooth profile using clamped sine wave
    let wave = ((ang * teeth).cos() * 2.4).clamp(-1.0, 1.0) * 0.5 + 0.5;
    let outer_r = base_r + tooth_h * wave;

    let outer_aa = ((outer_r - rad) / 0.012).clamp(0.0, 1.0);
    let inner_aa = ((rad - hole_r) / 0.012).clamp(0.0, 1.0);
    let coverage = outer_aa * inner_aa;

    // Subtle recessed inner ring between axle and teeth
    let ring_dist = (rad - (hole_r + (base_r - hole_r) * 0.55)).abs();
    let groove = if ring_dist < 0.022 {
        (1.0 - ring_dist / 0.022) * 0.35
    } else {
        0.0
    };

    (coverage, groove)
}

/// Procedurally render a classic "Settings" animated icon with interlocking cog wheels:
/// - Brushed slate-titanium translucent glass squircle
/// - Large 8-tooth machined silver cog wheel rotating clockwise
/// - Interlocking 6-tooth warm-steel cog wheel counter-rotating in synchronized gear ratio
/// - Subtle glowing axle hubs
pub fn generate_settings_frames(size: u32, frame_count: usize) -> Vec<RgbaImage> {
    let mut frames = Vec::with_capacity(frame_count);
    let s = size as f32;

    for f in 0..frame_count {
        let phase = (f as f32) / (frame_count as f32);
        // Rotate by 1 tooth pitch per loop for a completely seamless cycle!
        // Large gear has 8 teeth (3 pitches = 3/8 rev), small gear has 6 teeth (4 pitches = -4/6 rev)
        // Wait: 3/8 rev * 8 teeth = 3 teeth passed; 3 teeth on 6-tooth gear = 3/6 = 1/2 rev!
        let large_angle = phase * TAU * (3.0 / 8.0);
        let small_angle = -phase * TAU * (3.0 / 6.0) + (TAU / 12.0);

        let mut img = RgbaImage::new(size, size);

        for y in 0..size {
            for x in 0..size {
                let nx = (x as f32 + 0.5) / s;
                let ny = (y as f32 + 0.5) / s;

                // Squircle SDF
                let sx = (nx - 0.5) * 2.0;
                let sy = (ny - 0.5) * 2.0;
                let dist = (sx.abs().powf(4.2) + sy.abs().powf(4.2)).powf(1.0 / 4.2);

                if dist > 0.96 {
                    img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                    continue;
                }

                let edge_alpha = ((0.96 - dist) / 0.03).clamp(0.0, 1.0);

                // Brushed metallic dark slate glass background
                let mut r = 24.0 + (1.0 - ny) * 28.0 + nx * 10.0;
                let mut g = 28.0 + (1.0 - ny) * 32.0 + (1.0 - nx) * 10.0;
                let mut b = 38.0 + (1.0 - ny) * 40.0 + nx * 14.0;
                let mut a = 234.0 * edge_alpha;

                // Metallic glass rim highlight
                if dist > 0.87 {
                    let rim = ((dist - 0.87) / 0.08).clamp(0.0, 1.0);
                    let top_light = (1.0 - ny).clamp(0.0, 1.0) * 0.75 + 0.25;
                    r += rim * 145.0 * top_light;
                    g += rim * 160.0 * top_light;
                    b += rim * 185.0 * top_light;
                    a = (a + rim * 21.0).min(255.0);
                }

                // Large primary 8-tooth cog wheel at (0.41, 0.56)
                let (c1, g1) = eval_cog(nx, ny, 0.41, 0.56, 0.20, 0.058, 0.075, 8.0, large_angle);
                if c1 > 0.0 {
                    let sheen = (1.0 - (ny - 0.30).clamp(0.0, 0.6)) * 0.35 + 0.65;
                    let shade = (1.0 - g1) * sheen;
                    let gr = 205.0 * shade;
                    let gg = 218.0 * shade;
                    let gb = 236.0 * shade;
                    r = r * (1.0 - c1) + gr * c1;
                    g = g * (1.0 - c1) + gg * c1;
                    b = b * (1.0 - c1) + gb * c1;
                }

                // Glowing cyan accent ring inside large gear axle
                let d_hub1 = ((nx - 0.41).powi(2) + (ny - 0.56).powi(2)).sqrt();
                let hub_ring1 = (d_hub1 - 0.075).abs();
                if hub_ring1 < 0.014 {
                    let glow = 1.0 - hub_ring1 / 0.014;
                    r += glow * 45.0;
                    g += glow * 170.0;
                    b += glow * 235.0;
                }

                // Smaller interlocking 6-tooth cog wheel at (0.69, 0.33)
                let (c2, g2) = eval_cog(nx, ny, 0.69, 0.33, 0.135, 0.050, 0.052, 6.0, small_angle);
                if c2 > 0.0 {
                    let sheen = (1.0 - (ny - 0.12).clamp(0.0, 0.5)) * 0.35 + 0.65;
                    let shade = (1.0 - g2) * sheen;
                    let gr = 175.0 * shade + 35.0;
                    let gg = 188.0 * shade + 24.0;
                    let gb = 208.0 * shade + 10.0;
                    r = r * (1.0 - c2) + gr * c2;
                    g = g * (1.0 - c2) + gg * c2;
                    b = b * (1.0 - c2) + gb * c2;
                }

                // Subtle amber accent ring inside small gear axle
                let d_hub2 = ((nx - 0.69).powi(2) + (ny - 0.33).powi(2)).sqrt();
                let hub_ring2 = (d_hub2 - 0.052).abs();
                if hub_ring2 < 0.012 {
                    let glow = 1.0 - hub_ring2 / 0.012;
                    r += glow * 235.0;
                    g += glow * 165.0;
                    b += glow * 55.0;
                }

                img.put_pixel(
                    x,
                    y,
                    Rgba([
                        r.round().clamp(0.0, 255.0) as u8,
                        g.round().clamp(0.0, 255.0) as u8,
                        b.round().clamp(0.0, 255.0) as u8,
                        a.round().clamp(0.0, 255.0) as u8,
                    ]),
                );
            }
        }

        frames.push(img);
    }

    frames
}

/// Procedurally render a "Photo Viewer" animated icon:
/// - Translucent midnight-teal glass squircle
/// - Tilted back photo card + crisp white framed front photograph
/// - Animated sunset mountain landscape inside the frame: gently pulsing sun,
///   layered twilight mountain silhouettes, shimmering lake ripples, and a sweeping glass light-glint
pub fn generate_photo_viewer_frames(size: u32, frame_count: usize) -> Vec<RgbaImage> {
    let mut frames = Vec::with_capacity(frame_count);
    let s = size as f32;

    for f in 0..frame_count {
        let phase = (f as f32) / (frame_count as f32);
        let theta = phase * TAU;

        // Gentle breathing tilt & sun motion
        let sun_x = 0.63 + 0.03 * theta.cos();
        let sun_y = 0.36 + 0.025 * theta.sin();
        let glint_pos = -0.3 + phase * 1.9; // diagonal specular sheen sweep

        let mut img = RgbaImage::new(size, size);

        for y in 0..size {
            for x in 0..size {
                let nx = (x as f32 + 0.5) / s;
                let ny = (y as f32 + 0.5) / s;

                // Squircle SDF
                let sx = (nx - 0.5) * 2.0;
                let sy = (ny - 0.5) * 2.0;
                let dist = (sx.abs().powf(4.2) + sy.abs().powf(4.2)).powf(1.0 / 4.2);

                if dist > 0.96 {
                    img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                    continue;
                }

                let edge_alpha = ((0.96 - dist) / 0.03).clamp(0.0, 1.0);

                // Deep twilight-teal translucent glass background
                let mut r = 14.0 + (1.0 - ny) * 22.0 + nx * 12.0;
                let mut g = 24.0 + (1.0 - ny) * 36.0 + (1.0 - nx) * 14.0;
                let mut b = 40.0 + (1.0 - ny) * 46.0 + nx * 18.0;
                let mut a = 232.0 * edge_alpha;

                // Glass rim highlight
                if dist > 0.87 {
                    let rim = ((dist - 0.87) / 0.08).clamp(0.0, 1.0);
                    let top_light = (1.0 - ny).clamp(0.0, 1.0) * 0.7 + 0.3;
                    r += rim * 120.0 * top_light;
                    g += rim * 195.0 * top_light;
                    b += rim * 215.0 * top_light;
                    a = (a + rim * 23.0).min(255.0);
                }

                // Back tilted photo card (rotated slightly counter-clockwise)
                let bx = nx - 0.50;
                let by = ny - 0.50;
                let ca = 0.985; // ~10 deg
                let sa = -0.173;
                let rbx = bx * ca - by * sa;
                let rby = bx * sa + by * ca;
                let in_back_card = rbx.abs() < 0.30 && rby.abs() < 0.28;
                if in_back_card {
                    r = 165.0;
                    g = 182.0;
                    b = 204.0;
                    if rbx.abs() < 0.25 && rby > -0.23 && rby < 0.18 {
                        r = 46.0;
                        g = 72.0;
                        b = 104.0;
                    }
                }

                // Front Polaroid-style framed photo card (slightly rotated clockwise with gentle sway)
                let sway = 0.055 + 0.015 * theta.sin();
                let cs = sway.cos();
                let ss = sway.sin();
                let fx = nx - 0.51;
                let fy = ny - 0.51;
                let rfx = fx * cs + fy * ss;
                let rfy = -fx * ss + fy * cs;

                let in_front_frame = rfx.abs() < 0.31 && rfy > -0.28 && rfy < 0.31;
                if in_front_frame {
                    // Crisp white photo border
                    r = 240.0;
                    g = 244.0;
                    b = 250.0;

                    // Inner photo viewport
                    let in_photo = rfx.abs() < 0.265 && rfy > -0.235 && rfy < 0.185;
                    if in_photo {
                        // Normalized coordinates inside the photo: px in 0..1, py in 0..1
                        let px = (rfx + 0.265) / 0.53;
                        let py = (rfy + 0.235) / 0.42;

                        // Sunset sky gradient (indigo -> coral -> warm gold)
                        let sky_t = py.clamp(0.0, 1.0);
                        r = 38.0 + sky_t * 210.0;
                        g = 46.0 + sky_t * 118.0 + (1.0 - (sky_t - 0.5).abs() * 2.0).max(0.0) * 30.0;
                        b = 128.0 - sky_t * 50.0;

                        // Glowing animated sun
                        let sd = ((px - sun_x).powi(2) + (py - sun_y).powi(2)).sqrt();
                        if sd < 0.34 {
                            let halo = (1.0 - sd / 0.34).powf(2.0);
                            r = (r + halo * 140.0).min(255.0);
                            g = (g + halo * 110.0).min(255.0);
                            b = (b + halo * 40.0).min(255.0);
                        }
                        if sd < 0.125 {
                            let core = (1.0 - sd / 0.125).powf(0.4);
                            r = r * (1.0 - core) + 255.0 * core;
                            g = g * (1.0 - core) + 242.0 * core;
                            b = b * (1.0 - core) + 175.0 * core;
                        }

                        // Distant mountain ridge
                        let m_far = 0.62
                            - 0.18 * (1.0 - ((px - 0.30).abs() * 2.8).min(1.0))
                            - 0.14 * (1.0 - ((px - 0.72).abs() * 2.6).min(1.0));
                        if py > m_far && py <= 0.76 {
                            r = 52.0;
                            g = 44.0;
                            b = 88.0;
                        }

                        // Foreground mountain peak
                        let m_near = 0.76
                            - 0.28 * (1.0 - ((px - 0.42).abs() * 2.5).min(1.0))
                            - 0.16 * (1.0 - ((px - 0.85).abs() * 3.0).min(1.0));
                        if py > m_near && py <= 0.76 {
                            r = 24.0;
                            g = 30.0;
                            b = 58.0;
                        }

                        // Shimmering lake reflection along bottom of photo (py > 0.76)
                        if py > 0.76 {
                            let shimmer = ((px * 26.0 + theta * 2.0).sin() * 0.5 + 0.5)
                                * (1.0 - (px - sun_x).abs() * 2.2).clamp(0.0, 1.0);
                            r = 28.0 + shimmer * 215.0;
                            g = 48.0 + shimmer * 155.0;
                            b = 86.0 + shimmer * 65.0;
                        }

                        // Diagonal glass sheen sweeping across the photo
                        let diag = (px + py * 0.65 - glint_pos).abs();
                        if diag < 0.14 {
                            let sheen = (1.0 - diag / 0.14).powf(2.0) * 0.38;
                            r = (r + 255.0 * sheen).min(255.0);
                            g = (g + 255.0 * sheen).min(255.0);
                            b = (b + 255.0 * sheen).min(255.0);
                        }
                    }
                }

                img.put_pixel(
                    x,
                    y,
                    Rgba([
                        r.round().clamp(0.0, 255.0) as u8,
                        g.round().clamp(0.0, 255.0) as u8,
                        b.round().clamp(0.0, 255.0) as u8,
                        a.round().clamp(0.0, 255.0) as u8,
                    ]),
                );
            }
        }

        frames.push(img);
    }

    frames
}
