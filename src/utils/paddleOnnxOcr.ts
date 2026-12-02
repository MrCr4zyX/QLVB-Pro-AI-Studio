/**
 * Lazy-loaded PaddleOCR + ONNX Runtime Web engine for browser/PWA/WebView offline OCR.
 *
 * Uses:
 * - PP-OCRv3 DB-Net Text Detection ONNX (~2.4 MB, dynamic input HxW multiples of 32)
 * - PP-OCRv5 Latin Text Recognition ONNX (~7.8 MB, fixed height=48, dynamic width, 504 CTC classes)
 * - Browser Cache API ('qlvb-paddle-ocr-v1') so models are downloaded once and reused 100% offline.
 * - Single-threaded SIMD WASM (no SharedArrayBuffer / COOP / COEP requirement — safe on GitHub Pages & Android WebView).
 */

import type * as OrtNamespace from 'onnxruntime-web';
import { cropCanvasWithPadding, type CropBox } from './ocrImageProcessor';

export type DocumentRegion = 'left-header' | 'right-header' | 'title-summary' | 'body';

export interface PaddleTextBox {
  x: number;
  y: number;
  w: number;
  h: number;
  score: number;
  text: string;
  recConfidence: number;
  region: DocumentRegion;
}

export interface DocumentZoneBounds {
  leftHeader?: CropBox;
  rightHeader?: CropBox;
  titleSummary?: CropBox;
}

export interface PaddleOcrResult {
  boxes: PaddleTextBox[];
  leftHeaderText: string;
  rightHeaderText: string;
  titleSummaryText: string;
  fullText: string;
  /** Clean vertically-stacked line strips cropped from ocrCanvas using PaddleOCR DB-Net boxes */
  leftStripDataUrl: string | null;
  rightStripDataUrl: string | null;
  titleStripDataUrl: string | null;
  bodyStripDataUrl: string | null;
  /** Exact coordinate union boxes for targeted 2.2x Sauvola Re-OCR on suspicious/missing fields */
  zoneBounds: DocumentZoneBounds;
  /** Low-confidence boxes in key header/title zones eligible for targeted Re-OCR */
  suspiciousBoxes: PaddleTextBox[];
  avgConfidence: number;
  usedCache: boolean;
}

export interface PaddleOcrOptions {
  signal?: AbortSignal;
  onProgress?: (statusText: string) => void;
  columnSplitRatio?: number;
  headerHeightRatio?: number;
}

const CACHE_NAME = 'qlvb-paddle-ocr-v1';
const ORT_WASM_CDN = 'https://cdn.jsdelivr.net/npm/onnxruntime-web@1.31.1/dist/';
const ORT_WASM_BINARY_URL = `${ORT_WASM_CDN}ort-wasm-simd-threaded.wasm`;

const MODEL_URLS = {
  det: 'https://huggingface.co/monkt/paddleocr-onnx/resolve/main/detection/v3/det.onnx',
  rec: 'https://huggingface.co/monkt/paddleocr-onnx/resolve/main/languages/latin/rec.onnx',
  dict: 'https://huggingface.co/monkt/paddleocr-onnx/resolve/main/languages/latin/dict.txt',
} as const;

interface PaddleRuntimeState {
  ort: typeof OrtNamespace;
  detSession: OrtNamespace.InferenceSession;
  recSession: OrtNamespace.InferenceSession;
  dictChars: string[];
  usedCache: boolean;
}

let cachedRuntimePromise: Promise<PaddleRuntimeState> | null = null;

function checkAborted(signal?: AbortSignal) {
  if (signal?.aborted) {
    throw new DOMException('Aborted', 'AbortError');
  }
}

async function fetchWithCache(
  url: string,
  label: string,
  options?: { signal?: AbortSignal; onProgress?: (text: string) => void; contentType?: string }
): Promise<{ buffer: ArrayBuffer; fromCache: boolean }> {
  checkAborted(options?.signal);

  if (typeof caches !== 'undefined') {
    try {
      const cache = await caches.open(CACHE_NAME);
      const hit = await cache.match(url);
      if (hit && hit.ok) {
        const buffer = await hit.arrayBuffer();
        if (buffer.byteLength > 0) {
          return { buffer, fromCache: true };
        }
      }
    } catch {
      // Cache API unavailable (e.g. opaque origin / private mode)
    }
  }

  if (typeof navigator !== 'undefined' && navigator.onLine === false) {
    throw new Error('Bộ lõi PaddleOCR ONNX chưa được lưu sẵn trên máy khi ngoại tuyến.');
  }

  options?.onProgress?.(`Đang tải ${label} (lưu sẵn offline cho lần sau)...`);
  const response = await fetch(url, {
    mode: 'cors',
    signal: options?.signal,
  });

  if (!response.ok) {
    throw new Error(`Không thể tải ${label} (HTTP ${response.status}).`);
  }

  const totalBytes = Number(response.headers.get('content-length') || 0);
  let buffer: ArrayBuffer;

  if (response.body && totalBytes > 0 && options?.onProgress) {
    const reader = response.body.getReader();
    const chunks: Uint8Array[] = [];
    let received = 0;
    let lastPct = -1;

    while (true) {
      checkAborted(options.signal);
      const { done, value } = await reader.read();
      if (done) break;
      if (value) {
        chunks.push(value);
        received += value.byteLength;
        const pct = Math.min(100, Math.round((received / totalBytes) * 100));
        if (pct >= lastPct + 10 || pct === 100) {
          lastPct = pct;
          options.onProgress(`Đang tải ${label} (${pct}%)...`);
        }
      }
    }

    const merged = new Uint8Array(received);
    let offset = 0;
    for (const chunk of chunks) {
      merged.set(chunk, offset);
      offset += chunk.byteLength;
    }
    buffer = merged.buffer;
  } else {
    buffer = await response.arrayBuffer();
  }

  if (typeof caches !== 'undefined' && buffer.byteLength > 0) {
    try {
      const cache = await caches.open(CACHE_NAME);
      await cache.put(
        url,
        new Response(buffer.slice(0), {
          status: 200,
          headers: { 'Content-Type': options?.contentType || 'application/octet-stream' },
        })
      );
      // Politely request persistent storage so browser won't evict offline OCR cache under pressure
      if (typeof navigator !== 'undefined' && navigator.storage?.persist) {
        navigator.storage.persist().catch(() => {});
      }
    } catch {
      // Non-fatal if storage quota is full
    }
  }

  return { buffer, fromCache: false };
}

async function getOrInitPaddleRuntime(
  options?: PaddleOcrOptions
): Promise<PaddleRuntimeState> {
  if (cachedRuntimePromise) {
    return cachedRuntimePromise;
  }

  const initPromise = (async (): Promise<PaddleRuntimeState> => {
    checkAborted(options?.signal);
    options?.onProgress?.('Đang khởi tạo ONNX Runtime & PaddleOCR...');

    const ort = await import('onnxruntime-web/wasm');
    // Force single-threaded SIMD WASM so it runs reliably without COOP/COEP SharedArrayBuffer headers
    ort.env.wasm.numThreads = 1;
    ort.env.wasm.simd = true;
    ort.env.wasm.wasmPaths = ORT_WASM_CDN;
    ort.env.logLevel = 'error';

    // Download & permanently cache WASM binary + PaddleOCR models on first scan for 100% offline reuse
    const [wasmRes, detRes, recRes, dictRes] = await Promise.all([
      fetchWithCache(ORT_WASM_BINARY_URL, 'lõi ONNX WASM', {
        ...options,
        contentType: 'application/wasm',
      }).catch(() => null),
      fetchWithCache(MODEL_URLS.det, 'PaddleOCR phát hiện khung chữ (2.4 MB)', options),
      fetchWithCache(MODEL_URLS.rec, 'PaddleOCR nhận diện ký tự (7.8 MB)', options),
      fetchWithCache(MODEL_URLS.dict, 'từ điển PaddleOCR', options),
    ]);

    if (wasmRes && wasmRes.buffer.byteLength > 0) {
      ort.env.wasm.wasmBinary = new Uint8Array(wasmRes.buffer);
    }

    checkAborted(options?.signal);
    options?.onProgress?.('Đang khởi động lõi OCR Kép...');

    const sessionOpts: OrtNamespace.InferenceSession.SessionOptions = {
      executionProviders: ['wasm'],
      graphOptimizationLevel: 'all',
    };

    const [detSession, recSession] = await Promise.all([
      ort.InferenceSession.create(new Uint8Array(detRes.buffer), sessionOpts),
      ort.InferenceSession.create(new Uint8Array(recRes.buffer), sessionOpts),
    ]);

    const dictText = new TextDecoder('utf-8').decode(dictRes.buffer);
    const trimmedLines = dictText.replace(/\r?\n$/, '').split(/\r?\n/);
    // PaddleOCR CTC convention: index 0 = blank, 1..N = dict lines, N+1 = space
    const dictChars = ['', ...trimmedLines, ' '];

    return {
      ort: ort as unknown as typeof OrtNamespace,
      detSession,
      recSession,
      dictChars,
      usedCache: Boolean(wasmRes?.fromCache) && detRes.fromCache && recRes.fromCache,
    };
  })();

  cachedRuntimePromise = initPromise;
  try {
    return await initPromise;
  } catch (err) {
    cachedRuntimePromise = null;
    throw err;
  }
}

interface RawDetBox {
  x: number;
  y: number;
  w: number;
  h: number;
  score: number;
}

/**
 * Runs PP-OCRv3 DB-Net text detection on `canvas` and extracts tight bounding boxes
 * via fast pure-TypeScript connected components (zero OpenCV dependency).
 */
async function detectTextBoxes(
  runtime: PaddleRuntimeState,
  canvas: HTMLCanvasElement,
  signal?: AbortSignal
): Promise<RawDetBox[]> {
  checkAborted(signal);

  const srcW = canvas.width;
  const srcH = canvas.height;
  const maxSide = 960;
  let ratio = 1;
  if (Math.max(srcW, srcH) > maxSide) {
    ratio = maxSide / Math.max(srcW, srcH);
  }

  // DB-Net requires height & width to be multiples of 32
  const resizeW = Math.max(64, Math.round((srcW * ratio) / 32) * 32);
  const resizeH = Math.max(64, Math.round((srcH * ratio) / 32) * 32);

  const detCanvas = document.createElement('canvas');
  detCanvas.width = resizeW;
  detCanvas.height = resizeH;
  const ctx = detCanvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return [];
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, resizeW, resizeH);
  ctx.drawImage(canvas, 0, 0, resizeW, resizeH);

  const { data } = ctx.getImageData(0, 0, resizeW, resizeH);
  const hw = resizeW * resizeH;
  const inputData = new Float32Array(3 * hw);

  // Standard PaddleOCR DBNet normalization (ImageNet mean/std, BGR order as trained in PaddleOCR)
  const meanB = 0.406;
  const meanG = 0.456;
  const meanR = 0.485;
  const stdB = 0.225;
  const stdG = 0.224;
  const stdR = 0.229;

  for (let i = 0, p = 0; p < hw; p++, i += 4) {
    const r = data[i] / 255;
    const g = data[i + 1] / 255;
    const b = data[i + 2] / 255;
    inputData[p] = (b - meanB) / stdB;
    inputData[hw + p] = (g - meanG) / stdG;
    inputData[2 * hw + p] = (r - meanR) / stdR;
  }

  const inputName = runtime.detSession.inputNames[0];
  const outputName = runtime.detSession.outputNames[0];
  const inputTensor = new runtime.ort.Tensor('float32', inputData, [1, 3, resizeH, resizeW]);

  let probMap: Float32Array;
  let outH = resizeH;
  let outW = resizeW;
  try {
    const results = await runtime.detSession.run({ [inputName]: inputTensor });
    const outTensor = results[outputName];
    probMap = outTensor.data as Float32Array;
    if (outTensor.dims.length === 4) {
      outH = Number(outTensor.dims[2]);
      outW = Number(outTensor.dims[3]);
    }
    outTensor.dispose?.();
  } finally {
    inputTensor.dispose?.();
  }

  checkAborted(signal);

  // Pure-TS 2D Connected Component Labeling on thresholded probability map
  const binThresh = 0.28;
  const minBoxScore = 0.48;
  const totalPixels = outW * outH;
  const visited = new Uint8Array(totalPixels);
  const stack = new Int32Array(totalPixels);

  const scaleX = srcW / outW;
  const scaleY = srcH / outH;
  const boxes: RawDetBox[] = [];

  for (let y = 0; y < outH; y++) {
    const rowOff = y * outW;
    for (let x = 0; x < outW; x++) {
      const startIdx = rowOff + x;
      if (visited[startIdx] || probMap[startIdx] < binThresh) continue;

      let top = 0;
      stack[top++] = startIdx;
      visited[startIdx] = 1;

      let minX = x;
      let maxX = x;
      let minY = y;
      let maxY = y;
      let count = 0;
      let probSum = 0;

      while (top > 0) {
        const idx = stack[--top];
        const cy = (idx / outW) | 0;
        const cx = idx - cy * outW;
        count++;
        probSum += probMap[idx];

        if (cx < minX) minX = cx;
        if (cx > maxX) maxX = cx;
        if (cy < minY) minY = cy;
        if (cy > maxY) maxY = cy;

        // 4-neighbor connectivity
        if (cx > 0) {
          const n = idx - 1;
          if (!visited[n] && probMap[n] >= binThresh) {
            visited[n] = 1;
            stack[top++] = n;
          }
        }
        if (cx + 1 < outW) {
          const n = idx + 1;
          if (!visited[n] && probMap[n] >= binThresh) {
            visited[n] = 1;
            stack[top++] = n;
          }
        }
        if (cy > 0) {
          const n = idx - outW;
          if (!visited[n] && probMap[n] >= binThresh) {
            visited[n] = 1;
            stack[top++] = n;
          }
        }
        if (cy + 1 < outH) {
          const n = idx + outW;
          if (!visited[n] && probMap[n] >= binThresh) {
            visited[n] = 1;
            stack[top++] = n;
          }
        }
      }

      const rawW = maxX - minX + 1;
      const rawH = maxY - minY + 1;
      if (count < 12 || rawW < 4 || rawH < 3) continue;

      const avgScore = probSum / count;
      if (avgScore < minBoxScore) continue;

      // DB-Net shrinks text kernels during training; expand box outward proportionally (unclip)
      // Extra vertical headroom ensures Vietnamese diacritics (Ấ, ệ, ợ, ữ) are never clipped
      const expandY = Math.max(2, rawH * 0.42);
      const expandX = Math.max(3, rawH * 0.32);

      const ex1 = Math.max(0, (minX - expandX) * scaleX);
      const ey1 = Math.max(0, (minY - expandY) * scaleY);
      const ex2 = Math.min(srcW, (maxX + 1 + expandX) * scaleX);
      const ey2 = Math.min(srcH, (maxY + 1 + expandY) * scaleY);

      const bw = ex2 - ex1;
      const bh = ey2 - ey1;
      if (bw < 14 || bh < 10) continue;
      // Ignore giant page-border artifacts or vertical rules
      if (bh > srcH * 0.25 && bw > srcW * 0.7) continue;

      boxes.push({
        x: ex1,
        y: ey1,
        w: bw,
        h: bh,
        score: avgScore,
      });
    }
  }

  return mergeAdjacentLineFragments(boxes, srcW);
}

/**
 * Merges fragmented horizontal text boxes that belong to the same text line
 * WITHOUT bridging across the 2-column header gap.
 */
function mergeAdjacentLineFragments(boxes: RawDetBox[], pageWidth: number): RawDetBox[] {
  if (boxes.length <= 1) return boxes;

  const sorted = [...boxes].sort((a, b) => a.y - b.y || a.x - b.x);
  const merged: RawDetBox[] = [];

  for (const box of sorted) {
    let attached = false;
    for (let i = merged.length - 1; i >= 0; i--) {
      const m = merged[i];
      const yOverlap = Math.min(m.y + m.h, box.y + box.h) - Math.max(m.y, box.y);
      const minH = Math.min(m.h, box.h);
      const maxH = Math.max(m.h, box.h);
      // Must share >55% vertical overlap and similar line height
      if (yOverlap > minH * 0.55 && maxH <= minH * 1.8) {
        const left = m.x <= box.x ? m : box;
        const right = m.x <= box.x ? box : m;
        const gapX = right.x - (left.x + left.w);
        // Merge only tight intra-line word gaps (never bridge wide 2-column gutters!)
        const maxAllowedGap = Math.min(pageWidth * 0.045, Math.max(left.h, right.h) * 1.35);
        if (gapX <= maxAllowedGap && gapX >= -minH * 0.5) {
          const nx1 = Math.min(m.x, box.x);
          const ny1 = Math.min(m.y, box.y);
          const nx2 = Math.max(m.x + m.w, box.x + box.w);
          const ny2 = Math.max(m.y + m.h, box.y + box.h);
          merged[i] = {
            x: nx1,
            y: ny1,
            w: nx2 - nx1,
            h: ny2 - ny1,
            score: Math.max(m.score, box.score),
          };
          attached = true;
          break;
        }
      }
    }
    if (!attached) {
      merged.push({ ...box });
    }
  }

  return merged;
}

/**
 * Recognizes a single cropped text line using PP-OCRv5 Latin ONNX (input height = 48).
 */
async function recognizeLineBox(
  runtime: PaddleRuntimeState,
  sourceCanvas: HTMLCanvasElement,
  box: RawDetBox
): Promise<{ text: string; confidence: number }> {
  const targetH = 48;
  const aspect = box.w / Math.max(1, box.h);
  const targetW = Math.max(32, Math.min(640, Math.round(targetH * aspect)));

  const lineCanvas = document.createElement('canvas');
  lineCanvas.width = targetW;
  lineCanvas.height = targetH;
  const ctx = lineCanvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return { text: '', confidence: 0 };

  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, targetW, targetH);
  ctx.drawImage(sourceCanvas, box.x, box.y, box.w, box.h, 0, 0, targetW, targetH);

  const { data } = ctx.getImageData(0, 0, targetW, targetH);
  const hw = targetW * targetH;
  const inputData = new Float32Array(3 * hw);

  // PaddleOCR Rec normalization: (pixel / 255 - 0.5) / 0.5 in BGR order
  for (let i = 0, p = 0; p < hw; p++, i += 4) {
    inputData[p] = (data[i + 2] / 255 - 0.5) / 0.5;
    inputData[hw + p] = (data[i + 1] / 255 - 0.5) / 0.5;
    inputData[2 * hw + p] = (data[i] / 255 - 0.5) / 0.5;
  }

  const inputName = runtime.recSession.inputNames[0];
  const outputName = runtime.recSession.outputNames[0];
  const inputTensor = new runtime.ort.Tensor('float32', inputData, [1, 3, targetH, targetW]);

  try {
    const results = await runtime.recSession.run({ [inputName]: inputTensor });
    const outTensor = results[outputName];
    const probs = outTensor.data as Float32Array;
    const seqLen = Number(outTensor.dims[1] || 0);
    const numClasses = Number(outTensor.dims[2] || 0);

    let text = '';
    let prevIdx = -1;
    let confSum = 0;
    let charCount = 0;

    for (let t = 0; t < seqLen; t++) {
      const offset = t * numClasses;
      let maxIdx = 0;
      let maxVal = probs[offset];
      for (let c = 1; c < numClasses; c++) {
        const v = probs[offset + c];
        if (v > maxVal) {
          maxVal = v;
          maxIdx = c;
        }
      }

      if (maxIdx !== 0 && maxIdx !== prevIdx) {
        const ch = runtime.dictChars[maxIdx] ?? '';
        if (ch) {
          text += ch;
          confSum += maxVal;
          charCount++;
        }
      }
      prevIdx = maxIdx;
    }

    outTensor.dispose?.();
    return {
      text: text.replace(/\s+/g, ' ').trim(),
      confidence: charCount > 0 ? confSum / charCount : 0,
    };
  } finally {
    inputTensor.dispose?.();
  }
}

/**
 * Sorts boxes in natural reading order (top-to-bottom rows, left-to-right within same row).
 */
function sortBoxesReadingOrder<T extends { x: number; y: number; h: number }>(boxes: T[]): T[] {
  return [...boxes].sort((a, b) => {
    const rowTolerance = Math.min(a.h, b.h) * 0.55;
    if (Math.abs(a.y - b.y) <= rowTolerance) {
      return a.x - b.x;
    }
    return a.y - b.y;
  });
}

/**
 * Joins recognized boxes into clean multi-line text, placing same-row boxes on the same line.
 */
function boxesToLinesText(boxes: PaddleTextBox[]): string {
  const ordered = sortBoxesReadingOrder(boxes.filter((b) => b.text.length > 0));
  if (ordered.length === 0) return '';

  const rows: PaddleTextBox[][] = [];
  for (const box of ordered) {
    const lastRow = rows[rows.length - 1];
    if (lastRow) {
      const ref = lastRow[0];
      const yOverlap = Math.min(ref.y + ref.h, box.y + box.h) - Math.max(ref.y, box.y);
      if (yOverlap > Math.min(ref.h, box.h) * 0.45) {
        lastRow.push(box);
        continue;
      }
    }
    rows.push([box]);
  }

  return rows
    .map((row) =>
      row
        .sort((a, b) => a.x - b.x)
        .map((b) => b.text)
        .join(' ')
        .trim()
    )
    .filter(Boolean)
    .join('\n');
}

/**
 * Builds a crisp single-column vertical strip image from PaddleOCR-detected text boxes
 * cropped out of `ocrCanvas`. Eliminates desk borders, cross-column bleed, and horizontal rules
 * so Tesseract.js `vie` reads full Vietnamese stacked diacritics with far higher accuracy.
 */
function buildStripDataUrlFromBoxes(
  ocrCanvas: HTMLCanvasElement,
  boxes: RawDetBox[],
  maxBoxes = 16
): string | null {
  if (boxes.length === 0) return null;

  // Group boxes into clean visual lines first, then compute the tight bounding rect per visual line
  const ordered = sortBoxesReadingOrder(boxes).slice(0, maxBoxes);
  const lineRects: Array<{ x: number; y: number; w: number; h: number }> = [];

  for (const b of ordered) {
    const prev = lineRects[lineRects.length - 1];
    if (prev) {
      const yOverlap = Math.min(prev.y + prev.h, b.y + b.h) - Math.max(prev.y, b.y);
      if (yOverlap > Math.min(prev.h, b.h) * 0.48) {
        const nx1 = Math.min(prev.x, b.x);
        const ny1 = Math.min(prev.y, b.y);
        const nx2 = Math.max(prev.x + prev.w, b.x + b.w);
        const ny2 = Math.max(prev.y + prev.h, b.y + b.h);
        prev.x = nx1;
        prev.y = ny1;
        prev.w = nx2 - nx1;
        prev.h = ny2 - ny1;
        continue;
      }
    }
    lineRects.push({ x: b.x, y: b.y, w: b.w, h: b.h });
  }

  if (lineRects.length === 0) return null;

  const crops = lineRects.map((rect) => {
    // Expand crop slightly for Vietnamese ascenders/descenders and stacked tone marks
    const padY = Math.max(4, Math.round(rect.h * 0.14));
    const padX = Math.max(6, Math.round(rect.h * 0.18));
    return cropCanvasWithPadding(
      ocrCanvas,
      {
        x: Math.max(0, rect.x - padX),
        y: Math.max(0, rect.y - padY),
        w: rect.w + padX * 2,
        h: rect.h + padY * 2,
      },
      6
    );
  });

  const outerPad = 24;
  const lineGap = 16;
  const stripWidth = Math.max(...crops.map((c) => c.width)) + outerPad * 2;
  const stripHeight =
    crops.reduce((sum, c) => sum + c.height, 0) + lineGap * (crops.length - 1) + outerPad * 2;

  const strip = document.createElement('canvas');
  strip.width = stripWidth;
  strip.height = stripHeight;
  const ctx = strip.getContext('2d');
  if (!ctx) return null;

  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, stripWidth, stripHeight);

  let curY = outerPad;
  for (const crop of crops) {
    ctx.drawImage(crop, outerPad, curY);
    curY += crop.height + lineGap;
  }

  return strip.toDataURL('image/png');
}

function unionBoxes(boxes: Array<{ x: number; y: number; w: number; h: number }>): CropBox | undefined {
  if (boxes.length === 0) return undefined;
  let minX = boxes[0].x;
  let minY = boxes[0].y;
  let maxX = boxes[0].x + boxes[0].w;
  let maxY = boxes[0].y + boxes[0].h;
  for (let i = 1; i < boxes.length; i++) {
    const b = boxes[i];
    if (b.x < minX) minX = b.x;
    if (b.y < minY) minY = b.y;
    if (b.x + b.w > maxX) maxX = b.x + b.w;
    if (b.y + b.h > maxY) maxY = b.y + b.h;
  }
  return { x: minX, y: minY, w: maxX - minX, h: maxY - minY };
}

/**
 * Dynamic coordinate-based Nghị định 30 layout analyzer.
 * Works accurately on both full A4 scans AND tight close-up smartphone shots of the document top:
 * 1) Finds actual content-relative horizontal bounds [minX..maxX] (immune to off-center framing).
 * 2) Detects the exact 2-column vertical gutter X with minimum box crossings and maximum inter-column clearance.
 * 3) Detects paired 2-column rows to compute the true dynamic header floor (never slicing close-up V/v lines at 46%).
 * 4) Separates centered heading/summary blocks ('title-summary') from Left/Right header and body lines.
 */
function analyzeDocumentLayoutByCoordinates(
  rawBoxes: RawDetBox[],
  pageW: number,
  pageH: number,
  fallbackSplitRatio = 0.48,
  fallbackHeaderRatio = 0.56
): Array<RawDetBox & { region: DocumentRegion }> {
  if (rawBoxes.length === 0) return [];

  const heights = rawBoxes.map((b) => b.h).sort((a, b) => a - b);
  const medianH = heights[Math.floor(heights.length * 0.5)] || 24;

  // Content-relative horizontal bounds (handles off-center close-up framing)
  const contentMinX = Math.min(...rawBoxes.map((b) => b.x));
  const contentMaxX = Math.max(...rawBoxes.map((b) => b.x + b.w));
  const contentW = Math.max(pageW * 0.45, contentMaxX - contentMinX);
  const contentMidX = contentMinX + contentW * 0.5;

  // Step 1: Dynamic 2-column gutter search using upper non-full-width boxes
  const upperCandidateBoxes = rawBoxes.filter(
    (b) => b.y <= pageH * Math.max(0.68, fallbackHeaderRatio) && b.w < contentW * 0.54
  );

  let splitX = pageW * fallbackSplitRatio;
  if (upperCandidateBoxes.length >= 3) {
    const searchStart = contentMinX + contentW * 0.34;
    const searchEnd = contentMinX + contentW * 0.62;
    const steps = 28;
    let bestScore = Number.NEGATIVE_INFINITY;
    let bestSplit = splitX;

    for (let s = 0; s <= steps; s++) {
      const candX = searchStart + ((searchEnd - searchStart) * s) / steps;
      let crossings = 0;
      let leftCount = 0;
      let rightCount = 0;
      let maxLeftEdge = contentMinX;
      let minRightEdge = contentMaxX;

      for (const b of upperCandidateBoxes) {
        const bRight = b.x + b.w;
        if (b.x < candX - 4 && bRight > candX + 4) {
          crossings++;
        } else if (bRight <= candX + 4) {
          leftCount++;
          if (bRight > maxLeftEdge) maxLeftEdge = bRight;
        } else {
          rightCount++;
          if (b.x < minRightEdge) minRightEdge = b.x;
        }
      }

      if (leftCount === 0 || rightCount === 0) continue;
      const clearance = Math.max(0, minRightEdge - maxLeftEdge) / contentW;
      const balance = Math.min(leftCount, rightCount) / Math.max(1, leftCount + rightCount);
      const centerPreference = 1 - Math.abs((candX - contentMinX) / contentW - 0.47);
      const score = balance * 3.0 + clearance * 4.5 + centerPreference * 0.6 - crossings * 5.0;

      if (score > bestScore) {
        bestScore = score;
        bestSplit = candX;
      }
    }

    if (bestScore > 0) {
      splitX = bestSplit;
    }
  }

  // Step 2: Detect actual paired 2-column header rows (left box + right box on same visual row)
  const ordered = sortBoxesReadingOrder(rawBoxes);
  let twoColFloorY = 0;
  let twoColRowCount = 0;

  for (let i = 0; i < ordered.length; i++) {
    const a = ordered[i];
    if (a.w >= contentW * 0.56) continue;
    const aCenter = a.x + a.w / 2;
    for (let j = i + 1; j < ordered.length; j++) {
      const b = ordered[j];
      if (b.y > a.y + Math.max(a.h, medianH) * 1.4) break;
      if (b.w >= contentW * 0.56) continue;
      const yOverlap = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
      if (yOverlap <= Math.min(a.h, b.h) * 0.25) continue;

      const bCenter = b.x + b.w / 2;
      const onOppositeSides =
        (aCenter < splitX && bCenter > splitX) || (bCenter < splitX && aCenter > splitX);
      if (onOppositeSides) {
        const rowBottom = Math.max(a.y + a.h, b.y + b.h);
        if (rowBottom > twoColFloorY) twoColFloorY = rowBottom;
        twoColRowCount++;
      }
    }
  }

  // Compute dynamic header floor:
  // - If paired 2-column rows were detected, allow generous headroom below the last paired row
  //   for right-hand date line & left-hand "V/v ..." summary (stops automatically before centered heading/wide body!).
  // - Otherwise use adaptive fallback header ratio.
  const dynamicHeaderFloorY =
    twoColRowCount >= 1
      ? Math.max(twoColFloorY + medianH * 3.8, pageH * Math.min(fallbackHeaderRatio, 0.45))
      : pageH * fallbackHeaderRatio;

  // Step 3: Find the first wide/centered heading or full-width body start below the 2-column top
  let firstCenteredOrBodyY = Number.POSITIVE_INFINITY;
  for (const b of ordered) {
    if (b.y < twoColFloorY - medianH * 0.5) continue;
    const bCenter = b.x + b.w / 2;
    const crossesSplit = b.x < splitX - contentW * 0.04 && b.x + b.w > splitX + contentW * 0.04;
    const isCenteredShortHeading =
      Math.abs(bCenter - contentMidX) <= contentW * 0.14 &&
      b.y >= Math.max(twoColFloorY + medianH * 0.35, pageH * 0.16) &&
      (crossesSplit || b.h >= medianH * 1.12);
    const isWideFullLine = b.w >= contentW * 0.62 && crossesSplit;

    if (isCenteredShortHeading || isWideFullLine) {
      firstCenteredOrBodyY = b.y;
      break;
    }
  }

  const effectiveHeaderBottomY = Math.min(
    Math.max(twoColFloorY + medianH * 0.4, firstCenteredOrBodyY - medianH * 0.25),
    dynamicHeaderFloorY
  );

  // Step 4: Tag each box precisely into 'left-header' | 'right-header' | 'title-summary' | 'body'
  const titleSummaryLimitY =
    firstCenteredOrBodyY < Number.POSITIVE_INFINITY
      ? firstCenteredOrBodyY + medianH * 8.5
      : effectiveHeaderBottomY + medianH * 7.5;

  return ordered.map((b) => {
    const centerX = b.x + b.w / 2;
    const centerY = b.y + b.h / 2;
    const crossesSplit = b.x < splitX - contentW * 0.05 && b.x + b.w > splitX + contentW * 0.05;
    const isWide = b.w > contentW * 0.56 && crossesSplit;

    // Header 2-column zone (Agency, Số/Ký hiệu, V/v on Left; Quốc hiệu, Địa danh ngày tháng on Right)
    if (centerY <= effectiveHeaderBottomY && !isWide) {
      return {
        ...b,
        region: centerX <= splitX ? 'left-header' : 'right-header',
      };
    }

    // Immediate centered heading + Trích yếu zone directly underneath the 2-column header
    const isCenteredBand =
      Math.abs(centerX - contentMidX) <= contentW * 0.22 ||
      (crossesSplit && b.w <= contentW * 0.88);
    if (centerY <= titleSummaryLimitY && (isCenteredBand || b.h >= medianH * 1.08)) {
      return {
        ...b,
        region: 'title-summary',
      };
    }

    // For close-up shots where V/v extends slightly below effectiveHeaderBottomY on the left margin
    if (
      centerY <= effectiveHeaderBottomY + medianH * 3.2 &&
      !crossesSplit &&
      b.x + b.w <= splitX + contentW * 0.08
    ) {
      return {
        ...b,
        region: 'left-header',
      };
    }

    return {
      ...b,
      region: 'body',
    };
  });
}

/**
 * Executes PaddleOCR ONNX (DB-Net Detection + PP-OCRv5 Latin Recognition) with dynamic
 * coordinate-based 2-column Nghị định 30 layout analysis, returning clean region strips
 * and exact bounding boxes for targeted 2.2x Sauvola Re-OCR.
 */
export async function runPaddleOnnxOcr(
  enhancedCanvas: HTMLCanvasElement,
  ocrCanvas: HTMLCanvasElement,
  options: PaddleOcrOptions = {}
): Promise<PaddleOcrResult | null> {
  checkAborted(options.signal);

  const runtime = await getOrInitPaddleRuntime(options);
  checkAborted(options.signal);

  options.onProgress?.('OCR Kép: Đang định vị tọa độ 2 góc đầu trang & khung chữ...');
  const rawBoxes = await detectTextBoxes(runtime, enhancedCanvas, options.signal);

  if (rawBoxes.length === 0) {
    return null;
  }

  const pageW = enhancedCanvas.width;
  const pageH = enhancedCanvas.height;

  const classified = analyzeDocumentLayoutByCoordinates(
    rawBoxes,
    pageW,
    pageH,
    options.columnSplitRatio ?? 0.48,
    options.headerHeightRatio ?? 0.58
  );

  const leftRaw = sortBoxesReadingOrder(classified.filter((b) => b.region === 'left-header'));
  const rightRaw = sortBoxesReadingOrder(classified.filter((b) => b.region === 'right-header'));
  const titleRaw = sortBoxesReadingOrder(classified.filter((b) => b.region === 'title-summary'));
  const bodyRaw = sortBoxesReadingOrder(classified.filter((b) => b.region === 'body')).slice(0, 10);

  const boxesToRecognize = [...leftRaw, ...rightRaw, ...titleRaw, ...bodyRaw].slice(0, 36);
  const recognizedBoxes: PaddleTextBox[] = [];

  for (let i = 0; i < boxesToRecognize.length; i++) {
    checkAborted(options.signal);
    if (i === 0 || (i + 1) % 5 === 0 || i === boxesToRecognize.length - 1) {
      const pct = Math.round(((i + 1) / boxesToRecognize.length) * 100);
      options.onProgress?.(`OCR Kép: Đang đọc bố cục tọa độ & ký tự (${pct}%)...`);
    }
    const b = boxesToRecognize[i];
    const rec = await recognizeLineBox(runtime, enhancedCanvas, b);
    recognizedBoxes.push({
      x: b.x,
      y: b.y,
      w: b.w,
      h: b.h,
      score: b.score,
      text: rec.text,
      recConfidence: rec.confidence,
      region: b.region,
    });
  }

  const leftBoxes = recognizedBoxes.filter((b) => b.region === 'left-header');
  const rightBoxes = recognizedBoxes.filter((b) => b.region === 'right-header');
  const titleBoxes = recognizedBoxes.filter((b) => b.region === 'title-summary');
  const bodyBoxes = recognizedBoxes.filter((b) => b.region === 'body');

  const leftHeaderText = boxesToLinesText(leftBoxes);
  const rightHeaderText = boxesToLinesText(rightBoxes);
  const titleSummaryText = boxesToLinesText(titleBoxes);
  const fullText = [leftHeaderText, rightHeaderText, titleSummaryText, boxesToLinesText(bodyBoxes)]
    .filter(Boolean)
    .join('\n');

  const validConfs = recognizedBoxes.filter((b) => b.text.length > 0).map((b) => b.recConfidence);
  const avgConfidence =
    validConfs.length > 0
      ? validConfs.reduce((a, b) => a + b, 0) / validConfs.length
      : 0;

  // Identify suspicious / low-confidence boxes in key header & title zones for targeted Re-OCR
  const suspiciousBoxes = recognizedBoxes
    .filter(
      (b) =>
        b.region !== 'body' &&
        (b.recConfidence < 0.78 || b.text.length === 0 || /[|~_^\\]/.test(b.text))
    )
    .slice(0, 6);

  // Build ultra-clean cropped strips from coordinate-classified DB-Net boxes for Tesseract.js `vie`
  const leftStripDataUrl = buildStripDataUrlFromBoxes(ocrCanvas, leftRaw, 16);
  const rightStripDataUrl = buildStripDataUrlFromBoxes(ocrCanvas, rightRaw, 10);
  const titleStripDataUrl = buildStripDataUrlFromBoxes(ocrCanvas, titleRaw, 10);
  const bodyStripDataUrl = buildStripDataUrlFromBoxes(ocrCanvas, [...titleRaw, ...bodyRaw], 14);

  const zoneBounds: DocumentZoneBounds = {
    leftHeader: unionBoxes(leftRaw),
    rightHeader: unionBoxes(rightRaw),
    titleSummary: unionBoxes(titleRaw),
  };

  return {
    boxes: recognizedBoxes,
    leftHeaderText,
    rightHeaderText,
    titleSummaryText,
    fullText,
    leftStripDataUrl,
    rightStripDataUrl,
    titleStripDataUrl,
    bodyStripDataUrl,
    zoneBounds,
    suspiciousBoxes,
    avgConfidence,
    usedCache: runtime.usedCache,
  };
}
