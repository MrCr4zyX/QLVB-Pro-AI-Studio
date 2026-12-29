/**
 * Self-learning local OCR correction memory for Vietnamese administrative documents.
 *
 * - Combines a curated seed dictionary of common Vietnamese administrative OCR diacritic mistakes
 *   with user-taught corrections learned automatically when the user fixes scanned text and saves.
 * - STRICTLY intended ONLY for `agency` (Cơ quan ký) and `summary` (Trích yếu nội dung).
 * - NEVER applied to `number` (Số văn bản), `symbol` (Ký hiệu), or `issued` (Ngày ban hành).
 */

import { searchKey } from './dateUtils';

const STORAGE_KEY = 'qlvb_ocr_correction_memory_v1';
const TEACHER_LEARNING_PREF_KEY = 'qlvb_ocr_teacher_learning_v1';
const MAX_LEARNED_ENTRIES = 300;

export const OCR_DICTIONARY_UPDATED_EVENT = 'qlvb-ocr-dictionary-updated';

export type OcrDictionaryUpdateSource = 'user' | 'teacher' | 'sync' | 'backup';

export interface OcrDictionaryUpdateDetail {
  source: OcrDictionaryUpdateSource;
  addedCount: number;
  totalCount: number;
}

export interface CorrectionEntry {
  wrong: string;
  right: string;
  count: number;
  updatedAt: number;
}

export function isGeminiTeacherLearningEnabled(): boolean {
  if (typeof window === 'undefined' || !window.localStorage) return true;
  try {
    const raw = window.localStorage.getItem(TEACHER_LEARNING_PREF_KEY);
    if (raw === null) return true; // Enabled by default
    return raw !== '0' && raw !== 'false';
  } catch {
    return true;
  }
}

export function setGeminiTeacherLearningEnabled(enabled: boolean): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  try {
    window.localStorage.setItem(TEACHER_LEARNING_PREF_KEY, enabled ? '1' : '0');
  } catch {
    // Non-fatal
  }
}

function dispatchDictionaryUpdated(detail: OcrDictionaryUpdateDetail): void {
  if (typeof window === 'undefined') return;
  try {
    window.dispatchEvent(new CustomEvent<OcrDictionaryUpdateDetail>(OCR_DICTIONARY_UPDATED_EVENT, { detail }));
  } catch {
    // Non-fatal
  }
}

/**
 * Curated built-in seed pairs for high-frequency Vietnamese administrative OCR diacritic slips.
 * All pairs are strict diacritic/typo fixes (never alter numbers, codes, or dates).
 */
const BUILTIN_ADMIN_CORRECTIONS: ReadonlyArray<[string, string]> = [
  ['Cảnh sát cơ đông', 'Cảnh sát cơ động'],
  ['Canh sat co dong', 'Cảnh sát cơ động'],
  ['Huân luyện', 'Huấn luyện'],
  ['Huan luyen', 'Huấn luyện'],
  ['Tông kết công tác', 'Tổng kết công tác'],
  ['Tông kết', 'Tổng kết'],
  ['Sơ kêt', 'Sơ kết'],
  ['Triên khai thực hiện', 'Triển khai thực hiện'],
  ['Triên khai', 'Triển khai'],
  ['Thưc hiện', 'Thực hiện'],
  ['Thực hiên', 'Thực hiện'],
  ['Kê hoạch', 'Kế hoạch'],
  ['Kế hoach', 'Kế hoạch'],
  ['Quyêt định', 'Quyết định'],
  ['Quyết đinh', 'Quyết định'],
  ['Quy đinh', 'Quy định'],
  ['Hướng dân', 'Hướng dẫn'],
  ['Báo cao', 'Báo cáo'],
  ['Công tac', 'Công tác'],
  ['Công văn', 'Công văn'],
  ['Chi thị', 'Chỉ thị'],
  ['Chỉ thi', 'Chỉ thị'],
  ['Thông bao', 'Thông báo'],
  ['Thông tư', 'Thông tư'],
  ['Bô Công an', 'Bộ Công an'],
  ['Bộ Công an', 'Bộ Công an'],
  ['Bô Tư lệnh', 'Bộ Tư lệnh'],
  ['Bộ Tư lênh', 'Bộ Tư lệnh'],
  ['Trung đoan', 'Trung đoàn'],
  ['Tiêu đoàn', 'Tiểu đoàn'],
  ['Tiểu đoan', 'Tiểu đoàn'],
  ['Tô chức cán bộ', 'Tổ chức cán bộ'],
  ['Tổ chức can bộ', 'Tổ chức cán bộ'],
  ['Chinh trị tư tưởng', 'Chính trị tư tưởng'],
  ['Kiêm tra', 'Kiểm tra'],
  ['Phòng chông', 'Phòng chống'],
  ['Bảo vệ nội bô', 'Bảo vệ nội bộ'],
  ['An ninh trât tự', 'An ninh trật tự'],
  ['Đảm bảo an toàn', 'Đảm bảo an toàn'],
  ['Chê độ chính sách', 'Chế độ chính sách'],
  ['Chế độ chinh sách', 'Chế độ chính sách'],
  ['Hâu cần', 'Hậu cần'],
  ['Tài chinh', 'Tài chính'],
  ['Thi đua khen thương', 'Thi đua khen thưởng'],
  ['Khen thương', 'Khen thưởng'],
  ['Tuyên truyền', 'Tuyên truyền'],
  ['Tuyên truyên', 'Tuyên truyền'],
  ['Tuyển sinh đào tao', 'Tuyển sinh đào tạo'],
  ['Đào tao', 'Đào tạo'],
  ['Bồi dương', 'Bồi dưỡng'],
  ['Tập huân', 'Tập huấn'],
  ['Diên tập', 'Diễn tập'],
  ['Quân sư', 'Quân sự'],
  ['Võ thuât', 'Võ thuật'],
  ['Điều lênh', 'Điều lệnh'],
  ['Cán bô chiến sĩ', 'Cán bộ chiến sĩ'],
  ['Chiến si', 'Chiến sĩ'],
  ['Lực lương', 'Lực lượng'],
  ['Phối hơp', 'Phối hợp'],
  ['Tăng cương', 'Tăng cường'],
  ['Nâng cao chât lượng', 'Nâng cao chất lượng'],
  ['Chât lượng', 'Chất lượng'],
  ['Định ky', 'Định kỳ'],
  ['Đột xuât', 'Đột xuất'],
  ['Nghiêm tuc', 'Nghiêm túc'],
  ['Phục vu', 'Phục vụ'],
  ['Bảo đảm', 'Bảo đảm'],
  ['Đăk Lăk', 'Đắk Lắk'],
  ['Đắc Lắc', 'Đắk Lắk'],
  ['Đăk Nông', 'Đắk Nông'],
];

function loadLearnedEntries(): CorrectionEntry[] {
  if (typeof window === 'undefined' || !window.localStorage) return [];
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (item): item is CorrectionEntry =>
        Boolean(
          item &&
            typeof item.wrong === 'string' &&
            typeof item.right === 'string' &&
            item.wrong.trim().length > 0 &&
            item.right.trim().length > 0 &&
            item.wrong.toLocaleLowerCase('vi-VN') !== item.right.toLocaleLowerCase('vi-VN')
        )
    );
  } catch {
    return [];
  }
}

function saveLearnedEntries(entries: CorrectionEntry[]): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  try {
    const trimmed = [...entries]
      .sort((a, b) => b.count - a.count || b.updatedAt - a.updatedAt)
      .slice(0, MAX_LEARNED_ENTRIES);
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(trimmed));
  } catch {
    // Non-fatal if localStorage quota exceeded
  }
}

function escapeRegExp(str: string): string {
  return str.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function isUpperCaseWord(str: string): boolean {
  const letters = str.replace(/[^A-Za-zÀ-ỹ]/g, '');
  return letters.length >= 2 && letters === letters.toLocaleUpperCase('vi-VN');
}

function isCapitalizedStart(str: string): boolean {
  const first = str.charAt(0);
  return first !== '' && first === first.toLocaleUpperCase('vi-VN') && first !== first.toLocaleLowerCase('vi-VN');
}

/**
 * Matches the capitalization style of the replaced matched text when applying a correction.
 */
function matchCaseStyle(matchedText: string, replacement: string): string {
  if (isUpperCaseWord(matchedText)) {
    return replacement.toLocaleUpperCase('vi-VN');
  }
  if (isCapitalizedStart(matchedText)) {
    return replacement.charAt(0).toLocaleUpperCase('vi-VN') + replacement.slice(1);
  }
  return replacement.charAt(0).toLocaleLowerCase('vi-VN') + replacement.slice(1);
}

/**
 * Applies learned + built-in Vietnamese administrative OCR corrections to free-text fields
 * (`agency` and `summary` ONLY). Never call this on `number`, `symbol`, or `issued`.
 */
export function applyOcrCorrections(text: string): {
  text: string;
  appliedCount: number;
} {
  const cleaned = text.trim();
  if (!cleaned) return { text: '', appliedCount: 0 };

  const learned = loadLearnedEntries();
  const mergedMap = new Map<string, { wrong: string; right: string }>();

  // Load built-ins first, then let user-learned entries override built-ins if the user prefers another form
  for (const [wrong, right] of BUILTIN_ADMIN_CORRECTIONS) {
    const key = wrong.toLocaleLowerCase('vi-VN');
    if (key !== right.toLocaleLowerCase('vi-VN')) {
      mergedMap.set(key, { wrong, right });
    }
  }
  for (const entry of learned) {
    const key = entry.wrong.toLocaleLowerCase('vi-VN');
    if (key !== entry.right.toLocaleLowerCase('vi-VN')) {
      mergedMap.set(key, { wrong: entry.wrong, right: entry.right });
    }
  }

  // Sort longest phrase first so multi-word phrases replace before shorter sub-phrases
  const pairs = Array.from(mergedMap.values()).sort(
    (a, b) => b.wrong.length - a.wrong.length
  );

  let current = cleaned;
  let appliedCount = 0;

  for (const { wrong, right } of pairs) {
    // Universal word-boundary check without RegExp lookbehind (safe on all Android WebViews & iOS Safari)
    const boundaryPattern = new RegExp(
      `(^|[^A-Za-zÀ-ỹ0-9])(${escapeRegExp(wrong)})(?![A-Za-zÀ-ỹ0-9])`,
      'giu'
    );
    const next = current.replace(boundaryPattern, (full, prefix: string, matched: string) => {
      if (matched.toLocaleLowerCase('vi-VN') === right.toLocaleLowerCase('vi-VN')) {
        return full;
      }
      appliedCount++;
      return `${prefix}${matchCaseStyle(matched, right)}`;
    });
    current = next;
  }

  return { text: current, appliedCount };
}

function levenshtein(a: string, b: string): number {
  if (a === b) return 0;
  if (!a.length) return b.length;
  if (!b.length) return a.length;
  const dp = new Array<number>(b.length + 1);
  for (let j = 0; j <= b.length; j++) dp[j] = j;
  for (let i = 1; i <= a.length; i++) {
    let prev = dp[0];
    dp[0] = i;
    for (let j = 1; j <= b.length; j++) {
      const tmp = dp[j];
      const cost = a[i - 1] === b[j - 1] ? 0 : 1;
      dp[j] = Math.min(dp[j] + 1, dp[j - 1] + 1, prev + cost);
      prev = tmp;
    }
  }
  return dp[b.length];
}

function tokenizeVietnameseWords(text: string): string[] {
  return text
    .replace(/[.,;:!?()"'“”\[\]{}]/g, ' ')
    .split(/\s+/)
    .map((w) => w.trim())
    .filter(Boolean);
}

/**
 * Validates that a candidate (wrong -> right) pair is a genuine OCR typo/diacritic fix
 * rather than a completely new phrase, number, document code, or date.
 */
function isSafeLearnablePair(wrongPhrase: string, rightPhrase: string): boolean {
  const w = wrongPhrase.trim();
  const r = rightPhrase.trim();
  if (!w || !r) return false;
  if (w.toLocaleLowerCase('vi-VN') === r.toLocaleLowerCase('vi-VN')) return false;

  // HARD GUARD: Never learn anything containing digits, slashes, or document-code hyphens
  if (/[0-9\/\\]/.test(w) || /[0-9\/\\]/.test(r)) return false;

  // Must be genuine alphabetic Vietnamese text
  const letterRatioW = (w.match(/[A-Za-zÀ-ỹ]/g) || []).length / Math.max(1, w.replace(/\s+/g, '').length);
  const letterRatioR = (r.match(/[A-Za-zÀ-ỹ]/g) || []).length / Math.max(1, r.replace(/\s+/g, '').length);
  if (letterRatioW < 0.85 || letterRatioR < 0.85) return false;

  const wTokens = w.split(/\s+/);
  const rTokens = r.split(/\s+/);
  if (wTokens.length !== rTokens.length || wTokens.length < 1 || wTokens.length > 4) {
    return false;
  }

  // Require enough context (>= 2 words OR single word >= 5 chars) to prevent false positives on short syllables
  if (wTokens.length === 1 && w.length < 5) return false;

  // Require very close accent-stripped similarity (same base letters, or max 1-2 char OCR confusion like d/đ, l/i, rn/m)
  const baseW = searchKey(w);
  const baseR = searchKey(r);
  if (!baseW || !baseR) return false;
  if (baseW === baseR) return true;

  const baseDist = levenshtein(baseW, baseR);
  const maxAllowedDist = wTokens.length >= 2 ? 2 : 1;
  return baseDist <= maxAllowedDist && baseDist / Math.max(baseW.length, baseR.length) <= 0.25;
}

/**
 * Extracts clean 1..4-word correction pairs from a single (ocrOriginal -> userEdited) text pair
 * using Longest Common Subsequence (LCS) alignment on accent-stripped word keys.
 */
function extractCorrectionPairsFromText(
  ocrOriginal: string,
  userEdited: string
): Array<{ wrong: string; right: string }> {
  const a = tokenizeVietnameseWords(ocrOriginal);
  const b = tokenizeVietnameseWords(userEdited);
  if (a.length === 0 || b.length === 0) return [];
  // Ignore extreme rewrites (e.g. user wiped OCR text and typed something totally unrelated)
  if (a.length > 80 || b.length > 80) return [];

  const keyA = a.map((w) => searchKey(w));
  const keyB = b.map((w) => searchKey(w));

  // Build LCS table on accent-stripped keys (words with same base letters align even if diacritics differ!)
  const n = a.length;
  const m = b.length;
  const dp: number[][] = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0));

  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      if (keyA[i] === keyB[j] || (keyA[i].length >= 4 && keyB[j].length >= 4 && levenshtein(keyA[i], keyB[j]) <= 1)) {
        dp[i][j] = dp[i + 1][j + 1] + 1;
      } else {
        dp[i][j] = Math.max(dp[i + 1][j], dp[i][j + 1]);
      }
    }
  }

  // Walk aligned indices to find differing words with context
  const aligned: Array<{ ai: number; bi: number; differs: boolean }> = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    const similar =
      keyA[i] === keyB[j] ||
      (keyA[i].length >= 4 && keyB[j].length >= 4 && levenshtein(keyA[i], keyB[j]) <= 1);
    if (similar && dp[i][j] === dp[i + 1][j + 1] + 1) {
      const differs = a[i].toLocaleLowerCase('vi-VN') !== b[j].toLocaleLowerCase('vi-VN');
      aligned.push({ ai: i, bi: j, differs });
      i++;
      j++;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      i++;
    } else {
      j++;
    }
  }

  const pairs: Array<{ wrong: string; right: string }> = [];
  const seen = new Set<string>();

  let idx = 0;
  while (idx < aligned.length) {
    if (!aligned[idx].differs) {
      idx++;
      continue;
    }

    // Group adjacent differing tokens into a contiguous span
    let end = idx;
    while (
      end + 1 < aligned.length &&
      aligned[end + 1].differs &&
      aligned[end + 1].ai === aligned[end].ai + 1 &&
      aligned[end + 1].bi === aligned[end].bi + 1 &&
      end - idx + 1 < 4
    ) {
      end++;
    }

    // Expand single-word fixes by 1 adjacent context word when possible (e.g. "Huân" + "luyện" -> "Huân luyện" -> "Huấn luyện",
    // "Cảnh sát cơ" + "đông" -> "Cảnh sát cơ đông" -> "Cảnh sát cơ động") for high precision!
    let startIdx = idx;
    let endIdx = end;
    const spanLen = endIdx - startIdx + 1;

    if (spanLen === 1) {
      // Prefer attaching 1 adjacent word on the right or left to form a precise 2-word Vietnamese compound
      if (
        endIdx + 1 < aligned.length &&
        aligned[endIdx + 1].ai === aligned[endIdx].ai + 1 &&
        aligned[endIdx + 1].bi === aligned[endIdx].bi + 1
      ) {
        endIdx++;
      } else if (
        startIdx > 0 &&
        aligned[startIdx - 1].ai === aligned[startIdx].ai - 1 &&
        aligned[startIdx - 1].bi === aligned[startIdx].bi - 1
      ) {
        startIdx--;
      }
    }

    const wrongWords = aligned.slice(startIdx, endIdx + 1).map((x) => a[x.ai]);
    const rightWords = aligned.slice(startIdx, endIdx + 1).map((x) => b[x.bi]);
    const wrongPhrase = wrongWords.join(' ');
    const rightPhrase = rightWords.join(' ');

    if (isSafeLearnablePair(wrongPhrase, rightPhrase)) {
      const dedupKey = `${wrongPhrase.toLocaleLowerCase('vi-VN')}=>${rightPhrase.toLocaleLowerCase('vi-VN')}`;
      if (!seen.has(dedupKey)) {
        seen.add(dedupKey);
        pairs.push({ wrong: wrongPhrase, right: rightPhrase });
      }
    }

    idx = end + 1;
  }

  return pairs;
}

export interface OcrLearningSnapshot {
  agency: string;
  summary: string;
}

/**
 * Compares the original scanned `agency` and `summary` against the user's final saved values,
 * extracts safe typo/diacritic correction pairs, and persists them to local correction memory.
 * Strictly ignores `number`, `symbol`, and `issued`.
 */
export function learnFromUserCorrections(
  original: OcrLearningSnapshot | null,
  edited: OcrLearningSnapshot,
  source: 'user' | 'teacher' = 'user'
): number {
  if (!original) return 0;

  const extracted = [
    ...extractCorrectionPairsFromText(original.agency || '', edited.agency || ''),
    ...extractCorrectionPairsFromText(original.summary || '', edited.summary || ''),
  ];

  if (extracted.length === 0) return 0;

  const existing = loadLearnedEntries();
  const byWrongKey = new Map<string, CorrectionEntry>();
  for (const item of existing) {
    byWrongKey.set(item.wrong.toLocaleLowerCase('vi-VN'), item);
  }

  let learnedOrUpdated = 0;
  let touched = false;
  const now = Date.now();

  for (const pair of extracted) {
    const key = pair.wrong.toLocaleLowerCase('vi-VN');
    const prev = byWrongKey.get(key);
    if (prev && prev.right.toLocaleLowerCase('vi-VN') === pair.right.toLocaleLowerCase('vi-VN')) {
      prev.count += 1;
      prev.updatedAt = now;
      touched = true;
    } else {
      byWrongKey.set(key, {
        wrong: pair.wrong,
        right: pair.right,
        count: 1,
        updatedAt: now,
      });
      learnedOrUpdated += 1;
      touched = true;
    }
  }

  if (touched) {
    const nextList = Array.from(byWrongKey.values());
    saveLearnedEntries(nextList);
    if (learnedOrUpdated > 0) {
      dispatchDictionaryUpdated({
        source,
        addedCount: learnedOrUpdated,
        totalCount: Math.min(nextList.length, MAX_LEARNED_ENTRIES),
      });
    }
  }
  return learnedOrUpdated;
}

/**
 * Teacher–Student learning: compares raw on-device OCR Kép output (`ocrDraft`)
 * against Gemini AI's clean online output (`geminiTruth`) strictly on `agency` & `summary` ONLY.
 * Never touches `number`, `symbol`, or `issued`.
 */
export function learnFromGeminiTeacher(
  ocrDraft: OcrLearningSnapshot | null,
  geminiTruth: OcrLearningSnapshot | null
): number {
  if (!ocrDraft || !geminiTruth) return 0;
  return learnFromUserCorrections(ocrDraft, geminiTruth, 'teacher');
}

export function getLearnedCorrectionCount(): number {
  return loadLearnedEntries().length;
}

/**
 * Exports all valid learned OCR correction pairs sorted by priority for cross-device sync & backups.
 */
export function exportOcrCorrections(): CorrectionEntry[] {
  return [...loadLearnedEntries()]
    .sort((a, b) => b.count - a.count || b.updatedAt - a.updatedAt)
    .slice(0, MAX_LEARNED_ENTRIES);
}

/**
 * Smartly merges incoming correction entries from Google Sheets, Drive Excel, or JSON backups
 * into the local dictionary without overwriting words learned on other devices.
 * Strictly validates every pair via `isSafeLearnablePair` (never allows digits/codes/dates).
 */
export function mergeExternalOcrCorrections(
  incoming: unknown[],
  source: 'sync' | 'backup' = 'sync'
): { addedCount: number; updatedCount: number; totalCount: number } {
  if (!Array.isArray(incoming) || incoming.length === 0) {
    return { addedCount: 0, updatedCount: 0, totalCount: loadLearnedEntries().length };
  }

  const existing = loadLearnedEntries();
  const byWrongKey = new Map<string, CorrectionEntry>();
  for (const item of existing) {
    byWrongKey.set(item.wrong.toLocaleLowerCase('vi-VN'), { ...item });
  }

  let addedCount = 0;
  let updatedCount = 0;

  for (const raw of incoming) {
    if (!raw || typeof raw !== 'object') continue;
    const rec = raw as Record<string, unknown>;
    const wrong = String(rec.wrong ?? '').trim();
    const right = String(rec.right ?? '').trim();
    if (!isSafeLearnablePair(wrong, right)) continue;

    const rawCount = Number(rec.count);
    const count = Number.isFinite(rawCount) && rawCount >= 1 ? Math.round(rawCount) : 1;
    const rawUpdated = Number(rec.updatedAt ?? rec.updated_at);
    const updatedAt = Number.isFinite(rawUpdated) && rawUpdated > 0 ? rawUpdated : Date.now();

    const key = wrong.toLocaleLowerCase('vi-VN');
    const prev = byWrongKey.get(key);
    if (!prev) {
      byWrongKey.set(key, { wrong, right, count, updatedAt });
      addedCount++;
    } else if (prev.right.toLocaleLowerCase('vi-VN') === right.toLocaleLowerCase('vi-VN')) {
      const nextCount = Math.max(prev.count, count);
      const nextUpdatedAt = Math.max(prev.updatedAt, updatedAt);
      if (nextCount !== prev.count || nextUpdatedAt !== prev.updatedAt) {
        prev.count = nextCount;
        prev.updatedAt = nextUpdatedAt;
        updatedCount++;
      }
    } else if (updatedAt > prev.updatedAt || (updatedAt === prev.updatedAt && count > prev.count)) {
      byWrongKey.set(key, { wrong, right, count, updatedAt });
      updatedCount++;
    }
  }

  const finalList = Array.from(byWrongKey.values());
  if (addedCount > 0 || updatedCount > 0) {
    saveLearnedEntries(finalList);
    dispatchDictionaryUpdated({
      source,
      addedCount,
      totalCount: Math.min(finalList.length, MAX_LEARNED_ENTRIES),
    });
  }

  return {
    addedCount,
    updatedCount,
    totalCount: Math.min(finalList.length, MAX_LEARNED_ENTRIES),
  };
}

/**
 * Serializes learned OCR corrections as 2D string rows for Google Sheets & Excel (`TU_DIEN_OCR`).
 */
export function serializeOcrCorrectionsForTable(): string[][] {
  return exportOcrCorrections().map((entry) => [
    entry.wrong,
    entry.right,
    String(entry.count),
    String(entry.updatedAt),
  ]);
}

/**
 * Parses rows from Google Sheets or Excel sheet `TU_DIEN_OCR` into CorrectionEntry candidates.
 */
export function parseOcrCorrectionsFromRows(rows: Record<string, unknown>[]): CorrectionEntry[] {
  if (!Array.isArray(rows)) return [];
  const out: CorrectionEntry[] = [];
  for (const r of rows) {
    if (!r || typeof r !== 'object') continue;
    const wrong = String(r.wrong ?? '').trim();
    const right = String(r.right ?? '').trim();
    if (!wrong || !right) continue;
    const count = Math.max(1, parseInt(String(r.count ?? '1'), 10) || 1);
    const updatedAt = parseInt(String(r.updated_at ?? r.updatedAt ?? '0'), 10) || Date.now();
    out.push({ wrong, right, count, updatedAt });
  }
  return out;
}
