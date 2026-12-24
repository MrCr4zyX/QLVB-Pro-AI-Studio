use crate::model::{build_month_cells, count_alerts, display_date, EnrichedReport, ReportTag};
use crate::sync::WidgetConfig;
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateFont,
    GdipCreateFontFamilyFromName, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill,
    GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont, GdipDeleteFontFamily,
    GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDeleteStringFormat, GdipDisposeImage,
    GdipDrawArc, GdipDrawEllipse, GdipDrawLine, GdipDrawPath, GdipDrawString,
    GdipFillPath, GdipGetImageGraphicsContext, GdipGraphicsClear, GdipMeasureString,
    GdipResetClip, GdipSetClipRect, GdipSetSmoothingMode, GdipSetStringFormatAlign,
    GdipSetStringFormatFlags, GdipSetStringFormatLineAlign, GdipSetStringFormatTrimming,
    GdipSetTextRenderingHint, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, GpBitmap,
    GpBrush, GpFont, GpFontFamily, GpGraphics, GpImage, GpPath, GpPen, GpSolidFill, GpStringFormat,
    RectF,
};

const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
const UNIT_PIXEL: i32 = 2;
const FONT_STYLE_REGULAR: i32 = 0;
const FONT_STYLE_BOLD: i32 = 1;
const SMOOTHING_ANTI_ALIAS: i32 = 4;
const TEXT_RENDER_ANTI_ALIAS: i32 = 4; // Crisp smooth alpha without ClearType fringes on layered windows
const ALIGN_NEAR: i32 = 0;
const ALIGN_CENTER: i32 = 1;
const ALIGN_FAR: i32 = 2;
const FMT_FLAG_NO_WRAP: i32 = 0x1000;
const TRIMMING_ELLIPSIS_CHAR: i32 = 3;
const COMBINE_MODE_REPLACE: i32 = 0;
const FILL_MODE_ALTERNATE: i32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Calendar,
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
    BackToCalendar,
    BackToList,
    SelectReport(usize),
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
    pub scale: f32,
    pub config: &'a WidgetConfig,
    pub reports: &'a [EnrichedReport],
    pub list_indices: &'a [usize],
    pub selected_report_idx: Option<usize>,
    pub current_year: i32,
    pub current_month: u32,
    pub selected_date_iso: &'a str,
    pub view_mode: ViewMode,
    pub list_mode: ListMode,
    pub scroll_y: f32,
    pub syncing: bool,
    pub status_banner: &'a str,
    pub status_is_error: bool,
    pub hover_action: Option<&'a HitAction>,
}

pub struct RenderResult {
    pub hits: Vec<HitRegion>,
    pub max_scroll: f32,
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
    text_shadow: u32,
    accent: u32,
    accent_soft: u32,
    accent_border: u32,
    overdue: u32,
    overdue_bg: u32,
    urgent: u32,
    urgent_bg: u32,
    pending: u32,
    done: u32,
    drawer_fill: u32,
}

const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

fn build_palette(theme: &str, tint_pct: u8, is_wallpaper_mode: bool) -> Palette {
    let t = (tint_pct.min(85) as f32) / 85.0;
    let lerp = |lo: f32, hi: f32| -> u8 { (lo + t * (hi - lo)).round().clamp(0.0, 255.0) as u8 };

    match theme {
        "light" => Palette {
            shell_fill: argb(
                if is_wallpaper_mode { lerp(48.0, 178.0) } else { lerp(36.0, 130.0) },
                244,
                248,
                255,
            ),
            card_fill: argb(lerp(95.0, 175.0), 255, 255, 255),
            card_hover: argb(218, 255, 255, 255),
            border_subtle: argb(52, 15, 23, 42),
            border_strong: argb(82, 15, 23, 42),
            top_highlight: argb(190, 255, 255, 255),
            text_primary: argb(255, 15, 23, 42),
            text_secondary: argb(242, 30, 41, 59),
            text_muted: argb(215, 71, 85, 105),
            text_shadow: argb(115, 255, 255, 255),
            accent: argb(255, 29, 78, 216),
            accent_soft: argb(42, 37, 99, 235),
            accent_border: argb(165, 37, 99, 235),
            overdue: argb(255, 220, 38, 38),
            overdue_bg: argb(42, 220, 38, 38),
            urgent: argb(255, 217, 119, 6),
            urgent_bg: argb(44, 217, 119, 6),
            pending: argb(255, 202, 138, 4),
            done: argb(255, 5, 150, 105),
            drawer_fill: argb(218, 244, 248, 255),
        },
        "clear" => Palette {
            shell_fill: argb(lerp(18.0, 96.0), 10, 16, 30),
            card_fill: argb(lerp(34.0, 88.0), 12, 20, 38),
            card_hover: argb(115, 15, 23, 42),
            border_subtle: argb(68, 255, 255, 255),
            border_strong: argb(105, 255, 255, 255),
            top_highlight: argb(95, 255, 255, 255),
            text_primary: argb(255, 255, 255, 255),
            text_secondary: argb(242, 241, 245, 249),
            text_muted: argb(225, 203, 213, 225),
            text_shadow: argb(175, 0, 0, 0),
            accent: argb(255, 56, 189, 248),
            accent_soft: argb(60, 56, 189, 248),
            accent_border: argb(175, 56, 189, 248),
            overdue: argb(255, 248, 113, 113),
            overdue_bg: argb(72, 239, 68, 68),
            urgent: argb(255, 251, 191, 36),
            urgent_bg: argb(68, 245, 158, 11),
            pending: argb(255, 253, 224, 71),
            done: argb(255, 52, 211, 153),
            drawer_fill: argb(198, 10, 16, 30),
        },
        _ => Palette {
            shell_fill: argb(
                if is_wallpaper_mode { lerp(46.0, 168.0) } else { lerp(32.0, 128.0) },
                10,
                16,
                30,
            ),
            card_fill: argb(lerp(36.0, 82.0), 255, 255, 255),
            card_hover: argb(66, 255, 255, 255),
            border_subtle: argb(46, 255, 255, 255),
            border_strong: argb(80, 255, 255, 255),
            top_highlight: argb(82, 255, 255, 255),
            text_primary: argb(255, 248, 250, 252),
            text_secondary: argb(242, 226, 232, 240),
            text_muted: argb(215, 176, 190, 208),
            text_shadow: argb(155, 0, 0, 0),
            accent: argb(255, 56, 189, 248),
            accent_soft: argb(56, 56, 189, 248),
            accent_border: argb(165, 56, 189, 248),
            overdue: argb(255, 248, 113, 113),
            overdue_bg: argb(66, 239, 68, 68),
            urgent: argb(255, 251, 191, 36),
            urgent_bg: argb(64, 245, 158, 11),
            pending: argb(255, 253, 224, 71),
            done: argb(255, 52, 211, 153),
            drawer_fill: argb(218, 10, 16, 30),
        },
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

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

unsafe fn draw_text(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size_px: f32,
    bold: bool,
    color: u32,
    shadow_color: Option<u32>,
    h_align: i32,
    v_align: i32,
    wrap: bool,
) {
    if text.is_empty() || w <= 1.0 || h <= 1.0 {
        return;
    }
    let wide = to_wide(text);
    let mut font: *mut GpFont = null_mut();
    GdipCreateFont(
        family,
        size_px,
        if bold { FONT_STYLE_BOLD } else { FONT_STYLE_REGULAR },
        UNIT_PIXEL,
        &mut font,
    );
    let mut fmt: *mut GpStringFormat = null_mut();
    GdipCreateStringFormat(0, 0, &mut fmt);
    GdipSetStringFormatAlign(fmt, h_align);
    GdipSetStringFormatLineAlign(fmt, v_align);
    if !wrap {
        GdipSetStringFormatFlags(fmt, FMT_FLAG_NO_WRAP);
    }
    GdipSetStringFormatTrimming(fmt, TRIMMING_ELLIPSIS_CHAR);

    if let Some(sc) = shadow_color {
        let mut sbrush: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(sc, &mut sbrush);
        let srect = RectF {
            X: x,
            Y: y + 1.0,
            Width: w,
            Height: h,
        };
        GdipDrawString(
            g,
            wide.as_ptr(),
            wide.len() as i32,
            font,
            &srect,
            fmt,
            sbrush as *const GpBrush,
        );
        GdipDeleteBrush(sbrush as *mut GpBrush);
    }

    let mut brush: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(color, &mut brush);
    let rect = RectF {
        X: x,
        Y: y,
        Width: w,
        Height: h,
    };
    GdipDrawString(
        g,
        wide.as_ptr(),
        wide.len() as i32,
        font,
        &rect,
        fmt,
        brush as *const GpBrush,
    );

    GdipDeleteBrush(brush as *mut GpBrush);
    GdipDeleteStringFormat(fmt);
    GdipDeleteFont(font);
}

unsafe fn measure_text_height(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    text: &str,
    max_w: f32,
    size_px: f32,
    bold: bool,
) -> f32 {
    if text.is_empty() {
        return size_px * 1.3;
    }
    let wide = to_wide(text);
    let mut font: *mut GpFont = null_mut();
    GdipCreateFont(
        family,
        size_px,
        if bold { FONT_STYLE_BOLD } else { FONT_STYLE_REGULAR },
        UNIT_PIXEL,
        &mut font,
    );
    let mut fmt: *mut GpStringFormat = null_mut();
    GdipCreateStringFormat(0, 0, &mut fmt);
    let layout = RectF {
        X: 0.0,
        Y: 0.0,
        Width: max_w.max(10.0),
        Height: 2000.0,
    };
    let mut bounds = RectF {
        X: 0.0,
        Y: 0.0,
        Width: 0.0,
        Height: 0.0,
    };
    GdipMeasureString(
        g,
        wide.as_ptr(),
        wide.len() as i32,
        font,
        &layout,
        fmt,
        &mut bounds,
        null_mut(),
        null_mut(),
    );
    GdipDeleteStringFormat(fmt);
    GdipDeleteFont(font);
    bounds.Height.max(size_px * 1.25)
}

unsafe fn draw_icon_calendar(g: *mut GpGraphics, x: f32, y: f32, s: f32, color: u32) {
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(color, (1.4 * s / 13.0).max(1.0), UNIT_PIXEL, &mut pen);
    stroke_round_rect(g, x + s * 0.14, y + s * 0.24, s * 0.72, s * 0.62, s * 0.14, color, (1.4 * s / 13.0).max(1.0));
    GdipDrawLine(g, pen, x + s * 0.16, y + s * 0.44, x + s * 0.84, y + s * 0.44);
    GdipDrawLine(g, pen, x + s * 0.34, y + s * 0.13, x + s * 0.34, y + s * 0.30);
    GdipDrawLine(g, pen, x + s * 0.66, y + s * 0.13, x + s * 0.66, y + s * 0.30);
    GdipDeletePen(pen);
}

unsafe fn draw_icon_sync(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32, spinning: bool) {
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(color, (r * 0.28).max(1.2), UNIT_PIXEL, &mut pen);
    let offset = if spinning { 45.0 } else { 0.0 };
    GdipDrawArc(g, pen, cx - r, cy - r, r * 2.0, r * 2.0, -50.0 + offset, 125.0);
    GdipDrawArc(g, pen, cx - r, cy - r, r * 2.0, r * 2.0, 130.0 + offset, 125.0);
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
            return RenderResult { hits, max_scroll };
        }

        let mut g: *mut GpGraphics = null_mut();
        if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) != 0 || g.is_null() {
            GdipDisposeImage(bmp as *mut GpImage);
            return RenderResult { hits, max_scroll };
        }

        GdipSetSmoothingMode(g, SMOOTHING_ANTI_ALIAS);
        GdipSetTextRenderingHint(g, TEXT_RENDER_ANTI_ALIAS);

        // In DWM modes, start with fully transparent canvas so DWM Blur/Acrylic shows through.
        if !is_wp {
            GdipGraphicsClear(g, 0);
        }

        let fw = w as f32;
        let fh = h as f32;
        let rad = 12.0 * s;

        // Translucent glass shell tint + crisp subtle border + top specular highlight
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

        // Font family: Segoe UI (guaranteed crisp Vietnamese Unicode on Windows 10/11)
        let fam_name = to_wide_z("Segoe UI");
        let mut family: *mut GpFontFamily = null_mut();
        if GdipCreateFontFamilyFromName(fam_name.as_ptr(), null_mut(), &mut family) != 0 {
            let fallback = to_wide_z("Arial");
            GdipCreateFontFamilyFromName(fallback.as_ptr(), null_mut(), &mut family);
        }

        match input.view_mode {
            ViewMode::Calendar => {
                render_calendar_view(g, family, &pal, input, &mut hits);
            }
            ViewMode::List => {
                max_scroll = render_list_view(g, family, &pal, input, &mut hits);
            }
            ViewMode::Detail => {
                max_scroll = render_detail_view(g, family, &pal, input, &mut hits);
            }
        }

        if !family.is_null() {
            GdipDeleteFontFamily(family);
        }
        GdipDeleteGraphics(g);
        GdipDisposeImage(bmp as *mut GpImage);
    }

    RenderResult { hits, max_scroll }
}

unsafe fn render_calendar_view(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    pal: &Palette,
    input: &RenderInput,
    hits: &mut Vec<HitRegion>,
) {
    let s = input.scale;
    let pad_x = 8.0 * s;
    let pad_y = 7.0 * s;
    let fw = input.width as f32;
    let fh = input.height as f32;
    let inner_w = fw - pad_x * 2.0;
    let hover = input.hover_action;

    // 1. Header bar (24px)
    let hdr_h = 24.0 * s;
    let btn_sz = 22.0 * s;
    let gap = 3.0 * s;
    let btns_total = btn_sz * 3.0 + gap * 2.0;
    let drag_w = (inner_w - btns_total - 6.0 * s).max(40.0);

    let mark_sz = 21.0 * s;
    fill_round_rect(g, pad_x, pad_y + 1.5 * s, mark_sz, mark_sz, 6.0 * s, pal.accent_soft);
    stroke_round_rect(g, pad_x, pad_y + 1.5 * s, mark_sz, mark_sz, 6.0 * s, pal.accent_border, 1.0);
    draw_icon_calendar(g, pad_x + 4.0 * s, pad_y + 5.5 * s, 13.0 * s, pal.accent);

    draw_text(
        g,
        family,
        "QLVB LỊCH",
        pad_x + mark_sz + 5.0 * s,
        pad_y,
        62.0 * s,
        hdr_h,
        10.5 * s,
        true,
        pal.text_primary,
        Some(pal.text_shadow),
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    let sub = format_sync_subtitle(input.config, input.syncing);
    draw_text(
        g,
        family,
        &sub,
        pad_x + mark_sz + 62.0 * s,
        pad_y,
        (drag_w - mark_sz - 62.0 * s).max(10.0),
        hdr_h,
        9.2 * s,
        false,
        pal.text_muted,
        Some(pal.text_shadow),
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    hits.push(HitRegion {
        x: pad_x,
        y: pad_y,
        w: drag_w,
        h: hdr_h,
        action: HitAction::DragHeader,
    });

    // Header icon buttons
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

    // 2. Compact alert strip (22px)
    let mut cur_y = pad_y + hdr_h + 4.0 * s;
    let strip_h = 22.0 * s;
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
        let bg = if is_hov {
            pal.card_hover
        } else if highlight {
            tint_bg
        } else {
            pal.card_fill
        };
        let bdr = if highlight {
            (val_color & 0x00FF_FFFF) | 0x6E00_0000
        } else {
            pal.border_subtle
        };
        fill_round_rect(g, mx, cur_y, m_w, strip_h, 6.0 * s, bg);
        stroke_round_rect(g, mx, cur_y, m_w, strip_h, 6.0 * s, bdr, 1.0);
        draw_text(
            g,
            family,
            lbl,
            mx + 6.0 * s,
            cur_y,
            m_w * 0.68,
            strip_h,
            9.3 * s,
            true,
            pal.text_secondary,
            Some(pal.text_shadow),
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
        );
        draw_text(
            g,
            family,
            &cnt.to_string(),
            mx + 4.0 * s,
            cur_y,
            m_w - 10.0 * s,
            strip_h,
            11.0 * s,
            true,
            val_color,
            Some(pal.text_shadow),
            ALIGN_FAR,
            ALIGN_CENTER,
            false,
        );
        hits.push(HitRegion {
            x: mx,
            y: cur_y,
            w: m_w,
            h: strip_h,
            action: act,
        });
    }
    cur_y += strip_h + 4.0 * s;

    // Optional slim status banner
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
        draw_text(
            g,
            family,
            input.status_banner,
            pad_x + 6.0 * s,
            cur_y,
            inner_w - 12.0 * s,
            bh,
            9.2 * s,
            false,
            pal.text_primary,
            Some(pal.text_shadow),
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
        );
        cur_y += bh + 3.0 * s;
    }

    // 3. Calendar card container
    let card_h = (fh - cur_y - pad_y).max(120.0 * s);
    fill_round_rect(g, pad_x, cur_y, inner_w, card_h, 9.0 * s, pal.card_fill);
    stroke_round_rect(g, pad_x, cur_y, inner_w, card_h, 9.0 * s, pal.border_subtle, 1.0);

    let cp_x = pad_x + 6.0 * s;
    let cp_y = cur_y + 5.0 * s;
    let cw = inner_w - 12.0 * s;

    // Month nav row (22px)
    let nav_h = 22.0 * s;
    let nbtn = 22.0 * s;
    let hov_prev = hover == Some(&HitAction::PrevMonth);
    if hov_prev {
        fill_round_rect(g, cp_x, cp_y, nbtn, nav_h, 5.0 * s, pal.card_hover);
    }
    draw_text(
        g,
        family,
        "‹",
        cp_x,
        cp_y - 1.5 * s,
        nbtn,
        nav_h,
        15.0 * s,
        true,
        if hov_prev { pal.text_primary } else { pal.text_secondary },
        Some(pal.text_shadow),
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
    );
    hits.push(HitRegion {
        x: cp_x,
        y: cp_y,
        w: nbtn,
        h: nav_h,
        action: HitAction::PrevMonth,
    });

    let month_title = format!("THÁNG {:02}/{}", input.current_month, input.current_year);
    draw_text(
        g,
        family,
        &month_title,
        cp_x + nbtn,
        cp_y,
        (cw - nbtn * 2.0 - 28.0 * s).max(40.0),
        nav_h,
        11.5 * s,
        true,
        pal.text_primary,
        Some(pal.text_shadow),
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
    );

    let next_x = cp_x + cw - nbtn;
    let hov_next = hover == Some(&HitAction::NextMonth);
    if hov_next {
        fill_round_rect(g, next_x, cp_y, nbtn, nav_h, 5.0 * s, pal.card_hover);
    }
    draw_text(
        g,
        family,
        "›",
        next_x,
        cp_y - 1.5 * s,
        nbtn,
        nav_h,
        15.0 * s,
        true,
        if hov_next { pal.text_primary } else { pal.text_secondary },
        Some(pal.text_shadow),
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
    );
    hits.push(HitRegion {
        x: next_x,
        y: cp_y,
        w: nbtn,
        h: nav_h,
        action: HitAction::NextMonth,
    });

    let hn_w = 24.0 * s;
    let hn_x = next_x - hn_w - 3.0 * s;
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
    draw_text(
        g,
        family,
        "HN",
        hn_x,
        cp_y + 1.0 * s,
        hn_w,
        nav_h - 2.0 * s,
        9.0 * s,
        true,
        if hov_hn { pal.accent } else { pal.text_primary },
        Some(pal.text_shadow),
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
    );
    hits.push(HitRegion {
        x: hn_x,
        y: cp_y,
        w: hn_w,
        h: nav_h,
        action: HitAction::Today,
    });

    // Weekday row (15px)
    let wd_y = cp_y + nav_h + 2.0 * s;
    let wd_h = 14.0 * s;
    let col_w = cw / 7.0;
    let weekdays = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];
    for (i, label) in weekdays.iter().enumerate() {
        let col = match i {
            5 => pal.accent,
            6 => pal.overdue,
            _ => pal.text_muted,
        };
        draw_text(
            g,
            family,
            label,
            cp_x + i as f32 * col_w,
            wd_y,
            col_w,
            wd_h,
            9.2 * s,
            true,
            col,
            Some(pal.text_shadow),
            ALIGN_CENTER,
            ALIGN_CENTER,
            false,
        );
    }

    let mut sep_pen: *mut GpPen = null_mut();
    GdipCreatePen1(pal.border_subtle, 1.0, UNIT_PIXEL, &mut sep_pen);
    GdipDrawLine(g, sep_pen, cp_x, wd_y + wd_h + 1.5 * s, cp_x + cw, wd_y + wd_h + 1.5 * s);

    // Legend row at bottom of card (15px)
    let leg_h = 15.0 * s;
    let leg_y = cur_y + card_h - leg_h - 3.5 * s;
    GdipDrawLine(g, sep_pen, cp_x, leg_y - 2.0 * s, cp_x + cw, leg_y - 2.0 * s);
    GdipDeletePen(sep_pen);

    let leg_items = [
        ("Quá hạn", pal.overdue),
        ("≤ 7n", pal.urgent),
        ("Chờ", pal.pending),
        ("Xong", pal.done),
    ];
    let item_w = cw / 4.0;
    for (i, (label, dot_col)) in leg_items.iter().enumerate() {
        let lx = cp_x + i as f32 * item_w + 4.0 * s;
        fill_round_rect(g, lx, leg_y + 4.5 * s, 6.0 * s, 6.0 * s, 2.0 * s, *dot_col);
        draw_text(
            g,
            family,
            label,
            lx + 9.0 * s,
            leg_y,
            item_w - 9.0 * s,
            leg_h,
            8.8 * s,
            false,
            pal.text_muted,
            Some(pal.text_shadow),
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
        );
    }

    // Calendar day grid (5 or 6 rows)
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
        let is_selected = cell.date_iso == input.selected_date_iso;
        let is_hov = hover == Some(&act);

        if is_selected {
            fill_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, pal.accent_soft);
            stroke_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, pal.accent, 1.1);
        } else if is_hov {
            fill_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, pal.card_hover);
        }
        if cell.is_today && !is_selected {
            stroke_round_rect(g, cx, cy, cw_cell, ch_cell, 5.0 * s, pal.accent_border, 1.0);
        }

        let num_col = if cell.is_today {
            pal.accent
        } else if !cell.is_current_month {
            (pal.text_muted & 0x00FF_FFFF) | 0x7A00_0000
        } else {
            pal.text_primary
        };

        let num_h = ch_cell * 0.68;
        draw_text(
            g,
            family,
            &cell.day_num.to_string(),
            cx,
            cy + 0.5 * s,
            cw_cell,
            num_h,
            10.8 * s,
            cell.is_today || cell.status.is_some(),
            num_col,
            Some(pal.text_shadow),
            ALIGN_CENTER,
            ALIGN_CENTER,
            false,
        );

        if let Some(st) = cell.status {
            let bar_col = tag_color(pal, st);
            let bar_w = if cell.report_count > 1 { 11.0 * s } else { 14.0 * s };
            let bar_h = 3.0 * s;
            let bar_x = if cell.report_count > 1 {
                cx + (cw_cell - bar_w - 8.0 * s) * 0.5
            } else {
                cx + (cw_cell - bar_w) * 0.5
            };
            let bar_y = cy + ch_cell - bar_h - 2.6 * s;
            fill_round_rect(g, bar_x, bar_y, bar_w, bar_h, 1.5 * s, bar_col);
            if cell.report_count > 1 {
                draw_text(
                    g,
                    family,
                    &cell.report_count.to_string(),
                    bar_x + bar_w + 1.0 * s,
                    bar_y - 3.0 * s,
                    10.0 * s,
                    8.5 * s,
                    7.6 * s,
                    true,
                    pal.text_secondary,
                    Some(pal.text_shadow),
                    ALIGN_NEAR,
                    ALIGN_CENTER,
                    false,
                );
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
}

unsafe fn render_list_view(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    pal: &Palette,
    input: &RenderInput,
    hits: &mut Vec<HitRegion>,
) -> f32 {
    let s = input.scale;
    let fw = input.width as f32;
    let fh = input.height as f32;
    let rad = 12.0 * s;
    fill_round_rect(g, 0.5, 0.5, fw - 1.0, fh - 1.0, rad, pal.drawer_fill);
    stroke_round_rect(g, 0.5, 0.5, fw - 1.0, fh - 1.0, rad, pal.border_subtle, 1.0);

    let pad = 9.0 * s;
    let hdr_h = 34.0 * s;
    let back_sz = 22.0 * s;
    let back_act = HitAction::BackToCalendar;
    let hov_back = input.hover_action == Some(&back_act);
    fill_round_rect(
        g,
        pad,
        7.0 * s,
        back_sz,
        back_sz,
        6.0 * s,
        if hov_back { pal.card_hover } else { pal.card_fill },
    );
    draw_text(
        g,
        family,
        "‹",
        pad,
        5.5 * s,
        back_sz,
        back_sz,
        15.0 * s,
        true,
        pal.text_primary,
        None,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
    );
    hits.push(HitRegion {
        x: pad,
        y: 7.0 * s,
        w: back_sz,
        h: back_sz,
        action: back_act,
    });

    let title = match input.list_mode {
        ListMode::Overdue => "Báo cáo quá hạn".to_string(),
        ListMode::Urgent => "Sắp đến hạn (≤ 7 ngày)".to_string(),
        ListMode::Month => format!("Chờ nộp T{:02}/{}", input.current_month, input.current_year),
        ListMode::Day => format!("Ngày {}", display_date(input.selected_date_iso)),
    };
    draw_text(
        g,
        family,
        &title,
        pad + back_sz + 7.0 * s,
        5.0 * s,
        fw - pad * 2.0 - back_sz - 10.0 * s,
        16.0 * s,
        11.2 * s,
        true,
        pal.text_primary,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );
    draw_text(
        g,
        family,
        &format!("{} báo cáo", input.list_indices.len()),
        pad + back_sz + 7.0 * s,
        19.5 * s,
        fw - pad * 2.0 - back_sz - 10.0 * s,
        13.0 * s,
        9.2 * s,
        false,
        pal.text_muted,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    let mut sep_pen: *mut GpPen = null_mut();
    GdipCreatePen1(pal.border_subtle, 1.0, UNIT_PIXEL, &mut sep_pen);
    GdipDrawLine(g, sep_pen, 0.0, hdr_h, fw, hdr_h);
    GdipDeletePen(sep_pen);

    let body_y = hdr_h + 6.0 * s;
    let body_h = (fh - body_y - 6.0 * s).max(40.0 * s);
    let card_w = fw - pad * 2.0;

    if input.list_indices.is_empty() {
        let box_h = 84.0 * s;
        let by = body_y + (body_h - box_h) * 0.5;
        fill_round_rect(g, pad, by, card_w, box_h, 8.0 * s, pal.card_fill);
        stroke_round_rect(g, pad, by, card_w, box_h, 8.0 * s, pal.border_subtle, 1.0);
        let msg = if input.config.web_app_url.is_empty() && input.reports.is_empty() {
            "Chưa kết nối QLVB PRO"
        } else {
            "Không có lịch báo cáo"
        };
        let sub = if input.config.web_app_url.is_empty() && input.reports.is_empty() {
            "Bấm biểu tượng cài đặt để dán mã QLVB_SYNC_V1:..."
        } else {
            "Chọn ngày có vạch màu trên lịch để xem danh sách."
        };
        draw_text(g, family, msg, pad + 8.0 * s, by + 16.0 * s, card_w - 16.0 * s, 18.0 * s, 11.0 * s, true, pal.text_primary, None, ALIGN_CENTER, ALIGN_CENTER, false);
        draw_text(g, family, sub, pad + 10.0 * s, by + 38.0 * s, card_w - 20.0 * s, 32.0 * s, 9.5 * s, false, pal.text_muted, None, ALIGN_CENTER, ALIGN_NEAR, true);
        return 0.0;
    }

    GdipSetClipRect(g, 0.0, body_y, fw, body_h, COMBINE_MODE_REPLACE);
    let card_h = 54.0 * s;
    let gap = 5.0 * s;
    let total_content_h = input.list_indices.len() as f32 * (card_h + gap) - gap;
    let max_scroll = (total_content_h - body_h).max(0.0);
    let scroll = input.scroll_y.clamp(0.0, max_scroll);

    for (pos, &rep_idx) in input.list_indices.iter().enumerate() {
        let Some(rep) = input.reports.get(rep_idx) else {
            continue;
        };
        let cy = body_y + pos as f32 * (card_h + gap) - scroll;
        if cy + card_h < body_y || cy > body_y + body_h {
            continue;
        }
        let act = HitAction::SelectReport(rep_idx);
        let is_hov = input.hover_action == Some(&act);
        fill_round_rect(
            g,
            pad,
            cy,
            card_w,
            card_h,
            7.0 * s,
            if is_hov { pal.card_hover } else { pal.card_fill },
        );
        stroke_round_rect(
            g,
            pad,
            cy,
            card_w,
            card_h,
            7.0 * s,
            if is_hov { pal.border_strong } else { pal.border_subtle },
            1.0,
        );

        let tc = tag_color(pal, rep.tag);
        draw_text(g, family, &rep.doc_code, pad + 7.0 * s, cy + 5.0 * s, card_w * 0.56, 15.0 * s, 10.2 * s, true, pal.text_primary, None, ALIGN_NEAR, ALIGN_CENTER, false);
        draw_text(g, family, &rep.count_label, pad + card_w * 0.52, cy + 5.0 * s, card_w * 0.48 - 7.0 * s, 15.0 * s, 9.2 * s, true, tc, None, ALIGN_FAR, ALIGN_CENTER, false);

        let summary = if rep.doc.summary.is_empty() {
            "(Không có trích yếu)"
        } else {
            &rep.doc.summary
        };
        draw_text(g, family, summary, pad + 7.0 * s, cy + 21.0 * s, card_w - 14.0 * s, 17.0 * s, 9.8 * s, false, pal.text_secondary, None, ALIGN_NEAR, ALIGN_NEAR, false);

        let agency = if rep.doc.agency.is_empty() { "Chưa rõ cơ quan" } else { &rep.doc.agency };
        let right_meta = if input.list_mode == ListMode::Day {
            rep.kind.clone()
        } else {
            format!("{} · {}", display_date(&rep.due_date), rep.kind)
        };
        draw_text(g, family, agency, pad + 7.0 * s, cy + 37.5 * s, card_w * 0.52, 13.0 * s, 8.8 * s, false, pal.text_muted, None, ALIGN_NEAR, ALIGN_CENTER, false);
        draw_text(g, family, &right_meta, pad + card_w * 0.48, cy + 37.5 * s, card_w * 0.52 - 7.0 * s, 13.0 * s, 8.8 * s, false, pal.text_muted, None, ALIGN_FAR, ALIGN_CENTER, false);

        let hit_top = cy.max(body_y);
        let hit_bot = (cy + card_h).min(body_y + body_h);
        if hit_bot > hit_top {
            hits.push(HitRegion {
                x: pad,
                y: hit_top,
                w: card_w,
                h: hit_bot - hit_top,
                action: act,
            });
        }
    }

    GdipResetClip(g);
    draw_scrollbar(g, fw - 4.5 * s, body_y, body_h, scroll, max_scroll, total_content_h, pal, s);
    max_scroll
}

unsafe fn render_detail_view(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    pal: &Palette,
    input: &RenderInput,
    hits: &mut Vec<HitRegion>,
) -> f32 {
    let s = input.scale;
    let fw = input.width as f32;
    let fh = input.height as f32;
    let rad = 12.0 * s;
    fill_round_rect(g, 0.5, 0.5, fw - 1.0, fh - 1.0, rad, pal.drawer_fill);
    stroke_round_rect(g, 0.5, 0.5, fw - 1.0, fh - 1.0, rad, pal.border_subtle, 1.0);

    let pad = 9.0 * s;
    let hdr_h = 34.0 * s;
    let back_sz = 22.0 * s;
    let back_act = HitAction::BackToList;
    let hov_back = input.hover_action == Some(&back_act);
    fill_round_rect(
        g,
        pad,
        7.0 * s,
        back_sz,
        back_sz,
        6.0 * s,
        if hov_back { pal.card_hover } else { pal.card_fill },
    );
    draw_text(g, family, "‹", pad, 5.5 * s, back_sz, back_sz, 15.0 * s, true, pal.text_primary, None, ALIGN_CENTER, ALIGN_CENTER, false);
    hits.push(HitRegion {
        x: pad,
        y: 7.0 * s,
        w: back_sz,
        h: back_sz,
        action: back_act,
    });

    let Some(rep) = input.selected_report_idx.and_then(|i| input.reports.get(i)) else {
        return 0.0;
    };
    let tc = tag_color(pal, rep.tag);
    draw_text(
        g,
        family,
        &format!("{} · {}", rep.kind, rep.count_label),
        pad + back_sz + 7.0 * s,
        4.5 * s,
        fw - pad * 2.0 - back_sz - 10.0 * s,
        13.0 * s,
        9.0 * s,
        true,
        tc,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );
    draw_text(
        g,
        family,
        &rep.doc_code,
        pad + back_sz + 7.0 * s,
        17.0 * s,
        fw - pad * 2.0 - back_sz - 10.0 * s,
        15.0 * s,
        11.2 * s,
        true,
        pal.text_primary,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    let mut sep_pen: *mut GpPen = null_mut();
    GdipCreatePen1(pal.border_subtle, 1.0, UNIT_PIXEL, &mut sep_pen);
    GdipDrawLine(g, sep_pen, 0.0, hdr_h, fw, hdr_h);
    GdipDeletePen(sep_pen);

    let mut fields: Vec<(&str, String)> = vec![
        ("HẠN BÁO CÁO", rep.display_due.clone()),
        ("CHU KỲ LẶP", rep.repeat_rule.clone()),
        ("NGÀY BAN HÀNH", display_date(&rep.doc.issued)),
        ("ĐỘ MẬT", rep.doc.security_level.clone()),
        ("CƠ QUAN BAN HÀNH", if rep.doc.agency.is_empty() { "—".to_string() } else { rep.doc.agency.clone() }),
        ("TRÍCH YẾU NỘI DUNG", if rep.doc.summary.is_empty() { "—".to_string() } else { rep.doc.summary.clone() }),
        ("HIỆU LỰC", rep.doc.effect_status.clone()),
    ];
    if !rep.doc.type_name.is_empty() {
        fields.push(("LOẠI VĂN BẢN", rep.doc.type_name.clone()));
    }
    if !rep.doc.fields.is_empty() {
        fields.push(("LĨNH VỰC", rep.doc.fields.join(", ")));
    }
    if !rep.doc.notes.is_empty() {
        fields.push(("GHI CHÚ VĂN BẢN", rep.doc.notes.clone()));
    }
    if let Some(ref cd) = rep.completed_date {
        fields.push(("NGÀY HOÀN THÀNH", display_date(cd)));
        if !rep.result_symbol.is_empty() {
            fields.push(("SỐ BÁO CÁO KẾT QUẢ", rep.result_symbol.clone()));
        }
        if !rep.result_notes.is_empty() {
            fields.push(("GHI CHÚ KẾT QUẢ", rep.result_notes.clone()));
        }
    } else if !rep.notes.is_empty() {
        fields.push(("GHI CHÚ KỲ BÁO CÁO", rep.notes.clone()));
    }

    let body_y = hdr_h + 6.0 * s;
    let body_h = (fh - body_y - 6.0 * s).max(40.0 * s);
    let card_w = fw - pad * 2.0;

    let mut heights = Vec::with_capacity(fields.len());
    let mut total_h = 0.0f32;
    let gap = 5.0 * s;
    for (_, val) in &fields {
        let vh = measure_text_height(g, family, val, card_w - 14.0 * s, 10.2 * s, false);
        let box_h = 16.0 * s + vh + 7.0 * s;
        heights.push(box_h);
        total_h += box_h + gap;
    }
    total_h = (total_h - gap).max(0.0);
    let max_scroll = (total_h - body_h).max(0.0);
    let scroll = input.scroll_y.clamp(0.0, max_scroll);

    GdipSetClipRect(g, 0.0, body_y, fw, body_h, COMBINE_MODE_REPLACE);
    let mut y = body_y - scroll;
    for ((lbl, val), box_h) in fields.iter().zip(heights.iter()) {
        if y + box_h >= body_y && y <= body_y + body_h {
            fill_round_rect(g, pad, y, card_w, *box_h, 6.0 * s, pal.card_fill);
            stroke_round_rect(g, pad, y, card_w, *box_h, 6.0 * s, pal.border_subtle, 1.0);
            draw_text(g, family, lbl, pad + 7.0 * s, y + 4.0 * s, card_w - 14.0 * s, 11.0 * s, 8.2 * s, true, pal.text_muted, None, ALIGN_NEAR, ALIGN_CENTER, false);
            draw_text(g, family, val, pad + 7.0 * s, y + 16.0 * s, card_w - 14.0 * s, *box_h - 19.0 * s, 10.2 * s, false, pal.text_primary, None, ALIGN_NEAR, ALIGN_NEAR, true);
        }
        y += box_h + gap;
    }
    GdipResetClip(g);
    draw_scrollbar(g, fw - 4.5 * s, body_y, body_h, scroll, max_scroll, total_h, pal, s);
    max_scroll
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
