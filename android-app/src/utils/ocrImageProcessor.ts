/**
 * Advanced client-side image preprocessing pipeline for phone-captured Vietnamese
 * administrative documents (Nghị định 30/2020/NĐ-CP).
 *
 * Stages:
 * 1. Smart dark-border / desk auto-crop (trims dark table margins safely)
 * 2. Horizontal-projection auto-deskew (±7° coarse-to-fine)
 * 3. Smooth multi-scale illumination / shadow removal + gentle unsharp mask
 *    - Produces `enhancedCanvas` (natural clean RGB/luminance for PaddleOCR ONNX)
 *    - Produces `ocrCanvas` (adaptive percentile contrast + crisp strokes for Tesseract.js)
 * 4. Smart 2-column vertical gutter detection for Left/Right header crops
 */

export interface ProcessedDocumentImages {
  /** Clean deskewed & shadow-normalized canvas (ideal for PaddleOCR ONNX) */
  enhancedCanvas: HTMLCanvasElement;
  /** Adaptive high-contrast grayscale + sharpened canvas (ideal for Tesseract.js) */
  ocrCanvas: HTMLCanvasElement;
  /** Data URLs for Tesseract fallback or whole-page passes */
  fullUrl: string;
  leftHeaderUrl: string;
  rightHeaderUrl: string;
  /** Estimated horizontal split X ratio (0.38..0.58) between Left and Right header columns */
  columnSplitRatio: number;
  /** Header zone height ratio (0.42..1.0) */
  headerHeightRatio: number;
  /** Detected deskew angle in degrees */
  skewAngle: number;
  /** Whether outer dark desk/table borders were trimmed */
  wasAutoCropped: boolean;
}

export interface CropBox {
  x: number;
  y: number;
  w: number;
  h: number;
}

function loadImageElement(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('Không thể tải ảnh để tiền xử lý.'));
    img.src = src;
  });
}

function createCanvas(width: number, height: number): HTMLCanvasElement {
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(width));
  c.height = Math.max(1, Math.round(height));
  return c;
}

/**
 * Detects dark outer desk/table borders around a lighter paper page.
 * Returns a crop rectangle in source coordinates only if a clear dark margin exists.
 */
function detectDocumentBounds(sourceCanvas: HTMLCanvasElement): {
  x: number;
  y: number;
  w: number;
  h: number;
  cropped: boolean;
} {
  const sw = sourceCanvas.width;
  const sh = sourceCanvas.height;
  const fallback = { x: 0, y: 0, w: sw, h: sh, cropped: false };

  if (sw < 240 || sh < 180) return fallback;

  const probeW = Math.min(320, sw);
  const scale = probeW / sw;
  const probeH = Math.max(60, Math.round(sh * scale));

  const probe = createCanvas(probeW, probeH);
  const pCtx = probe.getContext('2d', { willReadFrequently: true });
  if (!pCtx) return fallback;
  pCtx.drawImage(sourceCanvas, 0, 0, probeW, probeH);
  const { data } = pCtx.getImageData(0, 0, probeW, probeH);

  // Measure central paper brightness (middle 50% of image)
  const cx0 = Math.floor(probeW * 0.25);
  const cx1 = Math.floor(probeW * 0.75);
  const cy0 = Math.floor(probeH * 0.2);
  const cy1 = Math.floor(probeH * 0.75);
  const centerLums: number[] = [];
  for (let y = cy0; y < cy1; y += 2) {
    for (let x = cx0; x < cx1; x += 2) {
      const idx = (y * probeW + x) * 4;
      centerLums.push(0.299 * data[idx] + 0.587 * data[idx + 1] + 0.114 * data[idx + 2]);
    }
  }
  centerLums.sort((a, b) => a - b);
  const paperLum = centerLums[Math.floor(centerLums.length * 0.75)] || 200;

  // If the center itself is very dark, skip border cropping to stay safe
  if (paperLum < 115) return fallback;
  const brightThreshold = Math.max(70, paperLum * 0.64);

  const rowBrightRatio = new Float32Array(probeH);
  const colBrightRatio = new Float32Array(probeW);

  for (let y = 0; y < probeH; y++) {
    let bright = 0;
    for (let x = 0; x < probeW; x++) {
      const idx = (y * probeW + x) * 4;
      const lum = 0.299 * data[idx] + 0.587 * data[idx + 1] + 0.114 * data[idx + 2];
      if (lum >= brightThreshold) {
        bright++;
        colBrightRatio[x]++;
      }
    }
    rowBrightRatio[y] = bright / probeW;
  }
  for (let x = 0; x < probeW; x++) {
    colBrightRatio[x] /= probeH;
  }

  let top = 0;
  while (top < probeH * 0.22 && rowBrightRatio[top] < 0.35) top++;

  let bottom = probeH - 1;
  while (bottom > probeH * 0.78 && rowBrightRatio[bottom] < 0.35) bottom--;

  let left = 0;
  while (left < probeW * 0.22 && colBrightRatio[left] < 0.35) left++;

  let right = probeW - 1;
  while (right > probeW * 0.78 && colBrightRatio[right] < 0.35) right--;

  const cropW = right - left + 1;
  const cropH = bottom - top + 1;

  // Require meaningful trimming (> 3%) and keep at least 60% of both dimensions
  const trimmedEnough =
    left > probeW * 0.03 ||
    probeW - 1 - right > probeW * 0.03 ||
    top > probeH * 0.03 ||
    probeH - 1 - bottom > probeH * 0.03;

  if (!trimmedEnough || cropW < probeW * 0.6 || cropH < probeH * 0.6) {
    return fallback;
  }

  // Add small safety padding (1.2%) so characters near paper edge are never clipped
  const padX = Math.round(sw * 0.012);
  const padY = Math.round(sh * 0.012);
  const rx = Math.max(0, Math.floor(left / scale) - padX);
  const ry = Math.max(0, Math.floor(top / scale) - padY);
  const rx2 = Math.min(sw, Math.ceil((right + 1) / scale) + padX);
  const ry2 = Math.min(sh, Math.ceil((bottom + 1) / scale) + padY);

  return {
    x: rx,
    y: ry,
    w: Math.max(100, rx2 - rx),
    h: Math.max(100, ry2 - ry),
    cropped: true,
  };
}

/**
 * Estimates small document tilt angle (±7°) using horizontal projection profile variance
 * on dark ink pixels in the upper 80% of the document.
 */
function estimateSkewAngle(sourceCanvas: HTMLCanvasElement): number {
  const sw = sourceCanvas.width;
  const sh = sourceCanvas.height;
  if (sw < 260 || sh < 180) return 0;

  const probeW = Math.min(440, sw);
  const scale = probeW / sw;
  const probeH = Math.max(100, Math.round(sh * 0.82 * scale));

  const probe = createCanvas(probeW, probeH);
  const ctx = probe.getContext('2d', { willReadFrequently: true });
  if (!ctx) return 0;
  ctx.drawImage(sourceCanvas, 0, 0, sw, Math.round(sh * 0.82), 0, 0, probeW, probeH);
  const { data } = ctx.getImageData(0, 0, probeW, probeH);

  // Build local-dark ink points (x, y) relative to center
  const gray = new Uint8Array(probeW * probeH);
  let sumLum = 0;
  for (let i = 0, p = 0; i < data.length; i += 4, p++) {
    const g = (0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2]) | 0;
    gray[p] = g;
    sumLum += g;
  }
  const meanLum = sumLum / Math.max(1, gray.length);
  const inkThreshold = Math.max(45, Math.min(185, meanLum - 28));

  const xs: number[] = [];
  const ys: number[] = [];
  const cx = probeW * 0.5;
  const cy = probeH * 0.5;
  const marginX = Math.floor(probeW * 0.05);
  const marginY = Math.floor(probeH * 0.05);

  for (let y = marginY; y < probeH - marginY; y += 2) {
    const rowOff = y * probeW;
    for (let x = marginX; x < probeW - marginX; x += 2) {
      const g = gray[rowOff + x];
      // Require local contrast against neighbors to ignore dark shadows / large blobs
      if (g < inkThreshold) {
        const rightDiff = x + 2 < probeW ? gray[rowOff + x + 2] - g : 0;
        const downDiff = y + 2 < probeH ? gray[rowOff + 2 * probeW + x] - g : 0;
        if (rightDiff > 16 || downDiff > 16) {
          xs.push(x - cx);
          ys.push(y - cy);
        }
      }
    }
  }

  // Need enough text edge pixels to reliably measure skew
  if (xs.length < 180) return 0;

  const bins = probeH + 64;
  const halfBins = Math.floor(bins / 2);
  const proj = new Int32Array(bins);

  const scoreAngle = (deg: number): number => {
    proj.fill(0);
    const rad = (deg * Math.PI) / 180;
    const sinA = Math.sin(rad);
    const cosA = Math.cos(rad);
    for (let i = 0; i < xs.length; i++) {
      const ry = Math.round(xs[i] * sinA + ys[i] * cosA) + halfBins;
      if (ry >= 0 && ry < bins) proj[ry]++;
    }
    // Sum of squared first-differences + variance rewards crisp text lines separated by white gaps
    let energy = 0;
    for (let b = 1; b < bins; b++) {
      const diff = proj[b] - proj[b - 1];
      energy += diff * diff + proj[b] * proj[b] * 0.15;
    }
    return energy;
  };

  const zeroScore = scoreAngle(0);
  let bestAngle = 0;
  let bestScore = zeroScore;

  // Coarse search: -7° to +7° step 1°
  for (let a = -7; a <= 7; a += 1) {
    const s = scoreAngle(a);
    if (s > bestScore) {
      bestScore = s;
      bestAngle = a;
    }
  }

  // Fine search around bestAngle: ±1° step 0.25°
  const coarseBest = bestAngle;
  for (let a = coarseBest - 1; a <= coarseBest + 1; a += 0.25) {
    if (a < -7.5 || a > 7.5) continue;
    const s = scoreAngle(a);
    if (s > bestScore) {
      bestScore = s;
      bestAngle = a;
    }
  }

  // Apply rotation only if meaningful (> 0.45°) and clearly better than 0° (+7% sharpness energy)
  if (Math.abs(bestAngle) < 0.45 || bestScore < zeroScore * 1.07) {
    return 0;
  }

  return Number(bestAngle.toFixed(2));
}

function rotateCanvas(source: HTMLCanvasElement, angleDeg: number): HTMLCanvasElement {
  if (Math.abs(angleDeg) < 0.35) return source;
  const w = source.width;
  const h = source.height;
  const rad = (angleDeg * Math.PI) / 180;
  const out = createCanvas(w, h);
  const ctx = out.getContext('2d');
  if (!ctx) return source;

  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, w, h);
  ctx.translate(w / 2, h / 2);
  ctx.rotate(rad);
  ctx.drawImage(source, -w / 2, -h / 2);
  return out;
}

/**
 * Applies a subtle 3x3 unsharp mask to a grayscale channel (Uint8ClampedArray RGBA)
 * to sharpen thin Vietnamese diacritics without creating dark halo artifacts.
 */
function applyGentleSharpenGray(
  gray: Uint8Array,
  width: number,
  height: number,
  amount = 0.5
): Uint8Array {
  const out = new Uint8Array(gray.length);
  out.set(gray);
  for (let y = 1; y < height - 1; y++) {
    const row = y * width;
    for (let x = 1; x < width - 1; x++) {
      const idx = row + x;
      const blur =
        (gray[idx - width - 1] +
          gray[idx - width] * 2 +
          gray[idx - width + 1] +
          gray[idx - 1] * 2 +
          gray[idx] * 4 +
          gray[idx + 1] * 2 +
          gray[idx + width - 1] +
          gray[idx + width] * 2 +
          gray[idx + width + 1]) >>
        4;
      const sharp = gray[idx] + (gray[idx] - blur) * amount;
      out[idx] = sharp < 0 ? 0 : sharp > 255 ? 255 : sharp | 0;
    }
  }
  return out;
}

/**
 * Detects the cleanest vertical whitespace gutter in the top header zone (between 38% and 58% width)
 * separating Left Column (Agency, Số/Ký hiệu, V/v) from Right Column (Quốc hiệu, Date).
 */
function detectHeaderColumnSplit(
  ocrCanvas: HTMLCanvasElement,
  headerHeightPx: number
): number {
  const w = ocrCanvas.width;
  const h = Math.min(ocrCanvas.height, Math.max(40, headerHeightPx));
  const ctx = ocrCanvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return 0.5;

  const { data } = ctx.getImageData(0, 0, w, h);
  const startX = Math.floor(w * 0.37);
  const endX = Math.floor(w * 0.59);
  const colInk = new Float32Array(endX - startX);

  for (let x = startX; x < endX; x++) {
    let dark = 0;
    for (let y = 0; y < h; y += 2) {
      const idx = (y * w + x) * 4;
      if (data[idx] < 170) dark++;
    }
    colInk[x - startX] = dark / (h / 2);
  }

  // Smooth with a 15px sliding window to find the widest clean vertical valley
  const win = Math.max(7, Math.round(w * 0.012));
  let bestX = Math.floor(w * 0.48);
  let bestScore = Number.POSITIVE_INFINITY;

  for (let i = win; i < colInk.length - win; i++) {
    let sum = 0;
    for (let k = -win; k <= win; k++) sum += colInk[i + k];
    const avgInk = sum / (win * 2 + 1);
    const ratio = (startX + i) / w;
    // Slight preference for staying close to 0.47 (standard Nghị định 30 left column is ~45-48% wide)
    const centerBias = Math.abs(ratio - 0.47) * 0.08;
    const score = avgInk + centerBias;
    if (score < bestScore) {
      bestScore = score;
      bestX = startX + i;
    }
  }

  const splitRatio = bestX / w;
  return Math.max(0.39, Math.min(0.57, splitRatio));
}

/**
 * Crops a rectangular region from a canvas with clean white padding around it.
 */
export function cropCanvasWithPadding(
  source: HTMLCanvasElement,
  box: CropBox,
  padPx = 18
): HTMLCanvasElement {
  const sx = Math.max(0, Math.floor(box.x));
  const sy = Math.max(0, Math.floor(box.y));
  const sw = Math.max(1, Math.min(source.width - sx, Math.ceil(box.w)));
  const sh = Math.max(1, Math.min(source.height - sy, Math.ceil(box.h)));

  const out = createCanvas(sw + padPx * 2, sh + padPx * 2);
  const ctx = out.getContext('2d');
  if (!ctx) return source;
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, out.width, out.height);
  ctx.drawImage(source, sx, sy, sw, sh, padPx, padPx, sw, sh);
  return out;
}

/**
 * Produces a 2.2x upscaled, integral-image Sauvola locally-adapted crop of a specific
 * bounding box for high-precision Re-OCR of suspicious/low-confidence lines.
 * Preserves soft anti-aliased stroke edges so stacked Vietnamese diacritics stay crisp.
 */
export function buildSauvolaUpscaledCrop(
  source: HTMLCanvasElement,
  box: CropBox,
  scale = 2.2
): string {
  const padY = Math.max(8, Math.round(box.h * 0.24));
  const padX = Math.max(10, Math.round(box.h * 0.28));
  const sx = Math.max(0, Math.floor(box.x - padX));
  const sy = Math.max(0, Math.floor(box.y - padY));
  const sw = Math.max(8, Math.min(source.width - sx, Math.ceil(box.w + padX * 2)));
  const sh = Math.max(8, Math.min(source.height - sy, Math.ceil(box.h + padY * 2)));

  // Cap upscaled dimensions so Re-OCR stays fast (< 0.4s) even on wide title blocks
  const effectiveScale = Math.min(scale, 1800 / Math.max(1, sw), 640 / Math.max(1, sh));
  const dstW = Math.max(32, Math.round(sw * Math.max(1, effectiveScale)));
  const dstH = Math.max(24, Math.round(sh * Math.max(1, effectiveScale)));
  const outerPad = 24;

  const work = createCanvas(dstW, dstH);
  const wCtx = work.getContext('2d', { willReadFrequently: true });
  if (!wCtx) {
    return cropCanvasWithPadding(source, box, outerPad).toDataURL('image/png');
  }
  wCtx.imageSmoothingEnabled = true;
  wCtx.imageSmoothingQuality = 'high';
  wCtx.fillStyle = '#ffffff';
  wCtx.fillRect(0, 0, dstW, dstH);
  wCtx.drawImage(source, sx, sy, sw, sh, 0, 0, dstW, dstH);

  const imgData = wCtx.getImageData(0, 0, dstW, dstH);
  const data = imgData.data;
  const n = dstW * dstH;
  const gray = new Uint8Array(n);
  for (let i = 0, p = 0; p < n; p++, i += 4) {
    gray[p] = (0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2]) | 0;
  }

  // Gentle unsharp pass first to rescue thin diacritic dots/hooks
  const sharp = applyGentleSharpenGray(gray, dstW, dstH, 0.7);

  // Integral image & squared integral image for O(1) local mean/std Sauvola window
  const stride = dstW + 1;
  const integ = new Float64Array(stride * (dstH + 1));
  const integSq = new Float64Array(stride * (dstH + 1));

  for (let y = 1; y <= dstH; y++) {
    let rowSum = 0;
    let rowSqSum = 0;
    const srcRow = (y - 1) * dstW;
    const dstRow = y * stride;
    const prevRow = (y - 1) * stride;
    for (let x = 1; x <= dstW; x++) {
      const v = sharp[srcRow + (x - 1)];
      rowSum += v;
      rowSqSum += v * v;
      integ[dstRow + x] = integ[prevRow + x] + rowSum;
      integSq[dstRow + x] = integSq[prevRow + x] + rowSqSum;
    }
  }

  const radius = Math.max(8, Math.min(24, Math.round(dstH * 0.22)));
  const k = 0.22;
  const R = 128;

  for (let y = 0; y < dstH; y++) {
    const y1 = Math.max(0, y - radius);
    const y2 = Math.min(dstH, y + radius + 1);
    const r1 = y1 * stride;
    const r2 = y2 * stride;
    for (let x = 0; x < dstW; x++) {
      const x1 = Math.max(0, x - radius);
      const x2 = Math.min(dstW, x + radius + 1);
      const area = (x2 - x1) * (y2 - y1);
      const sum = integ[r2 + x2] - integ[r1 + x2] - integ[r2 + x1] + integ[r1 + x1];
      const sqSum = integSq[r2 + x2] - integSq[r1 + x2] - integSq[r2 + x1] + integSq[r1 + x1];
      const mean = sum / area;
      const variance = Math.max(0, sqSum / area - mean * mean);
      const std = Math.sqrt(variance);

      // Soft Sauvola threshold (keeps clean grayscale transition around stroke edges)
      const thresh = mean * (1 + k * (std / R - 1));
      const v = sharp[y * dstW + x];
      let outVal: number;
      if (v >= thresh + 14) {
        outVal = 255;
      } else if (v <= thresh - 18) {
        outVal = 0;
      } else {
        outVal = Math.round(((v - (thresh - 18)) / 32) * 255);
      }

      const idx = (y * dstW + x) * 4;
      data[idx] = outVal;
      data[idx + 1] = outVal;
      data[idx + 2] = outVal;
      data[idx + 3] = 255;
    }
  }
  wCtx.putImageData(imgData, 0, 0);

  const padded = createCanvas(dstW + outerPad * 2, dstH + outerPad * 2);
  const pCtx = padded.getContext('2d');
  if (!pCtx) return work.toDataURL('image/png');
  pCtx.fillStyle = '#ffffff';
  pCtx.fillRect(0, 0, padded.width, padded.height);
  pCtx.drawImage(work, outerPad, outerPad);
  return padded.toDataURL('image/png');
}

/**
 * Estimates header height ratio adaptively by counting horizontal text bands so
 * close-up photos of the top of an A4 page are never prematurely sliced at 46%.
 */
function estimateAdaptiveHeaderHeightRatio(ocrCanvas: HTMLCanvasElement): number {
  const w = ocrCanvas.width;
  const h = ocrCanvas.height;
  const aspect = w / Math.max(1, h);
  const baseRatio = aspect > 2.2 ? 1.0 : aspect >= 1.1 ? 0.58 : 0.48;

  const ctx = ocrCanvas.getContext('2d', { willReadFrequently: true });
  if (!ctx || aspect > 2.2) return baseRatio;

  const { data } = ctx.getImageData(0, 0, w, h);
  let inBand = false;
  let bandCount = 0;
  let bandHeightSum = 0;
  let curBandStart = 0;

  for (let y = 0; y < h; y += 2) {
    let dark = 0;
    for (let x = Math.floor(w * 0.05); x < Math.floor(w * 0.95); x += 4) {
      if (data[(y * w + x) * 4] < 165) dark++;
    }
    const hasInk = dark >= 5;
    if (hasInk && !inBand) {
      inBand = true;
      curBandStart = y;
    } else if (!hasInk && inBand) {
      inBand = false;
      const bh = y - curBandStart;
      if (bh >= 8 && bh <= h * 0.14) {
        bandCount++;
        bandHeightSum += bh;
      }
    }
  }

  // Close-up photo of A4 header typically shows only 4..12 relatively tall lines across the whole image
  if (bandCount >= 3 && bandCount <= 12) {
    const avgBandRatio = bandHeightSum / Math.max(1, bandCount) / h;
    if (avgBandRatio >= 0.032) {
      return Math.min(0.92, Math.max(baseRatio, 0.78));
    }
  }

  return baseRatio;
}

/**
 * Full upgraded preprocessing pipeline for offline OCR (PaddleOCR ONNX + Tesseract.js).
 */
export async function preprocessDocumentImage(previewUrl: string): Promise<ProcessedDocumentImages> {
  const img = await loadImageElement(previewUrl);

  // Step 1: Draw original into working canvas, auto-crop dark desk borders
  const rawCanvas = createCanvas(img.naturalWidth, img.naturalHeight);
  const rawCtx = rawCanvas.getContext('2d');
  if (!rawCtx) {
    return {
      enhancedCanvas: rawCanvas,
      ocrCanvas: rawCanvas,
      fullUrl: previewUrl,
      leftHeaderUrl: previewUrl,
      rightHeaderUrl: previewUrl,
      columnSplitRatio: 0.5,
      headerHeightRatio: 0.5,
      skewAngle: 0,
      wasAutoCropped: false,
    };
  }
  rawCtx.fillStyle = '#ffffff';
  rawCtx.fillRect(0, 0, rawCanvas.width, rawCanvas.height);
  rawCtx.drawImage(img, 0, 0);

  const bounds = detectDocumentBounds(rawCanvas);

  // Normalize resolution: keep crisp stroke detail (1450..2000px width)
  const minTargetWidth = 1450;
  const maxTargetWidth = 2000;
  let width = bounds.w;
  let height = bounds.h;
  if (width < minTargetWidth) {
    const scale = Math.min(2.2, minTargetWidth / width);
    width = Math.round(width * scale);
    height = Math.round(height * scale);
  } else if (width > maxTargetWidth) {
    const scale = maxTargetWidth / width;
    width = Math.round(width * scale);
    height = Math.round(height * scale);
  }

  let workCanvas = createCanvas(width, height);
  const workCtx = workCanvas.getContext('2d', { willReadFrequently: true });
  if (workCtx) {
    workCtx.fillStyle = '#ffffff';
    workCtx.fillRect(0, 0, width, height);
    workCtx.drawImage(rawCanvas, bounds.x, bounds.y, bounds.w, bounds.h, 0, 0, width, height);
  }

  // Step 2: Estimate & correct document tilt (auto-deskew)
  const skewAngle = estimateSkewAngle(workCanvas);
  if (skewAngle !== 0) {
    workCanvas = rotateCanvas(workCanvas, skewAngle);
  }

  // Step 3: Multi-scale local illumination / shadow removal
  const w = workCanvas.width;
  const h = workCanvas.height;
  const wCtx = workCanvas.getContext('2d', { willReadFrequently: true });
  if (!wCtx) {
    const fallbackUrl = workCanvas.toDataURL('image/png');
    return {
      enhancedCanvas: workCanvas,
      ocrCanvas: workCanvas,
      fullUrl: fallbackUrl,
      leftHeaderUrl: fallbackUrl,
      rightHeaderUrl: fallbackUrl,
      columnSplitRatio: 0.5,
      headerHeightRatio: 0.5,
      skewAngle,
      wasAutoCropped: bounds.cropped,
    };
  }

  const srcImageData = wCtx.getImageData(0, 0, w, h);
  const srcPixels = srcImageData.data;

  // Estimate smooth background illumination at 1/28 scale (handles phone camera vignettes & shadows)
  const bgW = Math.max(18, Math.round(w / 28));
  const bgH = Math.max(10, Math.round(h / 28));
  const smallCanvas = createCanvas(bgW, bgH);
  const smallCtx = smallCanvas.getContext('2d');
  const bgCanvas = createCanvas(w, h);
  const bgCtx = bgCanvas.getContext('2d', { willReadFrequently: true });

  let bgPixels: Uint8ClampedArray | null = null;
  if (smallCtx && bgCtx) {
    smallCtx.imageSmoothingEnabled = true;
    smallCtx.drawImage(workCanvas, 0, 0, bgW, bgH);
    bgCtx.imageSmoothingEnabled = true;
    bgCtx.drawImage(smallCanvas, 0, 0, w, h);
    bgPixels = bgCtx.getImageData(0, 0, w, h).data;
  }

  // Build:
  // (A) enhancedCanvas: color-neutral illumination-balanced clean image for PaddleOCR ONNX
  // (B) normalizedGray: shadow-free luminance buffer for percentile contrast stretching + sharpening
  const enhancedCanvas = createCanvas(w, h);
  const enhCtx = enhancedCanvas.getContext('2d', { willReadFrequently: true });
  const enhImageData = enhCtx ? enhCtx.createImageData(w, h) : null;
  const enhData = enhImageData?.data;

  const pixelCount = w * h;
  const normGray = new Uint8Array(pixelCount);
  const histogram = new Uint32Array(256);

  for (let i = 0, p = 0; i < srcPixels.length; i += 4, p++) {
    const r = srcPixels[i];
    const g = srcPixels[i + 1];
    const b = srcPixels[i + 2];
    const gray = 0.299 * r + 0.587 * g + 0.114 * b;

    let bgGray = 245;
    if (bgPixels) {
      bgGray = Math.max(
        40,
        0.299 * bgPixels[i] + 0.587 * bgPixels[i + 1] + 0.114 * bgPixels[i + 2]
      );
    }

    const gain = Math.min(3.2, 246 / bgGray);
    const val = Math.min(255, Math.max(0, Math.round(gray * gain)));
    normGray[p] = val;
    histogram[val]++;

    if (enhData) {
      // Gentle color-balanced illumination normalization for PaddleOCR ONNX
      // (keeps natural anti-aliased strokes and red stamp distinction without hard clipping)
      const nr = Math.min(255, Math.round(r * gain));
      const ng = Math.min(255, Math.round(g * gain));
      const nb = Math.min(255, Math.round(b * gain));
      enhData[i] = nr;
      enhData[i + 1] = ng;
      enhData[i + 2] = nb;
      enhData[i + 3] = 255;
    }
  }

  if (enhCtx && enhImageData) {
    enhCtx.putImageData(enhImageData, 0, 0);
  }

  // Adaptive percentile contrast stretching (2nd percentile ink black, 86th percentile paper white)
  let acc = 0;
  const lowTarget = pixelCount * 0.015;
  const highTarget = pixelCount * 0.84;
  let lowVal = 75;
  let highVal = 228;
  let foundLow = false;

  for (let v = 0; v < 256; v++) {
    acc += histogram[v];
    if (!foundLow && acc >= lowTarget) {
      lowVal = Math.max(40, Math.min(135, v));
      foundLow = true;
    }
    if (acc >= highTarget) {
      highVal = Math.max(lowVal + 45, Math.min(242, v));
      break;
    }
  }

  // Gentle unsharp mask on shadow-free grayscale to sharpen Vietnamese diacritics
  const sharpened = applyGentleSharpenGray(normGray, w, h, 0.55);

  const ocrCanvas = createCanvas(w, h);
  const ocrCtx = ocrCanvas.getContext('2d', { willReadFrequently: true });
  if (ocrCtx) {
    const ocrImg = ocrCtx.createImageData(w, h);
    const out = ocrImg.data;
    const span = Math.max(32, highVal - lowVal);

    for (let p = 0, i = 0; p < pixelCount; p++, i += 4) {
      const v = sharpened[p];
      let mapped: number;
      if (v >= highVal) {
        mapped = 255;
      } else if (v <= lowVal) {
        mapped = Math.max(0, Math.round(v * 0.42));
      } else {
        // S-curve contrast boost preserving diacritic edges
        const t = (v - lowVal) / span;
        const curved = t * t * (3 - 2 * t);
        mapped = Math.round(curved * 225 + 30);
      }
      out[i] = mapped;
      out[i + 1] = mapped;
      out[i + 2] = mapped;
      out[i + 3] = 255;
    }
    ocrCtx.putImageData(ocrImg, 0, 0);
  }

  const fullUrl = ocrCanvas.toDataURL('image/png');

  // Step 4: Close-up-aware header height & vertical column gutter split
  const headerHeightRatio = estimateAdaptiveHeaderHeightRatio(ocrCanvas);
  const headerHeightPx = Math.round(h * headerHeightRatio);
  const columnSplitRatio = detectHeaderColumnSplit(ocrCanvas, headerHeightPx);

  // Give generous overlap around detected gutter so neither side ever clips a trailing letter
  const leftWidth = Math.round(w * Math.min(0.62, columnSplitRatio + 0.06));
  const rightStart = Math.round(w * Math.max(0.36, columnSplitRatio - 0.05));
  const rightWidth = w - rightStart;

  const leftHeaderUrl = cropCanvasWithPadding(
    ocrCanvas,
    { x: 0, y: 0, w: leftWidth, h: headerHeightPx },
    24
  ).toDataURL('image/png');

  const rightHeaderUrl = cropCanvasWithPadding(
    ocrCanvas,
    { x: rightStart, y: 0, w: rightWidth, h: headerHeightPx },
    24
  ).toDataURL('image/png');

  return {
    enhancedCanvas,
    ocrCanvas,
    fullUrl,
    leftHeaderUrl,
    rightHeaderUrl,
    columnSplitRatio,
    headerHeightRatio,
    skewAngle,
    wasAutoCropped: bounds.cropped,
  };
}
