//! WCAG 2.1 AA Relative Luminance, Dynamic Contrast Solver, & Exact Corporate Palette Resolver.

#[inline]
pub fn srgb_channel_to_linear(channel_8bit: u8) -> f64 {
    let x = (channel_8bit as f64) / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn wcag_relative_luminance(rgb: (u8, u8, u8)) -> f64 {
    0.2126 * srgb_channel_to_linear(rgb.0)
        + 0.7152 * srgb_channel_to_linear(rgb.1)
        + 0.0722 * srgb_channel_to_linear(rgb.2)
}

#[inline]
pub fn wcag_contrast_ratio(rgb1: (u8, u8, u8), rgb2: (u8, u8, u8)) -> f64 {
    let l1 = wcag_relative_luminance(rgb1);
    let l2 = wcag_relative_luminance(rgb2);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Python `round()` uses round-half-to-even; match exact channel rounding for 100% parity.
#[inline]
fn round_channel(val: f64) -> u8 {
    val.round_ties_even().clamp(0.0, 255.0) as u8
}

#[inline]
pub fn is_dark_background(bg_rgb: (u8, u8, u8)) -> bool {
    wcag_relative_luminance(bg_rgb) < 0.1791287847
}

/// Preserves exact corporate messenger colors (e.g. `#0000FF` and `#FF0000` on white `#FFFFFF`,
/// where `#FF0000` has 4.00:1 contrast) when `wcag_auto_adjust == false`, intervening only if
/// foreground and background are nearly indistinguishable (`< 1.8:1`).
#[inline]
pub fn resolve_emphasis_color(fg_rgb: (u8, u8, u8), bg_rgb: (u8, u8, u8), wcag_auto_adjust: bool) -> (u8, u8, u8) {
    if wcag_auto_adjust {
        ensure_wcag_contrast(fg_rgb, bg_rgb, 4.5)
    } else if wcag_contrast_ratio(fg_rgb, bg_rgb) < 1.8 {
        ensure_wcag_contrast(fg_rgb, bg_rgb, 3.5)
    } else {
        fg_rgb
    }
}

pub fn ensure_wcag_contrast(fg_rgb: (u8, u8, u8), bg_rgb: (u8, u8, u8), min_ratio: f64) -> (u8, u8, u8) {
    if wcag_contrast_ratio(fg_rgb, bg_rgb) >= min_ratio {
        return fg_rgb;
    }

    let prefer_white = is_dark_background(bg_rgb);
    let anchors: [(u8, u8, u8); 2] = if prefer_white {
        [(255, 255, 255), (0, 0, 0)]
    } else {
        [(0, 0, 0), (255, 255, 255)]
    };

    let mut saturated_start = fg_rgb;
    if anchors[0] == (0, 0, 0) {
        let max_c = fg_rgb.0.max(fg_rgb.1).max(fg_rgb.2);
        if max_c > 0 {
            let pure_hue = (
                if fg_rgb.0 == max_c { fg_rgb.0 } else { round_channel((fg_rgb.0 as f64) * 0.35) },
                if fg_rgb.1 == max_c { fg_rgb.1 } else { round_channel((fg_rgb.1 as f64) * 0.35) },
                if fg_rgb.2 == max_c { fg_rgb.2 } else { round_channel((fg_rgb.2 as f64) * 0.35) },
            );
            if wcag_contrast_ratio(pure_hue, bg_rgb) >= min_ratio {
                let (mut lo_s, mut hi_s, mut best_s) = (0.0_f64, 1.0_f64, pure_hue);
                for _ in 0..18 {
                    let mid_s = 0.5 * (lo_s + hi_s);
                    let cand_s = (
                        round_channel((fg_rgb.0 as f64) + ((pure_hue.0 as f64) - (fg_rgb.0 as f64)) * mid_s),
                        round_channel((fg_rgb.1 as f64) + ((pure_hue.1 as f64) - (fg_rgb.1 as f64)) * mid_s),
                        round_channel((fg_rgb.2 as f64) + ((pure_hue.2 as f64) - (fg_rgb.2 as f64)) * mid_s),
                    );
                    if wcag_contrast_ratio(cand_s, bg_rgb) >= min_ratio {
                        best_s = cand_s;
                        hi_s = mid_s;
                    } else {
                        lo_s = mid_s;
                    }
                }
                return best_s;
            }
            saturated_start = pure_hue;
        }
    }

    for anchor in anchors {
        if wcag_contrast_ratio(anchor, bg_rgb) < min_ratio {
            continue;
        }
        let start_rgb = if anchor == (0, 0, 0) { saturated_start } else { fg_rgb };
        let (mut lo_t, mut hi_t, mut best) = (0.0_f64, 1.0_f64, anchor);
        for _ in 0..18 {
            let mid_t = 0.5 * (lo_t + hi_t);
            let cand = (
                round_channel((start_rgb.0 as f64) + ((anchor.0 as f64) - (start_rgb.0 as f64)) * mid_t),
                round_channel((start_rgb.1 as f64) + ((anchor.1 as f64) - (start_rgb.1 as f64)) * mid_t),
                round_channel((start_rgb.2 as f64) + ((anchor.2 as f64) - (start_rgb.2 as f64)) * mid_t),
            );
            if wcag_contrast_ratio(cand, bg_rgb) >= min_ratio {
                best = cand;
                hi_t = mid_t;
            } else {
                lo_t = mid_t;
            }
        }
        return best;
    }

    anchors[0]
}

#[inline]
pub const fn rgb_to_colorref(rgb: (u8, u8, u8)) -> isize {
    (rgb.0 as isize) | ((rgb.1 as isize) << 8) | ((rgb.2 as isize) << 16)
}

#[inline]
pub const fn colorref_to_rgb(cref: isize) -> (u8, u8, u8) {
    let u = cref as u32;
    ((u & 0xFF) as u8, ((u >> 8) & 0xFF) as u8, ((u >> 16) & 0xFF) as u8)
}
