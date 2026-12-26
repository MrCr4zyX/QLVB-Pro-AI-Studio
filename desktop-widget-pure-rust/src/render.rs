use crate::model::{build_month_cells, count_alerts, display_date, EnrichedReport, ReportTag};
use crate::reminders::{
    count_reminders_on_date, reminders_for_iso, ReminderCalType, ReminderItem,
};
use crate::sync::WidgetConfig;
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, ExtTextOutW,
    GdiFlush, GetDC, GetTextExtentPoint32W, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, HFONT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreatePath, GdipCreatePen1,
    GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen,
    GdipDisposeImage, GdipDrawArc, GdipDrawEllipse, GdipDrawLine, GdipDrawPath, GdipFillPath,
    GdipGetImageGraphicsContext, GdipGraphicsClear, GdipSetPenDashStyle, GdipSetSmoothingMode,
    GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, GpBitmap, GpBrush, GpGraphics, GpImage,
    GpPath, GpPen, GpSolidFill,
};

const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
const UNIT_PIXEL: i32 = 2;
const SMOOTHING_ANTI_ALIAS: i32 = 4;
const ALIGN_NEAR: i32 = 0;
const ALIGN_CENTER: i32 = 1;
const ALIGN_FAR: i32 = 2;
const FILL_MODE_ALTERNATE: i32 = 0;
const DASH_STYLE_DASH: i32 = 1;

const TRANSPARENT_MODE: i32 = 1;
const CLEARTYPE_QUALITY_MODE: u32 = 5;
const ETO_CLIPPED_FLAG: u32 = 0x0004;
const FW_REGULAR: i32 = 400;
const FW_SEMIBOLD: i32 = 600;
const FW_BOLD: i32 = 700;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BottomPanel {
    Closed,
    List,
    Detail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListMode {
    Day,
    Overdue,
    Urgent,
    Month,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitAction {
    DragHeader,
    Sync,
    ToggleLock,
    OpenSettings,
    FilterOverdue,
    FilterUrgent,
    FilterMonth,
    PrevMonth,
    NextMonth,
    Today,
    SelectDay(String),
    ClosePanel,
    BackToList,
    OpenMainApp,
    SelectReport(usize),
    AddReminderForDay(String),
    ToggleReminderDone(String, String),
}

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: HitAction,
}

impl HitRegion {
    pub fn contains(&self, px: i32, py: i32) -> bool {
        let fx = px as f32;
        let fy = py as f32;
        fx >= self.x && fx <= self.x + self.w && fy >= self.y && fy <= self.y + self.h
    }
}

pub struct RenderInput<'a> {
    pub width: u32,
    pub height: u32,
    pub calendar_height: f32,
    pub scale: f32,
    pub config: &'a WidgetConfig,
    pub reports: &'a [EnrichedReport],
    pub reminders: &'a [ReminderItem],
    pub list_indices: &'a [usize],
    pub selected_report_idx: Option<usize>,
    pub current_year: i32,
    pub current_month: u32,
    pub selected_date_iso: &'a str,
    pub bottom_panel: BottomPanel,
    pub list_mode: ListMode,
    pub scroll_y: f32,
    pub summary_scroll_y: f32,
    pub hover_summary: bool,
    pub syncing: bool,
    pub status_banner: &'a str,
    pub status_is_error: bool,
    pub hover_action: Option<&'a HitAction>,
}

pub struct RenderResult {
    pub hits: Vec<HitRegion>,
    pub max_scroll: f32,
    pub summary_rect: Option<(f32, f32, f32, f32)>,
    pub summary_max_scroll: f32,
}

pub struct GdiPlusGuard(usize);

impl GdiPlusGuard {
    pub fn init() -> Option<Self> {
        unsafe {
            let mut token: usize = 0;
            let mut input: GdiplusStartupInput = std::mem::zeroed();
            input.GdiplusVersion = 1;
            if GdiplusStartup(&mut token, &input, null_mut()) == 0 {
                Some(Self(token))
            } else {
                None
            }
        }
    }
}

impl Drop for GdiPlusGuard {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                GdiplusShutdown(self.0);
            }
        }
    }
}

struct Palette {
    shell_fill: u32,
    card_fill: u32,
    card_hover: u32,
    border_subtle: u32,
    border_strong: u32,
    top_highlight: u32,
    text_primary: u32,
    text_secondary: u32,
    text_muted: u32,
    text_dim: u32,
    text_shadow: Option<u32>,
    accent: u32,
    accent_soft: u32,
    accent_border: u32,
    overdue: u32,
    overdue_bg: u32,
    urgent: u32,
    urgent_bg: u32,
    pending: u32,
    done: u32,
    panel_fill: u32,
    empty_border: u32,
}

const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

const fn argb_to_colorref(c: u32) -> COLORREF {
    let r = (c >> 16) & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = c & 0xFF;
    r | (g << 8) | (b << 16)
}

fn build_palette(theme: &str, tint_pct: u8, is_wallpaper_mode: bool) -> Palette {
    let t = (tint_pct.min(85) as f32) / 85.0;
    let lerp = |lo: f32, hi: f32| -> u8 { (lo + t * (hi - lo)).round().clamp(0.0, 255.0) as u8 };

    match theme {
        "light" => Palette {
            shell_fill: argb(
                if is_wallpaper_mode { lerp(56.0, 185.0) } else { lerp(40.0, 140.0) },
                244,
                248,
                255,
            ),
            card_fill: argb(lerp(98.0, 178.0), 255, 255, 255),
            card_hover: argb(222, 255, 255, 255),
            border_subtle: argb(52, 15, 23, 42),
            border_strong: argb(86, 15, 23, 42),
            top_highlight: argb(195, 255, 255, 255),
            text_primary: argb(255, 15, 23, 42),
            text_secondary: argb(255, 30, 41, 59),
            text_muted: argb(255, 71, 85, 105),
            text_dim: argb(255, 148, 163, 184),
            text_shadow: None,
            accent: argb(255, 29, 78, 216),
            accent_soft: argb(42, 37, 99, 235),
            accent_border: argb(165, 37, 99, 235),
            overdue: argb(255, 220, 38, 38),
            overdue_bg: argb(42, 220, 38, 38),
            urgent: argb(255, 217, 119, 6),
            urgent_bg: argb(44, 217, 119, 6),
            pending: argb(255, 202, 138, 4),
            done: argb(255, 5, 150, 105),
            panel_fill: argb(175, 255, 255, 255),
            empty_border: argb(82, 15, 23, 42),
        },
        "clear" => Palette {
            shell_fill: argb(lerp(20.0, 108.0), 8, 13, 25),
            card_fill: argb(lerp(36.0, 102.0), 8, 13, 25),
            card_hover: argb(135, 15, 23, 42),
            border_subtle: argb(58, 255, 255, 255),
            border_strong: argb(106, 255, 255, 255),
            top_highlight: argb(96, 255, 255, 255),
            text_primary: argb(255, 255, 255, 255),
            text_secondary: argb(255, 241, 245, 249),
            text_muted: argb(255, 203, 213, 225),
            text_dim: argb(255, 128, 145, 170),
            text_shadow: Some(argb(128, 0, 0, 0)),
            accent: argb(255, 56, 189, 248),
            accent_soft: argb(62, 56, 189, 248),
            accent_border: argb(180, 56, 189, 248),
            overdue: argb(255, 248, 113, 113),
            overdue_bg: argb(78, 239, 68, 68),
            urgent: argb(255, 251, 191, 36),
            urgent_bg: argb(72, 245, 158, 11),
            pending: argb(255, 253, 224, 71),
            done: argb(255, 52, 211, 153),
            panel_fill: argb(145, 8, 13, 25),
            empty_border: argb(82, 255, 255, 255),
        },
        _ => Palette {
            shell_fill: argb(
                if is_wallpaper_mode { lerp(68.0, 206.0) } else { lerp(44.0, 156.0) },
                9,
                14,
                26,
            ),
            // Deep obsidian inner card fill so crisp ClearType white numbers pop strongly
            card_fill: argb(lerp(66.0, 168.0), 8, 13, 24),
            card_hover: argb(56, 255, 255, 255),
            border_subtle: argb(46, 255, 255, 255),
            border_strong: argb(92, 255, 255, 255),
            top_highlight: argb(84, 255, 255, 255),
            text_primary: argb(255, 255, 255, 255),
            text_secondary: argb(255, 232, 238, 246),
            text_muted: argb(255, 174, 189, 210),
            text_dim: argb(255, 108, 122, 146),
            text_shadow: None,
            accent: argb(255, 56, 189, 248),
            accent_soft: argb(58, 56, 189, 248),
            accent_border: argb(175, 56, 189, 248),
            overdue: argb(255, 248, 113, 113),
            overdue_bg: argb(76, 239, 68, 68),
            urgent: argb(255, 251, 191, 36),
            urgent_bg: argb(72, 245, 158, 11),
            pending: argb(255, 253, 224, 71),
            done: argb(255, 52, 211, 153),
            panel_fill: argb(162, 8, 13, 24),
            empty_border: argb(72, 255, 255, 255),
        },
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------- True Win32 ClearType Text Engine (ExtTextOutW + CLEARTYPE_QUALITY) ----------

struct TextCmd {
    text: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    size_px: i32,
    weight: i32,
    color: u32,
    shadow_color: Option<u32>,
    h_align: i32,
    v_align: i32,
    wrap: bool,
    scroll_offset_y: i32,
    clip: Option<(i32, i32, i32, i32)>,
}

struct TextEnv {
    measure_dc: HDC,
    fonts: HashMap<(i32, i32), HFONT>,
}

impl TextEnv {
    unsafe fn new() -> Self {
        Self {
            measure_dc: CreateCompatibleDC(null_mut()),
            fonts: HashMap::new(),
        }
    }

    unsafe fn get_font(&mut self, size_px: i32, weight: i32) -> HFONT {
        let sz = size_px.max(8);
        let key = (sz, weight);
        if let Some(&f) = self.fonts.get(&key) {
            return f;
        }
        let face = to_wide_z("Segoe UI");
        let f = CreateFontW(
            -sz,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY_MODE,
            0,
            face.as_ptr(),
        );
        self.fonts.insert(key, f);
        f
    }

    unsafe fn extent(&mut self, text: &str, size_px: i32, weight: i32) -> (i32, i32) {
        if text.is_empty() || self.measure_dc.is_null() {
            return (0, size_px.max(8));
        }
        let font = self.get_font(size_px, weight);
        let old = SelectObject(self.measure_dc, font as _);
        let wide = to_wide(text);
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(self.measure_dc, wide.as_ptr(), wide.len() as i32, &mut sz);
        SelectObject(self.measure_dc, old);
        (sz.cx, sz.cy.max(1))
    }

    unsafe fn measure_width(&mut self, text: &str, size_px: f32, bold: bool) -> f32 {
        let weight = if bold { FW_BOLD } else { FW_REGULAR };
        self.extent(text, size_px.round() as i32, weight).0 as f32
    }

    unsafe fn ellipsize(&mut self, text: &str, max_w: i32, size_px: i32, weight: i32) -> String {
        if max_w <= 4 || text.is_empty() {
            return String::new();
        }
        if self.extent(text, size_px, weight).0 <= max_w {
            return text.to_string();
        }
        let ell = "…";
        let ell_w = self.extent(ell, size_px, weight).0;
        if ell_w >= max_w {
            return String::new();
        }
        let offsets: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        let mut lo = 0usize;
        let mut hi = offsets.len();
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let byte_end = if mid >= offsets.len() { text.len() } else { offsets[mid] };
            let cand = format!("{}…", &text[..byte_end]);
            if self.extent(&cand, size_px, weight).0 <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        if lo == 0 {
            ell.to_string()
        } else {
            let byte_end = if lo >= offsets.len() { text.len() } else { offsets[lo] };
            format!("{}…", &text[..byte_end])
        }
    }

    unsafe fn wrap_lines(
        &mut self,
        text: &str,
        max_w: i32,
        size_px: i32,
        weight: i32,
    ) -> (Vec<String>, i32) {
        let (_, raw_h) = self.extent("Ag", size_px, weight);
        let step_y = ((raw_h as f32) * 1.22).round().max(raw_h as f32) as i32;
        if text.is_empty() {
            return (Vec::new(), step_y);
        }
        let lim = max_w.max(12);
        let mut lines = Vec::new();
        for para in text.split('\n') {
            let mut cur = String::new();
            for word in para.split_whitespace() {
                let cand = if cur.is_empty() {
                    word.to_string()
                } else {
                    format!("{} {}", cur, word)
                };
                if self.extent(&cand, size_px, weight).0 <= lim {
                    cur = cand;
                } else {
                    if !cur.is_empty() {
                        lines.push(cur);
                        cur = String::new();
                    }
                    if self.extent(word, size_px, weight).0 <= lim {
                        cur = word.to_string();
                    } else {
                        // Force-split an extra-long single token across lines
                        let mut piece = String::new();
                        for ch in word.chars() {
                            piece.push(ch);
                            if self.extent(&piece, size_px, weight).0 > lim && piece.chars().count() > 1 {
                                piece.pop();
                                lines.push(piece);
                                piece = ch.to_string();
                            }
                        }
                        cur = piece;
                    }
                }
            }
            if !cur.is_empty() || lines.is_empty() {
                lines.push(cur);
            }
        }
        (lines, step_y)
    }

    unsafe fn measure_height_w(
        &mut self,
        text: &str,
        max_w: f32,
        size_px: f32,
        weight: i32,
    ) -> (f32, f32) {
        let s_px = size_px.round().max(8.0) as i32;
        if text.is_empty() {
            let lh = size_px * 1.25;
            return (lh, lh);
        }
        let (lines, step_y) = self.wrap_lines(text, max_w.round() as i32, s_px, weight);
        let n = lines.len().max(1) as i32;
        ((n * step_y) as f32, step_y as f32)
    }

    unsafe fn measure_height(&mut self, text: &str, max_w: f32, size_px: f32, bold: bool) -> f32 {
        let weight = if bold { FW_BOLD } else { FW_REGULAR };
        self.measure_height_w(text, max_w, size_px, weight).0
    }
}

impl Drop for TextEnv {
    fn drop(&mut self) {
        unsafe {
            for (_, f) in self.fonts.drain() {
                if !f.is_null() {
                    DeleteObject(f as _);
                }
            }
            if !self.measure_dc.is_null() {
                DeleteDC(self.measure_dc);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_text(
    cmds: &mut Vec<TextCmd>,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size_px: f32,
    weight: i32,
    color: u32,
    shadow_color: Option<u32>,
    h_align: i32,
    v_align: i32,
    wrap: bool,
    clip: Option<(f32, f32, f32, f32)>,
) {
    push_text_scrolled(
        cmds,
        text,
        x,
        y,
        w,
        h,
        size_px,
        weight,
        color,
        shadow_color,
        h_align,
        v_align,
        wrap,
        0,
        clip,
    );
}

#[allow(clippy::too_many_arguments)]
fn push_text_scrolled(
    cmds: &mut Vec<TextCmd>,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size_px: f32,
    weight: i32,
    color: u32,
    shadow_color: Option<u32>,
    h_align: i32,
    v_align: i32,
    wrap: bool,
    scroll_offset_y: i32,
    clip: Option<(f32, f32, f32, f32)>,
) {
    if text.is_empty() || w <= 1.0 || h <= 1.0 {
        return;
    }
    cmds.push(TextCmd {
        text: text.to_string(),
        x: x.round() as i32,
        y: y.round() as i32,
        w: w.round().max(2.0) as i32,
        h: h.round().max(2.0) as i32,
        size_px: size_px.round().max(8.0) as i32,
        weight,
        color,
        shadow_color,
        h_align,
        v_align,
        wrap,
        scroll_offset_y,
        clip: clip.map(|(cx, cy, cw, ch)| {
            (
                cx.round() as i32,
                cy.round() as i32,
                cw.round().max(1.0) as i32,
                ch.round().max(1.0) as i32,
            )
        }),
    });
}

fn intersect_rect(a: RECT, b: (i32, i32, i32, i32)) -> RECT {
    RECT {
        left: a.left.max(b.0),
        top: a.top.max(b.1),
        right: a.right.min(b.0 + b.2),
        bottom: a.bottom.min(b.1 + b.3),
    }
}

unsafe fn draw_cmd_onto_dc(
    mem_dc: HDC,
    cmd: &TextCmd,
    color: u32,
    dy_offset: i32,
    clip_rc: &RECT,
    env: &mut TextEnv,
) {
    let font = env.get_font(cmd.size_px, cmd.weight);
    SelectObject(mem_dc, font as _);
    SetTextColor(mem_dc, argb_to_colorref(color));

    if !cmd.wrap {
        let fitted = env.ellipsize(&cmd.text, cmd.w, cmd.size_px, cmd.weight);
        if fitted.is_empty() {
            return;
        }
        let (tw, th) = env.extent(&fitted, cmd.size_px, cmd.weight);
        let tx = match cmd.h_align {
            ALIGN_CENTER => cmd.x + (cmd.w - tw) / 2,
            ALIGN_FAR => cmd.x + cmd.w - tw,
            _ => cmd.x,
        };
        let ty = match cmd.v_align {
            ALIGN_CENTER => cmd.y + (cmd.h - th) / 2,
            ALIGN_FAR => cmd.y + cmd.h - th,
            _ => cmd.y,
        } + dy_offset;
        let wide = to_wide(&fitted);
        ExtTextOutW(
            mem_dc,
            tx,
            ty,
            ETO_CLIPPED_FLAG,
            clip_rc,
            wide.as_ptr(),
            wide.len() as u32,
            null(),
        );
    } else {
        let (lines, step_y) = env.wrap_lines(&cmd.text, cmd.w, cmd.size_px, cmd.weight);
        let total_h = (lines.len() as i32) * step_y;
        let start_y = match cmd.v_align {
            ALIGN_CENTER => cmd.y + ((cmd.h - total_h) / 2).max(0),
            _ => cmd.y,
        } + dy_offset - cmd.scroll_offset_y;
        for (idx, line) in lines.iter().enumerate() {
            let ly = start_y + (idx as i32) * step_y;
            if ly >= clip_rc.bottom || ly + step_y <= clip_rc.top {
                continue;
            }
            if line.is_empty() {
                continue;
            }
            let (lw, _) = env.extent(line, cmd.size_px, cmd.weight);
            let lx = match cmd.h_align {
                ALIGN_CENTER => cmd.x + (cmd.w - lw) / 2,
                ALIGN_FAR => cmd.x + cmd.w - lw,
                _ => cmd.x,
            };
            let wide = to_wide(line);
            ExtTextOutW(
                mem_dc,
                lx,
                ly,
                ETO_CLIPPED_FLAG,
                clip_rc,
                wide.as_ptr(),
                wide.len() as u32,
                null(),
            );
        }
    }
}

unsafe fn flush_text_cmds(
    buf_bgra: &mut [u8],
    w: u32,
    h: u32,
    is_wp: bool,
    cmds: &[TextCmd],
    env: &mut TextEnv,
) {
    if cmds.is_empty() || w == 0 || h == 0 {
        return;
    }
    let total_px = (w * h) as usize;
    let total_bytes = total_px * 4;
    if buf_bgra.len() < total_bytes {
        return;
    }

    let screen_dc = GetDC(null_mut());
    let mem_dc = CreateCompatibleDC(screen_dc);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [std::mem::zeroed()],
    };

    let mut dib_bits: *mut std::ffi::c_void = null_mut();
    let hbmp = CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut dib_bits, null_mut(), 0);
    if hbmp.is_null() || dib_bits.is_null() {
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
        return;
    }

    let dib_slice = std::slice::from_raw_parts_mut(dib_bits as *mut u8, total_bytes);
    let old_bmp = SelectObject(mem_dc, hbmp as _);
    SetBkMode(mem_dc, TRANSPARENT_MODE);

    if is_wp {
        // Opaque wallpaper-blurred surface: render direct LCD subpixel ClearType straight
        // onto existing card/shell background pixels, then restore original alpha mask.
        let mut saved_alpha = vec![0u8; total_px];
        for i in 0..total_px {
            saved_alpha[i] = buf_bgra[i * 4 + 3];
        }
        dib_slice.copy_from_slice(&buf_bgra[..total_bytes]);

        for cmd in cmds {
            let mut clip_rc = RECT {
                left: cmd.x.max(0),
                top: cmd.y.max(0),
                right: (cmd.x + cmd.w).min(w as i32),
                bottom: (cmd.y + cmd.h).min(h as i32),
            };
            if let Some(cr) = cmd.clip {
                clip_rc = intersect_rect(clip_rc, cr);
            }
            if clip_rc.right <= clip_rc.left || clip_rc.bottom <= clip_rc.top {
                continue;
            }
            if let Some(sc) = cmd.shadow_color {
                draw_cmd_onto_dc(mem_dc, cmd, sc, 1, &clip_rc, env);
            }
            draw_cmd_onto_dc(mem_dc, cmd, cmd.color, 0, &clip_rc, env);
        }

        GdiFlush();

        for (i, &orig_a) in saved_alpha.iter().enumerate() {
            let idx = i * 4;
            if orig_a == 255 {
                buf_bgra[idx] = dib_slice[idx];
                buf_bgra[idx + 1] = dib_slice[idx + 1];
                buf_bgra[idx + 2] = dib_slice[idx + 2];
                buf_bgra[idx + 3] = 255;
            } else if orig_a == 0 {
                buf_bgra[idx] = 0;
                buf_bgra[idx + 1] = 0;
                buf_bgra[idx + 2] = 0;
                buf_bgra[idx + 3] = 0;
            } else {
                buf_bgra[idx] = dib_slice[idx].min(orig_a);
                buf_bgra[idx + 1] = dib_slice[idx + 1].min(orig_a);
                buf_bgra[idx + 2] = dib_slice[idx + 2].min(orig_a);
                buf_bgra[idx + 3] = orig_a;
            }
        }
    } else {
        // Translucent DWM Blur / Acrylic mode: extract TrueType-hinted ClearType glyph coverage
        // cleanly on black scratch DIB and composite with solid premultiplied alpha + gamma boost.
        let stride = (w as usize) * 4;
        dib_slice.fill(0);

        let composite_pass = |mem_dc: HDC,
                              dib_slice: &mut [u8],
                              buf_bgra: &mut [u8],
                              cmd: &TextCmd,
                              col: u32,
                              dy: i32,
                              clip_rc: &RECT,
                              env: &mut TextEnv| {
            let x0 = clip_rc.left.max(0) as usize;
            let x1 = clip_rc.right.min(w as i32) as usize;
            let y0 = clip_rc.top.max(0) as usize;
            let y1 = clip_rc.bottom.min(h as i32) as usize;
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            for row in y0..y1 {
                let s = row * stride + x0 * 4;
                let e = row * stride + x1 * 4;
                dib_slice[s..e].fill(0);
            }

            draw_cmd_onto_dc(mem_dc, cmd, argb(255, 255, 255, 255), dy, clip_rc, env);
            GdiFlush();

            let ca_base = ((col >> 24) & 0xFF) as f32 / 255.0;
            let cr = ((col >> 16) & 0xFF) as f32;
            let cg = ((col >> 8) & 0xFF) as f32;
            let cb = (col & 0xFF) as f32;

            for row in y0..y1 {
                let base = row * stride;
                for col_x in x0..x1 {
                    let idx = base + col_x * 4;
                    let sb = dib_slice[idx] as u32;
                    let sg = dib_slice[idx + 1] as u32;
                    let sr = dib_slice[idx + 2] as u32;
                    if (sb | sg | sr) == 0 {
                        continue;
                    }
                    let lum = ((sr * 77 + sg * 150 + sb * 29) >> 8).min(255);
                    if lum == 0 {
                        continue;
                    }
                    let cov = ((lum as f32 / 255.0).powf(0.78) * ca_base).clamp(0.0, 1.0);
                    let inv = 1.0 - cov;
                    let db = buf_bgra[idx] as f32;
                    let dg = buf_bgra[idx + 1] as f32;
                    let dr = buf_bgra[idx + 2] as f32;
                    let da = buf_bgra[idx + 3] as f32;

                    buf_bgra[idx] = (db * inv + cb * cov).round().clamp(0.0, 255.0) as u8;
                    buf_bgra[idx + 1] = (dg * inv + cg * cov).round().clamp(0.0, 255.0) as u8;
                    buf_bgra[idx + 2] = (dr * inv + cr * cov).round().clamp(0.0, 255.0) as u8;
                    buf_bgra[idx + 3] = (da * inv + 255.0 * cov).round().clamp(0.0, 255.0) as u8;
                }
            }
        };

        for cmd in cmds {
            let mut clip_rc = RECT {
                left: cmd.x.max(0),
                top: cmd.y.max(0),
                right: (cmd.x + cmd.w).min(w as i32),
                bottom: (cmd.y + cmd.h).min(h as i32),
            };
            if let Some(cr) = cmd.clip {
                clip_rc = intersect_rect(clip_rc, cr);
            }
            if clip_rc.right <= clip_rc.left || clip_rc.bottom <= clip_rc.top {
                continue;
            }
            if let Some(sc) = cmd.shadow_color {
                let mut sh_rc = clip_rc;
                sh_rc.bottom = (sh_rc.bottom + 1).min(h as i32);
                composite_pass(mem_dc, dib_slice, buf_bgra, cmd, sc, 1, &sh_rc, env);
            }
            composite_pass(mem_dc, dib_slice, buf_bgra, cmd, cmd.color, 0, &clip_rc, env);
        }
    }

    SelectObject(mem_dc, old_bmp);
    DeleteObject(hbmp as _);
    DeleteDC(mem_dc);
    ReleaseDC(null_mut(), screen_dc);
}

// ---------- GDI+ Vector Shapes ----------

unsafe fn make_rounded_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FILL_MODE_ALTERNATE, &mut path);
    let rad = r.max(0.5).min(w.min(h) * 0.5);
    let d = rad * 2.0;
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    path
}

unsafe fn fill_round_rect(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
    let path = make_rounded_path(x, y, w, h, r);
    let mut brush: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(color, &mut brush);
    GdipFillPath(g, brush as *mut GpBrush, path);
    GdipDeleteBrush(brush as *mut GpBrush);
    GdipDeletePath(path);
}

unsafe fn stroke_round_rect(
    g: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: u32,
    stroke_w: f32,
) {
    let path = make_rounded_path(x, y, w, h, r);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(color, stroke_w, UNIT_PIXEL, &mut pen);
    GdipDrawPath(g, pen, path);
    GdipDeletePen(pen);
    GdipDeletePath(path);
}

unsafe fn stroke_round_rect_dashed(
    g: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: u32,
    stroke_w: f32,
) {
    let path = make_rounded_path(x, y, w, h, r);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(color, stroke_w, UNIT_PIXEL, &mut pen);
    GdipSetPenDashStyle(pen, DASH_STYLE_DASH);
    GdipDrawPath(g, pen, path);
    GdipDeletePen(pen);
    GdipDeletePath(path);
}

unsafe fn draw_icon_calendar(g: *mut GpGraphics, x: f32, y: f32, s: f32, color: u32) {
    let sw = (1.4 * s / 13.0).max(1.0);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(color, sw, UNIT_PIXEL, &mut pen);
    stroke_round_rect(g, x + s * 0.14, y + s * 0.24, s * 0.72, s * 0.62, s * 0.14, color, sw);
    GdipDrawLine(g, pen, x + s * 0.16, y + s * 0.44, x + s * 0.84, y + s * 0.44);
    GdipDrawLine(g, pen, x + s * 0.34, y + s * 0.13, x + s * 0.34, y + s * 0.30);
    GdipDrawLine(g, pen, x + s * 0.66, y + s * 0.13, x + s * 0.66, y + s * 0.30);
    GdipDeletePen(pen);
}

unsafe fn draw_icon_sync(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32, spinning: bool) {
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(color, (r * 0.25).max(1.2), UNIT_PIXEL, &mut pen);
    let offset = if spinning { 45.0 } else { 0.0 };
    GdipDrawArc(g, pen, cx - r, cy - r, r * 2.0, r * 2.0, -35.0 + offset, 120.0);
    GdipDrawArc(g, pen, cx - r, cy - r, r * 2.0, r * 2.0, 145.0 + offset, 120.0);
    let tip = (r * 0.42).max(2.0);
    for end_deg in [85.0f32 + offset, 265.0f32 + offset] {
        let a = end_deg.to_radians();
        let ex = cx + a.cos() * r;
        let ey = cy + a.sin() * r;
        let t1 = (end_deg + 145.0).to_radians();
        let t2 = (end_deg - 120.0).to_radians();
        GdipDrawLine(g, pen, ex, ey, ex + t1.cos() * tip, ey + t1.sin() * tip);
        GdipDrawLine(g, pen, ex, ey, ex + t2.cos() * tip, ey + t2.sin() * tip);
    }
    GdipDeletePen(pen);
}

unsafe fn draw_icon_lock(g: *mut GpGraphics, cx: f32, cy: f32, s: f32, color: u32, locked: bool) {
    let sw = (s * 0.11).max(1.1);
    stroke_round_rect(g, cx - s * 0.34, cy - s * 0.04, s * 0.68, s * 0.46, s * 0.12, color, sw);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(color, sw, UNIT_PIXEL, &mut pen);
    if locked {
        GdipDrawArc(g, pen, cx - s * 0.20, cy - s * 0.42, s * 0.40, s * 0.48, 180.0, 180.0);
    } else {
        GdipDrawArc(g, pen, cx - s * 0.20, cy - s * 0.46, s * 0.40, s * 0.44, 180.0, 145.0);
    }
    GdipDeletePen(pen);
}

unsafe fn draw_icon_gear(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    let sw = (r * 0.28).max(1.2);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(color, sw, UNIT_PIXEL, &mut pen);
    GdipDrawEllipse(g, pen, cx - r * 0.52, cy - r * 0.52, r * 1.04, r * 1.04);
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        let x1 = cx + ang.cos() * r * 0.72;
        let y1 = cy + ang.sin() * r * 0.72;
        let x2 = cx + ang.cos() * r * 1.02;
        let y2 = cy + ang.sin() * r * 1.02;
        GdipDrawLine(g, pen, x1, y1, x2, y2);
    }
    GdipDeletePen(pen);
}

fn tag_color(pal: &Palette, tag: ReportTag) -> u32 {
    match tag {
        ReportTag::Overdue => pal.overdue,
        ReportTag::Urgent | ReportTag::Orange => pal.urgent,
        ReportTag::Yellow => pal.pending,
        ReportTag::Done => pal.done,
        ReportTag::Normal => pal.accent,
    }
}

fn format_sync_subtitle(cfg: &WidgetConfig, syncing: bool) -> String {
    if syncing {
        return "Đang đồng bộ...".to_string();
    }
    if cfg.web_app_url.is_empty() {
        return "Chưa kết nối".to_string();
    }
    if let Some(ref iso) = cfg.last_synced_at {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(iso) {
            let local = dt.with_timezone(&chrono::Local);
            return local.format("%H:%M · %d/%m").to_string();
        }
    }
    "Sẵn sàng".to_string()
}

pub fn render_widget(buf_bgra: &mut [u8], input: &RenderInput) -> RenderResult {
    let mut hits = Vec::new();
    let mut max_scroll = 0.0f32;
    let mut summary_rect: Option<(f32, f32, f32, f32)> = None;
    let mut summary_max_scroll = 0.0f32;
    let w = input.width as i32;
    let h = input.height as i32;
    let s = input.scale;
    let is_wp = input.config.blur_mode == "wallpaper";
    let pal = build_palette(&input.config.theme, input.config.tint_pct, is_wp);

    unsafe {
        let mut bmp: *mut GpBitmap = null_mut();
        if GdipCreateBitmapFromScan0(
            w,
            h,
            w * 4,
            PIXEL_FORMAT_32BPP_PARGB,
            buf_bgra.as_mut_ptr(),
            &mut bmp,
        ) != 0
            || bmp.is_null()
        {
            return RenderResult { hits, max_scroll, summary_rect, summary_max_scroll };
        }

        let mut g: *mut GpGraphics = null_mut();
        if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) != 0 || g.is_null() {
            GdipDisposeImage(bmp as *mut GpImage);
            return RenderResult { hits, max_scroll, summary_rect, summary_max_scroll };
        }

        GdipSetSmoothingMode(g, SMOOTHING_ANTI_ALIAS);
        if !is_wp {
            GdipGraphicsClear(g, 0);
        }

        let fw = w as f32;
        let fh = h as f32;
        let rad = 12.0 * s;

        if is_wp {
            fill_round_rect(g, 0.0, 0.0, fw, fh, rad, pal.shell_fill);
        } else {
            fill_round_rect(g, 0.5, 0.5, fw - 1.0, fh - 1.0, rad, pal.shell_fill);
        }
        stroke_round_rect(g, 0.5, 0.5, fw - 1.0, fh - 1.0, rad, pal.border_subtle, 1.0);
        let mut hi_pen: *mut GpPen = null_mut();
        GdipCreatePen1(pal.top_highlight, 1.0, UNIT_PIXEL, &mut hi_pen);
        GdipDrawLine(g, hi_pen, rad, 1.2 * s, fw - rad, 1.2 * s);
        GdipDeletePen(hi_pen);

        let mut text_env = TextEnv::new();
        let mut text_cmds: Vec<TextCmd> = Vec::with_capacity(96);

        let cal_h = input.calendar_height.min(fh);
        render_calendar_section(g, &pal, input, cal_h, &mut hits, &mut text_env, &mut text_cmds);

        if input.bottom_panel != BottomPanel::Closed && fh > cal_h + 40.0 * s {
            let panel_x = 8.0 * s;
            let panel_y = cal_h + 2.0 * s;
            let panel_w = fw - panel_x * 2.0;
            let panel_h = fh - panel_y - 8.0 * s;
            max_scroll = render_bottom_list(
                g,
                &pal,
                input,
                panel_x,
                panel_y,
                panel_w,
                panel_h,
                &mut hits,
                &mut text_env,
                &mut text_cmds,
            );
        }

        // Commit GDI+ shapes before drawing crisp ClearType GDI text onto the bitmap
        GdipDeleteGraphics(g);
        flush_text_cmds(buf_bgra, input.width, input.height, is_wp, &text_cmds, &mut text_env);

        if input.bottom_panel == BottomPanel::Detail {
            hits.clear();
            text_cmds.clear();
            let mut g2: *mut GpGraphics = null_mut();
            if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g2) == 0 && !g2.is_null() {
                GdipSetSmoothingMode(g2, SMOOTHING_ANTI_ALIAS);
                let (d_max, s_rect, s_max) = render_full_detail_overlay(
                    g2,
                    &pal,
                    input,
                    fw,
                    fh,
                    rad,
                    &mut hits,
                    &mut text_env,
                    &mut text_cmds,
                );
                max_scroll = d_max;
                summary_rect = s_rect;
                summary_max_scroll = s_max;
                GdipDeleteGraphics(g2);
                flush_text_cmds(buf_bgra, input.width, input.height, is_wp, &text_cmds, &mut text_env);
            }
        }

        GdipDisposeImage(bmp as *mut GpImage);
    }

    RenderResult { hits, max_scroll, summary_rect, summary_max_scroll }
}

unsafe fn render_calendar_section(
    g: *mut GpGraphics,
    pal: &Palette,
    input: &RenderInput,
    section_h: f32,
    hits: &mut Vec<HitRegion>,
    text_env: &mut TextEnv,
    text_cmds: &mut Vec<TextCmd>,
) {
    let s = input.scale;
    let pad_x = 8.0 * s;
    let pad_y = 7.0 * s;
    let fw = input.width as f32;
    let inner_w = fw - pad_x * 2.0;
    let hover = input.hover_action;

    // 1. Header bar ("QLVB Calendar" + sync subtitle + 3 icons)
    let hdr_h = 24.0 * s;
    let btn_sz = 22.0 * s;
    let gap = 3.0 * s;
    let btns_total = btn_sz * 3.0 + gap * 2.0;
    let drag_w = (inner_w - btns_total - 6.0 * s).max(40.0);

    let mark_sz = 21.0 * s;
    fill_round_rect(g, pad_x, pad_y + 1.5 * s, mark_sz, mark_sz, 6.0 * s, pal.accent_soft);
    stroke_round_rect(g, pad_x, pad_y + 1.5 * s, mark_sz, mark_sz, 6.0 * s, pal.accent_border, 1.0);
    draw_icon_calendar(g, pad_x + 4.0 * s, pad_y + 5.5 * s, 13.0 * s, pal.accent);

    let title_str = "QLVB Calendar";
    let title_x = pad_x + mark_sz + 6.0 * s;
    let title_w = text_env.measure_width(title_str, 12.2 * s, true) + 4.0 * s;
    push_text(
        text_cmds,
        title_str,
        title_x,
        pad_y,
        title_w,
        hdr_h,
        12.2 * s,
        FW_BOLD,
        pal.text_primary,
        pal.text_shadow,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
        None,
    );

    let sub = format_sync_subtitle(input.config, input.syncing);
    let sub_x = title_x + title_w + 3.0 * s;
    let sub_w = (pad_x + drag_w - sub_x).max(0.0);
    if sub_w > 18.0 * s {
        push_text(
            text_cmds,
            &sub,
            sub_x,
            pad_y,
            sub_w,
            hdr_h,
            10.2 * s,
            FW_REGULAR,
            pal.text_muted,
            pal.text_shadow,
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
            None,
        );
    }

    hits.push(HitRegion {
        x: pad_x,
        y: pad_y,
        w: drag_w,
        h: hdr_h,
        action: HitAction::DragHeader,
    });

    let btn_specs = [
        (HitAction::Sync, false),
        (HitAction::ToggleLock, input.config.locked),
        (HitAction::OpenSettings, false),
    ];
    let mut bx = fw - pad_x - btns_total;
    for (act, active) in btn_specs {
        let is_hov = hover == Some(&act);
        let bg = if active {
            pal.accent_soft
        } else if is_hov {
            pal.card_hover
        } else {
            pal.card_fill
        };
        fill_round_rect(g, bx, pad_y + 1.0 * s, btn_sz, btn_sz, 6.0 * s, bg);
        if active || is_hov {
            stroke_round_rect(
                g,
                bx,
                pad_y + 1.0 * s,
                btn_sz,
                btn_sz,
                6.0 * s,
                if active { pal.accent_border } else { pal.border_subtle },
                1.0,
            );
        }
        let icon_color = if active {
            pal.accent
        } else if is_hov {
            pal.text_primary
        } else {
            pal.text_secondary
        };
        let cx = bx + btn_sz * 0.5;
        let cy = pad_y + 1.0 * s + btn_sz * 0.5;
        match act {
            HitAction::Sync => draw_icon_sync(g, cx, cy, 5.4 * s, icon_color, input.syncing),
            HitAction::ToggleLock => draw_icon_lock(g, cx, cy, 13.0 * s, icon_color, input.config.locked),
            HitAction::OpenSettings => draw_icon_gear(g, cx, cy, 5.5 * s, icon_color),
            _ => {}
        }
        hits.push(HitRegion {
            x: bx,
            y: pad_y + 1.0 * s,
            w: btn_sz,
            h: btn_sz,
            action: act,
        });
        bx += btn_sz + gap;
    }

    // 2. Alert strip (Quá hạn | ≤ 7 ngày | Tháng)
    let mut cur_y = pad_y + hdr_h + 5.0 * s;
    let strip_h = 24.0 * s;
    let (overdue_c, urgent_c, month_c) =
        count_alerts(input.reports, input.current_year, input.current_month);
    let m_gap = 4.0 * s;
    let m_w = (inner_w - m_gap * 2.0) / 3.0;
    let metrics = [
        ("Quá hạn", overdue_c, pal.overdue, pal.overdue_bg, HitAction::FilterOverdue, overdue_c > 0),
        ("≤ 7 ngày", urgent_c, pal.urgent, pal.urgent_bg, HitAction::FilterUrgent, urgent_c > 0),
        ("Tháng", month_c, pal.accent, pal.card_fill, HitAction::FilterMonth, false),
    ];
    for (idx, (lbl, cnt, val_color, tint_bg, act, highlight)) in metrics.into_iter().enumerate() {
        let mx = pad_x + (idx as f32) * (m_w + m_gap);
        let is_hov = hover == Some(&act);
        let is_sel = input.bottom_panel != BottomPanel::Closed
            && matches!(
                (&act, input.list_mode),
                (HitAction::FilterOverdue, ListMode::Overdue)
                    | (HitAction::FilterUrgent, ListMode::Urgent)
                    | (HitAction::FilterMonth, ListMode::Month)
            );
        let bg = if is_sel {
            pal.accent_soft
        } else if is_hov {
            pal.card_hover
        } else if highlight {
            tint_bg
        } else {
            pal.card_fill
        };
        let bdr = if is_sel {
            pal.accent_border
        } else if highlight {
            (val_color & 0x00FF_FFFF) | 0x6E00_0000
        } else {
            pal.border_subtle
        };
        fill_round_rect(g, mx, cur_y, m_w, strip_h, 6.0 * s, bg);
        stroke_round_rect(g, mx, cur_y, m_w, strip_h, 6.0 * s, bdr, 1.0);
        push_text(
            text_cmds,
            lbl,
            mx + 7.0 * s,
            cur_y,
            m_w * 0.70,
            strip_h,
            10.2 * s,
            FW_SEMIBOLD,
            pal.text_secondary,
            pal.text_shadow,
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
            None,
        );
        push_text(
            text_cmds,
            &cnt.to_string(),
            mx + 4.0 * s,
            cur_y - 0.5 * s,
            m_w - 11.0 * s,
            strip_h,
            13.8 * s,
            FW_BOLD,
            val_color,
            pal.text_shadow,
            ALIGN_FAR,
            ALIGN_CENTER,
            false,
            None,
        );
        hits.push(HitRegion {
            x: mx,
            y: cur_y,
            w: m_w,
            h: strip_h,
            action: act,
        });
    }
    cur_y += strip_h + 5.0 * s;

    if !input.status_banner.is_empty() {
        let bh = 18.0 * s;
        fill_round_rect(
            g,
            pad_x,
            cur_y,
            inner_w,
            bh,
            5.0 * s,
            if input.status_is_error { pal.overdue_bg } else { pal.card_fill },
        );
        push_text(
            text_cmds,
            input.status_banner,
            pad_x + 6.0 * s,
            cur_y,
            inner_w - 12.0 * s,
            bh,
            9.6 * s,
            FW_REGULAR,
            pal.text_primary,
            pal.text_shadow,
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
            None,
        );
        cur_y += bh + 3.0 * s;
    }

    // 3. Calendar card container (reserve space below for expanded 2-line lunar info bar when enabled)
    let show_lunar = input.config.show_lunar;
    let lunar_box_h = if show_lunar { 40.0 * s } else { 0.0 };
    let lunar_gap = if show_lunar { 5.0 * s } else { 0.0 };
    let card_h = (section_h - cur_y - 6.0 * s - lunar_box_h - lunar_gap).max(120.0 * s);
    fill_round_rect(g, pad_x, cur_y, inner_w, card_h, 9.0 * s, pal.card_fill);
    stroke_round_rect(g, pad_x, cur_y, inner_w, card_h, 9.0 * s, pal.border_subtle, 1.0);

    let cp_x = pad_x + 6.0 * s;
    let cp_y = cur_y + 5.0 * s;
    let cw = inner_w - 12.0 * s;

    // Month nav row:  ‹   THÁNG 12/2026        [ Hôm nay ]  ›
    let nav_h = 22.0 * s;
    let nbtn = 22.0 * s;
    let hov_prev = hover == Some(&HitAction::PrevMonth);
    if hov_prev {
        fill_round_rect(g, cp_x, cp_y, nbtn, nav_h, 5.0 * s, pal.card_hover);
    }
    push_text(
        text_cmds,
        "‹",
        cp_x,
        cp_y - 1.0 * s,
        nbtn,
        nav_h,
        15.5 * s,
        FW_BOLD,
        if hov_prev { pal.text_primary } else { pal.text_secondary },
        pal.text_shadow,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
        None,
    );
    hits.push(HitRegion {
        x: cp_x,
        y: cp_y,
        w: nbtn,
        h: nav_h,
        action: HitAction::PrevMonth,
    });

    let next_x = cp_x + cw - nbtn;
    let hov_next = hover == Some(&HitAction::NextMonth);
    if hov_next {
        fill_round_rect(g, next_x, cp_y, nbtn, nav_h, 5.0 * s, pal.card_hover);
    }
    push_text(
        text_cmds,
        "›",
        next_x,
        cp_y - 1.0 * s,
        nbtn,
        nav_h,
        15.5 * s,
        FW_BOLD,
        if hov_next { pal.text_primary } else { pal.text_secondary },
        pal.text_shadow,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
        None,
    );
    hits.push(HitRegion {
        x: next_x,
        y: cp_y,
        w: nbtn,
        h: nav_h,
        action: HitAction::NextMonth,
    });

    let hn_w = 58.0 * s;
    let hn_x = next_x - hn_w - 4.0 * s;
    let hov_hn = hover == Some(&HitAction::Today);
    fill_round_rect(
        g,
        hn_x,
        cp_y + 1.0 * s,
        hn_w,
        nav_h - 2.0 * s,
        5.0 * s,
        if hov_hn { pal.accent_soft } else { pal.card_fill },
    );
    stroke_round_rect(
        g,
        hn_x,
        cp_y + 1.0 * s,
        hn_w,
        nav_h - 2.0 * s,
        5.0 * s,
        if hov_hn { pal.accent_border } else { pal.border_subtle },
        1.0,
    );
    push_text(
        text_cmds,
        "Hôm nay",
        hn_x,
        cp_y + 1.0 * s,
        hn_w,
        nav_h - 2.0 * s,
        10.2 * s,
        FW_BOLD,
        if hov_hn { pal.accent } else { pal.text_primary },
        pal.text_shadow,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
        None,
    );
    hits.push(HitRegion {
        x: hn_x,
        y: cp_y,
        w: hn_w,
        h: nav_h,
        action: HitAction::Today,
    });

    let month_title = format!("THÁNG {:02}/{}", input.current_month, input.current_year);
    let m_x = cp_x + nbtn + 4.0 * s;
    let m_w = (hn_x - m_x - 4.0 * s).max(80.0 * s);
    push_text(
        text_cmds,
        &month_title,
        m_x,
        cp_y,
        m_w,
        nav_h,
        12.4 * s,
        FW_BOLD,
        pal.text_primary,
        pal.text_shadow,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
        None,
    );

    // Weekday row
    let wd_y = cp_y + nav_h + 3.0 * s;
    let wd_h = 15.0 * s;
    let col_w = cw / 7.0;
    let weekdays = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];
    for (i, label) in weekdays.iter().enumerate() {
        let col = match i {
            5 => pal.accent,
            6 => pal.overdue,
            _ => pal.text_muted,
        };
        push_text(
            text_cmds,
            label,
            cp_x + i as f32 * col_w,
            wd_y,
            col_w,
            wd_h,
            10.4 * s,
            FW_BOLD,
            col,
            pal.text_shadow,
            ALIGN_CENTER,
            ALIGN_CENTER,
            false,
            None,
        );
    }

    let mut sep_pen: *mut GpPen = null_mut();
    GdipCreatePen1(pal.border_subtle, 1.0, UNIT_PIXEL, &mut sep_pen);
    GdipDrawLine(g, sep_pen, cp_x, wd_y + wd_h + 1.5 * s, cp_x + cw, wd_y + wd_h + 1.5 * s);

    // Bottom legend bar — full unabbreviated Vietnamese text!
    let leg_h = 16.0 * s;
    let leg_y = cur_y + card_h - leg_h - 3.5 * s;
    GdipDrawLine(g, sep_pen, cp_x, leg_y - 2.0 * s, cp_x + cw, leg_y - 2.0 * s);
    GdipDeletePen(sep_pen);

    let leg_items: [(&str, u32, f32); 4] = [
        ("Quá hạn", pal.overdue, 0.27),
        ("≤ 7 ngày", pal.urgent, 0.29),
        ("Chờ", pal.pending, 0.21),
        ("Xong", pal.done, 0.23),
    ];
    let mut lx = cp_x + 4.0 * s;
    for (label, dot_col, frac) in leg_items {
        let slot_w = (cw - 8.0 * s) * frac;
        fill_round_rect(g, lx, leg_y + 4.8 * s, 6.2 * s, 6.2 * s, 2.0 * s, dot_col);
        push_text(
            text_cmds,
            label,
            lx + 9.2 * s,
            leg_y,
            (slot_w - 9.2 * s).max(16.0 * s),
            leg_h,
            9.8 * s,
            FW_SEMIBOLD,
            pal.text_muted,
            pal.text_shadow,
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
            None,
        );
        lx += slot_w;
    }

    // Calendar day grid
    let grid_y = wd_y + wd_h + 4.0 * s;
    let grid_h = (leg_y - 4.0 * s - grid_y).max(60.0 * s);
    let cells = build_month_cells(input.current_year, input.current_month, input.reports);
    let rows = (cells.len() / 7).max(5);
    let row_h = grid_h / rows as f32;

    for (idx, cell) in cells.iter().enumerate() {
        let r = idx / 7;
        let c = idx % 7;
        let cx = cp_x + c as f32 * col_w + 1.0 * s;
        let cy = grid_y + r as f32 * row_h + 1.0 * s;
        let cw_cell = col_w - 2.0 * s;
        let ch_cell = row_h - 2.0 * s;

        let act = HitAction::SelectDay(cell.date_iso.clone());
        let is_selected = cell.date_iso == input.selected_date_iso && input.list_mode == ListMode::Day;
        let is_hov = hover == Some(&act);

        let is_sunday = c == 6;
        if is_selected {
            fill_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, pal.accent_soft);
            stroke_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, pal.accent, 1.1);
        } else if is_hov {
            fill_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, pal.card_hover);
        } else if cell.is_holiday && cell.is_current_month {
            let hol_bg = if input.config.theme == "light" {
                argb(28, 220, 38, 38)
            } else {
                argb(38, 239, 68, 68)
            };
            fill_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, hol_bg);
        } else if cell.is_rest_day && cell.is_current_month && input.config.show_lunar {
            let wk_bg = if input.config.theme == "light" {
                argb(12, 15, 23, 42)
            } else {
                argb(14, 255, 255, 255)
            };
            fill_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, wk_bg);
        }
        if cell.is_today && !is_selected {
            stroke_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, pal.accent_border, 1.0);
        }

        let num_col = if cell.is_today {
            pal.accent
        } else if !cell.is_current_month {
            pal.text_dim
        } else if cell.is_holiday || (is_sunday && input.config.show_lunar) {
            pal.overdue
        } else {
            pal.text_primary
        };
        let cfg_weight = input.config.day_font_weight.clamp(300, 700) as i32;
        let num_weight = if cell.is_current_month || cell.is_today {
            cfg_weight
        } else {
            cfg_weight.min(500)
        };
        let day_sz_logical = input.config.day_font_size.clamp(10, 18) as f32;
        let num_size = day_sz_logical * s;

        if show_lunar {
            // Uniform TOP alignment across ALL day cells regardless of whether a deadline bar is present.
            let is_compact_6 = rows >= 6;
            let top_pad = if is_compact_6 { 1.5 * s } else { 2.5 * s };
            let num_box_h = (day_sz_logical + 2.5) * s;
            let bar_h = 3.0 * s;
            let bar_bottom_pad = if is_compact_6 { 1.8 * s } else { 2.4 * s };
            let bar_y = cy + ch_cell - bar_h - bar_bottom_pad;
            // Guarantee generous >= 1mm (~4.2 logical px) clear spacing between lunar numeral and bar
            let min_lunar_bar_gap = if is_compact_6 { 4.2 * s } else { 4.8 * s };
            let lunar_h = 9.6 * s;
            let max_lunar_y = bar_y - min_lunar_bar_gap - lunar_h;
            let preferred_lunar_y = cy + top_pad + num_box_h - (if is_compact_6 { 0.8 * s } else { 0.0 });
            let lunar_y = preferred_lunar_y.min(max_lunar_y).max(cy + top_pad + (day_sz_logical - 1.5) * s);

            push_text(
                text_cmds,
                &cell.day_num.to_string(),
                cx,
                cy + top_pad,
                cw_cell,
                num_box_h,
                num_size,
                num_weight,
                num_col,
                pal.text_shadow,
                ALIGN_CENTER,
                ALIGN_NEAR,
                false,
                None,
            );
            let lunar_col = if !cell.is_current_month {
                pal.text_dim
            } else if cell.is_holiday || cell.lunar_label.starts_with("1/") {
                pal.overdue
            } else if cell.is_lunar_special {
                pal.urgent
            } else {
                pal.text_muted
            };
            let lunar_weight = if cell.is_lunar_special && cell.is_current_month {
                FW_SEMIBOLD
            } else {
                FW_REGULAR
            };
            push_text(
                text_cmds,
                &cell.lunar_label,
                cx,
                lunar_y,
                cw_cell,
                lunar_h,
                8.2 * s,
                lunar_weight,
                lunar_col,
                pal.text_shadow,
                ALIGN_CENTER,
                ALIGN_CENTER,
                false,
                None,
            );
        } else {
            let num_box_h = (day_sz_logical + 3.0) * s;
            push_text(
                text_cmds,
                &cell.day_num.to_string(),
                cx,
                cy + 3.0 * s,
                cw_cell,
                num_box_h,
                num_size,
                num_weight,
                num_col,
                pal.text_shadow,
                ALIGN_CENTER,
                ALIGN_NEAR,
                false,
                None,
            );
        }

        if let Some(st) = cell.status {
            let bar_col = tag_color(pal, st);
            let bar_w = if cell.report_count > 1 { 12.0 * s } else { 15.0 * s };
            let bar_h = 3.0 * s;
            let bar_bottom_pad = if show_lunar && rows >= 6 { 1.8 * s } else { 2.4 * s };
            let bar_x = if cell.report_count > 1 {
                cx + (cw_cell - bar_w - 10.0 * s) * 0.5
            } else {
                cx + (cw_cell - bar_w) * 0.5
            };
            let bar_y = cy + ch_cell - bar_h - bar_bottom_pad;
            fill_round_rect(g, bar_x, bar_y, bar_w, bar_h, 1.5 * s, bar_col);
            if cell.report_count > 1 {
                push_text(
                    text_cmds,
                    &cell.report_count.to_string(),
                    bar_x + bar_w + 2.0 * s,
                    bar_y - 3.8 * s,
                    14.0 * s,
                    10.5 * s,
                    8.6 * s,
                    FW_BOLD,
                    pal.text_primary,
                    pal.text_shadow,
                    ALIGN_NEAR,
                    ALIGN_CENTER,
                    false,
                    None,
                );
            }
        }

        let (rem_active, rem_total) = count_reminders_on_date(input.reminders, &cell.date_iso);
        if rem_total > 0 {
            let dot_d = 4.6 * s;
            let dot_x = cx + cw_cell - dot_d - 2.6 * s;
            let dot_y = cy + 2.6 * s;
            let dot_col = if input.config.theme == "light" {
                if rem_active > 0 {
                    argb(255, 109, 40, 217)
                } else {
                    argb(145, 124, 58, 237)
                }
            } else if rem_active > 0 {
                argb(255, 167, 139, 250)
            } else {
                argb(120, 167, 139, 250)
            };
            if rem_active > 0 {
                fill_round_rect(g, dot_x, dot_y, dot_d, dot_d, dot_d * 0.5, dot_col);
            } else {
                stroke_round_rect(g, dot_x, dot_y, dot_d, dot_d, dot_d * 0.5, dot_col, 1.0);
            }
        }

        hits.push(HitRegion {
            x: cx,
            y: cy,
            w: cw_cell,
            h: ch_cell,
            action: act,
        });
    }

    // 4. Expanded 2-line Vietnamese lunar summary footer (updates whenever user selects a day)
    if show_lunar {
        let info_y = cur_y + card_h + lunar_gap;
        let info_opt = crate::lunar::lunar_footer_info(input.selected_date_iso);
        let (box_bg, box_bdr, accent_col) = match &info_opt {
            Some(inf) if inf.is_holiday => {
                let bg = if input.config.theme == "light" {
                    argb(40, 220, 38, 38)
                } else {
                    argb(48, 239, 68, 68)
                };
                (bg, (pal.overdue & 0x00FF_FFFF) | 0x8000_0000, pal.overdue)
            }
            Some(inf) if inf.is_special => {
                let bg = if input.config.theme == "light" {
                    argb(38, 217, 119, 6)
                } else {
                    argb(42, 245, 158, 11)
                };
                (bg, (pal.urgent & 0x00FF_FFFF) | 0x7A00_0000, pal.urgent)
            }
            _ => (pal.card_fill, pal.border_subtle, pal.accent),
        };
        fill_round_rect(g, pad_x, info_y, inner_w, lunar_box_h, 8.5 * s, box_bg);
        stroke_round_rect(g, pad_x, info_y, inner_w, lunar_box_h, 8.5 * s, box_bdr, 1.0);
        // Subtle left accent stripe
        fill_round_rect(g, pad_x + 5.5 * s, info_y + 7.5 * s, 2.8 * s, lunar_box_h - 15.0 * s, 1.4 * s, accent_col);

        if let Some(inf) = info_opt {
            let tx = pad_x + 13.0 * s;
            let tw = inner_w - 21.0 * s;
            push_text(
                text_cmds,
                &inf.line1,
                tx,
                info_y + 4.5 * s,
                tw,
                16.0 * s,
                10.8 * s,
                FW_BOLD,
                pal.text_primary,
                pal.text_shadow,
                ALIGN_NEAR,
                ALIGN_CENTER,
                false,
                None,
            );
            let line2_col = if inf.is_holiday {
                pal.overdue
            } else if inf.is_special {
                pal.urgent
            } else {
                pal.text_muted
            };
            let right_w = 88.0 * s;
            push_text(
                text_cmds,
                &inf.line2,
                tx,
                info_y + 20.5 * s,
                (tw - right_w - 4.0 * s).max(80.0 * s),
                14.5 * s,
                9.8 * s,
                if inf.is_holiday || inf.is_special { FW_SEMIBOLD } else { FW_REGULAR },
                line2_col,
                pal.text_shadow,
                ALIGN_NEAR,
                ALIGN_CENTER,
                false,
                None,
            );
            push_text(
                text_cmds,
                &inf.right_meta,
                tx + tw - right_w,
                info_y + 20.5 * s,
                right_w,
                14.5 * s,
                9.2 * s,
                FW_REGULAR,
                pal.text_muted,
                pal.text_shadow,
                ALIGN_FAR,
                ALIGN_CENTER,
                false,
                None,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn render_bottom_list(
    g: *mut GpGraphics,
    pal: &Palette,
    input: &RenderInput,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitRegion>,
    text_env: &mut TextEnv,
    text_cmds: &mut Vec<TextCmd>,
) -> f32 {
    let s = input.scale;
    fill_round_rect(g, x, y, w, h, 9.0 * s, pal.panel_fill);
    stroke_round_rect(g, x, y, w, h, 9.0 * s, pal.border_subtle, 1.0);

    let pad = 8.0 * s;
    let hdr_h = 24.0 * s;

    let is_light = input.config.theme == "light";
    let violet = if is_light {
        argb(255, 109, 40, 217)
    } else {
        argb(255, 167, 139, 250)
    };
    let violet_soft = if is_light {
        argb(26, 109, 40, 217)
    } else {
        argb(42, 139, 92, 246)
    };
    let violet_border = if is_light {
        argb(90, 109, 40, 217)
    } else {
        argb(105, 167, 139, 250)
    };

    let day_rem_idxs = if input.list_mode == ListMode::Day {
        reminders_for_iso(input.reminders, input.selected_date_iso)
    } else {
        Vec::new()
    };

    let close_sz = 19.0 * s;
    let close_x = x + w - pad - close_sz;
    let close_y = y + 5.5 * s;

    let add_btn_w = if input.list_mode == ListMode::Day {
        48.0 * s
    } else {
        0.0
    };
    let hdr_right_reserve = if input.list_mode == ListMode::Day {
        close_sz + add_btn_w + 18.0 * s
    } else {
        close_sz + 14.0 * s
    };

    let title = match input.list_mode {
        ListMode::Overdue => "Báo cáo quá hạn".to_string(),
        ListMode::Urgent => "Sắp đến hạn (≤ 7 ngày)".to_string(),
        ListMode::Month => format!("Chờ nộp Tháng {:02}/{}", input.current_month, input.current_year),
        ListMode::Day => format!("Ngày {}", display_date(input.selected_date_iso)),
    };

    let avail_hdr_w = (w - pad * 2.0 - hdr_right_reserve).max(80.0 * s);
    let tw = (text_env.measure_width(&title, 11.4 * s, true) + 6.0 * s).min(avail_hdr_w * 0.62);
    push_text(
        text_cmds,
        &title,
        x + pad,
        y + 3.0 * s,
        tw,
        hdr_h,
        11.4 * s,
        FW_BOLD,
        pal.text_primary,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
        None,
    );

    let count_str = if input.list_mode == ListMode::Day && !day_rem_idxs.is_empty() {
        if input.list_indices.is_empty() {
            format!("{} nhắc việc", day_rem_idxs.len())
        } else {
            format!("{} BC · {} nhắc", input.list_indices.len(), day_rem_idxs.len())
        }
    } else {
        format!("{} báo cáo", input.list_indices.len())
    };
    push_text(
        text_cmds,
        &count_str,
        x + pad + tw,
        y + 3.0 * s,
        (avail_hdr_w - tw).max(20.0 * s),
        hdr_h,
        9.8 * s,
        FW_REGULAR,
        pal.text_muted,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
        None,
    );

    // `+ Nhắc` quick-add button in Day mode
    if input.list_mode == ListMode::Day {
        let add_h = 18.0 * s;
        let add_x = close_x - add_btn_w - 5.0 * s;
        let add_y = y + 6.0 * s;
        let add_act = HitAction::AddReminderForDay(input.selected_date_iso.to_string());
        let hov_add = input.hover_action == Some(&add_act);
        fill_round_rect(
            g,
            add_x,
            add_y,
            add_btn_w,
            add_h,
            5.0 * s,
            if hov_add { violet } else { violet_soft },
        );
        stroke_round_rect(g, add_x, add_y, add_btn_w, add_h, 5.0 * s, violet_border, 1.0);
        push_text(
            text_cmds,
            "+ Nhắc",
            add_x,
            add_y - 0.5 * s,
            add_btn_w,
            add_h,
            9.2 * s,
            FW_BOLD,
            if hov_add { argb(255, 255, 255, 255) } else { violet },
            None,
            ALIGN_CENTER,
            ALIGN_CENTER,
            false,
            None,
        );
        hits.push(HitRegion {
            x: add_x,
            y: add_y,
            w: add_btn_w,
            h: add_h,
            action: add_act,
        });
    }

    // Close button `×`
    let close_act = HitAction::ClosePanel;
    let hov_close = input.hover_action == Some(&close_act);
    if hov_close {
        fill_round_rect(g, close_x, close_y, close_sz, close_sz, 5.0 * s, pal.card_hover);
    }
    push_text(
        text_cmds,
        "×",
        close_x,
        close_y - 1.0 * s,
        close_sz,
        close_sz,
        14.0 * s,
        FW_BOLD,
        if hov_close { pal.text_primary } else { pal.text_muted },
        None,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
        None,
    );
    hits.push(HitRegion {
        x: close_x,
        y: close_y,
        w: close_sz,
        h: close_sz,
        action: close_act,
    });

    let body_y = y + hdr_h + 5.0 * s;
    let body_h = (y + h - body_y - 8.0 * s).max(40.0 * s);
    let card_w = w - pad * 2.0;

    if input.list_indices.is_empty() && day_rem_idxs.is_empty() {
        stroke_round_rect_dashed(g, x + pad, body_y, card_w, body_h, 8.0 * s, pal.empty_border, 1.0);
        let msg = if input.config.web_app_url.is_empty() && input.reports.is_empty() {
            "Chưa kết nối dữ liệu QLVB PRO"
        } else {
            "Không có lịch báo cáo"
        };
        let sub = if input.config.web_app_url.is_empty() && input.reports.is_empty() {
            "Bấm biểu tượng cài đặt để dán mã QLVB_SYNC_V1:..."
        } else if input.list_mode == ListMode::Day {
            "Chọn ngày có vạch màu hoặc bấm + Nhắc để thêm nhắc việc cá nhân."
        } else {
            "Chọn các ngày có vạch màu trên lịch để xem danh sách báo cáo."
        };
        let mid_y = body_y + (body_h - 52.0 * s) * 0.5;
        push_text(
            text_cmds,
            msg,
            x + pad + 10.0 * s,
            mid_y,
            card_w - 20.0 * s,
            18.0 * s,
            11.4 * s,
            FW_BOLD,
            pal.text_primary,
            None,
            ALIGN_CENTER,
            ALIGN_CENTER,
            false,
            None,
        );
        push_text(
            text_cmds,
            sub,
            x + pad + 16.0 * s,
            mid_y + 20.0 * s,
            card_w - 32.0 * s,
            34.0 * s,
            10.0 * s,
            FW_REGULAR,
            pal.text_muted,
            None,
            ALIGN_CENTER,
            ALIGN_NEAR,
            true,
            None,
        );
        return 0.0;
    }

    let body_clip = Some((x, body_y, w, body_h));
    let rem_card_h = 38.0 * s;
    let rep_card_h = 52.0 * s;
    let sec_lbl_h = 13.5 * s;
    let gap = 5.0 * s;

    let mut total_content_h = 0.0f32;
    let has_rem = !day_rem_idxs.is_empty();
    let has_rep = !input.list_indices.is_empty();
    if has_rem {
        total_content_h += sec_lbl_h + 2.0 * s;
        total_content_h += day_rem_idxs.len() as f32 * (rem_card_h + gap) - gap;
    }
    if has_rem && has_rep {
        total_content_h += gap + sec_lbl_h + 2.0 * s;
    }
    if has_rep {
        total_content_h += input.list_indices.len() as f32 * (rep_card_h + gap) - gap;
    }

    let max_scroll = (total_content_h - body_h).max(0.0);
    let scroll = input.scroll_y.clamp(0.0, max_scroll);
    let mut cur_y = body_y - scroll;

    // 1) Personal Reminders section (only in Day mode)
    if has_rem {
        if cur_y + sec_lbl_h >= body_y && cur_y <= body_y + body_h {
            push_text(
                text_cmds,
                "NHẮC VIỆC CÁ NHÂN",
                x + pad + 2.0 * s,
                cur_y,
                card_w,
                sec_lbl_h,
                8.8 * s,
                FW_BOLD,
                violet,
                None,
                ALIGN_NEAR,
                ALIGN_CENTER,
                false,
                body_clip,
            );
        }
        cur_y += sec_lbl_h + 2.0 * s;

        for (rpos, &rem_idx) in day_rem_idxs.iter().enumerate() {
            let Some(item) = input.reminders.get(rem_idx) else {
                continue;
            };
            let cy = cur_y;
            cur_y += rem_card_h + if rpos + 1 < day_rem_idxs.len() { gap } else { 0.0 };
            if cy + rem_card_h < body_y || cy > body_y + body_h {
                continue;
            }
            let done = item.is_done_on(input.selected_date_iso);
            let toggle_act = HitAction::ToggleReminderDone(
                item.id.clone(),
                input.selected_date_iso.to_string(),
            );
            let hov_row = input.hover_action == Some(&toggle_act);

            let vis_top = cy.max(body_y);
            let vis_bot = (cy + rem_card_h).min(body_y + body_h);
            if cy >= body_y && cy + rem_card_h <= body_y + body_h {
                fill_round_rect(
                    g,
                    x + pad,
                    cy,
                    card_w,
                    rem_card_h,
                    6.5 * s,
                    if hov_row { pal.card_hover } else { violet_soft },
                );
                stroke_round_rect(
                    g,
                    x + pad,
                    cy,
                    card_w,
                    rem_card_h,
                    6.5 * s,
                    if done { pal.border_subtle } else { violet_border },
                    1.0,
                );
                // Left violet accent bar
                fill_round_rect(
                    g,
                    x + pad + 2.0 * s,
                    cy + 5.0 * s,
                    2.6 * s,
                    rem_card_h - 10.0 * s,
                    1.3 * s,
                    if done { pal.text_dim } else { violet },
                );
            } else {
                fill_round_rect(
                    g,
                    x + pad,
                    vis_top,
                    card_w,
                    vis_bot - vis_top,
                    4.0 * s,
                    if hov_row { pal.card_hover } else { violet_soft },
                );
            }

            // Checkbox indicator
            let chk_sz = 14.5 * s;
            let chk_x = x + pad + 9.0 * s;
            let chk_y = cy + (rem_card_h - chk_sz) * 0.5;
            if cy >= body_y - 2.0 * s && cy + rem_card_h <= body_y + body_h + 2.0 * s {
                if done {
                    fill_round_rect(g, chk_x, chk_y, chk_sz, chk_sz, 3.8 * s, violet);
                } else {
                    stroke_round_rect(g, chk_x, chk_y, chk_sz, chk_sz, 3.8 * s, violet, 1.2);
                }
            }
            if done {
                push_text(
                    text_cmds,
                    "✓",
                    chk_x,
                    chk_y - 0.8 * s,
                    chk_sz,
                    chk_sz,
                    9.8 * s,
                    FW_BOLD,
                    argb(255, 255, 255, 255),
                    None,
                    ALIGN_CENTER,
                    ALIGN_CENTER,
                    false,
                    body_clip,
                );
            }

            let txt_x = chk_x + chk_sz + 7.0 * s;
            let txt_w = (x + pad + card_w - txt_x - 8.0 * s).max(40.0 * s);
            let title_col = if done { pal.text_muted } else { pal.text_primary };
            push_text(
                text_cmds,
                &item.title,
                txt_x,
                cy + 4.0 * s,
                txt_w,
                15.0 * s,
                10.6 * s,
                if done { FW_REGULAR } else { FW_BOLD },
                title_col,
                None,
                ALIGN_NEAR,
                ALIGN_CENTER,
                false,
                body_clip,
            );

            let mut meta_parts: Vec<String> = Vec::new();
            if let Some(ref t) = item.time_hhmm {
                meta_parts.push(t.clone());
            } else {
                meta_parts.push("Cả ngày".to_string());
            }
            if item.cal_type == ReminderCalType::Lunar {
                meta_parts.push(format!("ÂL {:02}/{:02}", item.day, item.month));
            }
            if item.repeat != crate::reminders::ReminderRepeat::None {
                meta_parts.push(item.repeat_label().to_string());
            }
            if !item.note.trim().is_empty() {
                meta_parts.push(item.note.trim().to_string());
            }
            let meta_line = if done {
                format!("Đã xong · {}", meta_parts.join(" · "))
            } else {
                meta_parts.join(" · ")
            };
            push_text(
                text_cmds,
                &meta_line,
                txt_x,
                cy + 19.5 * s,
                txt_w,
                14.0 * s,
                9.2 * s,
                FW_REGULAR,
                pal.text_muted,
                None,
                ALIGN_NEAR,
                ALIGN_CENTER,
                false,
                body_clip,
            );

            if vis_bot > vis_top {
                hits.push(HitRegion {
                    x: x + pad,
                    y: vis_top,
                    w: card_w,
                    h: vis_bot - vis_top,
                    action: toggle_act,
                });
            }
        }

        if has_rep {
            cur_y += gap;
            if cur_y + sec_lbl_h >= body_y && cur_y <= body_y + body_h {
                push_text(
                    text_cmds,
                    "BÁO CÁO",
                    x + pad + 2.0 * s,
                    cur_y,
                    card_w,
                    sec_lbl_h,
                    8.8 * s,
                    FW_BOLD,
                    pal.accent,
                    None,
                    ALIGN_NEAR,
                    ALIGN_CENTER,
                    false,
                    body_clip,
                );
            }
            cur_y += sec_lbl_h + 2.0 * s;
        }
    }

    // 2) Reports section
    for (pos, &rep_idx) in input.list_indices.iter().enumerate() {
        let Some(rep) = input.reports.get(rep_idx) else {
            continue;
        };
        let cy = cur_y + pos as f32 * (rep_card_h + gap);
        if cy + rep_card_h < body_y || cy > body_y + body_h {
            continue;
        }
        let act = HitAction::SelectReport(rep_idx);
        let is_hov = input.hover_action == Some(&act);
        if cy >= body_y && cy + rep_card_h <= body_y + body_h {
            fill_round_rect(
                g,
                x + pad,
                cy,
                card_w,
                rep_card_h,
                7.0 * s,
                if is_hov { pal.card_hover } else { pal.card_fill },
            );
            stroke_round_rect(
                g,
                x + pad,
                cy,
                card_w,
                rep_card_h,
                7.0 * s,
                if is_hov { pal.border_strong } else { pal.border_subtle },
                1.0,
            );
        } else {
            fill_round_rect(
                g,
                x + pad,
                cy.max(body_y),
                card_w,
                (cy + rep_card_h).min(body_y + body_h) - cy.max(body_y),
                5.0 * s,
                if is_hov { pal.card_hover } else { pal.card_fill },
            );
        }

        let tc = tag_color(pal, rep.tag);
        push_text(text_cmds, &rep.doc_code, x + pad + 7.0 * s, cy + 4.0 * s, card_w * 0.56, 15.0 * s, 11.4 * s, FW_BOLD, pal.text_primary, None, ALIGN_NEAR, ALIGN_CENTER, false, body_clip);
        push_text(text_cmds, &rep.count_label, x + pad + card_w * 0.52, cy + 4.0 * s, card_w * 0.48 - 7.0 * s, 15.0 * s, 10.0 * s, FW_BOLD, tc, None, ALIGN_FAR, ALIGN_CENTER, false, body_clip);

        let summary = if rep.doc.summary.is_empty() {
            "(Không có trích yếu)"
        } else {
            &rep.doc.summary
        };
        push_text(text_cmds, summary, x + pad + 7.0 * s, cy + 19.5 * s, card_w - 14.0 * s, 15.0 * s, 10.2 * s, FW_REGULAR, pal.text_secondary, None, ALIGN_NEAR, ALIGN_CENTER, false, body_clip);

        let agency = if rep.doc.agency.is_empty() { "Chưa rõ cơ quan" } else { &rep.doc.agency };
        let rest_tag = if rep.completed_date.is_none() {
            crate::lunar::rest_day_short_tag(&rep.due_date)
        } else {
            None
        };
        let mut right_meta = if input.list_mode == ListMode::Day {
            rep.kind.clone()
        } else {
            format!("{} · {}", display_date(&rep.due_date), rep.kind)
        };
        if let Some(tag) = rest_tag {
            right_meta.push_str(&format!(" · {}", tag));
        }
        let meta_col = if rest_tag.is_some() { pal.urgent } else { pal.text_muted };
        push_text(text_cmds, agency, x + pad + 7.0 * s, cy + 35.0 * s, card_w * 0.48, 13.0 * s, 9.4 * s, FW_REGULAR, pal.text_muted, None, ALIGN_NEAR, ALIGN_CENTER, false, body_clip);
        push_text(text_cmds, &right_meta, x + pad + card_w * 0.44, cy + 35.0 * s, card_w * 0.56 - 7.0 * s, 13.0 * s, 9.4 * s, if rest_tag.is_some() { FW_SEMIBOLD } else { FW_REGULAR }, meta_col, None, ALIGN_FAR, ALIGN_CENTER, false, body_clip);

        let hit_top = cy.max(body_y);
        let hit_bot = (cy + rep_card_h).min(body_y + body_h);
        if hit_bot > hit_top {
            hits.push(HitRegion {
                x: x + pad,
                y: hit_top,
                w: card_w,
                h: hit_bot - hit_top,
                action: act,
            });
        }
    }

    draw_scrollbar(g, x + w - 4.5 * s, body_y, body_h, scroll, max_scroll, total_content_h, pal, s);
    max_scroll
}

enum DetailRow {
    Pair {
        left_lbl: &'static str,
        left_val: String,
        right_lbl: &'static str,
        right_val: String,
    },
    Single {
        lbl: &'static str,
        val: String,
    },
}

fn non_empty_or_dash(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        "—".to_string()
    } else {
        t.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn render_full_detail_overlay(
    g: *mut GpGraphics,
    pal: &Palette,
    input: &RenderInput,
    fw: f32,
    fh: f32,
    rad: f32,
    hits: &mut Vec<HitRegion>,
    text_env: &mut TextEnv,
    text_cmds: &mut Vec<TextCmd>,
) -> (f32, Option<(f32, f32, f32, f32)>, f32) {
    let s = input.scale;
    let is_light = input.config.theme == "light";
    let overlay_bg = if is_light {
        argb(248, 244, 248, 255)
    } else {
        argb(246, 10, 16, 28)
    };
    let card_bg = if is_light {
        argb(242, 255, 255, 255)
    } else {
        argb(232, 16, 24, 40)
    };
    let card_border = if is_light {
        argb(58, 15, 23, 42)
    } else {
        argb(66, 148, 163, 184)
    };

    // Full-widget dimmed glass overlay
    fill_round_rect(g, 0.5, 0.5, fw - 1.0, fh - 1.0, rad, overlay_bg);
    stroke_round_rect(g, 0.5, 0.5, fw - 1.0, fh - 1.0, rad, pal.border_strong, 1.0);

    let pad = 12.0 * s;
    let hdr_h = 52.0 * s;

    // Close button `×` (returns smoothly to calendar + report list)
    let close_sz = 26.0 * s;
    let close_x = fw - pad - close_sz;
    let close_y = 13.0 * s;
    let back_act = HitAction::BackToList;
    let hov_close = input.hover_action == Some(&back_act);
    fill_round_rect(
        g,
        close_x,
        close_y,
        close_sz,
        close_sz,
        7.0 * s,
        if hov_close { pal.card_hover } else { card_bg },
    );
    stroke_round_rect(
        g,
        close_x,
        close_y,
        close_sz,
        close_sz,
        7.0 * s,
        if hov_close { pal.border_strong } else { card_border },
        1.0,
    );
    push_text(
        text_cmds,
        "×",
        close_x,
        close_y - 1.0 * s,
        close_sz,
        close_sz,
        16.0 * s,
        FW_BOLD,
        if hov_close { pal.text_primary } else { pal.text_secondary },
        None,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
        None,
    );
    hits.push(HitRegion {
        x: close_x,
        y: close_y,
        w: close_sz,
        h: close_sz,
        action: back_act,
    });

    // Quick-launch main QLVB PRO app button next to `×`
    let open_w = 70.0 * s;
    let open_x = close_x - 6.0 * s - open_w;
    let open_y = close_y;
    let open_act = HitAction::OpenMainApp;
    let hov_open = input.hover_action == Some(&open_act);
    fill_round_rect(
        g,
        open_x,
        open_y,
        open_w,
        close_sz,
        7.0 * s,
        if hov_open { pal.card_hover } else { pal.accent_soft },
    );
    stroke_round_rect(
        g,
        open_x,
        open_y,
        open_w,
        close_sz,
        7.0 * s,
        if hov_open { pal.accent } else { pal.accent_border },
        1.0,
    );
    push_text(
        text_cmds,
        "Mở app ↗",
        open_x,
        open_y,
        open_w,
        close_sz,
        10.2 * s,
        FW_BOLD,
        if hov_open { pal.text_primary } else { pal.accent },
        None,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
        None,
    );
    hits.push(HitRegion {
        x: open_x,
        y: open_y,
        w: open_w,
        h: close_sz,
        action: open_act,
    });

    let Some(rep) = input.selected_report_idx.and_then(|i| input.reports.get(i)) else {
        return (0.0, None, 0.0);
    };

    let tc = tag_color(pal, rep.tag);
    let title_w = (open_x - pad - 8.0 * s).max(70.0 * s);
    push_text(
        text_cmds,
        &format!("{} · {}", rep.kind, rep.count_label),
        pad,
        9.0 * s,
        title_w,
        16.0 * s,
        10.5 * s,
        FW_BOLD,
        tc,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
        None,
    );
    push_text(
        text_cmds,
        &rep.doc_code,
        pad,
        24.0 * s,
        title_w,
        22.0 * s,
        15.0 * s,
        FW_BOLD,
        pal.text_primary,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
        None,
    );

    let mut sep_pen: *mut GpPen = null_mut();
    GdipCreatePen1(pal.border_subtle, 1.0, UNIT_PIXEL, &mut sep_pen);
    GdipDrawLine(g, sep_pen, pad, hdr_h, fw - pad, hdr_h);
    GdipDeletePen(sep_pen);

    let mut rows: Vec<DetailRow> = vec![
        DetailRow::Pair {
            left_lbl: "HẠN BÁO CÁO",
            left_val: non_empty_or_dash(&rep.display_due),
            right_lbl: "CHU KỲ LẶP",
            right_val: non_empty_or_dash(&rep.repeat_rule),
        },
    ];
    if rep.completed_date.is_none() {
        if let Some(note) = crate::lunar::rest_day_note(&rep.due_date) {
            rows.push(DetailRow::Single {
                lbl: "LƯU Ý LỊCH NGHỈ",
                val: note,
            });
        }
    }
    rows.extend(vec![
        DetailRow::Pair {
            left_lbl: "NGÀY BAN HÀNH",
            left_val: non_empty_or_dash(&display_date(&rep.doc.issued)),
            right_lbl: "ĐỘ MẬT",
            right_val: non_empty_or_dash(&rep.doc.security_level),
        },
        DetailRow::Single {
            lbl: "CƠ QUAN BAN HÀNH",
            val: non_empty_or_dash(&rep.doc.agency),
        },
        DetailRow::Single {
            lbl: "TRÍCH YẾU NỘI DUNG",
            val: non_empty_or_dash(&rep.doc.summary),
        },
        DetailRow::Pair {
            left_lbl: "LOẠI VĂN BẢN",
            left_val: non_empty_or_dash(&rep.doc.type_name),
            right_lbl: "HIỆU LỰC",
            right_val: non_empty_or_dash(&rep.doc.effect_status),
        },
    ]);
    if !rep.doc.fields.is_empty() {
        rows.push(DetailRow::Single {
            lbl: "LĨNH VỰC CÔNG TÁC",
            val: rep.doc.fields.join(", "),
        });
    }
    if !rep.doc.notes.trim().is_empty() {
        rows.push(DetailRow::Single {
            lbl: "GHI CHÚ VĂN BẢN",
            val: rep.doc.notes.clone(),
        });
    }
    if let Some(ref cd) = rep.completed_date {
        if !rep.result_symbol.trim().is_empty() {
            rows.push(DetailRow::Pair {
                left_lbl: "NGÀY HOÀN THÀNH",
                left_val: display_date(cd),
                right_lbl: "SỐ BÁO CÁO KẾT QUẢ",
                right_val: rep.result_symbol.clone(),
            });
        } else {
            rows.push(DetailRow::Single {
                lbl: "NGÀY HOÀN THÀNH",
                val: display_date(cd),
            });
        }
        if !rep.result_notes.trim().is_empty() {
            rows.push(DetailRow::Single {
                lbl: "GHI CHÚ KẾT QUẢ",
                val: rep.result_notes.clone(),
            });
        }
    } else if !rep.notes.trim().is_empty() {
        rows.push(DetailRow::Single {
            lbl: "GHI CHÚ KỲ BÁO CÁO",
            val: rep.notes.clone(),
        });
    }

    let body_y = hdr_h + 10.0 * s;
    let body_h = (fh - body_y - 10.0 * s).max(40.0 * s);
    let body_clip = Some((0.0, body_y, fw, body_h));
    let content_w = fw - pad * 2.0;
    let col_gap = 8.0 * s;
    let half_w = (content_w - col_gap) * 0.5;
    let row_gap = 8.0 * s;
    let lbl_size = 9.2 * s;
    let val_size = 11.8 * s;
    let inner_pad_x = 10.0 * s;
    let min_box_h = 46.0 * s;

    let mut heights = Vec::with_capacity(rows.len());
    let mut summary_full_h = 0.0f32;
    let mut summary_max_scroll = 0.0f32;
    let mut summary_rect: Option<(f32, f32, f32, f32)> = None;
    let mut total_h = 0.0f32;
    for row in &rows {
        let bh = match row {
            DetailRow::Pair { left_val, right_val, .. } => {
                let (lh, _) = text_env.measure_height_w(left_val, half_w - inner_pad_x * 2.0, val_size, FW_SEMIBOLD);
                let (rh, _) = text_env.measure_height_w(right_val, half_w - inner_pad_x * 2.0, val_size, FW_SEMIBOLD);
                (21.0 * s + lh.max(rh) + 10.0 * s).max(min_box_h)
            }
            DetailRow::Single { lbl, val } => {
                let is_summary = *lbl == "TRÍCH YẾU NỘI DUNG";
                let (vh, step_y) = text_env.measure_height_w(val, content_w - inner_pad_x * 2.0, val_size, FW_SEMIBOLD);
                if is_summary {
                    let max_visible_vh = step_y * 4.0;
                    if vh > max_visible_vh + 1.0 {
                        let (scroll_vh, _) = text_env.measure_height_w(
                            val,
                            content_w - inner_pad_x * 2.0 - 6.0 * s,
                            val_size,
                            FW_SEMIBOLD,
                        );
                        summary_full_h = scroll_vh;
                        summary_max_scroll = (scroll_vh - max_visible_vh).max(0.0);
                        (21.0 * s + max_visible_vh + 11.0 * s).max(min_box_h)
                    } else {
                        summary_full_h = vh;
                        (21.0 * s + vh + 11.0 * s).max(min_box_h)
                    }
                } else {
                    (21.0 * s + vh + 11.0 * s).max(min_box_h)
                }
            }
        };
        heights.push(bh);
        total_h += bh + row_gap;
    }
    total_h = (total_h - row_gap).max(0.0);
    let max_scroll = (total_h - body_h).max(0.0);
    let scroll = input.scroll_y.clamp(0.0, max_scroll);
    let sum_scroll = input.summary_scroll_y.clamp(0.0, summary_max_scroll);

    let mut fy = body_y - scroll;
    for (row, bh) in rows.iter().zip(heights.iter()) {
        if fy + bh >= body_y && fy <= body_y + body_h {
            let mut draw_field_card = |x: f32, y: f32, w: f32, h: f32, lbl: &str, val: &str, is_scrollable_summary: bool| {
                let cy0 = y.max(body_y);
                let cy1 = (y + h).min(body_y + body_h);
                if cy1 <= cy0 {
                    return;
                }
                let active_bdr = if is_scrollable_summary && input.hover_summary {
                    pal.accent_border
                } else {
                    card_border
                };
                if y >= body_y && y + h <= body_y + body_h {
                    fill_round_rect(g, x, y, w, h, 8.5 * s, card_bg);
                    stroke_round_rect(g, x, y, w, h, 8.5 * s, active_bdr, if is_scrollable_summary && input.hover_summary { 1.2 } else { 1.0 });
                } else {
                    fill_round_rect(g, x, cy0, w, cy1 - cy0, 6.0 * s, card_bg);
                }
                push_text(
                    text_cmds,
                    lbl,
                    x + inner_pad_x,
                    y + 6.0 * s,
                    w - inner_pad_x * 2.0 - if is_scrollable_summary { 64.0 * s } else { 0.0 },
                    13.0 * s,
                    lbl_size,
                    FW_BOLD,
                    pal.text_muted,
                    None,
                    ALIGN_NEAR,
                    ALIGN_CENTER,
                    false,
                    body_clip,
                );
                if is_scrollable_summary {
                    summary_rect = Some((x, cy0, w, cy1 - cy0));
                    push_text(
                        text_cmds,
                        "Cuộn xem ↕",
                        x + w - inner_pad_x - 66.0 * s,
                        y + 6.0 * s,
                        66.0 * s,
                        13.0 * s,
                        8.8 * s,
                        FW_SEMIBOLD,
                        if input.hover_summary { pal.accent } else { pal.text_muted },
                        None,
                        ALIGN_FAR,
                        ALIGN_CENTER,
                        false,
                        body_clip,
                    );
                }
                let text_x = x + inner_pad_x;
                let text_y = y + 20.5 * s;
                let text_w = w - inner_pad_x * 2.0 - if is_scrollable_summary { 6.0 * s } else { 0.0 };
                let text_h = (h - 27.5 * s).max(16.0 * s);
                let text_clip = if is_scrollable_summary {
                    let top = text_y.max(body_y);
                    let bot = (text_y + text_h).min(body_y + body_h);
                    if bot > top {
                        Some((text_x, top, text_w, bot - top))
                    } else {
                        body_clip
                    }
                } else {
                    body_clip
                };
                push_text_scrolled(
                    text_cmds,
                    val,
                    text_x,
                    text_y,
                    text_w,
                    text_h,
                    val_size,
                    FW_SEMIBOLD,
                    pal.text_primary,
                    None,
                    ALIGN_NEAR,
                    ALIGN_NEAR,
                    true,
                    if is_scrollable_summary { sum_scroll.round() as i32 } else { 0 },
                    text_clip,
                );
                if is_scrollable_summary && y >= body_y && y + h <= body_y + body_h {
                    draw_scrollbar(
                        g,
                        x + w - 5.5 * s,
                        text_y,
                        text_h,
                        sum_scroll,
                        summary_max_scroll,
                        summary_full_h,
                        pal,
                        s,
                    );
                }
            };
            match row {
                DetailRow::Pair { left_lbl, left_val, right_lbl, right_val } => {
                    draw_field_card(pad, fy, half_w, *bh, left_lbl, left_val, false);
                    draw_field_card(pad + half_w + col_gap, fy, half_w, *bh, right_lbl, right_val, false);
                }
                DetailRow::Single { lbl, val } => {
                    let is_sc_sum = *lbl == "TRÍCH YẾU NỘI DUNG" && summary_max_scroll > 0.0;
                    draw_field_card(pad, fy, content_w, *bh, lbl, val, is_sc_sum);
                }
            }
        }
        fy += bh + row_gap;
    }

    draw_scrollbar(g, fw - 5.5 * s, body_y, body_h, scroll, max_scroll, total_h, pal, s);
    (max_scroll, summary_rect, summary_max_scroll)
}

unsafe fn draw_scrollbar(
    g: *mut GpGraphics,
    x: f32,
    y: f32,
    track_h: f32,
    scroll: f32,
    max_scroll: f32,
    content_h: f32,
    pal: &Palette,
    s: f32,
) {
    if max_scroll <= 1.0 || content_h <= track_h {
        return;
    }
    let ratio = (track_h / content_h).clamp(0.14, 1.0);
    let thumb_h = (track_h * ratio).max(18.0 * s);
    let frac = (scroll / max_scroll).clamp(0.0, 1.0);
    let ty = y + (track_h - thumb_h) * frac;
    let col = (pal.text_muted & 0x00FF_FFFF) | 0x8000_0000;
    fill_round_rect(g, x, ty, 3.0 * s, thumb_h, 1.5 * s, col);
}
