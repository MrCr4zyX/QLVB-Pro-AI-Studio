import {
  AppDataState,
  Document,
  Schedule,
  ReportHistory,
  DocumentType,
  WorkField,
  DocumentField,
  DocumentAmendment,
  ResultAudit,
  DocumentChangeLog,
} from '../types';
import { markWeeklyBackupCompleted } from '../hooks/useNotifications';
import {
  mergeExternalOcrCorrections,
  parseOcrCorrectionsFromRows,
  serializeOcrCorrectionsForTable,
} from '../utils/ocrCorrectionMemory';

export interface GoogleSheetsSyncConfig {
  webAppUrl: string;
  secret: string;
  autoSyncEnabled: boolean;
  lastSyncedRevision: number;
  lastSyncedAt: string | null;
  lastSyncError: string | null;
  pendingSync: boolean;
  deviceLabel: string;
  spreadsheetName: string | null;
}

export interface GoogleSheetsPingResult {
  ok: boolean;
  message: string;
  spreadsheetName?: string;
  revision?: number;
  updatedAt?: string;
  deviceName?: string;
}

export interface GoogleSheetsPushResult {
  ok: boolean;
  message: string;
  revision?: number;
  updatedAt?: string;
  mergedState?: AppDataState;
  wasMerged?: boolean;
  queuedOffline?: boolean;
  blockedSafety?: boolean;
}

export interface GoogleSheetsPullResult {
  ok: boolean;
  message: string;
  revision?: number;
  updatedAt?: string;
  deviceName?: string;
  data?: AppDataState;
  stats?: {
    documents: number;
    schedules: number;
    reports: number;
  };
}

export interface GoogleSheetsAutoCheckResult {
  action: 'none' | 'pulled' | 'pushed' | 'merged';
  revision?: number;
  data?: AppDataState;
  message?: string;
}

export interface DeletedDocTombstone {
  id: string;
  deletedAt: number;
}

const CONFIG_STORAGE_KEY = 'qlvb_gsheets_sync_config_v1';
const DELETED_DOCS_STORAGE_KEY = 'qlvb_gsheets_deleted_docs_v1';
const TOMBSTONE_TTL_MS = 30 * 24 * 60 * 60 * 1000; // 30 days
const QUICK_BUNDLE_PREFIX = 'QLVB_SYNC_V1:';
export const GSHEETS_STATUS_EVENT = 'qlvb-gsheets-status-updated';

function detectDefaultDeviceLabel(): string {
  if (typeof navigator === 'undefined') return 'Thiết bị QLVB';
  const ua = navigator.userAgent || '';
  if ((window as unknown as { AndroidBridge?: unknown }).AndroidBridge) return 'Android APK';
  if (/Android/i.test(ua)) return 'Android Mobile';
  if (/iPhone|iPad|iPod/i.test(ua)) return 'iOS Mobile';
  if (/Windows/i.test(ua)) return 'Máy tính Windows';
  if (/Mac/i.test(ua)) return 'Máy tính Mac';
  return 'Trình duyệt Web';
}

export function getDefaultGoogleSheetsConfig(): GoogleSheetsSyncConfig {
  return {
    webAppUrl: '',
    secret: '',
    autoSyncEnabled: false,
    lastSyncedRevision: 0,
    lastSyncedAt: null,
    lastSyncError: null,
    pendingSync: false,
    deviceLabel: detectDefaultDeviceLabel(),
    spreadsheetName: null,
  };
}

export function loadGoogleSheetsConfig(): GoogleSheetsSyncConfig {
  const defaults = getDefaultGoogleSheetsConfig();
  if (typeof window === 'undefined') return defaults;
  try {
    const raw = localStorage.getItem(CONFIG_STORAGE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw);
    return {
      ...defaults,
      webAppUrl: typeof parsed.webAppUrl === 'string' ? parsed.webAppUrl.trim() : '',
      secret: typeof parsed.secret === 'string' ? parsed.secret : '',
      autoSyncEnabled: Boolean(parsed.autoSyncEnabled),
      lastSyncedRevision: Number.isFinite(Number(parsed.lastSyncedRevision))
        ? Number(parsed.lastSyncedRevision)
        : 0,
      lastSyncedAt: typeof parsed.lastSyncedAt === 'string' ? parsed.lastSyncedAt : null,
      lastSyncError: typeof parsed.lastSyncError === 'string' ? parsed.lastSyncError : null,
      pendingSync: Boolean(parsed.pendingSync),
      deviceLabel:
        typeof parsed.deviceLabel === 'string' && parsed.deviceLabel.trim()
          ? parsed.deviceLabel.trim()
          : defaults.deviceLabel,
      spreadsheetName: typeof parsed.spreadsheetName === 'string' ? parsed.spreadsheetName : null,
    };
  } catch {
    return defaults;
  }
}

export function saveGoogleSheetsConfig(
  patch: Partial<GoogleSheetsSyncConfig>
): GoogleSheetsSyncConfig {
  const next: GoogleSheetsSyncConfig = {
    ...loadGoogleSheetsConfig(),
    ...patch,
  };
  if (typeof window !== 'undefined') {
    try {
      localStorage.setItem(CONFIG_STORAGE_KEY, JSON.stringify(next));
      window.dispatchEvent(new CustomEvent(GSHEETS_STATUS_EVENT, { detail: next }));
    } catch (e) {
      console.warn('Unable to save Google Sheets sync config:', e);
    }
  }
  return next;
}

/**
 * Strictly validate that the URL points to a Google Apps Script Web App deployment (/exec).
 */
export function isValidAppsScriptUrl(url: string): boolean {
  const trimmed = (url || '').trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'https:') return false;
    if (parsed.hostname !== 'script.google.com') return false;
    return /^\/macros\/(u\/\d+\/)?s\/[A-Za-z0-9_-]+\/exec$/.test(parsed.pathname);
  } catch {
    return false;
  }
}

/**
 * Generate a strong random sync secret using Web Crypto API.
 */
export function generateStrongSyncSecret(): string {
  const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789';
  const bytes = new Uint8Array(24);
  if (typeof crypto !== 'undefined' && crypto.getRandomValues) {
    crypto.getRandomValues(bytes);
  } else {
    for (let i = 0; i < bytes.length; i++) {
      bytes[i] = Math.floor(Math.random() * 256);
    }
  }
  let out = 'QLVB_';
  for (let i = 0; i < bytes.length; i++) {
    out += alphabet[bytes[i] % alphabet.length];
  }
  return out;
}

/**
 * Detect whether current local data only contains the initial 5 demo documents (doc-001..doc-005).
 */
export function isSampleOnlyData(state: AppDataState): boolean {
  if (!Array.isArray(state.documents) || state.documents.length === 0 || state.documents.length > 5) {
    return false;
  }
  return state.documents.every((d) => /^doc-00[1-5]$/.test(d.id));
}

/**
 * Encode URL + SYNC_SECRET into a compact 1-tap transfer string for new PWA/APK devices.
 */
export function encodeQuickSyncBundle(webAppUrl: string, secret: string): string | null {
  const cleanUrl = (webAppUrl || '').trim();
  const cleanSecret = (secret || '').trim();
  if (!isValidAppsScriptUrl(cleanUrl) || !cleanSecret) return null;
  try {
    const json = JSON.stringify({ u: cleanUrl, s: cleanSecret });
    const bytes = new TextEncoder().encode(json);
    let binary = '';
    bytes.forEach((b) => {
      binary += String.fromCharCode(b);
    });
    return `${QUICK_BUNDLE_PREFIX}${window.btoa(binary)}`;
  } catch {
    return null;
  }
}

/**
 * Decode a 1-tap sync bundle string into validated webAppUrl and secret.
 */
export function decodeQuickSyncBundle(
  raw: string
): { webAppUrl: string; secret: string } | null {
  const clean = (raw || '').trim();
  if (!clean.startsWith(QUICK_BUNDLE_PREFIX)) return null;
  try {
    const b64 = clean.slice(QUICK_BUNDLE_PREFIX.length).trim();
    const binary = window.atob(b64);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {
      bytes[i] = binary.charCodeAt(i);
    }
    const parsed = JSON.parse(new TextDecoder().decode(bytes));
    const u = typeof parsed?.u === 'string' ? parsed.u.trim() : '';
    const s = typeof parsed?.s === 'string' ? parsed.s.trim() : '';
    if (!isValidAppsScriptUrl(u) || !s) return null;
    return { webAppUrl: u, secret: s };
  } catch {
    return null;
  }
}

/**
 * Load active local deletion tombstones (pruned after 30 days) so concurrent merges
 * do not resurrect recently deleted documents.
 */
export function loadDeletedDocumentTombstones(): DeletedDocTombstone[] {
  if (typeof window === 'undefined') return [];
  try {
    const raw = localStorage.getItem(DELETED_DOCS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const cutoff = Date.now() - TOMBSTONE_TTL_MS;
    return parsed
      .filter(
        (item): item is DeletedDocTombstone =>
          Boolean(item) &&
          typeof item.id === 'string' &&
          item.id.trim().length > 0 &&
          typeof item.deletedAt === 'number' &&
          item.deletedAt >= cutoff
      )
      .slice(0, 300);
  } catch {
    return [];
  }
}

function saveDeletedDocumentTombstones(list: DeletedDocTombstone[]): void {
  if (typeof window === 'undefined') return;
  try {
    localStorage.setItem(DELETED_DOCS_STORAGE_KEY, JSON.stringify(list.slice(0, 300)));
  } catch {
    // Ignore storage quota/restriction errors
  }
}

export function recordDeletedDocumentId(docId: string): void {
  const cleanId = (docId || '').trim();
  if (!cleanId) return;
  const existing = loadDeletedDocumentTombstones().filter((item) => item.id !== cleanId);
  existing.unshift({ id: cleanId, deletedAt: Date.now() });
  saveDeletedDocumentTombstones(existing);
}

export function clearDeletedDocumentId(docId: string): void {
  const cleanId = (docId || '').trim();
  if (!cleanId) return;
  const existing = loadDeletedDocumentTombstones();
  const filtered = existing.filter((item) => item.id !== cleanId);
  if (filtered.length !== existing.length) {
    saveDeletedDocumentTombstones(filtered);
  }
}

/**
 * Serialize AppDataState into the exact 9 PC-compatible sheet tables (matching excelSync.ts).
 */
export function serializeStateForSheets(state: AppDataState) {
  return {
    VAN_BAN: state.documents.map((d) => [
      d.id,
      d.issued || '',
      d.number || '',
      d.symbol || '',
      d.agency || '',
      d.summary || '',
      d.notes || '',
      d.attachment || '',
      d.updated || '',
      d.security_level || 'Thường',
      d.type_id !== null && d.type_id !== undefined ? String(d.type_id) : '',
      d.effect_status || 'Cần rà soát',
      d.expiry_date || '',
      d.amendment_text || '',
    ]),
    LICH_BAO_CAO: state.schedules.map((s) => [
      s.id,
      s.document_id,
      s.kind,
      s.start_date || '',
      s.day_of_month !== null && s.day_of_month !== undefined ? String(s.day_of_month) : '',
      s.repeat_rule || 'Không lặp',
      s.precision || 'day',
    ]),
    LICH_SU: state.reports.map((r) => [
      r.id,
      r.schedule_id,
      r.due_date,
      r.completed_date || '',
      r.notes || '',
      r.result_symbol || '',
      r.result_attachment || '',
      r.result_notes || '',
      r.result_updated || '',
    ]),
    NHAT_KY_KET_QUA: state.resultAudits.map((a) => [
      a.id,
      a.report_id,
      a.action,
      a.changed_at,
      a.completed_date || '',
      a.result_symbol || '',
      a.result_attachment || '',
      a.result_notes || '',
    ]),
    LICH_SU_THAY_DOI: state.changeLogs.map((l) => [
      l.id,
      l.document_id,
      l.changed_at,
      l.action,
      l.document_label,
      l.details,
    ]),
    LOAI_VAN_BAN: state.documentTypes.map((t) => [String(t.id), t.name, String(t.active)]),
    LINH_VUC: state.workFields.map((f) => [String(f.id), f.name, String(f.active)]),
    VAN_BAN_LINH_VUC: state.documentFields.map((df) => [df.document_id, String(df.field_id)]),
    VAN_BAN_SUA_DOI: state.documentAmendments.map((da) => [da.document_id, da.amendment_id]),
    TU_DIEN_OCR: serializeOcrCorrectionsForTable(),
  };
}

/**
 * Smartly merges incoming TU_DIEN_OCR rows from Google Sheets into local OCR correction memory.
 */
function mergeRemoteOcrDictionary(raw: Record<string, Record<string, unknown>[]>): {
  addedCount: number;
  updatedCount: number;
  totalCount: number;
} {
  const rows = Array.isArray(raw?.TU_DIEN_OCR) ? raw.TU_DIEN_OCR : [];
  if (rows.length === 0) {
    return { addedCount: 0, updatedCount: 0, totalCount: 0 };
  }
  return mergeExternalOcrCorrections(parseOcrCorrectionsFromRows(rows), 'sync');
}

/**
 * Parse raw sheet object arrays returned by Apps Script back into a typed AppDataState.
 */
export function parseRemoteSheetsData(
  raw: Record<string, Record<string, unknown>[]>,
  fallbackCatalog: AppDataState
): AppDataState {
  const arr = (key: string): Record<string, unknown>[] =>
    Array.isArray(raw?.[key]) ? raw[key] : [];

  const documentTypes: DocumentType[] = arr('LOAI_VAN_BAN')
    .map((r) => ({
      id: Number(r.id),
      name: String(r.name || '').trim(),
      active: Number(r.active ?? 1),
    }))
    .filter((t) => Number.isFinite(t.id) && t.id > 0 && Boolean(t.name));

  const workFields: WorkField[] = arr('LINH_VUC')
    .map((r) => ({
      id: Number(r.id),
      name: String(r.name || '').trim(),
      active: Number(r.active ?? 1),
    }))
    .filter((f) => Number.isFinite(f.id) && f.id > 0 && Boolean(f.name));

  const documents: Document[] = arr('VAN_BAN')
    .map((r) => ({
      id: String(r.id || '').trim(),
      issued: String(r.issued || '').trim(),
      number: String(r.number || '').trim(),
      symbol: String(r.symbol || '').trim(),
      agency: String(r.agency || '').trim(),
      summary: String(r.summary || '').trim(),
      notes: String(r.notes || '').trim(),
      attachment: String(r.attachment || '').trim(),
      updated: String(r.updated || new Date().toISOString()).trim(),
      security_level: (['Thường', 'Mật', 'Tối mật', 'Tuyệt mật'].includes(
        String(r.security_level)
      )
        ? String(r.security_level)
        : 'Thường') as Document['security_level'],
      type_id: r.type_id !== undefined && r.type_id !== '' ? Number(r.type_id) : null,
      effect_status: (['Còn hiệu lực', 'Hết hiệu lực', 'Cần rà soát'].includes(
        String(r.effect_status)
      )
        ? String(r.effect_status)
        : 'Cần rà soát') as Document['effect_status'],
      expiry_date: r.expiry_date ? String(r.expiry_date).trim() : null,
      amendment_text: String(r.amendment_text || '').trim(),
    }))
    .filter((d) => d.id && (d.number || d.summary));

  const schedules: Schedule[] = arr('LICH_BAO_CAO')
    .map((r) => ({
      id: String(r.id || '').trim(),
      document_id: String(r.document_id || '').trim(),
      kind: String(r.kind || 'Định kỳ 1').trim(),
      start_date: r.start_date ? String(r.start_date).trim() : null,
      day_of_month:
        r.day_of_month !== undefined && r.day_of_month !== '' ? Number(r.day_of_month) : null,
      repeat_rule: String(r.repeat_rule || 'Không lặp').trim(),
      precision: (['day', 'month', 'year'].includes(String(r.precision))
        ? String(r.precision)
        : 'day') as Schedule['precision'],
    }))
    .filter((s) => s.id && s.document_id);

  const reports: ReportHistory[] = arr('LICH_SU')
    .map((r) => ({
      id: String(r.id || '').trim(),
      schedule_id: String(r.schedule_id || '').trim(),
      due_date: String(r.due_date || '').trim(),
      completed_date: r.completed_date ? String(r.completed_date).trim() : null,
      notes: String(r.notes || '').trim(),
      result_symbol: String(r.result_symbol || '').trim(),
      result_attachment: String(r.result_attachment || '').trim(),
      result_notes: String(r.result_notes || '').trim(),
      result_updated: String(r.result_updated || '').trim(),
    }))
    .filter((r) => r.id && r.schedule_id && r.due_date);

  const docFieldsSet = new Set<string>();
  const documentFields: DocumentField[] = [];
  for (const r of arr('VAN_BAN_LINH_VUC')) {
    const document_id = String(r.document_id || '').trim();
    const field_id = Number(r.field_id);
    if (!document_id || !Number.isFinite(field_id) || field_id <= 0) continue;
    const key = `${document_id}::${field_id}`;
    if (!docFieldsSet.has(key)) {
      docFieldsSet.add(key);
      documentFields.push({ document_id, field_id });
    }
  }

  const amendSet = new Set<string>();
  const documentAmendments: DocumentAmendment[] = [];
  for (const r of arr('VAN_BAN_SUA_DOI')) {
    const document_id = String(r.document_id || '').trim();
    const amendment_id = String(r.amendment_id || '').trim();
    if (!document_id || !amendment_id) continue;
    const key = `${document_id}::${amendment_id}`;
    if (!amendSet.has(key)) {
      amendSet.add(key);
      documentAmendments.push({ document_id, amendment_id });
    }
  }

  const resultAudits: ResultAudit[] = arr('NHAT_KY_KET_QUA')
    .map((r) => ({
      id: String(r.id || '').trim(),
      report_id: String(r.report_id || '').trim(),
      action: String(r.action || '').trim(),
      changed_at: String(r.changed_at || '').trim(),
      completed_date: r.completed_date ? String(r.completed_date).trim() : null,
      result_symbol: String(r.result_symbol || '').trim(),
      result_attachment: String(r.result_attachment || '').trim(),
      result_notes: String(r.result_notes || '').trim(),
    }))
    .filter((a) => a.id && a.report_id);

  const changeLogs: DocumentChangeLog[] = arr('LICH_SU_THAY_DOI')
    .map((r) => ({
      id: String(r.id || '').trim(),
      document_id: String(r.document_id || '').trim(),
      changed_at: String(r.changed_at || '').trim(),
      action: String(r.action || '').trim(),
      document_label: String(r.document_label || '').trim(),
      details: String(r.details || '').trim(),
    }))
    .filter((l) => l.id && l.document_id);

  return {
    documents,
    schedules,
    reports,
    documentTypes: documentTypes.length > 0 ? documentTypes : fallbackCatalog.documentTypes,
    workFields: workFields.length > 0 ? workFields : fallbackCatalog.workFields,
    documentFields,
    documentAmendments,
    resultAudits,
    changeLogs,
  };
}

/**
 * Conflict-free ID-based merge preferring newer updated/result_updated timestamps,
 * honoring local deletion tombstones (preventing delete resurrection),
 * and strictly deduplicating relations & audit/change logs.
 */
export function mergeAppDataStates(
  local: AppDataState,
  remote: AppDataState,
  tombstones: DeletedDocTombstone[] = loadDeletedDocumentTombstones()
): AppDataState {
  const tombstoneMap = new Map<string, number>();
  tombstones.forEach((t) => tombstoneMap.set(t.id, t.deletedAt));

  const docMap = new Map<string, Document>();
  remote.documents.forEach((d) => {
    const deletedAt = tombstoneMap.get(d.id);
    if (deletedAt) {
      const remoteTs = Date.parse(d.updated || '') || 0;
      if (deletedAt >= remoteTs) {
        return; // Respect local deletion instead of resurrecting
      }
    }
    docMap.set(d.id, d);
  });
  local.documents.forEach((d) => {
    const existing = docMap.get(d.id);
    if (!existing) {
      docMap.set(d.id, d);
    } else {
      const localTs = Date.parse(d.updated || '') || 0;
      const remoteTs = Date.parse(existing.updated || '') || 0;
      docMap.set(d.id, localTs >= remoteTs ? d : existing);
    }
  });

  const validDocIds = new Set(docMap.keys());

  const schedMap = new Map<string, Schedule>();
  remote.schedules.forEach((s) => {
    if (validDocIds.has(s.document_id)) schedMap.set(s.id, s);
  });
  local.schedules.forEach((s) => {
    if (validDocIds.has(s.document_id)) schedMap.set(s.id, s);
  });

  const validScheduleIds = new Set(schedMap.keys());

  const repMap = new Map<string, ReportHistory>();
  remote.reports.forEach((r) => {
    if (validScheduleIds.has(r.schedule_id)) repMap.set(r.id, r);
  });
  local.reports.forEach((r) => {
    if (!validScheduleIds.has(r.schedule_id)) return;
    const existing = repMap.get(r.id);
    if (!existing) {
      repMap.set(r.id, r);
    } else {
      const localTs = Date.parse(r.result_updated || '') || 0;
      const remoteTs = Date.parse(existing.result_updated || '') || 0;
      if (localTs === remoteTs) {
        // Prefer whichever has a completed_date if timestamps match
        repMap.set(r.id, r.completed_date || !existing.completed_date ? r : existing);
      } else {
        repMap.set(r.id, localTs > remoteTs ? r : existing);
      }
    }
  });

  const typeMap = new Map<number, DocumentType>();
  remote.documentTypes.forEach((t) => typeMap.set(t.id, t));
  local.documentTypes.forEach((t) => typeMap.set(t.id, t));

  const fieldMap = new Map<number, WorkField>();
  remote.workFields.forEach((f) => fieldMap.set(f.id, f));
  local.workFields.forEach((f) => fieldMap.set(f.id, f));

  const docFieldMap = new Map<string, DocumentField>();
  [...remote.documentFields, ...local.documentFields].forEach((df) => {
    if (validDocIds.has(df.document_id)) {
      docFieldMap.set(`${df.document_id}::${df.field_id}`, df);
    }
  });

  const amendMap = new Map<string, DocumentAmendment>();
  [...remote.documentAmendments, ...local.documentAmendments].forEach((da) => {
    if (validDocIds.has(da.document_id) && validDocIds.has(da.amendment_id)) {
      amendMap.set(`${da.document_id}::${da.amendment_id}`, da);
    }
  });

  const auditMap = new Map<string, ResultAudit>();
  [...remote.resultAudits, ...local.resultAudits].forEach((a) => {
    auditMap.set(a.id, a);
  });

  const logMap = new Map<string, DocumentChangeLog>();
  [...remote.changeLogs, ...local.changeLogs].forEach((l) => {
    logMap.set(l.id, l);
  });

  return {
    documents: Array.from(docMap.values()),
    schedules: Array.from(schedMap.values()),
    reports: Array.from(repMap.values()),
    documentTypes: Array.from(typeMap.values()),
    workFields: Array.from(fieldMap.values()),
    documentFields: Array.from(docFieldMap.values()),
    documentAmendments: Array.from(amendMap.values()),
    resultAudits: Array.from(auditMap.values()).sort((a, b) =>
      (b.changed_at || '').localeCompare(a.changed_at || '')
    ),
    changeLogs: Array.from(logMap.values()).sort((a, b) =>
      (b.changed_at || '').localeCompare(a.changed_at || '')
    ),
  };
}

async function postToAppsScript(
  webAppUrl: string,
  payload: Record<string, unknown>,
  options?: { timeoutMs?: number; keepalive?: boolean }
): Promise<any> {
  if (!isValidAppsScriptUrl(webAppUrl)) {
    throw new Error(
      'Đường dẫn Apps Script không hợp lệ. Phải bắt đầu bằng https://script.google.com/macros/s/... và kết thúc bằng /exec.'
    );
  }

  const timeoutMs = options?.timeoutMs ?? 25000;
  const controller = new AbortController();
  const timer = window.setTimeout(() => controller.abort(), timeoutMs);
  const bodyStr = JSON.stringify(payload);
  // Browsers enforce a ~64KB ceiling on keepalive fetch bodies
  const useKeepalive = Boolean(options?.keepalive) && bodyStr.length < 60000;

  try {
    const resp = await fetch(webAppUrl.trim(), {
      method: 'POST',
      redirect: 'follow',
      keepalive: useKeepalive,
      headers: {
        // text/plain avoids CORS preflight (OPTIONS) which Apps Script Web Apps do not serve
        'Content-Type': 'text/plain;charset=utf-8',
      },
      body: bodyStr,
      signal: controller.signal,
    });

    const text = await resp.text();
    let json: any;
    try {
      json = JSON.parse(text);
    } catch {
      if (text.includes('accounts.google.com') || text.includes('Sign in')) {
        throw new Error(
          'Apps Script đang yêu cầu đăng nhập Google. Hãy triển khai lại với quyền truy cập "Bất kỳ ai" (Anyone).'
        );
      }
      throw new Error(
        `Phản hồi từ Apps Script không phải JSON hợp lệ (HTTP ${resp.status}). Kiểm tra lại URL /exec.`
      );
    }

    if (!resp.ok && !json?.conflict) {
      throw new Error(json?.error || `Lỗi máy chủ Apps Script (HTTP ${resp.status})`);
    }
    return json;
  } catch (err: any) {
    if (err?.name === 'AbortError') {
      throw new Error('Kết nối tới Google Sheets quá thời gian chờ. Vui lòng thử lại.');
    }
    throw err;
  } finally {
    window.clearTimeout(timer);
  }
}

export async function pingGoogleSheet(
  webAppUrl: string,
  secret: string
): Promise<GoogleSheetsPingResult> {
  try {
    if (!secret.trim()) {
      return { ok: false, message: 'Vui lòng nhập Mã bí mật (SYNC_SECRET) trước khi kiểm tra.' };
    }
    const res = await postToAppsScript(webAppUrl, {
      action: 'ping',
      secret: secret.trim(),
    });
    if (!res.ok) {
      return { ok: false, message: res.error || 'Không thể kết nối tới Google Sheets.' };
    }
    saveGoogleSheetsConfig({
      webAppUrl: webAppUrl.trim(),
      secret: secret.trim(),
      spreadsheetName: res.spreadsheetName || null,
      lastSyncError: null,
    });
    return {
      ok: true,
      message: `Kết nối thành công tới "${res.spreadsheetName || 'QLVB_PRO_AutoBackup'}" (Phiên bản #${res.revision || 0})`,
      spreadsheetName: res.spreadsheetName,
      revision: Number(res.revision || 0),
      updatedAt: res.updatedAt || '',
      deviceName: res.deviceName || '',
    };
  } catch (err: any) {
    const msg = err?.message || 'Lỗi kết nối tới Google Sheets.';
    return { ok: false, message: msg };
  }
}

export async function pushStateToGoogleSheet(
  state: AppDataState,
  options?: {
    force?: boolean;
    isBackground?: boolean;
    keepalive?: boolean;
    configOverride?: Partial<GoogleSheetsSyncConfig>;
  }
): Promise<GoogleSheetsPushResult> {
  const cfg = {
    ...loadGoogleSheetsConfig(),
    ...(options?.configOverride || {}),
  };

  if (!isValidAppsScriptUrl(cfg.webAppUrl) || !cfg.secret.trim()) {
    return {
      ok: false,
      message: 'Chưa cấu hình đầy đủ URL Apps Script (/exec) và Mã bí mật.',
    };
  }

  // Safety rail: never silently overwrite a populated Google Sheet with 0 local documents in background
  if (options?.isBackground && state.documents.length === 0 && cfg.lastSyncedRevision > 0) {
    const msg =
      'Tạm dừng tự động đẩy vì máy hiện có 0 văn bản (tránh xóa nhầm dữ liệu trên Sheet). Hãy bấm "Đẩy lên Sheet ngay" nếu bạn thực sự muốn cập nhật.';
    saveGoogleSheetsConfig({
      pendingSync: false,
      lastSyncError: msg,
    });
    return { ok: false, blockedSafety: true, message: msg };
  }

  if (typeof navigator !== 'undefined' && !navigator.onLine) {
    saveGoogleSheetsConfig({
      pendingSync: true,
      lastSyncError: 'Đang ngoại tuyến — sẽ tự động đẩy lên Google Sheets khi có mạng.',
    });
    return {
      ok: false,
      queuedOffline: true,
      message: 'Đang ngoại tuyến — đã đưa vào hàng chờ đồng bộ tự động.',
    };
  }

  try {
    const sheetsPayload = serializeStateForSheets(state);
    const res = await postToAppsScript(
      cfg.webAppUrl,
      {
        action: 'push',
        secret: cfg.secret.trim(),
        expectedRevision: options?.force ? null : cfg.lastSyncedRevision,
        force: Boolean(options?.force),
        deviceName: cfg.deviceLabel,
        sheets: sheetsPayload,
      },
      { keepalive: options?.keepalive }
    );

    // Optimistic lock conflict: another device pushed a newer revision -> auto-merge & retry once
    if (res && res.conflict && res.data) {
      mergeRemoteOcrDictionary(res.data);
      const remoteState = parseRemoteSheetsData(res.data, state);
      const mergedState = mergeAppDataStates(state, remoteState, loadDeletedDocumentTombstones());
      const retryRes = await postToAppsScript(
        cfg.webAppUrl,
        {
          action: 'push',
          secret: cfg.secret.trim(),
          expectedRevision: Number(res.revision || 0),
          force: false,
          deviceName: cfg.deviceLabel,
          sheets: serializeStateForSheets(mergedState),
        },
        { keepalive: options?.keepalive }
      );

      if (!retryRes?.ok) {
        const errMsg = retryRes?.error || 'Xung đột đồng bộ liên tiếp. Vui lòng thử lại.';
        saveGoogleSheetsConfig({ pendingSync: true, lastSyncError: errMsg });
        return { ok: false, message: errMsg };
      }

      const nowIso = retryRes.updatedAt || new Date().toISOString();
      const newRev = Number(retryRes.revision || Number(res.revision || 0) + 1);
      saveGoogleSheetsConfig({
        lastSyncedRevision: newRev,
        lastSyncedAt: nowIso,
        lastSyncError: null,
        pendingSync: false,
        spreadsheetName: retryRes.spreadsheetName || cfg.spreadsheetName,
      });
      markWeeklyBackupCompleted();

      return {
        ok: true,
        message: `Đã tự động gộp thay đổi từ thiết bị khác và đồng bộ lên Google Sheets (Phiên bản #${newRev}).`,
        revision: newRev,
        updatedAt: nowIso,
        mergedState,
        wasMerged: true,
      };
    }

    if (!res?.ok) {
      const errMsg = res?.error || 'Không thể đẩy dữ liệu lên Google Sheets.';
      saveGoogleSheetsConfig({ pendingSync: true, lastSyncError: errMsg });
      return { ok: false, message: errMsg };
    }

    const nowIso = res.updatedAt || new Date().toISOString();
    const newRev = Number(res.revision || cfg.lastSyncedRevision + 1);
    saveGoogleSheetsConfig({
      lastSyncedRevision: newRev,
      lastSyncedAt: nowIso,
      lastSyncError: null,
      pendingSync: false,
      spreadsheetName: res.spreadsheetName || cfg.spreadsheetName,
    });
    markWeeklyBackupCompleted();

    return {
      ok: true,
      message: `Đã đồng bộ ${state.documents.length} văn bản & ${state.reports.length} kỳ báo cáo lên Google Sheets (Phiên bản #${newRev}).`,
      revision: newRev,
      updatedAt: nowIso,
    };
  } catch (err: any) {
    const errMsg = err?.message || 'Lỗi đẩy dữ liệu lên Google Sheets.';
    saveGoogleSheetsConfig({ pendingSync: true, lastSyncError: errMsg });
    return { ok: false, message: errMsg };
  }
}

export async function pullStateFromGoogleSheet(
  currentState: AppDataState,
  overwrite = false
): Promise<GoogleSheetsPullResult> {
  const cfg = loadGoogleSheetsConfig();
  if (!isValidAppsScriptUrl(cfg.webAppUrl) || !cfg.secret.trim()) {
    return {
      ok: false,
      message: 'Chưa cấu hình đầy đủ URL Apps Script (/exec) và Mã bí mật.',
    };
  }

  try {
    const res = await postToAppsScript(cfg.webAppUrl, {
      action: 'pull',
      secret: cfg.secret.trim(),
    });

    if (!res?.ok || !res?.data) {
      return {
        ok: false,
        message: res?.error || 'Không đọc được dữ liệu từ Google Sheets.',
      };
    }

    const ocrMerge = mergeRemoteOcrDictionary(res.data);
    const remoteState = parseRemoteSheetsData(res.data, currentState);
    if (
      remoteState.documents.length === 0 &&
      remoteState.schedules.length === 0 &&
      remoteState.reports.length === 0 &&
      Number(res.revision || 0) === 0
    ) {
      return {
        ok: false,
        message: 'Google Sheet hiện đang trống (chưa có dữ liệu sao lưu nào). Hãy bấm "Đồng bộ lên Sheet" trước.',
      };
    }

    const nextState = overwrite
      ? remoteState
      : mergeAppDataStates(currentState, remoteState);

    const rev = Number(res.revision || 0);
    const updatedAt = res.updatedAt || new Date().toISOString();
    saveGoogleSheetsConfig({
      lastSyncedRevision: rev,
      lastSyncedAt: updatedAt,
      lastSyncError: null,
      pendingSync: false,
      spreadsheetName: res.spreadsheetName || cfg.spreadsheetName,
    });

    const ocrNote =
      ocrMerge.addedCount > 0 ? `, +${ocrMerge.addedCount} từ điển OCR` : '';

    return {
      ok: true,
      message: overwrite
        ? `Đã tải đè từ Google Sheets (Phiên bản #${rev}): ${remoteState.documents.length} văn bản, ${remoteState.reports.length} kỳ báo cáo${ocrNote}.`
        : `Đã gộp dữ liệu từ Google Sheets (Phiên bản #${rev}): tổng ${nextState.documents.length} văn bản, ${nextState.reports.length} kỳ báo cáo${ocrNote}.`,
      revision: rev,
      updatedAt,
      deviceName: res.deviceName || '',
      data: nextState,
      stats: {
        documents: remoteState.documents.length,
        schedules: remoteState.schedules.length,
        reports: remoteState.reports.length,
      },
    };
  } catch (err: any) {
    return {
      ok: false,
      message: err?.message || 'Lỗi tải dữ liệu từ Google Sheets.',
    };
  }
}

/**
 * 2-way background check on startup / foreground resume:
 * - If local has unsynced edits (`pendingSync`), pushes (with conflict auto-merge if needed).
 * - Otherwise pings server; if another device pushed a newer revision, automatically pulls it.
 */
export async function checkAndAutoPullFromGoogleSheet(
  currentState: AppDataState
): Promise<GoogleSheetsAutoCheckResult> {
  const cfg = loadGoogleSheetsConfig();
  if (
    !cfg.autoSyncEnabled ||
    !isValidAppsScriptUrl(cfg.webAppUrl) ||
    !cfg.secret.trim() ||
    (typeof navigator !== 'undefined' && !navigator.onLine)
  ) {
    return { action: 'none' };
  }

  // 1. Outbound pending edits take priority (handles both clean push and conflict merge)
  if (cfg.pendingSync) {
    const pushRes = await pushStateToGoogleSheet(currentState, { isBackground: true });
    if (pushRes.ok && pushRes.wasMerged && pushRes.mergedState) {
      return {
        action: 'merged',
        revision: pushRes.revision,
        data: pushRes.mergedState,
        message: pushRes.message,
      };
    }
    if (pushRes.ok) {
      return {
        action: 'pushed',
        revision: pushRes.revision,
        message: pushRes.message,
      };
    }
    return { action: 'none' };
  }

  // 2. Inbound check: only auto-pull when device has already synced at least once (rev > 0)
  //    OR device currently only has initial sample data.
  const ping = await pingGoogleSheet(cfg.webAppUrl, cfg.secret);
  if (!ping.ok) return { action: 'none' };

  const serverRev = Number(ping.revision || 0);
  if (serverRev <= cfg.lastSyncedRevision || serverRev === 0) {
    return { action: 'none' };
  }

  const canOverwriteCleanly = cfg.lastSyncedRevision > 0 || isSampleOnlyData(currentState);
  const pullRes = await pullStateFromGoogleSheet(currentState, canOverwriteCleanly);
  if (pullRes.ok && pullRes.data) {
    return {
      action: 'pulled',
      revision: pullRes.revision,
      data: pullRes.data,
      message: `Đã tự động cập nhật dữ liệu mới từ Google Sheets (Phiên bản #${pullRes.revision || serverRev}).`,
    };
  }
  return { action: 'none' };
}

/**
 * Build ready-to-paste Google Apps Script (Code.gs) with user's secret injected safely.
 */
export function buildAppsScriptTemplate(userSecret?: string): string {
  const safeSecret = (userSecret || 'THAY_MA_BI_MAT_CUA_BAN_TAI_DAY')
    .trim()
    .replace(/\\/g, '\\\\')
    .replace(/'/g, "\\'");

  return `/**
 * QLVB PRO — Google Sheets Auto-Sync Web App (Code.gs)
 * Tự động quản lý đủ 10 sheet (9 bảng chuẩn tương thích QLVB PC + TU_DIEN_OCR) và 1 sheet _META kiểm soát phiên bản.
 *
 * CÁCH CÀI ĐẶT:
 * 1. Mở Google Sheet "QLVB_PRO_AutoBackup" -> Tiện ích mở rộng -> Apps Script
 * 2. Xóa toàn bộ mã cũ, dán toàn bộ đoạn mã này và bấm Lưu (Ctrl+S)
 * 3. Bấm Triển khai (Deploy) -> Triển khai mới (New deployment) -> Loại: Ứng dụng web (Web app)
 *    - Thực thi với tư cách (Execute as): Tôi (Me)
 *    - Ai có quyền truy cập (Who has access): Bất kỳ ai (Anyone)
 * 4. Cấp quyền Google -> Sao chép URL kết thúc bằng /exec dán vào ứng dụng QLVB PRO.
 */

const SYNC_SECRET = '${safeSecret}';

const SHEET_SCHEMAS = {
  VAN_BAN: [
    'id', 'issued', 'number', 'symbol', 'agency', 'summary',
    'notes', 'attachment', 'updated', 'security_level',
    'type_id', 'effect_status', 'expiry_date', 'amendment_text'
  ],
  LICH_BAO_CAO: [
    'id', 'document_id', 'kind', 'start_date', 'day_of_month', 'repeat_rule', 'precision'
  ],
  LICH_SU: [
    'id', 'schedule_id', 'due_date', 'completed_date', 'notes',
    'result_symbol', 'result_attachment', 'result_notes', 'result_updated'
  ],
  NHAT_KY_KET_QUA: [
    'id', 'report_id', 'action', 'changed_at', 'completed_date',
    'result_symbol', 'result_attachment', 'result_notes'
  ],
  LICH_SU_THAY_DOI: [
    'id', 'document_id', 'changed_at', 'action', 'document_label', 'details'
  ],
  LOAI_VAN_BAN: ['id', 'name', 'active'],
  LINH_VUC: ['id', 'name', 'active'],
  VAN_BAN_LINH_VUC: ['document_id', 'field_id'],
  VAN_BAN_SUA_DOI: ['document_id', 'amendment_id'],
  TU_DIEN_OCR: ['wrong', 'right', 'count', 'updated_at']
};

function doGet() {
  return jsonOut_({
    ok: true,
    service: 'QLVB PRO Google Sheets Auto-Sync',
    message: 'Web App đang hoạt động. Sử dụng POST để đồng bộ.'
  });
}

function doPost(e) {
  const lock = LockService.getScriptLock();
  try {
    lock.waitLock(15000);
    const raw = (e && e.postData && e.postData.contents) ? e.postData.contents : '{}';
    const payload = JSON.parse(raw);

    if (!SYNC_SECRET || SYNC_SECRET === 'THAY_MA_BI_MAT_CUA_BAN_TAI_DAY') {
      return jsonOut_({ ok: false, error: 'Chưa đặt mã bí mật SYNC_SECRET trong Apps Script.' });
    }
    if (!payload || String(payload.secret || '') !== SYNC_SECRET) {
      return jsonOut_({ ok: false, error: 'Sai mã bí mật SYNC_SECRET. Vui lòng kiểm tra lại.' });
    }

    const ss = SpreadsheetApp.getActiveSpreadsheet();
    const action = String(payload.action || '');

    if (action === 'ping') {
      const meta = readMeta_(ss);
      return jsonOut_({
        ok: true,
        spreadsheetName: ss.getName(),
        revision: meta.revision,
        updatedAt: meta.updatedAt,
        deviceName: meta.deviceName
      });
    }

    if (action === 'pull') {
      const meta = readMeta_(ss);
      return jsonOut_({
        ok: true,
        spreadsheetName: ss.getName(),
        revision: meta.revision,
        updatedAt: meta.updatedAt,
        deviceName: meta.deviceName,
        data: readAllSheets_(ss)
      });
    }

    if (action === 'push') {
      const meta = readMeta_(ss);
      const force = Boolean(payload.force);
      const expectedRev = payload.expectedRevision;

      if (
        !force &&
        meta.revision > 0 &&
        expectedRev !== null &&
        expectedRev !== undefined &&
        Number(expectedRev) !== meta.revision
      ) {
        return jsonOut_({
          ok: false,
          conflict: true,
          spreadsheetName: ss.getName(),
          revision: meta.revision,
          updatedAt: meta.updatedAt,
          deviceName: meta.deviceName,
          data: readAllSheets_(ss)
        });
      }

      const incomingSheets = payload.sheets || {};
      const sheetNames = Object.keys(SHEET_SCHEMAS);
      for (let i = 0; i < sheetNames.length; i++) {
        const name = sheetNames[i];
        const headers = SHEET_SCHEMAS[name];
        const rows = Array.isArray(incomingSheets[name]) ? incomingSheets[name] : [];
        writeSheet_(ss, name, headers, rows);
      }

      const nextRev = meta.revision + 1;
      const nowIso = new Date().toISOString();
      const deviceName = String(payload.deviceName || 'QLVB PRO');
      writeMeta_(ss, {
        revision: nextRev,
        updatedAt: nowIso,
        deviceName: deviceName
      });

      // Xóa Sheet1 trống mặc định nếu còn tồn tại
      const defaultSheet = ss.getSheetByName('Sheet1') || ss.getSheetByName('Trang tính1');
      if (defaultSheet && ss.getSheets().length > 1 && defaultSheet.getLastRow() === 0) {
        ss.deleteSheet(defaultSheet);
      }

      return jsonOut_({
        ok: true,
        spreadsheetName: ss.getName(),
        revision: nextRev,
        updatedAt: nowIso,
        deviceName: deviceName
      });
    }

    return jsonOut_({ ok: false, error: 'Hành động không hợp lệ: ' + action });
  } catch (err) {
    return jsonOut_({ ok: false, error: String(err && err.message ? err.message : err) });
  } finally {
    try { lock.releaseLock(); } catch (_) {}
  }
}

function writeSheet_(ss, name, headers, rows) {
  let sheet = ss.getSheetByName(name);
  if (!sheet) {
    sheet = ss.insertSheet(name);
  }
  sheet.clearContents();
  const normalizedRows = [headers];
  for (let i = 0; i < rows.length; i++) {
    const r = Array.isArray(rows[i]) ? rows[i] : [];
    const fixed = [];
    for (let c = 0; c < headers.length; c++) {
      const val = r[c];
      fixed.push(val === null || val === undefined ? '' : String(val));
    }
    normalizedRows.push(fixed);
  }

  const range = sheet.getRange(1, 1, normalizedRows.length, headers.length);
  range.setNumberFormat('@');
  range.setValues(normalizedRows);
  sheet.setFrozenRows(1);
  sheet.getRange(1, 1, 1, headers.length).setFontWeight('bold');
}

function readAllSheets_(ss) {
  const out = {};
  const sheetNames = Object.keys(SHEET_SCHEMAS);
  for (let i = 0; i < sheetNames.length; i++) {
    const name = sheetNames[i];
    const sheet = ss.getSheetByName(name);
    if (!sheet || sheet.getLastRow() < 2) {
      out[name] = [];
      continue;
    }
    const values = sheet.getDataRange().getDisplayValues();
    const headers = values[0];
    const list = [];
    for (let r = 1; r < values.length; r++) {
      const rowObj = {};
      let hasAny = false;
      for (let c = 0; c < headers.length; c++) {
        const key = String(headers[c] || '').trim();
        if (!key) continue;
        const cell = values[r][c];
        if (cell !== '') hasAny = true;
        rowObj[key] = cell;
      }
      if (hasAny) list.push(rowObj);
    }
    out[name] = list;
  }
  return out;
}

function readMeta_(ss) {
  const sheet = ss.getSheetByName('_META');
  if (!sheet || sheet.getLastRow() < 2) {
    return { revision: 0, updatedAt: '', deviceName: '' };
  }
  const values = sheet.getDataRange().getDisplayValues();
  const map = {};
  for (let r = 1; r < values.length; r++) {
    if (values[r][0]) map[String(values[r][0]).trim()] = String(values[r][1] || '');
  }
  return {
    revision: parseInt(map.revision || '0', 10) || 0,
    updatedAt: map.updatedAt || '',
    deviceName: map.deviceName || ''
  };
}

function writeMeta_(ss, meta) {
  let sheet = ss.getSheetByName('_META');
  if (!sheet) {
    sheet = ss.insertSheet('_META');
  }
  sheet.clearContents();
  const rows = [
    ['key', 'value'],
    ['revision', String(meta.revision)],
    ['updatedAt', String(meta.updatedAt)],
    ['deviceName', String(meta.deviceName)],
    ['format', 'QLVB_PRO_9_SHEETS']
  ];
  const range = sheet.getRange(1, 1, rows.length, 2);
  range.setNumberFormat('@');
  range.setValues(rows);
  sheet.setFrozenRows(1);
}

function jsonOut_(obj) {
  return ContentService
    .createTextOutput(JSON.stringify(obj))
    .setMimeType(ContentService.MimeType.JSON);
}
`;
}
