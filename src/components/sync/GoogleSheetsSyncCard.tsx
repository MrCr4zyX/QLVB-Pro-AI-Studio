import React, { useState, useEffect, useRef } from 'react';
import {
  FileSpreadsheet,
  RefreshCw,
  Upload,
  Download,
  CheckCircle2,
  AlertCircle,
  Copy,
  Check,
  Eye,
  EyeOff,
  ChevronDown,
  ChevronUp,
  Sparkles,
  CloudOff,
  ShieldCheck,
  Code2,
  Share2,
  ClipboardPaste,
  SlidersHorizontal,
} from 'lucide-react';
import { AppDataState } from '../../types';
import {
  GoogleSheetsSyncConfig,
  GSHEETS_STATUS_EVENT,
  loadGoogleSheetsConfig,
  saveGoogleSheetsConfig,
  isValidAppsScriptUrl,
  isSampleOnlyData,
  generateStrongSyncSecret,
  encodeQuickSyncBundle,
  decodeQuickSyncBundle,
  pingGoogleSheet,
  pushStateToGoogleSheet,
  pullStateFromGoogleSheet,
  buildAppsScriptTemplate,
} from '../../services/googleSheetsSyncService';
import { playSuccessChime, playAlertChime } from '../../utils/soundUtils';
import { showConfirm, showToast } from '../AppFeedback';

interface GoogleSheetsSyncCardProps {
  appState: AppDataState;
  onApplyRemoteState: (newState: AppDataState) => void;
  formatDateTime: (dateStr: string) => string;
}

async function copyTextSafely(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fallback below
  }
  try {
    const textarea = document.createElement('textarea');
    textarea.value = text;
    textarea.setAttribute('readonly', '');
    textarea.style.position = 'fixed';
    textarea.style.opacity = '0';
    document.body.appendChild(textarea);
    textarea.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(textarea);
    return ok;
  } catch {
    return false;
  }
}

export const GoogleSheetsSyncCard: React.FC<GoogleSheetsSyncCardProps> = ({
  appState,
  onApplyRemoteState,
  formatDateTime,
}) => {
  const [config, setConfig] = useState<GoogleSheetsSyncConfig>(() => loadGoogleSheetsConfig());
  const [urlInput, setUrlInput] = useState(() => loadGoogleSheetsConfig().webAppUrl);
  const [secretInput, setSecretInput] = useState(() => loadGoogleSheetsConfig().secret);
  const [showSecret, setShowSecret] = useState(false);
  const [pullOverwrite, setPullOverwrite] = useState(false);
  const [showConfigPanel, setShowConfigPanel] = useState(() => {
    const initial = loadGoogleSheetsConfig();
    return !(isValidAppsScriptUrl(initial.webAppUrl) && initial.secret.trim().length > 0);
  });
  const [showGuide, setShowGuide] = useState(() => !loadGoogleSheetsConfig().webAppUrl);
  const [copiedCode, setCopiedCode] = useState(false);
  const [copiedQuickBundle, setCopiedQuickBundle] = useState(false);
  const [showPasteBox, setShowPasteBox] = useState(false);
  const [quickBundleInput, setQuickBundleInput] = useState('');
  const [busyAction, setBusyAction] = useState<'ping' | 'push' | 'pull' | null>(null);
  const [statusBanner, setStatusBanner] = useState<{
    type: 'success' | 'error' | 'info';
    text: string;
  } | null>(null);
  const copyTimerRef = useRef<number | null>(null);
  const bundleTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const onConfigUpdated = (e: Event) => {
      const detail = (e as CustomEvent<GoogleSheetsSyncConfig>).detail;
      if (detail) {
        setConfig(detail);
      } else {
        setConfig(loadGoogleSheetsConfig());
      }
    };
    window.addEventListener(GSHEETS_STATUS_EVENT, onConfigUpdated);
    return () => {
      window.removeEventListener(GSHEETS_STATUS_EVENT, onConfigUpdated);
      if (copyTimerRef.current) window.clearTimeout(copyTimerRef.current);
      if (bundleTimerRef.current) window.clearTimeout(bundleTimerRef.current);
    };
  }, []);

  const isUrlValid = isValidAppsScriptUrl(urlInput);
  const isConfigured = isUrlValid && secretInput.trim().length > 0;

  const persistInputs = () => {
    const updated = saveGoogleSheetsConfig({
      webAppUrl: urlInput.trim(),
      secret: secretInput.trim(),
    });
    setConfig(updated);
    return updated;
  };

  const handleGenerateSecret = async () => {
    if (secretInput.trim().length > 0) {
      const confirmed = await showConfirm({
        title: 'Đổi mã bí mật SYNC_SECRET?',
        message:
          'Bạn đã có mã bí mật. Nếu tạo mã mới, bạn sẽ cần cập nhật lại mã này trong Apps Script (Code.gs) trên Google Sheet và trên các thiết bị khác. Tiếp tục tạo mã mới?',
        confirmText: 'Tạo mã mới',
        cancelText: 'Giữ mã cũ',
        danger: true,
      });
      if (!confirmed) return;
    }
    const nextSecret = generateStrongSyncSecret();
    setSecretInput(nextSecret);
    setShowSecret(true);
    const updated = saveGoogleSheetsConfig({ secret: nextSecret });
    setConfig(updated);
    showToast('Đã tạo mã bí mật mới. Hãy copy lại mã Apps Script để dán vào Google Sheet.', 'info');
  };

  const handleCopyQuickBundle = async () => {
    const bundle = encodeQuickSyncBundle(urlInput.trim(), secretInput.trim());
    if (!bundle) {
      setStatusBanner({
        type: 'error',
        text: 'Hãy nhập đủ URL Apps Script (/exec) và Mã bí mật trước khi sao chép mã cài nhanh.',
      });
      return;
    }
    const ok = await copyTextSafely(bundle);
    if (ok) {
      setCopiedQuickBundle(true);
      showToast('Đã sao chép Mã cài nhanh! Dán 1 lần trên PWA/APK máy mới để kết nối ngay.', 'success');
      if (bundleTimerRef.current) window.clearTimeout(bundleTimerRef.current);
      bundleTimerRef.current = window.setTimeout(() => setCopiedQuickBundle(false), 3000);
    } else {
      showToast('Trình duyệt không cho phép tự sao chép. Vui lòng thử lại.', 'warning');
    }
  };

  const handleApplyQuickBundle = async () => {
    const decoded = decodeQuickSyncBundle(quickBundleInput);
    if (!decoded) {
      setStatusBanner({
        type: 'error',
        text: 'Mã cài nhanh không hợp lệ. Hãy sao chép nguyên chuỗi bắt đầu bằng QLVB_SYNC_V1: từ máy đã kết nối.',
      });
      return;
    }
    setUrlInput(decoded.webAppUrl);
    setSecretInput(decoded.secret);
    const updated = saveGoogleSheetsConfig({
      webAppUrl: decoded.webAppUrl,
      secret: decoded.secret,
      lastSyncError: null,
    });
    setConfig(updated);
    setQuickBundleInput('');
    setShowPasteBox(false);

    setBusyAction('ping');
    setStatusBanner({ type: 'info', text: 'Đã nạp cấu hình! Đang kiểm tra kết nối tới Google Sheets...' });
    const res = await pingGoogleSheet(decoded.webAppUrl, decoded.secret);
    setBusyAction(null);
    if (res.ok) {
      playSuccessChime();
      setStatusBanner({
        type: 'success',
        text: `${res.message}. Bạn có thể bấm "Tải về từ Sheet" rồi bật Tự động đồng bộ.`,
      });
      setShowGuide(false);
    } else {
      playAlertChime();
      setStatusBanner({ type: 'error', text: res.message });
    }
  };

  const handleCopyScript = async () => {
    const code = buildAppsScriptTemplate(secretInput.trim());
    const ok = await copyTextSafely(code);
    if (ok) {
      setCopiedCode(true);
      showToast('Đã sao chép toàn bộ mã Apps Script (Code.gs)!', 'success');
      if (copyTimerRef.current) window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = window.setTimeout(() => setCopiedCode(false), 3000);
    } else {
      showToast('Trình duyệt không cho phép tự sao chép. Hãy mở khung mã bên dưới để copy thủ công.', 'warning');
    }
  };

  const handleTestConnection = async () => {
    persistInputs();
    if (!isUrlValid) {
      setStatusBanner({
        type: 'error',
        text: 'URL Apps Script chưa đúng định dạng (phải là https://script.google.com/macros/s/.../exec).',
      });
      return;
    }
    if (!secretInput.trim()) {
      setStatusBanner({
        type: 'error',
        text: 'Vui lòng nhập hoặc tạo Mã bí mật (SYNC_SECRET) trùng khớp với mã trong Apps Script.',
      });
      return;
    }

    setBusyAction('ping');
    setStatusBanner({ type: 'info', text: 'Đang kiểm tra kết nối tới Google Sheets...' });
    const res = await pingGoogleSheet(urlInput.trim(), secretInput.trim());
    setBusyAction(null);

    if (res.ok) {
      playSuccessChime();
      setStatusBanner({ type: 'success', text: res.message });
      setShowGuide(false);
    } else {
      playAlertChime();
      setStatusBanner({ type: 'error', text: res.message });
    }
  };

  const handleToggleAutoSync = () => {
    if (!config.autoSyncEnabled && !isConfigured) {
      setStatusBanner({
        type: 'error',
        text: 'Vui lòng dán URL Apps Script (/exec) và Mã bí mật trước khi bật tự động đồng bộ.',
      });
      return;
    }
    const nextEnabled = !config.autoSyncEnabled;
    const updated = saveGoogleSheetsConfig({
      webAppUrl: urlInput.trim(),
      secret: secretInput.trim(),
      autoSyncEnabled: nextEnabled,
    });
    setConfig(updated);
    showToast(
      nextEnabled
        ? 'Đã bật tự động đồng bộ 24/7 lên Google Sheets!'
        : 'Đã tắt chế độ tự động đồng bộ Google Sheets.',
      nextEnabled ? 'success' : 'info'
    );
  };

  const handlePushNow = async () => {
    const activeCfg = persistInputs();

    // Safety guard 1: confirm before pushing 0 documents
    if (appState.documents.length === 0) {
      const confirmedEmpty = await showConfirm({
        title: 'Xác nhận đồng bộ dữ liệu trống?',
        message:
          'Trên máy hiện có 0 văn bản. Nếu tiếp tục đồng bộ lên Google Sheet đang khớp phiên bản, dữ liệu trên Sheet có thể bị cập nhật về trống. Bạn có chắc chắn muốn tiếp tục?',
        confirmText: 'Vẫn đồng bộ lên',
        cancelText: 'Hủy',
        danger: true,
      });
      if (!confirmedEmpty) return;
    }

    // Safety guard 2: new device with only 5 sample docs pushing to an already-populated Sheet
    if (activeCfg.lastSyncedRevision === 0 && isSampleOnlyData(appState)) {
      setBusyAction('ping');
      const ping = await pingGoogleSheet(urlInput.trim(), secretInput.trim());
      setBusyAction(null);
      if (ping.ok && (ping.revision || 0) > 0) {
        const pullInstead = await showConfirm({
          title: 'Google Sheet đã có dữ liệu thật!',
          message: `Google Sheet hiện đang có Phiên bản #${ping.revision}, còn máy này mới chỉ có 5 văn bản mẫu. Nếu đồng bộ lên, 5 văn bản mẫu sẽ bị trộn chung vào Sheet. Bạn có muốn Tải về từ Sheet (thay cho dữ liệu mẫu) ngay không?`,
          confirmText: 'Tải về từ Sheet ngay',
          cancelText: 'Hủy thao tác',
        });
        if (pullInstead) {
          setBusyAction('pull');
          setStatusBanner({ type: 'info', text: 'Đang tải dữ liệu thật từ Google Sheets về máy...' });
          const pullRes = await pullStateFromGoogleSheet(appState, true);
          setBusyAction(null);
          if (pullRes.ok && pullRes.data) {
            onApplyRemoteState(pullRes.data);
            playSuccessChime();
            setStatusBanner({ type: 'success', text: pullRes.message });
            showToast('Đã tải dữ liệu thật từ Google Sheets về máy!', 'success');
          } else {
            playAlertChime();
            setStatusBanner({ type: 'error', text: pullRes.message });
          }
        }
        return;
      }
    }

    setBusyAction('push');
    setStatusBanner({ type: 'info', text: 'Đang đồng bộ 10 bảng dữ liệu lên Google Sheets...' });
    const res = await pushStateToGoogleSheet(appState, {
      configOverride: { webAppUrl: urlInput.trim(), secret: secretInput.trim() },
    });
    setBusyAction(null);

    if (res.ok) {
      if (res.mergedState) {
        onApplyRemoteState(res.mergedState);
      }
      playSuccessChime();
      setStatusBanner({ type: 'success', text: res.message });
      showToast('Đã đồng bộ dữ liệu lên Google Sheets thành công!', 'success');
    } else {
      playAlertChime();
      setStatusBanner({ type: res.queuedOffline ? 'info' : 'error', text: res.message });
    }
  };

  const handlePullNow = async () => {
    persistInputs();
    if (pullOverwrite) {
      const confirmed = await showConfirm({
        title: 'Ghi đè dữ liệu từ Google Sheets',
        message:
          'Chế độ Ghi đè sẽ thay thế toàn bộ dữ liệu hiện tại trên máy bằng dữ liệu trên Google Sheet. Bạn có chắc chắn tiếp tục?',
        confirmText: 'Tải & Ghi đè',
        cancelText: 'Hủy',
        danger: true,
      });
      if (!confirmed) return;
    }

    setBusyAction('pull');
    setStatusBanner({ type: 'info', text: 'Đang tải dữ liệu từ Google Sheets về máy...' });
    const res = await pullStateFromGoogleSheet(appState, pullOverwrite);
    setBusyAction(null);

    if (res.ok && res.data) {
      onApplyRemoteState(res.data);
      playSuccessChime();
      setStatusBanner({ type: 'success', text: res.message });
      showToast('Đã đồng bộ dữ liệu từ Google Sheets về máy!', 'success');
    } else {
      playAlertChime();
      setStatusBanner({ type: 'error', text: res.message });
    }
  };

  return (
    <div className="bg-white dark:bg-slate-900 rounded-3xl p-4 border-2 border-slate-200/90 dark:border-slate-700/80 shadow-xs space-y-3.5">
      {/* Header */}
      <div className="flex items-center justify-between gap-2">
        <h3 className="text-xs font-bold text-slate-900 dark:text-slate-100 flex items-center gap-1.5 uppercase tracking-tight">
          <FileSpreadsheet className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0" />
          <span>GOOGLE SHEETS TỰ ĐỘNG 24/7</span>
        </h3>
        <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-slate-100 dark:bg-slate-800 text-slate-700 dark:text-slate-300 border border-slate-200 dark:border-slate-700 shrink-0">
          Không hết hạn phiên
        </span>
      </div>

      <p className="text-xs text-slate-600 dark:text-slate-300 leading-relaxed">
        Tự động đồng bộ đủ 10 bảng (9 bảng chuẩn PC + <code className="dark:text-sky-300">TU_DIEN_OCR</code>) vào 1 file{' '}
        <strong className="text-slate-800 dark:text-slate-100">
          {config.spreadsheetName || 'QLVB_PRO_AutoBackup'}
        </strong>{' '}
        duy nhất. Hoạt động song song và độc lập với Google Drive.
      </p>

      {/* Sync status bar */}
      <div className="bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700/80 rounded-2xl px-3 py-2.5 flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="flex items-center gap-2 min-w-0">
          {config.pendingSync ? (
            <CloudOff className="w-4 h-4 text-amber-600 dark:text-amber-400 shrink-0" />
          ) : config.lastSyncedAt ? (
            <CheckCircle2 className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0" />
          ) : (
            <ShieldCheck className="w-4 h-4 text-slate-400 dark:text-slate-500 shrink-0" />
          )}
          <span className="text-slate-700 dark:text-slate-200 font-medium truncate">
            {config.pendingSync
              ? 'Đang có thay đổi chờ đồng bộ lên Sheet (tự chạy khi có mạng)'
              : config.lastSyncedAt
              ? `Đồng bộ gần nhất: ${formatDateTime(config.lastSyncedAt)} • Phiên bản #${config.lastSyncedRevision}`
              : 'Chưa kết nối Google Sheet tự động'}
          </span>
        </div>

        {/* Auto-sync toggle */}
        <button
          type="button"
          onClick={handleToggleAutoSync}
          className={`inline-flex items-center gap-2 px-2.5 py-1 rounded-xl text-[11px] font-bold border transition shrink-0 ${
            config.autoSyncEnabled
              ? 'bg-blue-50 dark:bg-blue-950/70 border-blue-200 dark:border-blue-700 text-blue-700 dark:text-sky-300'
              : 'bg-white dark:bg-slate-900 border-slate-200 dark:border-slate-700 text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          <span
            className={`w-2 h-2 rounded-full ${
              config.autoSyncEnabled ? 'bg-blue-600 dark:bg-sky-400 animate-pulse' : 'bg-slate-400 dark:bg-slate-500'
            }`}
          />
          {config.autoSyncEnabled ? 'Tự động đồng bộ: BẬT' : 'Tự động đồng bộ: TẮT'}
        </button>
      </div>

      {config.lastSyncError && !statusBanner && (
        <div className="bg-amber-50 dark:bg-amber-950/50 border border-amber-200 dark:border-amber-800/70 rounded-xl px-3 py-2 text-[11px] text-amber-800 dark:text-amber-200 flex items-start gap-2">
          <AlertCircle className="w-4 h-4 text-amber-600 dark:text-amber-400 shrink-0 mt-0.5" />
          <span className="break-words">{config.lastSyncError}</span>
        </div>
      )}

      {/* Status feedback banner */}
      {statusBanner && (
        <div
          className={`rounded-xl px-3 py-2.5 text-xs flex items-start gap-2 border ${
            statusBanner.type === 'success'
              ? 'bg-emerald-50 dark:bg-emerald-950/60 border-emerald-200 dark:border-emerald-800/70 text-emerald-800 dark:text-emerald-200'
              : statusBanner.type === 'error'
              ? 'bg-rose-50 dark:bg-rose-950/60 border-rose-200 dark:border-rose-800/70 text-rose-800 dark:text-rose-200'
              : 'bg-blue-50 dark:bg-blue-950/60 border-blue-200 dark:border-blue-800/70 text-blue-800 dark:text-sky-200'
          }`}
        >
          {statusBanner.type === 'error' ? (
            <AlertCircle className="w-4 h-4 text-rose-600 dark:text-rose-400 shrink-0 mt-0.5" />
          ) : (
            <CheckCircle2
              className={`w-4 h-4 shrink-0 mt-0.5 ${
                statusBanner.type === 'success' ? 'text-emerald-600 dark:text-emerald-400' : 'text-blue-600 dark:text-sky-400'
              }`}
            />
          )}
          <span className="flex-1 leading-relaxed break-words">{statusBanner.text}</span>
          <button
            type="button"
            onClick={() => setStatusBanner(null)}
            className="opacity-60 hover:opacity-100 font-bold px-1"
          >
            ✕
          </button>
        </div>
      )}

      {/* Action buttons */}
      <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
        <button
          type="button"
          onClick={handleTestConnection}
          disabled={busyAction !== null}
          className="flex items-center justify-center gap-1.5 py-2.5 px-3 rounded-xl bg-slate-100 dark:bg-slate-800 hover:bg-slate-200 dark:hover:bg-slate-700 border border-slate-200 dark:border-slate-700 text-xs font-bold text-slate-700 dark:text-slate-200 transition disabled:opacity-50"
        >
          <RefreshCw className={`w-4 h-4 ${busyAction === 'ping' ? 'animate-spin' : ''}`} />
          <span>{busyAction === 'ping' ? 'Đang kiểm tra...' : 'Kiểm tra kết nối'}</span>
        </button>

        <button
          type="button"
          onClick={handlePushNow}
          disabled={busyAction !== null || !isConfigured}
          className="flex items-center justify-center gap-1.5 py-2.5 px-3 rounded-xl bg-blue-600 hover:bg-blue-700 text-xs font-bold text-white shadow-xs transition disabled:opacity-45"
        >
          <Upload className={`w-4 h-4 ${busyAction === 'push' ? 'animate-bounce' : ''}`} />
          <span>{busyAction === 'push' ? 'Đang tải lên...' : 'Đồng bộ lên Sheet'}</span>
        </button>

        <button
          type="button"
          onClick={handlePullNow}
          disabled={busyAction !== null || !isConfigured}
          className="flex items-center justify-center gap-1.5 py-2.5 px-3 rounded-xl bg-white dark:bg-slate-800/90 hover:bg-slate-50 dark:hover:bg-slate-700 border border-blue-200 dark:border-blue-800/70 text-xs font-bold text-blue-700 dark:text-sky-300 transition disabled:opacity-45"
        >
          <Download className={`w-4 h-4 ${busyAction === 'pull' ? 'animate-bounce' : ''}`} />
          <span>{busyAction === 'pull' ? 'Đang tải về...' : 'Tải về từ Sheet'}</span>
        </button>
      </div>

      {/* Pull mode toggle */}
      <div className="flex items-center justify-between gap-2 text-[11px] text-slate-600 dark:text-slate-300 px-1">
        <label className="inline-flex items-start gap-2 cursor-pointer select-none">
          <input
            type="checkbox"
            checked={pullOverwrite}
            onChange={(e) => setPullOverwrite(e.target.checked)}
            className="rounded border-slate-300 dark:border-slate-600 text-blue-600 focus:ring-blue-500 mt-0.5 shrink-0"
          />
          <span className="leading-snug">
            Khi tải về từ Sheet: Ghi đè toàn bộ (mặc định sẽ Gộp thông minh giữ dữ liệu mới nhất)
          </span>
        </label>
      </div>

      {/* Collapsible Configuration inputs (URL Apps Script, SYNC_SECRET, Quick device setup) */}
      <div className="border-t border-slate-100 dark:border-slate-800 pt-3">
        <button
          type="button"
          onClick={() => setShowConfigPanel((prev) => !prev)}
          className="w-full flex items-center justify-between text-xs font-bold text-slate-700 dark:text-slate-200 hover:text-blue-700 dark:hover:text-sky-400 transition text-left gap-2"
        >
          <span className="flex items-center gap-1.5 min-w-0">
            <SlidersHorizontal className="w-4 h-4 text-blue-600 dark:text-sky-400 shrink-0" />
            <span className="truncate">Cấu hình kết nối Apps Script (URL &amp; Mã bí mật)</span>
          </span>
          {showConfigPanel ? (
            <ChevronUp className="w-4 h-4 shrink-0 text-slate-400" />
          ) : (
            <ChevronDown className="w-4 h-4 shrink-0 text-slate-400" />
          )}
        </button>

        {showConfigPanel && (
          <div className="mt-3 space-y-2.5 bg-slate-50/70 dark:bg-slate-800/60 border border-slate-200/80 dark:border-slate-700/80 rounded-2xl p-3">
            <div>
              <label className="block text-[11px] font-bold text-slate-700 dark:text-slate-200 uppercase tracking-wide mb-1">
                URL Ứng dụng web Apps Script (kết thúc bằng /exec)
              </label>
              <input
                type="url"
                value={urlInput}
                onChange={(e) => setUrlInput(e.target.value)}
                onBlur={persistInputs}
                placeholder="https://script.google.com/macros/s/.../exec"
                className="w-full px-3 py-2 rounded-xl bg-white dark:bg-slate-950 border border-slate-200 dark:border-slate-700 text-xs text-slate-800 dark:text-slate-100 placeholder:text-slate-400 dark:placeholder:text-slate-500 focus:outline-none focus:border-blue-500 focus:ring-1 focus:ring-blue-500/30"
              />
              {urlInput.trim() && !isUrlValid && (
                <p className="text-[11px] text-amber-700 dark:text-amber-300 mt-1">
                  URL phải có dạng https://script.google.com/macros/s/.../exec
                </p>
              )}
            </div>

            <div>
              <div className="flex items-center justify-between gap-2 mb-1">
                <label className="block text-[11px] font-bold text-slate-700 dark:text-slate-200 uppercase tracking-wide">
                  Mã bí mật bảo vệ (SYNC_SECRET)
                </label>
                <button
                  type="button"
                  onClick={handleGenerateSecret}
                  className="inline-flex items-center gap-1 text-[11px] font-bold text-blue-600 dark:text-sky-400 hover:text-blue-700 dark:hover:text-sky-300"
                >
                  <Sparkles className="w-3 h-3" />
                  Tạo mã ngẫu nhiên
                </button>
              </div>
              <div className="relative">
                <input
                  type={showSecret ? 'text' : 'password'}
                  value={secretInput}
                  onChange={(e) => setSecretInput(e.target.value)}
                  onBlur={persistInputs}
                  placeholder="Nhập mã bí mật khớp với SYNC_SECRET trong Apps Script"
                  className="w-full pl-3 pr-10 py-2 rounded-xl bg-white dark:bg-slate-950 border border-slate-200 dark:border-slate-700 text-xs text-slate-800 dark:text-slate-100 placeholder:text-slate-400 dark:placeholder:text-slate-500 focus:outline-none focus:border-blue-500 focus:ring-1 focus:ring-blue-500/30 font-mono"
                />
                <button
                  type="button"
                  onClick={() => setShowSecret((v) => !v)}
                  className="absolute right-2.5 top-1/2 -translate-y-1/2 text-slate-400 hover:text-slate-700 dark:hover:text-slate-200 p-1"
                  aria-label={showSecret ? 'Ẩn mã bí mật' : 'Hiện mã bí mật'}
                >
                  {showSecret ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
                </button>
              </div>
            </div>

            {/* 1-tap quick setup strip for secondary PWA / APK devices */}
            <div className="pt-2 border-t border-slate-200/80 dark:border-slate-700/80 flex flex-wrap items-center justify-between gap-2">
              <span className="text-[11px] text-slate-500 dark:text-slate-400 font-medium">
                Cài nhanh sang PWA / APK / máy khác:
              </span>
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={handleCopyQuickBundle}
                  disabled={!isConfigured}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-white dark:bg-slate-900 hover:bg-blue-50 dark:hover:bg-slate-800 border border-slate-200 dark:border-slate-700 hover:border-blue-200 dark:hover:border-blue-700 text-[11px] font-bold text-slate-700 dark:text-slate-200 hover:text-blue-700 dark:hover:text-sky-300 transition disabled:opacity-45"
                >
                  {copiedQuickBundle ? <Check className="w-3.5 h-3.5 text-emerald-600 dark:text-emerald-400" /> : <Share2 className="w-3.5 h-3.5 text-blue-600 dark:text-sky-400" />}
                  <span>{copiedQuickBundle ? 'Đã chép mã cài nhanh!' : 'Chép mã cài nhanh'}</span>
                </button>
                <button
                  type="button"
                  onClick={() => setShowPasteBox((v) => !v)}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-white dark:bg-slate-900 hover:bg-blue-50 dark:hover:bg-slate-800 border border-slate-200 dark:border-slate-700 hover:border-blue-200 dark:hover:border-blue-700 text-[11px] font-bold text-slate-700 dark:text-slate-200 hover:text-blue-700 dark:hover:text-sky-300 transition"
                >
                  <ClipboardPaste className="w-3.5 h-3.5 text-blue-600 dark:text-sky-400" />
                  <span>Dán cấu hình máy mới</span>
                </button>
              </div>
            </div>

            {showPasteBox && (
              <div className="pt-1.5 space-y-2">
                <input
                  type="text"
                  value={quickBundleInput}
                  onChange={(e) => setQuickBundleInput(e.target.value)}
                  placeholder="Dán chuỗi QLVB_SYNC_V1:... đã sao chép từ máy cũ"
                  className="w-full px-3 py-2 rounded-xl bg-white dark:bg-slate-950 border border-blue-200 dark:border-blue-800 text-xs text-slate-800 dark:text-slate-100 placeholder:text-slate-400 dark:placeholder:text-slate-500 focus:outline-none focus:border-blue-500 font-mono"
                />
                <div className="flex items-center justify-end gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      setShowPasteBox(false);
                      setQuickBundleInput('');
                    }}
                    className="px-3 py-1.5 rounded-lg bg-slate-100 dark:bg-slate-800 hover:bg-slate-200 dark:hover:bg-slate-700 text-[11px] font-bold text-slate-600 dark:text-slate-300 transition"
                  >
                    Hủy
                  </button>
                  <button
                    type="button"
                    onClick={handleApplyQuickBundle}
                    disabled={!quickBundleInput.trim() || busyAction !== null}
                    className="px-3 py-1.5 rounded-lg bg-blue-600 hover:bg-blue-700 text-[11px] font-bold text-white transition disabled:opacity-45"
                  >
                    Áp dụng &amp; Kiểm tra ngay
                  </button>
                </div>
              </div>
            )}
          </div>
        )}
      </div>

      {/* Expandable 2-minute setup guide & Copy Apps Script code */}
      <div className="border-t border-slate-100 dark:border-slate-800 pt-3">
        <button
          type="button"
          onClick={() => setShowGuide((prev) => !prev)}
          className="w-full flex items-center justify-between text-xs font-bold text-slate-700 dark:text-slate-200 hover:text-blue-700 dark:hover:text-sky-400 transition text-left gap-2"
        >
          <span className="flex items-center gap-1.5">
            <Code2 className="w-4 h-4 text-blue-600 dark:text-sky-400 shrink-0" />
            <span>Hướng dẫn gắn vào QLVB_PRO_AutoBackup & Sao chép mã Apps Script (Code.gs)</span>
          </span>
          {showGuide ? (
            <ChevronUp className="w-4 h-4 shrink-0 text-slate-400" />
          ) : (
            <ChevronDown className="w-4 h-4 shrink-0 text-slate-400" />
          )}
        </button>

        {showGuide && (
          <div className="mt-3 space-y-3 bg-slate-50 dark:bg-slate-800/70 border border-slate-200/80 dark:border-slate-700/80 rounded-2xl p-3.5 text-xs text-slate-700 dark:text-slate-300">
            <ol className="list-decimal pl-4 space-y-1.5 leading-relaxed text-[11.5px]">
              <li>
                Bấm <strong className="text-blue-700 dark:text-sky-300">Tạo mã ngẫu nhiên</strong> ở ô Mã bí mật phía trên (nếu chưa có), sau đó bấm nút <strong className="text-slate-900 dark:text-slate-100">Sao chép mã Apps Script</strong> bên dưới.
              </li>
              <li>
                Mở file Google Sheet <strong className="text-slate-900 dark:text-slate-100">QLVB_PRO_AutoBackup</strong> trên trình duyệt → chọn menu <strong className="text-slate-900 dark:text-slate-100">Tiện ích mở rộng (Extensions) → Apps Script</strong>.
              </li>
              <li>
                Xóa đoạn mã mặc định, dán toàn bộ mã vừa sao chép vào tệp <code className="bg-slate-200/70 dark:bg-slate-700 px-1 rounded text-slate-800 dark:text-sky-200">Code.gs</code> rồi bấm biểu tượng <strong className="text-slate-900 dark:text-slate-100">Lưu</strong>.
              </li>
              <li>
                Bấm <strong className="text-slate-900 dark:text-slate-100">Triển khai (Deploy) → Triển khai mới (New deployment)</strong> → chọn loại <strong className="text-slate-900 dark:text-slate-100">Ứng dụng web (Web app)</strong>:
                <div className="mt-1 pl-2 text-slate-600 dark:text-slate-300 space-y-0.5">
                  <div>• Thực thi với tư cách: <strong className="text-slate-800 dark:text-slate-100">Tôi (Me)</strong></div>
                  <div>• Ai có quyền truy cập: <strong className="text-slate-800 dark:text-slate-100">Bất kỳ ai (Anyone)</strong> (đã khóa bằng Mã bí mật riêng của bạn)</div>
                </div>
              </li>
              <li>
                Bấm <strong className="text-slate-900 dark:text-slate-100">Triển khai</strong> → Cấp quyền Google → sao chép <strong className="text-slate-900 dark:text-slate-100">URL ứng dụng web (/exec)</strong> dán vào ô trên cùng, bấm <strong className="text-slate-900 dark:text-slate-100">Kiểm tra kết nối</strong> và bật <strong className="text-slate-900 dark:text-slate-100">Tự động đồng bộ</strong>!
              </li>
            </ol>

            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={handleCopyScript}
                className="inline-flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-blue-600 hover:bg-blue-700 text-white font-bold text-xs transition shadow-xs"
              >
                {copiedCode ? <Check className="w-4 h-4" /> : <Copy className="w-4 h-4" />}
                {copiedCode ? 'Đã sao chép Code.gs!' : 'Sao chép mã Apps Script (Code.gs)'}
              </button>
              <span className="text-[11px] text-slate-500 dark:text-slate-400">
                Mã đã tự động chèn sẵn SYNC_SECRET bạn nhập ở trên.
              </span>
            </div>

            <details className="text-[11px]">
              <summary className="cursor-pointer text-blue-600 dark:text-sky-400 font-semibold hover:underline">
                Xem trước mã Code.gs (nếu cần copy thủ công)
              </summary>
              <pre className="mt-2 p-2.5 rounded-xl bg-white dark:bg-slate-950 border border-slate-200 dark:border-slate-700 text-[10.5px] text-slate-700 dark:text-slate-200 overflow-x-auto max-h-56 select-text font-mono leading-relaxed">
                {buildAppsScriptTemplate(secretInput.trim())}
              </pre>
            </details>
          </div>
        )}
      </div>
    </div>
  );
};
