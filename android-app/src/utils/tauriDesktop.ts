/**
 * Lightweight bridge between the QLVB PRO web UI and the Tauri v2 + Rust desktop host.
 * Strictly no-op when running in standard browser, PWA, single-HTML, or Android APK.
 */

export interface DesktopAppSettings {
  closeToTray: boolean;
  unloadWebviewOnHide: boolean;
  autostartEnabled: boolean;
  notifyEnabled: boolean;
  notifyOnStartup: boolean;
  bgSyncEnabled: boolean;
  bgSyncIntervalMin: number;
}

export interface DesktopDueAlertSummary {
  id: string;
  dueDate: string;
  docCode: string;
  summary: string;
}

export interface DesktopBgStatePayload {
  webAppUrl?: string;
  secret?: string;
  lastSyncedRevision?: number;
  spreadsheetName?: string | null;
  overdueCount: number;
  urgentTodayCount: number;
  soon7Count: number;
  totalAlertsCount: number;
  dueAlerts: DesktopDueAlertSummary[];
  lastBackupAt: string | null;
}

interface TauriGlobal {
  core?: {
    invoke?: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  };
  event?: {
    listen?: (
      event: string,
      handler: (e: { payload: unknown }) => void
    ) => Promise<() => void>;
  };
}

function getTauriGlobal(): TauriGlobal | null {
  if (typeof window === 'undefined') return null;
  const candidate = (window as unknown as { __TAURI__?: TauriGlobal }).__TAURI__;
  if (candidate?.core?.invoke) return candidate;
  return null;
}

export function isTauriDesktop(): boolean {
  return getTauriGlobal() !== null;
}

async function invokeTauri<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
  const tauri = getTauriGlobal();
  if (!tauri?.core?.invoke) return null;
  try {
    return await tauri.core.invoke<T>(cmd, args);
  } catch (err) {
    console.warn(`QLVB Desktop invoke(${cmd}) failed:`, err);
    return null;
  }
}

export async function getDesktopSettings(): Promise<DesktopAppSettings | null> {
  return invokeTauri<DesktopAppSettings>('get_desktop_settings');
}

export async function updateDesktopSettings(
  patch: Partial<DesktopAppSettings>
): Promise<DesktopAppSettings | null> {
  return invokeTauri<DesktopAppSettings>('update_desktop_settings', { patch });
}

export async function syncDesktopBgState(payload: DesktopBgStatePayload): Promise<void> {
  await invokeTauri('sync_desktop_bg_state', { payload });
}

export async function sendDesktopToastDetailed(
  title: string,
  body: string
): Promise<{ ok: boolean; error?: string }> {
  const tauri = getTauriGlobal();
  if (!tauri?.core?.invoke) {
    return { ok: false, error: 'Chưa kết nối được cầu nối Tauri Desktop.' };
  }
  try {
    await tauri.core.invoke('send_desktop_toast', { title, body });
    return { ok: true };
  } catch (err) {
    console.warn('QLVB Desktop toast failed:', err);
    const msg =
      typeof err === 'string'
        ? err
        : err instanceof Error
          ? err.message
          : 'Lỗi không xác định khi gửi thông báo Windows.';
    return { ok: false, error: msg };
  }
}

export async function sendDesktopToast(title: string, body: string): Promise<boolean> {
  const res = await sendDesktopToastDetailed(title, body);
  return res.ok;
}

export async function hideDesktopWindowToTray(): Promise<void> {
  await invokeTauri('hide_to_tray');
}

export async function listenDesktopEvent(
  eventName: string,
  handler: (payload: unknown) => void
): Promise<() => void> {
  const tauri = getTauriGlobal();
  if (!tauri?.event?.listen) return () => {};
  try {
    return await tauri.event.listen(eventName, (e) => handler(e.payload));
  } catch {
    return () => {};
  }
}
