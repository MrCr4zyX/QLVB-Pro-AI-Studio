use image::RgbaImage;
use std::path::PathBuf;
use std::time::SystemTime;

#[cfg(target_os = "windows")]
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
#[cfg(target_os = "windows")]
use windows_sys::Win32::Foundation::POINT;
#[cfg(target_os = "windows")]
use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETDESKWALLPAPER};

pub struct WallpaperBlurCache {
    cached_path: Option<PathBuf>,
    cached_mtime: Option<SystemTime>,
    cached_image: Option<RgbaImage>,
    cached_region_key: Option<(i32, i32, u32, u32, u32, u8)>,
    cached_bgra: Vec<u8>,
}

impl Default for WallpaperBlurCache {
    fn default() -> Self {
        Self {
            cached_path: None,
            cached_mtime: None,
            cached_image: None,
            cached_region_key: None,
            cached_bgra: Vec::new(),
        }
    }
}

impl WallpaperBlurCache {
    pub fn invalidate_region(&mut self) {
        self.cached_region_key = None;
    }

    /// Produce a premultiplied BGRA buffer (w * h * 4) containing the exact Windows wallpaper
    /// behind (win_x, win_y, w, h) blurred with a 3-pass separable box blur (true Gaussian feel).
    pub fn render_blurred_bgra(
        &mut self,
        win_x: i32,
        win_y: i32,
        w: u32,
        h: u32,
        blur_radius: u32,
        corner_radius_px: f32,
        theme: &str,
    ) -> &[u8] {
        let theme_code: u8 = match theme {
            "light" => 1,
            "clear" => 2,
            _ => 0,
        };
        let radius = blur_radius.min(36);
        self.ensure_wallpaper_loaded();

        let key = (win_x, win_y, w, h, radius, theme_code);
        if self.cached_region_key == Some(key) && self.cached_bgra.len() == (w * h * 4) as usize {
            return &self.cached_bgra;
        }

        let total = (w * h * 4) as usize;
        let mut rgba = vec![0u8; total];

        if let Some(ref wp) = self.cached_image {
            let (mon_x, mon_y, mon_w, mon_h) = monitor_bounds_at(win_x + (w as i32) / 2, win_y + (h as i32) / 2);
            sample_wallpaper_cover(wp, mon_x, mon_y, mon_w, mon_h, win_x, win_y, w, h, radius, &mut rgba);
        } else {
            fill_fallback_gradient(w, h, theme_code, &mut rgba);
        }

        if radius > 0 {
            gaussian_like_blur_rgba(&mut rgba, w as usize, h as usize, radius as usize);
        }

        // Convert RGBA -> premultiplied BGRA with smooth anti-aliased rounded corners
        self.cached_bgra.resize(total, 0);
        let fw = w as f32;
        let fh = h as f32;
        let cr = corner_radius_px.max(1.0).min(fw.min(fh) * 0.5);

        for y in 0..h {
            let fy = y as f32 + 0.5;
            for x in 0..w {
                let fx = x as f32 + 0.5;
                let cov = rounded_rect_coverage(fx, fy, fw, fh, cr);
                let idx = ((y * w + x) * 4) as usize;
                let r = rgba[idx] as f32;
                let g = rgba[idx + 1] as f32;
                let b = rgba[idx + 2] as f32;
                let a = (cov * 255.0).round().clamp(0.0, 255.0);
                let af = a / 255.0;
                self.cached_bgra[idx] = (b * af).round().clamp(0.0, 255.0) as u8;
                self.cached_bgra[idx + 1] = (g * af).round().clamp(0.0, 255.0) as u8;
                self.cached_bgra[idx + 2] = (r * af).round().clamp(0.0, 255.0) as u8;
                self.cached_bgra[idx + 3] = a as u8;
            }
        }

        self.cached_region_key = Some(key);
        &self.cached_bgra
    }

    fn ensure_wallpaper_loaded(&mut self) {
        let Some(path) = get_current_wallpaper_path() else {
            return;
        };
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if self.cached_path.as_ref() == Some(&path) && self.cached_mtime == mtime && self.cached_image.is_some()
        {
            return;
        }
        if let Ok(img) = image::open(&path) {
            let rgba = img.to_rgba8();
            if rgba.width() > 0 && rgba.height() > 0 {
                self.cached_image = Some(rgba);
                self.cached_path = Some(path);
                self.cached_mtime = mtime;
                self.cached_region_key = None;
            }
        }
    }
}

fn rounded_rect_coverage(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = if x < r {
        r - x
    } else if x > w - r {
        x - (w - r)
    } else {
        0.0
    };
    let cy = if y < r {
        r - y
    } else if y > h - r {
        y - (h - r)
    } else {
        0.0
    };
    if cx == 0.0 && cy == 0.0 {
        return 1.0;
    }
    let dist = (cx * cx + cy * cy).sqrt();
    (r - dist + 0.5).clamp(0.0, 1.0)
}

fn get_current_wallpaper_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut buf = [0u16; 1024];
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                buf.len() as u32,
                buf.as_mut_ptr() as *mut _,
                0,
            )
        };
        if ok != 0 {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            if len > 0 {
                let s = String::from_utf16_lossy(&buf[..len]);
                let p = PathBuf::from(s.trim());
                if p.exists() {
                    return Some(p);
                }
            }
        }
        // Fallback: Windows caches the active transcoded wallpaper here (handles slideshow/themes)
        if let Ok(appdata) = std::env::var("APPDATA") {
            let transcoded = PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Themes")
                .join("TranscodedWallpaper");
            if transcoded.exists() {
                return Some(transcoded);
            }
        }
    }
    None
}

fn monitor_bounds_at(px: i32, py: i32) -> (i32, i32, u32, u32) {
    #[cfg(target_os = "windows")]
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: px, y: py }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut info) != 0 {
            let rc = info.rcMonitor;
            let mw = (rc.right - rc.left).max(1) as u32;
            let mh = (rc.bottom - rc.top).max(1) as u32;
            return (rc.left, rc.top, mw, mh);
        }
    }
    (0, 0, 1920, 1080)
}

fn sample_wallpaper_cover(
    wp: &RgbaImage,
    mon_x: i32,
    mon_y: i32,
    mon_w: u32,
    mon_h: u32,
    win_x: i32,
    win_y: i32,
    w: u32,
    h: u32,
    _radius: u32,
    out_rgba: &mut [u8],
) {
    let iw = wp.width() as f32;
    let ih = wp.height() as f32;
    let mw = mon_w as f32;
    let mh = mon_h as f32;

    // Cover/Fill mapping (default Windows wallpaper fit mode)
    let scale = (mw / iw).max(mh / ih);
    let draw_w = iw * scale;
    let draw_h = ih * scale;
    let off_x = (draw_w - mw) * 0.5;
    let off_y = (draw_h - mh) * 0.5;

    let max_ix = (wp.width() - 1) as i32;
    let max_iy = (wp.height() - 1) as i32;
    let raw = wp.as_raw();
    let stride = wp.width() as usize * 4;

    for y in 0..h {
        let sy = (((win_y + y as i32 - mon_y) as f32 + off_y) / scale).round() as i32;
        let cy = sy.clamp(0, max_iy) as usize;
        for x in 0..w {
            let sx = (((win_x + x as i32 - mon_x) as f32 + off_x) / scale).round() as i32;
            let cx = sx.clamp(0, max_ix) as usize;
            let src = cy * stride + cx * 4;
            let dst = ((y * w + x) * 4) as usize;
            out_rgba[dst] = raw[src];
            out_rgba[dst + 1] = raw[src + 1];
            out_rgba[dst + 2] = raw[src + 2];
            out_rgba[dst + 3] = 255;
        }
    }
}

fn fill_fallback_gradient(w: u32, h: u32, theme_code: u8, out_rgba: &mut [u8]) {
    for y in 0..h {
        let ty = y as f32 / h.max(1) as f32;
        for x in 0..w {
            let tx = x as f32 / w.max(1) as f32;
            let t = (tx * 0.45 + ty * 0.55).clamp(0.0, 1.0);
            let (r, g, b) = if theme_code == 1 {
                (215.0 + 25.0 * t, 228.0 + 18.0 * t, 248.0 - 8.0 * t)
            } else {
                (16.0 + 18.0 * t, 28.0 + 24.0 * t, 54.0 + 32.0 * t)
            };
            let idx = ((y * w + x) * 4) as usize;
            out_rgba[idx] = r as u8;
            out_rgba[idx + 1] = g as u8;
            out_rgba[idx + 2] = b as u8;
            out_rgba[idx + 3] = 255;
        }
    }
}

/// Fast 3-pass separable box blur approximating a true Gaussian blur with arbitrary radius.
fn gaussian_like_blur_rgba(buf: &mut [u8], w: usize, h: usize, radius: usize) {
    if w == 0 || h == 0 || radius == 0 {
        return;
    }
    let mut tmp = vec![0u8; buf.len()];
    // Three passes converge tightly to a smooth Gaussian kernel without banding
    let r = radius.max(1).min(w.max(h) / 2);
    for _ in 0..3 {
        box_blur_h(buf, &mut tmp, w, h, r);
        box_blur_v(&tmp, buf, w, h, r);
    }
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let denom = (2 * r + 1) as u32;
    for y in 0..h {
        let row = y * w * 4;
        let mut sr: u32 = 0;
        let mut sg: u32 = 0;
        let mut sb: u32 = 0;

        for dx in 0..=(2 * r) {
            let sx = dx.saturating_sub(r).min(w - 1);
            let idx = row + sx * 4;
            sr += src[idx] as u32;
            sg += src[idx + 1] as u32;
            sb += src[idx + 2] as u32;
        }

        for x in 0..w {
            let out_idx = row + x * 4;
            dst[out_idx] = (sr / denom) as u8;
            dst[out_idx + 1] = (sg / denom) as u8;
            dst[out_idx + 2] = (sb / denom) as u8;
            dst[out_idx + 3] = 255;

            let rem_x = x.saturating_sub(r);
            let add_x = (x + r + 1).min(w - 1);
            let rem_idx = row + rem_x * 4;
            let add_idx = row + add_x * 4;
            sr = sr + src[add_idx] as u32 - src[rem_idx] as u32;
            sg = sg + src[add_idx + 1] as u32 - src[rem_idx + 1] as u32;
            sb = sb + src[add_idx + 2] as u32 - src[rem_idx + 2] as u32;
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let denom = (2 * r + 1) as u32;
    for x in 0..w {
        let mut sr: u32 = 0;
        let mut sg: u32 = 0;
        let mut sb: u32 = 0;

        for dy in 0..=(2 * r) {
            let sy = dy.saturating_sub(r).min(h - 1);
            let idx = (sy * w + x) * 4;
            sr += src[idx] as u32;
            sg += src[idx + 1] as u32;
            sb += src[idx + 2] as u32;
        }

        for y in 0..h {
            let out_idx = (y * w + x) * 4;
            dst[out_idx] = (sr / denom) as u8;
            dst[out_idx + 1] = (sg / denom) as u8;
            dst[out_idx + 2] = (sb / denom) as u8;
            dst[out_idx + 3] = 255;

            let rem_y = y.saturating_sub(r);
            let add_y = (y + r + 1).min(h - 1);
            let rem_idx = (rem_y * w + x) * 4;
            let add_idx = (add_y * w + x) * 4;
            sr = sr + src[add_idx] as u32 - src[rem_idx] as u32;
            sg = sg + src[add_idx + 1] as u32 - src[rem_idx + 1] as u32;
            sb = sb + src[add_idx + 2] as u32 - src[rem_idx + 2] as u32;
        }
    }
}
