use crate::model::{build_month_cells, count_alerts, display_date, EnrichedReport, ReportTag};
use crate::sync::WidgetConfig;
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathArc, GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateFont,
    GdipCreateFontFamilyFromName, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill,
    GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont, GdipDeleteFontFamily,
    GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDeleteStringFormat, GdipDisposeImage,
    GdipDrawArc, GdipDrawEllipse, GdipDrawLine, GdipDrawPath, GdipDrawString, GdipFillPath,
    GdipGetImageGraphicsContext, GdipGraphicsClear, GdipMeasureString, GdipResetClip,
    GdipSetClipRect, GdipSetPenDashStyle, GdipSetSmoothingMode, GdipSetStringFormatAlign,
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
const TEXT_RENDER_ANTI_ALIAS_GRID_FIT: i32 = 3;
const TEXT_RENDER_CLEARTYPE_GRID_FIT: i32 = 5;
const ALIGN_NEAR: i32 = 0;
const ALIGN_CENTER: i32 = 1;
const ALIGN_FAR: i32 = 2;
const FMT_FLAG_NO_WRAP: i32 = 0x1000;
const TRIMMING_ELLIPSIS_CHAR: i32 = 3;
const COMBINE_MODE_REPLACE: i32 = 0;
const FILL_MODE_ALTERNATE: i32 = 0;
const DASH_STYLE_DASH: i32 = 1;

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
    pub calendar_height: f32,
    pub scale: f32,
    pub config: &'a WidgetConfig,
    pub reports: &'a [EnrichedReport],
    pub list_indices: &'a [usize],
    pub selected_report_idx: Option<usize>,
    pub current_year: i32,
    pub current_month: u32,
    pub selected_date_iso: &'a str,
    pub bottom_panel: BottomPanel,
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
            text_secondary: argb(242, 30, 41, 59),
            text_muted: argb(215, 71, 85, 105),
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
            text_secondary: argb(245, 241, 245, 249),
            text_muted: argb(228, 203, 213, 225),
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
            // Deep obsidian inner card fill instead of milky white overlay so white text pops crisply
            card_fill: argb(lerp(56.0, 156.0), 8, 13, 24),
            card_hover: argb(56, 255, 255, 255),
            border_subtle: argb(46, 255, 255, 255),
            border_strong: argb(92, 255, 255, 255),
            top_highlight: argb(84, 255, 255, 255),
            text_primary: argb(255, 255, 255, 255),
            text_secondary: argb(245, 232, 238, 246),
            text_muted: argb(220, 168, 182, 202),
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

#[allow(clippy::too_many_arguments)]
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
    let rx = x.round();
    let ry = y.round();
    let rw = w.round().max(2.0);
    let rh = h.round().max(2.0);
    let rsize = size_px.round().max(8.0);

    let wide = to_wide(text);
    let mut font: *mut GpFont = null_mut();
    GdipCreateFont(
        family,
        rsize,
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
            X: rx,
            Y: ry + 1.0,
            Width: rw,
            Height: rh,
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
        X: rx,
        Y: ry,
        Width: rw,
        Height: rh,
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

unsafe fn measure_text_width(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    text: &str,
    size_px: f32,
    bold: bool,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let wide = to_wide(text);
    let mut font: *mut GpFont = null_mut();
    GdipCreateFont(
        family,
        size_px.round().max(8.0),
        if bold { FONT_STYLE_BOLD } else { FONT_STYLE_REGULAR },
        UNIT_PIXEL,
        &mut font,
    );
    let mut fmt: *mut GpStringFormat = null_mut();
    GdipCreateStringFormat(0, 0, &mut fmt);
    GdipSetStringFormatFlags(fmt, FMT_FLAG_NO_WRAP);
    let layout = RectF {
        X: 0.0,
        Y: 0.0,
        Width: 1000.0,
        Height: 80.0,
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
    bounds.Width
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
        size_px.round().max(8.0),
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
    // Arrowheads so the refresh icon reads cleanly instead of plain parentheses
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
        // True ClearTypeGridFit on opaque wallpaper-blurred buffer (alpha=255),
        // AntiAliasGridFit on translucent DWM/Acrylic buffers to avoid alpha fringes.
        GdipSetTextRenderingHint(
            g,
            if is_wp {
                TEXT_RENDER_CLEARTYPE_GRID_FIT
            } else {
                TEXT_RENDER_ANTI_ALIAS_GRID_FIT
            },
        );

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

        let fam_name = to_wide_z("Segoe UI");
        let mut family: *mut GpFontFamily = null_mut();
        if GdipCreateFontFamilyFromName(fam_name.as_ptr(), null_mut(), &mut family) != 0 {
            let fallback = to_wide_z("Arial");
            GdipCreateFontFamilyFromName(fallback.as_ptr(), null_mut(), &mut family);
        }

        // Always draw the Calendar face at the top so the user always sees it
        let cal_h = input.calendar_height.min(fh);
        render_calendar_section(g, family, &pal, input, cal_h, &mut hits);

        // Draw the bottom docked Report List right below the calendar when opened
        if input.bottom_panel != BottomPanel::Closed && fh > cal_h + 40.0 * s {
            let panel_x = 8.0 * s;
            let panel_y = cal_h + 2.0 * s;
            let panel_w = fw - panel_x * 2.0;
            let panel_h = fh - panel_y - 8.0 * s;
            max_scroll = render_bottom_list(g, family, &pal, input, panel_x, panel_y, panel_w, panel_h, &mut hits);
        }

        // Full-widget frosted document detail overlay (matches Tauri full detail card layout)
        if input.bottom_panel == BottomPanel::Detail {
            hits.clear();
            max_scroll = render_full_detail_overlay(g, family, &pal, input, fw, fh, rad, &mut hits);
        }

        if !family.is_null() {
            GdipDeleteFontFamily(family);
        }
        GdipDeleteGraphics(g);
        GdipDisposeImage(bmp as *mut GpImage);
    }

    RenderResult { hits, max_scroll }
}

unsafe fn render_calendar_section(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    pal: &Palette,
    input: &RenderInput,
    section_h: f32,
    hits: &mut Vec<HitRegion>,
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
    let title_w = measure_text_width(g, family, title_str, 11.8 * s, true) + 4.0 * s;
    draw_text(
        g,
        family,
        title_str,
        title_x,
        pad_y,
        title_w,
        hdr_h,
        11.8 * s,
        true,
        pal.text_primary,
        pal.text_shadow,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    let sub = format_sync_subtitle(input.config, input.syncing);
    let sub_x = title_x + title_w + 3.0 * s;
    let sub_w = (pad_x + drag_w - sub_x).max(0.0);
    if sub_w > 18.0 * s {
        draw_text(
            g,
            family,
            &sub,
            sub_x,
            pad_y,
            sub_w,
            hdr_h,
            9.6 * s,
            false,
            pal.text_muted,
            pal.text_shadow,
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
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
    let strip_h = 23.0 * s;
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
        draw_text(
            g,
            family,
            lbl,
            mx + 7.0 * s,
            cur_y,
            m_w * 0.72,
            strip_h,
            9.8 * s,
            true,
            pal.text_secondary,
            pal.text_shadow,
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
            m_w - 11.0 * s,
            strip_h,
            12.0 * s,
            true,
            val_color,
            pal.text_shadow,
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
            pal.text_shadow,
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
        );
        cur_y += bh + 3.0 * s;
    }

    // 3. Calendar card container
    let card_h = (section_h - cur_y - 6.0 * s).max(120.0 * s);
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
        pal.text_shadow,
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
        pal.text_shadow,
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

    let hn_w = 56.0 * s;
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
    draw_text(
        g,
        family,
        "Hôm nay",
        hn_x,
        cp_y + 1.0 * s,
        hn_w,
        nav_h - 2.0 * s,
        9.8 * s,
        true,
        if hov_hn { pal.accent } else { pal.text_primary },
        pal.text_shadow,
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

    // Month label gets full crisp space between `‹` and `Hôm nay` with ZERO clipping
    let month_title = format!("THÁNG {:02}/{}", input.current_month, input.current_year);
    let m_x = cp_x + nbtn + 4.0 * s;
    let m_w = (hn_x - m_x - 4.0 * s).max(80.0 * s);
    draw_text(
        g,
        family,
        &month_title,
        m_x,
        cp_y,
        m_w,
        nav_h,
        12.2 * s,
        true,
        pal.text_primary,
        pal.text_shadow,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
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
        draw_text(
            g,
            family,
            label,
            cp_x + i as f32 * col_w,
            wd_y,
            col_w,
            wd_h,
            10.0 * s,
            true,
            col,
            pal.text_shadow,
            ALIGN_CENTER,
            ALIGN_CENTER,
            false,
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
        draw_text(
            g,
            family,
            label,
            lx + 9.2 * s,
            leg_y,
            (slot_w - 9.2 * s).max(16.0 * s),
            leg_h,
            9.6 * s,
            false,
            pal.text_muted,
            pal.text_shadow,
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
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
            (pal.text_muted & 0x00FF_FFFF) | 0x9E00_0000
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
            11.8 * s,
            cell.is_current_month || cell.is_today,
            num_col,
            pal.text_shadow,
            ALIGN_CENTER,
            ALIGN_CENTER,
            false,
        );

        if let Some(st) = cell.status {
            let bar_col = tag_color(pal, st);
            let bar_w = if cell.report_count > 1 { 12.0 * s } else { 15.0 * s };
            let bar_h = 3.0 * s;
            let bar_x = if cell.report_count > 1 {
                cx + (cw_cell - bar_w - 9.0 * s) * 0.5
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
                    bar_x + bar_w + 2.0 * s,
                    bar_y - 3.5 * s,
                    12.0 * s,
                    10.0 * s,
                    8.6 * s,
                    true,
                    pal.text_primary,
                    pal.text_shadow,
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

#[allow(clippy::too_many_arguments)]
unsafe fn render_bottom_list(
    g: *mut GpGraphics,
    family: *const GpFontFamily,
    pal: &Palette,
    input: &RenderInput,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitRegion>,
) -> f32 {
    let s = input.scale;
    fill_round_rect(g, x, y, w, h, 9.0 * s, pal.panel_fill);
    stroke_round_rect(g, x, y, w, h, 9.0 * s, pal.border_subtle, 1.0);

    let pad = 8.0 * s;
    let hdr_h = 24.0 * s;

    let title = match input.list_mode {
        ListMode::Overdue => "Báo cáo quá hạn".to_string(),
        ListMode::Urgent => "Sắp đến hạn (≤ 7 ngày)".to_string(),
        ListMode::Month => format!("Chờ nộp Tháng {:02}/{}", input.current_month, input.current_year),
        ListMode::Day => format!("Ngày {}", display_date(input.selected_date_iso)),
    };

    let tw = measure_text_width(g, family, &title, 11.2 * s, true) + 6.0 * s;
    draw_text(
        g,
        family,
        &title,
        x + pad,
        y + 3.0 * s,
        tw.min(w - 92.0 * s),
        hdr_h,
        11.2 * s,
        true,
        pal.text_primary,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    let count_str = format!("{} báo cáo", input.list_indices.len());
    draw_text(
        g,
        family,
        &count_str,
        x + pad + tw.min(w - 92.0 * s),
        y + 3.0 * s,
        90.0 * s,
        hdr_h,
        9.6 * s,
        false,
        pal.text_muted,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    // Close button `×`
    let close_sz = 19.0 * s;
    let close_x = x + w - pad - close_sz;
    let close_y = y + 5.5 * s;
    let close_act = HitAction::ClosePanel;
    let hov_close = input.hover_action == Some(&close_act);
    if hov_close {
        fill_round_rect(g, close_x, close_y, close_sz, close_sz, 5.0 * s, pal.card_hover);
    }
    draw_text(
        g,
        family,
        "×",
        close_x,
        close_y - 1.0 * s,
        close_sz,
        close_sz,
        13.5 * s,
        true,
        if hov_close { pal.text_primary } else { pal.text_muted },
        None,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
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

    if input.list_indices.is_empty() {
        // Dashed rounded empty card matching Image 3 closely
        stroke_round_rect_dashed(g, x + pad, body_y, card_w, body_h, 8.0 * s, pal.empty_border, 1.0);
        let msg = if input.config.web_app_url.is_empty() && input.reports.is_empty() {
            "Chưa kết nối dữ liệu QLVB PRO"
        } else {
            "Không có lịch báo cáo"
        };
        let sub = if input.config.web_app_url.is_empty() && input.reports.is_empty() {
            "Bấm biểu tượng cài đặt để dán mã QLVB_SYNC_V1:..."
        } else {
            "Chọn các ngày có vạch màu trên lịch để xem danh sách báo cáo."
        };
        let mid_y = body_y + (body_h - 52.0 * s) * 0.5;
        draw_text(
            g,
            family,
            msg,
            x + pad + 10.0 * s,
            mid_y,
            card_w - 20.0 * s,
            18.0 * s,
            11.0 * s,
            true,
            pal.text_primary,
            None,
            ALIGN_CENTER,
            ALIGN_CENTER,
            false,
        );
        draw_text(
            g,
            family,
            sub,
            x + pad + 16.0 * s,
            mid_y + 20.0 * s,
            card_w - 32.0 * s,
            34.0 * s,
            9.6 * s,
            false,
            pal.text_muted,
            None,
            ALIGN_CENTER,
            ALIGN_NEAR,
            true,
        );
        return 0.0;
    }

    GdipSetClipRect(g, x, body_y, w, body_h, COMBINE_MODE_REPLACE);
    let card_h = 50.0 * s;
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
            x + pad,
            cy,
            card_w,
            card_h,
            7.0 * s,
            if is_hov { pal.card_hover } else { pal.card_fill },
        );
        stroke_round_rect(
            g,
            x + pad,
            cy,
            card_w,
            card_h,
            7.0 * s,
            if is_hov { pal.border_strong } else { pal.border_subtle },
            1.0,
        );

        let tc = tag_color(pal, rep.tag);
        draw_text(g, family, &rep.doc_code, x + pad + 7.0 * s, cy + 4.0 * s, card_w * 0.56, 14.0 * s, 10.8 * s, true, pal.text_primary, None, ALIGN_NEAR, ALIGN_CENTER, false);
        draw_text(g, family, &rep.count_label, x + pad + card_w * 0.52, cy + 4.0 * s, card_w * 0.48 - 7.0 * s, 14.0 * s, 9.6 * s, true, tc, None, ALIGN_FAR, ALIGN_CENTER, false);

        let summary = if rep.doc.summary.is_empty() {
            "(Không có trích yếu)"
        } else {
            &rep.doc.summary
        };
        draw_text(g, family, summary, x + pad + 7.0 * s, cy + 19.0 * s, card_w - 14.0 * s, 15.0 * s, 9.9 * s, false, pal.text_secondary, None, ALIGN_NEAR, ALIGN_CENTER, false);

        let agency = if rep.doc.agency.is_empty() { "Chưa rõ cơ quan" } else { &rep.doc.agency };
        let right_meta = if input.list_mode == ListMode::Day {
            rep.kind.clone()
        } else {
            format!("{} · {}", display_date(&rep.due_date), rep.kind)
        };
        draw_text(g, family, agency, x + pad + 7.0 * s, cy + 34.0 * s, card_w * 0.52, 13.0 * s, 9.0 * s, false, pal.text_muted, None, ALIGN_NEAR, ALIGN_CENTER, false);
        draw_text(g, family, &right_meta, x + pad + card_w * 0.48, cy + 34.0 * s, card_w * 0.52 - 7.0 * s, 13.0 * s, 9.0 * s, false, pal.text_muted, None, ALIGN_FAR, ALIGN_CENTER, false);

        let hit_top = cy.max(body_y);
        let hit_bot = (cy + card_h).min(body_y + body_h);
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

    GdipResetClip(g);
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
    family: *const GpFontFamily,
    pal: &Palette,
    input: &RenderInput,
    fw: f32,
    fh: f32,
    rad: f32,
    hits: &mut Vec<HitRegion>,
) -> f32 {
    let s = input.scale;
    let is_light = input.config.theme == "light";
    let overlay_bg = if is_light {
        argb(238, 244, 248, 255)
    } else {
        argb(230, 10, 16, 28)
    };
    let card_bg = if is_light {
        argb(225, 255, 255, 255)
    } else {
        argb(205, 16, 24, 40)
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
    draw_text(
        g,
        family,
        "×",
        close_x,
        close_y - 1.0 * s,
        close_sz,
        close_sz,
        15.5 * s,
        true,
        if hov_close { pal.text_primary } else { pal.text_secondary },
        None,
        ALIGN_CENTER,
        ALIGN_CENTER,
        false,
    );
    hits.push(HitRegion {
        x: close_x,
        y: close_y,
        w: close_sz,
        h: close_sz,
        action: back_act,
    });

    let Some(rep) = input.selected_report_idx.and_then(|i| input.reports.get(i)) else {
        return 0.0;
    };

    let tc = tag_color(pal, rep.tag);
    let title_w = (close_x - pad - 10.0 * s).max(80.0 * s);
    draw_text(
        g,
        family,
        &format!("{} · {}", rep.kind, rep.count_label),
        pad,
        9.0 * s,
        title_w,
        16.0 * s,
        10.2 * s,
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
        pad,
        24.0 * s,
        title_w,
        22.0 * s,
        14.6 * s,
        true,
        pal.text_primary,
        None,
        ALIGN_NEAR,
        ALIGN_CENTER,
        false,
    );

    let mut sep_pen: *mut GpPen = null_mut();
    GdipCreatePen1(pal.border_subtle, 1.0, UNIT_PIXEL, &mut sep_pen);
    GdipDrawLine(g, sep_pen, pad, hdr_h, fw - pad, hdr_h);
    GdipDeletePen(sep_pen);

    // Exact 2-col & 1-col structured rows matching full detail screenshot
    let mut rows: Vec<DetailRow> = vec![
        DetailRow::Pair {
            left_lbl: "HẠN BÁO CÁO",
            left_val: non_empty_or_dash(&rep.display_due),
            right_lbl: "CHU KỲ LẶP",
            right_val: non_empty_or_dash(&rep.repeat_rule),
        },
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
    ];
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
    let content_w = fw - pad * 2.0;
    let col_gap = 8.0 * s;
    let half_w = (content_w - col_gap) * 0.5;
    let row_gap = 8.0 * s;
    let lbl_size = 8.8 * s;
    let val_size = 11.4 * s;
    let inner_pad_x = 10.0 * s;
    let min_box_h = 46.0 * s;

    let mut heights = Vec::with_capacity(rows.len());
    let mut total_h = 0.0f32;
    for row in &rows {
        let bh = match row {
            DetailRow::Pair { left_val, right_val, .. } => {
                let lh = measure_text_height(g, family, left_val, half_w - inner_pad_x * 2.0, val_size, true);
                let rh = measure_text_height(g, family, right_val, half_w - inner_pad_x * 2.0, val_size, true);
                (22.0 * s + lh.max(rh) + 9.0 * s).max(min_box_h)
            }
            DetailRow::Single { val, .. } => {
                let vh = measure_text_height(g, family, val, content_w - inner_pad_x * 2.0, val_size, true);
                (22.0 * s + vh + 10.0 * s).max(min_box_h)
            }
        };
        heights.push(bh);
        total_h += bh + row_gap;
    }
    total_h = (total_h - row_gap).max(0.0);
    let max_scroll = (total_h - body_h).max(0.0);
    let scroll = input.scroll_y.clamp(0.0, max_scroll);

    let draw_field_card = |x: f32, y: f32, w: f32, h: f32, lbl: &str, val: &str| {
        fill_round_rect(g, x, y, w, h, 8.5 * s, card_bg);
        stroke_round_rect(g, x, y, w, h, 8.5 * s, card_border, 1.0);
        draw_text(
            g,
            family,
            lbl,
            x + inner_pad_x,
            y + 6.0 * s,
            w - inner_pad_x * 2.0,
            13.0 * s,
            lbl_size,
            true,
            pal.text_muted,
            None,
            ALIGN_NEAR,
            ALIGN_CENTER,
            false,
        );
        draw_text(
            g,
            family,
            val,
            x + inner_pad_x,
            y + 20.5 * s,
            w - inner_pad_x * 2.0,
            h - 26.0 * s,
            val_size,
            true,
            pal.text_primary,
            None,
            ALIGN_NEAR,
            ALIGN_NEAR,
            true,
        );
    };

    GdipSetClipRect(g, 0.0, body_y, fw, body_h, COMBINE_MODE_REPLACE);
    let mut fy = body_y - scroll;
    for (row, bh) in rows.iter().zip(heights.iter()) {
        if fy + bh >= body_y && fy <= body_y + body_h {
            match row {
                DetailRow::Pair { left_lbl, left_val, right_lbl, right_val } => {
                    draw_field_card(pad, fy, half_w, *bh, left_lbl, left_val);
                    draw_field_card(pad + half_w + col_gap, fy, half_w, *bh, right_lbl, right_val);
                }
                DetailRow::Single { lbl, val } => {
                    draw_field_card(pad, fy, content_w, *bh, lbl, val);
                }
            }
        }
        fy += bh + row_gap;
    }
    GdipResetClip(g);
    draw_scrollbar(g, fw - 5.5 * s, body_y, body_h, scroll, max_scroll, total_h, pal, s);
    max_scroll
}

fn total_content_or_h(v: f32) -> f32 {
    v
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
