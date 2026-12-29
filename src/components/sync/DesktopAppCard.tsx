import React, { useEffect, useState } from 'react';
import { Monitor, Cpu, BellRing, Power, Minimize2, RefreshCw, ChevronDown, ChevronUp } from 'lucide-react';
import {
  DesktopAppSettings,
  getDesktopSettings,
  hideDesktopWindowToTray,
  isTauriDesktop,
  sendDesktopToastDetailed,
  updateDesktopSettings,
} from '../../utils/tauriDesktop';
import { showToast } from '../AppFeedback';

export const DesktopAppCard: React.FC = () => {
  const [isDesktop] = useState(() => isTauriDesktop());
  const [settings, setSettings] = useState<DesktopAppSettings | null>(null);
  const [isSaving, setIsSaving] = useState(false);
  const [isExpanded, setIsExpanded] = useState(false);

  useEffect(() => {
    if (!isDesktop) return;
    let active = true;
    getDesktopSettings().then((res) => {
      if (active && res) setSettings(res);
    });
    return () => {
      active = false;
    };
  }, [isDesktop]);

  if (!isDesktop || !settings) return null;

  const applyPatch = async (patch: Partial<DesktopAppSettings>, toastMsg?: string) => {
    setIsSaving(true);
    try {
      const next = await updateDesktopSettings(patch);
      if (next) {
        setSettings(next);
        if (toastMsg) showToast(toastMsg, 'success');
      }
    } finally {
      setIsSaving(false);
    }
  };

  const handleTestToast = async () => {
    const res = await sendDesktopToastDetailed(
      'QLVB PRO Desktop',
      'Thông báo Windows hoạt động bình thường ngay cả khi đã thu gọn giải phóng RAM!'
    );
    if (res.ok) {
      showToast('Đã gửi thông báo Windows thử nghiệm.', 'success');
    } else {
      const detail = res.error ? ` ${res.error}` : '';
      showToast(
        `Không gửi được thông báo Windows.${detail} Kiểm tra Settings → System → Notifications hoặc tắt Do Not Disturb.`,
        'error'
      );
    }
  };

  return (
    <div className="bg-white dark:bg-slate-900 rounded-3xl border-2 border-sky-300 dark:border-sky-500/60 shadow-xs overflow-hidden">
      <button
        type="button"
        onClick={() => setIsExpanded((prev) => !prev)}
        aria-expanded={isExpanded}
        className={`w-full p-4 flex items-center justify-between gap-3 bg-white dark:bg-slate-900 hover:bg-sky-50/50 dark:hover:bg-slate-800/80 text-slate-800 dark:text-slate-100 text-left cursor-pointer transition-colors ${
          isExpanded ? 'border-b border-sky-100 dark:border-slate-700/80' : ''
        }`}
      >
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="w-9 h-9 rounded-xl bg-sky-50 dark:bg-sky-950/60 border border-sky-200 dark:border-sky-700/70 flex items-center justify-center shrink-0">
            <Monitor className="w-5 h-5 text-blue-600 dark:text-sky-400" />
          </div>
          <div className="min-w-0">
            <h3 className="text-sm font-bold text-slate-800 dark:text-slate-100 tracking-tight truncate">
              Ứng dụng Desktop PC (Tiết kiệm RAM & Chạy nền)
            </h3>
            <p className="text-[11px] text-slate-500 dark:text-slate-400 font-medium truncate">
              Tauri WebView2 + nhân Rust chạy ngầm nhận hạn báo cáo & khởi động cùng Windows
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <span className="text-[10px] font-bold px-2.5 py-1 rounded-lg bg-emerald-50 dark:bg-emerald-950/70 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-700/70">
            Portable EXE
          </span>
          {isExpanded ? (
            <ChevronUp className="w-4 h-4 text-sky-600 dark:text-sky-400" />
          ) : (
            <ChevronDown className="w-4 h-4 text-sky-600 dark:text-sky-400" />
          )}
        </div>
      </button>

      {isExpanded && (
      <div className="p-4 space-y-3">
        {/* Toggle 1: Close to Tray */}
        <label className="flex items-start justify-between gap-3 p-3 rounded-xl border border-slate-200 dark:border-slate-700/80 hover:border-blue-200 dark:hover:border-blue-700 hover:bg-blue-50/30 dark:hover:bg-slate-800/60 cursor-pointer transition-colors">
          <div className="flex items-start gap-2.5">
            <Minimize2 className="w-4 h-4 text-blue-600 dark:text-blue-400 shrink-0 mt-0.5" />
            <div>
              <div className="text-xs font-bold text-slate-800 dark:text-slate-100">
                Thu nhỏ xuống khay hệ thống khi bấm đóng (×)
              </div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5">
                Thay vì thoát hẳn, ứng dụng tiếp tục chạy ngầm bên cạnh đồng hồ Windows (bấm chuột phải icon để thoát hẳn).
              </div>
            </div>
          </div>
          <input
            type="checkbox"
            disabled={isSaving}
            checked={settings.closeToTray}
            onChange={(e) =>
              void applyPatch(
                { closeToTray: e.target.checked },
                e.target.checked ? 'Đã bật chạy nền trong khay hệ thống.' : 'Đã tắt thu nhỏ xuống khay.'
              )
            }
            className="w-4 h-4 mt-0.5 accent-blue-600 rounded cursor-pointer shrink-0"
          />
        </label>

        {/* Toggle 2: Unload WebView2 when hidden */}
        <label className="flex items-start justify-between gap-3 p-3 rounded-xl border border-emerald-200 dark:border-emerald-800/70 bg-emerald-50/40 dark:bg-emerald-950/30 hover:bg-emerald-50/70 dark:hover:bg-emerald-950/50 cursor-pointer transition-colors">
          <div className="flex items-start gap-2.5">
            <Cpu className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0 mt-0.5" />
            <div>
              <div className="text-xs font-bold text-emerald-950 dark:text-emerald-200">
                Giải phóng WebView2 khi chạy nền (Siêu tiết kiệm RAM ~10 MB)
              </div>
              <div className="text-[11px] text-emerald-800/80 dark:text-emerald-300/80 mt-0.5">
                Khi thu gọn xuống khay, tiến trình trình duyệt WebView2 sẽ đóng hoàn toàn để trả lại ~180 MB RAM cho máy tính; chỉ còn nhân Rust ~10 MB canh hạn và gửi thông báo. Bấm icon khay sẽ mở lại tức thì.
              </div>
            </div>
          </div>
          <input
            type="checkbox"
            disabled={isSaving || !settings.closeToTray}
            checked={settings.unloadWebviewOnHide}
            onChange={(e) =>
              void applyPatch(
                { unloadWebviewOnHide: e.target.checked },
                e.target.checked
                  ? 'Đã bật giải phóng WebView2 khi chạy nền.'
                  : 'Đã chuyển sang chế độ ẩn nhanh (giữ WebView2).'
              )
            }
            className="w-4 h-4 mt-0.5 accent-emerald-600 rounded cursor-pointer shrink-0"
          />
        </label>

        {/* Toggle 3: Autostart with Windows */}
        <label className="flex items-start justify-between gap-3 p-3 rounded-xl border border-slate-200 dark:border-slate-700/80 hover:border-blue-200 dark:hover:border-blue-700 hover:bg-blue-50/30 dark:hover:bg-slate-800/60 cursor-pointer transition-colors">
          <div className="flex items-start gap-2.5">
            <Power className="w-4 h-4 text-indigo-600 dark:text-indigo-400 shrink-0 mt-0.5" />
            <div>
              <div className="text-xs font-bold text-slate-800 dark:text-slate-100">
                Khởi động cùng Windows (chế độ nền nhẹ)
              </div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5">
                Tự chạy ở khay hệ thống khi mở máy (không bật cửa sổ nặng, không tốn RAM khởi động).
              </div>
            </div>
          </div>
          <input
            type="checkbox"
            disabled={isSaving}
            checked={settings.autostartEnabled}
            onChange={(e) =>
              void applyPatch(
                { autostartEnabled: e.target.checked },
                e.target.checked
                  ? 'Đã bật khởi động cùng Windows (chạy nền).'
                  : 'Đã tắt khởi động cùng Windows.'
              )
            }
            className="w-4 h-4 mt-0.5 accent-indigo-600 rounded cursor-pointer shrink-0"
          />
        </label>

        {/* Toggle 4: Native Windows Toast */}
        <label className="flex items-start justify-between gap-3 p-3 rounded-xl border border-slate-200 dark:border-slate-700/80 hover:border-blue-200 dark:hover:border-blue-700 hover:bg-blue-50/30 dark:hover:bg-slate-800/60 cursor-pointer transition-colors">
          <div className="flex items-start gap-2.5">
            <BellRing className="w-4 h-4 text-amber-600 dark:text-amber-400 shrink-0 mt-0.5" />
            <div>
              <div className="text-xs font-bold text-slate-800 dark:text-slate-100">
                Thông báo Windows Toast định kỳ (09:00, 14:00 & Thứ 2 sao lưu)
              </div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5">
                Nhân Rust tự nhắc việc đến hạn / quá hạn và lịch sao lưu ngay cả khi WebView2 đã giải phóng RAM.
              </div>
            </div>
          </div>
          <input
            type="checkbox"
            disabled={isSaving}
            checked={settings.notifyEnabled}
            onChange={(e) =>
              void applyPatch(
                { notifyEnabled: e.target.checked },
                e.target.checked ? 'Đã bật thông báo Windows Toast.' : 'Đã tắt thông báo Windows Toast.'
              )
            }
            className="w-4 h-4 mt-0.5 accent-amber-600 rounded cursor-pointer shrink-0"
          />
        </label>

        {/* Toggle 4b: Startup / Windows login reminder */}
        <label className="flex items-start justify-between gap-3 p-3 rounded-xl border border-slate-200 dark:border-slate-700/80 hover:border-blue-200 dark:hover:border-blue-700 hover:bg-blue-50/30 dark:hover:bg-slate-800/60 cursor-pointer transition-colors">
          <div className="flex items-start gap-2.5">
            <BellRing className="w-4 h-4 text-sky-600 dark:text-sky-400 shrink-0 mt-0.5" />
            <div>
              <div className="text-xs font-bold text-slate-800 dark:text-slate-100">
                Nhắc kiểm tra mỗi lần mở ứng dụng / đăng nhập máy tính
              </div>
              <div className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5">
                Tự hiện thông báo tóm tắt hạn báo cáo (hoặc nhắc kiểm tra lịch hôm nay) sau khi mở app hoặc đăng nhập Windows.
              </div>
            </div>
          </div>
          <input
            type="checkbox"
            disabled={isSaving || !settings.notifyEnabled}
            checked={settings.notifyOnStartup ?? true}
            onChange={(e) =>
              void applyPatch(
                { notifyOnStartup: e.target.checked },
                e.target.checked
                  ? 'Đã bật nhắc kiểm tra khi mở app / đăng nhập Windows.'
                  : 'Đã tắt nhắc kiểm tra khi mở app.'
              )
            }
            className="w-4 h-4 mt-0.5 accent-sky-600 rounded cursor-pointer shrink-0"
          />
        </label>

        {/* Toggle 5: Background Google Sheets polling */}
        <div className="flex flex-wrap items-center justify-between gap-3 p-3 rounded-xl border border-slate-200 dark:border-slate-700/80 bg-slate-50/70 dark:bg-slate-800/60">
          <label className="flex items-center gap-2.5 cursor-pointer flex-1 min-w-[220px]">
            <input
              type="checkbox"
              disabled={isSaving}
              checked={settings.bgSyncEnabled}
              onChange={(e) =>
                void applyPatch(
                  { bgSyncEnabled: e.target.checked },
                  e.target.checked
                    ? 'Đã bật kiểm tra Google Sheets khi chạy nền.'
                    : 'Đã tắt kiểm tra Google Sheets khi chạy nền.'
                )
              }
              className="w-4 h-4 accent-blue-600 rounded cursor-pointer shrink-0"
            />
            <div className="flex items-center gap-1.5 text-xs font-bold text-slate-800 dark:text-slate-100">
              <RefreshCw className="w-3.5 h-3.5 text-blue-600 dark:text-blue-400 shrink-0" />
              <span>Nhân Rust tự kiểm tra Google Sheets khi ẩn</span>
            </div>
          </label>
          <select
            disabled={isSaving || !settings.bgSyncEnabled}
            value={settings.bgSyncIntervalMin}
            onChange={(e) =>
              void applyPatch({ bgSyncIntervalMin: Number(e.target.value) || 15 })
            }
            className="text-xs font-semibold text-slate-700 dark:text-slate-200 bg-white dark:bg-slate-900 border border-slate-300 dark:border-slate-700 rounded-lg px-2.5 py-1.5 outline-none focus:border-blue-500 disabled:opacity-50"
          >
            <option value={5}>Mỗi 5 phút</option>
            <option value={10}>Mỗi 10 phút</option>
            <option value={15}>Mỗi 15 phút</option>
            <option value={30}>Mỗi 30 phút</option>
            <option value={60}>Mỗi 1 tiếng</option>
            <option value={1440}>Mỗi 1 ngày</option>
          </select>
        </div>

        {/* Quick actions */}
        <div className="flex flex-wrap items-center gap-2 pt-1">
          <button
            type="button"
            onClick={() => void handleTestToast()}
            className="px-3.5 py-2 rounded-xl bg-amber-50 dark:bg-amber-950/60 text-amber-800 dark:text-amber-200 border border-amber-200 dark:border-amber-800/70 hover:bg-amber-100 dark:hover:bg-amber-900/60 text-xs font-bold flex items-center gap-1.5 transition-colors cursor-pointer"
          >
            <BellRing className="w-3.5 h-3.5" />
            Gửi thông báo Windows thử
          </button>
          <button
            type="button"
            onClick={() => void hideDesktopWindowToTray()}
            className="px-3.5 py-2 rounded-xl bg-slate-900 dark:bg-blue-600 text-white hover:bg-slate-800 dark:hover:bg-blue-500 text-xs font-bold flex items-center gap-1.5 transition-colors cursor-pointer"
          >
            <Minimize2 className="w-3.5 h-3.5" />
            Thu gọn xuống khay ngay (Tiết kiệm RAM)
          </button>
        </div>
      </div>
      )}
    </div>
  );
};
