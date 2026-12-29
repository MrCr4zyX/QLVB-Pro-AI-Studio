import React, { useState, useEffect, useMemo, useCallback, useRef, lazy, Suspense } from 'react';
import {
  TabType,
  Document,
  Schedule,
  EnrichedReport,
  EnrichedDocument,
  AppDataState,
} from './types';
import {
  loadAppData,
  saveAppData,
  getEnrichedReports,
  getEnrichedDocuments,
  ensureSchedulesAndReports,
} from './services/storageService';
import {
  loadGoogleSheetsConfig,
  saveGoogleSheetsConfig,
  pushStateToGoogleSheet,
  checkAndAutoPullFromGoogleSheet,
  isValidAppsScriptUrl,
  recordDeletedDocumentId,
  clearDeletedDocumentId,
} from './services/googleSheetsSyncService';
import {
  OCR_DICTIONARY_UPDATED_EVENT,
  type OcrDictionaryUpdateDetail,
} from './utils/ocrCorrectionMemory';
import { useNotifications } from './hooks/useNotifications';
import { Header } from './components/Header';
import { BottomNav } from './components/BottomNav';
import { SidebarNav, type PeriodMode } from './components/SidebarNav';
import { DashboardTab } from './components/DashboardTab';
import { toLocalIsoDate } from './utils/dateUtils';
import { DocumentsTab } from './components/DocumentsTab';
import { ReportsTab } from './components/ReportsTab';
import { CalendarTab } from './components/CalendarTab';
import { ReportResultModal } from './components/ReportResultModal';
import { NotificationModal } from './components/NotificationModal';
import { ErrorBoundary } from './components/ErrorBoundary';
import { AppFeedbackHost, showConfirm, showToast } from './components/AppFeedback';
import { isTauriDesktop, listenDesktopEvent } from './utils/tauriDesktop';
import { useAppTheme } from './utils/theme';

const loadDocumentModal = () =>
  import('./components/DocumentModal').then((m) => ({ default: m.DocumentModal }));

const SyncTab = lazy(() =>
  import('./components/SyncTab').then((m) => ({ default: m.SyncTab }))
);
const DocumentModal = lazy(loadDocumentModal);
const InstallApkModal = lazy(() =>
  import('./components/InstallApkModal').then((m) => ({ default: m.InstallApkModal }))
);

const TabLoadingFallback: React.FC = () => (
  <div className="flex items-center justify-center py-16 px-4">
    <div className="flex items-center gap-2.5 bg-white dark:bg-slate-900 px-4 py-2.5 rounded-2xl border border-slate-200 dark:border-slate-700 shadow-xs text-xs font-semibold text-slate-600 dark:text-slate-300">
      <span className="w-4 h-4 rounded-full border-2 border-blue-600 dark:border-blue-400 border-t-transparent animate-spin" />
      <span>Đang tải đồng bộ...</span>
    </div>
  </div>
);

const splashPreviewImage = './app-logo.png';

export default function App() {
  useAppTheme();
  const [appState, setAppState] = useState<AppDataState>(() => loadAppData());
  const [currentTab, setCurrentTab] = useState<TabType>(() => {
    if (typeof window !== 'undefined') {
      const params = new URLSearchParams(window.location.search);
      const hash = window.location.hash || '';
      if (
        params.get('apk_auth') === '1' ||
        params.get('auto_oauth') === '1' ||
        params.get('pwa_origin') ||
        params.get('tab') === 'sync' ||
        params.get('code') ||
        hash.includes('access_token=') ||
        window.location.pathname.includes('/__/auth/handler')
      ) {
        return 'sync';
      }
    }
    return 'dashboard';
  });

  // Modals state
  const [isDocModalOpen, setIsDocModalOpen] = useState(false);
  const [docToEdit, setDocToEdit] = useState<Document | null>(null);
  const [isDocModalReadOnly, setIsDocModalReadOnly] = useState(false);
  const [quickScanFile, setQuickScanFile] = useState<File | null>(null);
  const [quickScanAutoCamera, setQuickScanAutoCamera] = useState(false);

  const [isReportResultModalOpen, setIsReportResultModalOpen] = useState(false);
  const [selectedReportId, setSelectedReportId] = useState<string | null>(null);

  const [isNotificationModalOpen, setIsNotificationModalOpen] = useState(false);
  const [isInstallModalOpen, setIsInstallModalOpen] = useState(false);
  const [reportsInitialFilter, setReportsInitialFilter] = useState<string | null>(null);
  const [reportsPeriod, setReportsPeriod] = useState<{ mode: 'Toàn bộ' | 'Tháng' | 'Quý' | 'Năm'; year: number; month: number; quarter: number } | null>(null);
  const [reportsNavigationId, setReportsNavigationId] = useState(0);

  // Dashboard period filter state (shared between SidebarNav on desktop and DashboardTab)
  const initialNow = useMemo(() => new Date(), []);
  const [periodMode, setPeriodMode] = useState<PeriodMode>('Toàn bộ');
  const [selectedYear, setSelectedYear] = useState<number>(initialNow.getFullYear());
  const [selectedMonth, setSelectedMonth] = useState<number>(initialNow.getMonth() + 1);
  const [selectedQuarter, setSelectedQuarter] = useState<number>(Math.floor(initialNow.getMonth() / 3) + 1);

  // Online status
  const [isOnline, setIsOnline] = useState(
    typeof navigator !== 'undefined' ? navigator.onLine : true
  );

  // Refs for debounced 24/7 Google Sheets 2-way auto-sync
  const appStateRef = useRef<AppDataState>(appState);
  appStateRef.current = appState;
  const skipNextAutoSyncRef = useRef<boolean>(true);
  const autoSyncInFlightRef = useRef<boolean>(false);
  const lastAutoCheckAtRef = useRef<number>(0);

  const runBackgroundGoogleSheetsSync = useCallback(async (opts?: { keepalive?: boolean }) => {
    if (autoSyncInFlightRef.current) return;
    const cfg = loadGoogleSheetsConfig();
    if (!cfg.autoSyncEnabled || !isValidAppsScriptUrl(cfg.webAppUrl) || !cfg.secret.trim()) {
      return;
    }
    autoSyncInFlightRef.current = true;
    try {
      const res = await pushStateToGoogleSheet(appStateRef.current, {
        isBackground: true,
        keepalive: opts?.keepalive,
      });
      if (res.ok && res.wasMerged && res.mergedState) {
        skipNextAutoSyncRef.current = true;
        setAppState(ensureSchedulesAndReports(res.mergedState));
        showToast(
          'Đã tự động gộp dữ liệu mới từ thiết bị khác trên Google Sheets.',
          'info'
        );
      }
    } finally {
      autoSyncInFlightRef.current = false;
    }
  }, []);

  const runTwoWayAutoCheck = useCallback(async (force = false) => {
    if (autoSyncInFlightRef.current) return;
    const now = Date.now();
    // Throttle foreground resume checks to once every 90 seconds
    if (!force && now - lastAutoCheckAtRef.current < 90000) return;

    const cfg = loadGoogleSheetsConfig();
    if (
      !cfg.autoSyncEnabled ||
      !isValidAppsScriptUrl(cfg.webAppUrl) ||
      !cfg.secret.trim() ||
      (typeof navigator !== 'undefined' && !navigator.onLine)
    ) {
      return;
    }

    lastAutoCheckAtRef.current = now;
    autoSyncInFlightRef.current = true;
    try {
      const res = await checkAndAutoPullFromGoogleSheet(appStateRef.current);
      if ((res.action === 'pulled' || res.action === 'merged') && res.data) {
        skipNextAutoSyncRef.current = true;
        setAppState(ensureSchedulesAndReports(res.data));
        if (res.message) {
          showToast(res.message, 'info');
        }
      }
    } finally {
      autoSyncInFlightRef.current = false;
    }
  }, []);

  useEffect(() => {
    const handleOnline = () => {
      setIsOnline(true);
      void runTwoWayAutoCheck(true);
    };
    const handleOffline = () => setIsOnline(false);

    const handleVisibilityChange = () => {
      if (document.visibilityState === 'hidden') {
        // Flush pending edits early if user switches away / closes app before 8s debounce
        const cfg = loadGoogleSheetsConfig();
        if (cfg.autoSyncEnabled && cfg.pendingSync && navigator.onLine) {
          void runBackgroundGoogleSheetsSync({ keepalive: true });
        }
      } else if (document.visibilityState === 'visible') {
        void runTwoWayAutoCheck(false);
      }
    };

    const handlePageHide = () => {
      const cfg = loadGoogleSheetsConfig();
      if (cfg.autoSyncEnabled && cfg.pendingSync && navigator.onLine) {
        void runBackgroundGoogleSheetsSync({ keepalive: true });
      }
    };

    window.addEventListener('online', handleOnline);
    window.addEventListener('offline', handleOffline);
    document.addEventListener('visibilitychange', handleVisibilityChange);
    window.addEventListener('pagehide', handlePageHide);

    const checkPendingApkAuth = () => {
      const bridge = (window as any).AndroidBridge;
      if (bridge && typeof bridge.hasPendingAuthUri === 'function' && bridge.hasPendingAuthUri()) {
        setCurrentTab('sync');
        window.dispatchEvent(new CustomEvent('k02-apk-auth-received'));
      }
    };
    (window as any).onApkAuthCallback = () => {
      setCurrentTab('sync');
      window.dispatchEvent(new CustomEvent('k02-apk-auth-received'));
    };
    checkPendingApkAuth();

    // On startup: flush pending edits OR pull newer revision from another device
    const startupTimer = window.setTimeout(() => {
      void runTwoWayAutoCheck(true);
    }, 1200);

    let unlistenOpenSettings: (() => void) | null = null;
    let unlistenForceSync: (() => void) | null = null;
    if (isTauriDesktop()) {
      void listenDesktopEvent('tray-open-settings', () => {
        setCurrentTab('sync');
      }).then((fn) => {
        unlistenOpenSettings = fn;
      });
      void listenDesktopEvent('tray-force-sync', () => {
        void runTwoWayAutoCheck(true);
      }).then((fn) => {
        unlistenForceSync = fn;
      });
    }

    return () => {
      window.clearTimeout(startupTimer);
      unlistenOpenSettings?.();
      unlistenForceSync?.();
      window.removeEventListener('online', handleOnline);
      window.removeEventListener('offline', handleOffline);
      document.removeEventListener('visibilitychange', handleVisibilityChange);
      window.removeEventListener('pagehide', handlePageHide);
    };
  }, [runBackgroundGoogleSheetsSync, runTwoWayAutoCheck]);

  // Save to localStorage whenever state changes & schedule 24/7 Google Sheets auto-sync
  useEffect(() => {
    saveAppData(appState);

    if (skipNextAutoSyncRef.current) {
      skipNextAutoSyncRef.current = false;
      return;
    }

    const cfg = loadGoogleSheetsConfig();
    if (!cfg.autoSyncEnabled || !isValidAppsScriptUrl(cfg.webAppUrl) || !cfg.secret.trim()) {
      return;
    }

    // Mark pendingSync IMMEDIATELY so closing the app before the 8s debounce still pushes on next open
    if (!cfg.pendingSync) {
      saveGoogleSheetsConfig({
        pendingSync: true,
        lastSyncError:
          typeof navigator !== 'undefined' && !navigator.onLine
            ? 'Đang ngoại tuyến — sẽ tự động đẩy lên Google Sheets khi có mạng.'
            : null,
      });
    }

    if (typeof navigator !== 'undefined' && !navigator.onLine) {
      return;
    }

    const timer = window.setTimeout(() => {
      void runBackgroundGoogleSheetsSync();
    }, 8000);

    return () => window.clearTimeout(timer);
  }, [appState, runBackgroundGoogleSheetsSync]);

  // Auto-sync newly learned OCR dictionary terms (from Gemini teacher or user edits) to Google Sheets
  useEffect(() => {
    let dictSyncTimer: number | null = null;
    const handleOcrDictUpdated = (event: Event) => {
      const detail = (event as CustomEvent<OcrDictionaryUpdateDetail>).detail;
      if (!detail || (detail.source !== 'teacher' && detail.source !== 'user')) return;
      if (detail.addedCount <= 0) return;

      const cfg = loadGoogleSheetsConfig();
      if (!cfg.autoSyncEnabled || !isValidAppsScriptUrl(cfg.webAppUrl) || !cfg.secret.trim()) {
        return;
      }

      if (!cfg.pendingSync) {
        saveGoogleSheetsConfig({ pendingSync: true });
      }
      if (typeof navigator !== 'undefined' && !navigator.onLine) return;

      if (dictSyncTimer !== null) window.clearTimeout(dictSyncTimer);
      dictSyncTimer = window.setTimeout(() => {
        dictSyncTimer = null;
        void runBackgroundGoogleSheetsSync();
      }, 6000);
    };

    window.addEventListener(OCR_DICTIONARY_UPDATED_EVENT, handleOcrDictUpdated);
    return () => {
      if (dictSyncTimer !== null) window.clearTimeout(dictSyncTimer);
      window.removeEventListener(OCR_DICTIONARY_UPDATED_EVENT, handleOcrDictUpdated);
    };
  }, [runBackgroundGoogleSheetsSync]);

  // Silently prefetch DocumentModal during browser idle time after startup paint
  useEffect(() => {
    const win = window as Window & {
      requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => number;
      cancelIdleCallback?: (id: number) => void;
    };
    if (typeof win.requestIdleCallback === 'function') {
      const id = win.requestIdleCallback(() => {
        void loadDocumentModal();
      }, { timeout: 2500 });
      return () => win.cancelIdleCallback?.(id);
    }
    const timer = window.setTimeout(() => {
      void loadDocumentModal();
    }, 1500);
    return () => window.clearTimeout(timer);
  }, []);

  // Enriched records
  const enrichedReports = useMemo(() => getEnrichedReports(appState), [appState]);
  const enrichedDocuments = useMemo(() => getEnrichedDocuments(appState), [appState]);

  const dashboardProgress = useMemo(() => {
    const filtered = enrichedReports.filter((r) => {
      if (periodMode === 'Toàn bộ') return true;
      const raw = r.due_date;
      if (!raw) return false;
      const reportYear = parseInt(raw.slice(0, 4), 10);
      if (reportYear !== selectedYear) return false;
      if (periodMode === 'Năm') return true;
      const reportMonth = raw.length >= 7 ? parseInt(raw.slice(5, 7), 10) : null;
      if (periodMode === 'Tháng') return reportMonth === selectedMonth;
      if (periodMode === 'Quý') {
        if (!reportMonth) return false;
        return Math.floor((reportMonth - 1) / 3) + 1 === selectedQuarter;
      }
      return true;
    });
    const todayStr = toLocalIsoDate();
    const sevenDaysLater = toLocalIsoDate(new Date(Date.now() + 7 * 24 * 60 * 60 * 1000));
    const totalReports = filtered.length;
    const completed = filtered.filter((r) => r.completed_date).length;
    const overdue = filtered.filter(
      (r) => !r.completed_date && r.precision === 'day' && r.due_date < todayStr
    ).length;
    const upcoming = filtered.filter(
      (r) => !r.completed_date && r.precision === 'day' && r.due_date >= todayStr && r.due_date <= sevenDaysLater
    ).length;
    const completionRate = totalReports > 0 ? (completed / totalReports) * 100 : 0;
    return { totalReports, completed, overdue, upcoming, completionRate };
  }, [enrichedReports, periodMode, selectedYear, selectedMonth, selectedQuarter]);

  // Notification hook
  const {
    alertReports,
    overdueCount,
    totalAlertsCount,
    isBackupReminderDue,
    dismissScheduledBackupReminder,
    permission,
    requestPermission,
  } = useNotifications(enrichedReports);

  // Selected report for result editor
  const currentReportForEditor = useMemo(() => {
    if (!selectedReportId) return null;
    return enrichedReports.find((r) => r.id === selectedReportId) || null;
  }, [enrichedReports, selectedReportId]);

  // Scheds & Fields for editing doc
  const docSchedules = useMemo(() => {
    if (!docToEdit) return [];
    return appState.schedules.filter((s) => s.document_id === docToEdit.id);
  }, [appState.schedules, docToEdit]);

  const docFieldIds = useMemo(() => {
    if (!docToEdit) return [];
    return appState.documentFields
      .filter((df) => df.document_id === docToEdit.id)
      .map((df) => df.field_id);
  }, [appState.documentFields, docToEdit]);

  // Action Handlers
  const handleOpenDocModal = (doc?: EnrichedDocument, readOnly = false) => {
    setDocToEdit(doc || null);
    setIsDocModalReadOnly(readOnly);
    setQuickScanFile(null);
    setQuickScanAutoCamera(false);
    setIsDocModalOpen(true);
  };

  const handleQuickScanDocument = (file: File | null) => {
    setDocToEdit(null);
    setIsDocModalReadOnly(false);
    if (file) {
      setQuickScanFile(file);
      setQuickScanAutoCamera(false);
    } else {
      setQuickScanFile(null);
      setQuickScanAutoCamera(true);
    }
    setIsDocModalOpen(true);
  };

  const handleSaveDocument = (
    docData: Partial<Document>,
    schedules: Schedule[],
    selectedFieldIds: number[]
  ) => {
    setAppState((prev) => {
      const docId = docData.id || `doc-${Date.now()}`;
      clearDeletedDocumentId(docId);
      const fullDoc = { ...docData, id: docId } as Document;

      // Update or add document
      const otherDocs = prev.documents.filter((d) => d.id !== docId);
      const updatedDocs = [fullDoc, ...otherDocs];

      // Update schedules: remove old ones for this doc, add new ones
      const otherSchedules = prev.schedules.filter((s) => s.document_id !== docId);
      const updatedSchedules = [...otherSchedules, ...schedules];

      // Update document fields
      const otherDocFields = prev.documentFields.filter((df) => df.document_id !== docId);
      const newDocFields = selectedFieldIds.map((fid) => ({
        document_id: docId,
        field_id: fid,
      }));

      // Log change
      const log = {
        id: `log-${Date.now()}`,
        document_id: docId,
        changed_at: new Date().toISOString(),
        action: docToEdit ? 'Chỉnh sửa' : 'Thêm mới',
        document_label: `${fullDoc.number}/${fullDoc.symbol}`,
        details: `Cập nhật văn bản và ${schedules.length} lịch báo cáo`,
      };

      const nextState: AppDataState = {
        ...prev,
        documents: updatedDocs,
        schedules: updatedSchedules,
        documentFields: [...otherDocFields, ...newDocFields],
        changeLogs: [log, ...prev.changeLogs],
      };

      return ensureSchedulesAndReports(nextState);
    });
    showToast(
      docToEdit
        ? `Đã cập nhật văn bản ${docData.number}/${docData.symbol}`
        : `Đã thêm văn bản ${docData.number}/${docData.symbol}`,
      'success'
    );
  };

  const handleDeleteDocument = async (docId: string) => {
    const doc = appState.documents.find((d) => d.id === docId);
    if (!doc) return;

    const confirmed = await showConfirm({
      title: 'Xóa văn bản',
      message: `Xác nhận xóa văn bản ${doc.number}/${doc.symbol} cùng toàn bộ lịch báo cáo liên quan?`,
      confirmText: 'Xóa',
      cancelText: 'Hủy',
      danger: true,
    });

    if (confirmed) {
      recordDeletedDocumentId(docId);
      setAppState((prev) => {
        const schedulesToDelete = new Set(
          prev.schedules.filter((s) => s.document_id === docId).map((s) => s.id)
        );

        return {
          ...prev,
          documents: prev.documents.filter((d) => d.id !== docId),
          schedules: prev.schedules.filter((s) => s.document_id !== docId),
          reports: prev.reports.filter((r) => !schedulesToDelete.has(r.schedule_id)),
          documentFields: prev.documentFields.filter((df) => df.document_id !== docId),
          documentAmendments: prev.documentAmendments.filter(
            (da) => da.document_id !== docId && da.amendment_id !== docId
          ),
          changeLogs: [
            {
              id: `log-${Date.now()}`,
              document_id: docId,
              changed_at: new Date().toISOString(),
              action: 'Xóa văn bản',
              document_label: `${doc.number}/${doc.symbol}`,
              details: 'Đã xóa văn bản và các lịch liên quan',
            },
            ...prev.changeLogs,
          ],
        };
      });
      showToast(`Đã xóa văn bản ${doc.number}/${doc.symbol}`, 'info');
    }
  };

  const handleToggleReportComplete = useCallback(
    async (reportId: string) => {
      const report = appState.reports.find((r) => r.id === reportId);
      if (!report) return;

      if (report.completed_date) {
        const confirmed = await showConfirm({
          title: 'Hoàn tác kỳ báo cáo',
          message: 'Chuyển kỳ báo cáo này về chưa hoàn thành? Thông tin kết quả vẫn được giữ.',
          confirmText: 'Hoàn tác',
          cancelText: 'Hủy',
        });
        if (confirmed) {
          const now = new Date().toISOString();
          setAppState((prev) => ({
            ...prev,
            reports: prev.reports.map((r) =>
              r.id === reportId
                ? { ...r, completed_date: null, result_updated: now }
                : r
            ),
            resultAudits: [
              {
                id: `audit-${Date.now()}`,
                report_id: reportId,
                action: 'Hoàn tác',
                changed_at: now,
                completed_date: null,
                result_symbol: report.result_symbol,
                result_attachment: report.result_attachment,
                result_notes: report.result_notes,
              },
              ...prev.resultAudits,
            ],
          }));
          showToast('Đã chuyển kỳ báo cáo về trạng thái chưa hoàn thành.', 'info');
        }
      } else {
        // Open result editor to enter details or quick complete
        setSelectedReportId(reportId);
        setIsReportResultModalOpen(true);
      }
    },
    [appState.reports]
  );

  const handleSaveReportResult = (
    reportId: string,
    completedDate: string,
    resultSymbol: string,
    resultAttachment: string,
    resultNotes: string
  ) => {
    const now = new Date().toISOString();
    setAppState((prev) => ({
      ...prev,
      reports: prev.reports.map((r) =>
        r.id === reportId
          ? {
              ...r,
              completed_date: completedDate,
              result_symbol: resultSymbol,
              result_attachment: resultAttachment,
              result_notes: resultNotes,
              result_updated: now,
            }
          : r
      ),
      resultAudits: [
        {
          id: `audit-${Date.now()}`,
          report_id: reportId,
          action: 'Lưu kết quả',
          changed_at: now,
          completed_date: completedDate,
          result_symbol: resultSymbol,
          result_attachment: resultAttachment,
          result_notes: resultNotes,
        },
        ...prev.resultAudits,
      ],
    }));
  };

  const handleUndoReport = (reportId: string) => {
    const now = new Date().toISOString();
    const report = appState.reports.find((r) => r.id === reportId);
    if (!report) return;

    setAppState((prev) => ({
      ...prev,
      reports: prev.reports.map((r) =>
        r.id === reportId
          ? { ...r, completed_date: null, result_updated: now }
          : r
      ),
      resultAudits: [
        {
          id: `audit-${Date.now()}`,
          report_id: reportId,
          action: 'Hoàn tác',
          changed_at: now,
          completed_date: null,
          result_symbol: report.result_symbol,
          result_attachment: report.result_attachment,
          result_notes: report.result_notes,
        },
        ...prev.resultAudits,
      ],
    }));
  };

  const handleOpenReportResult = (reportId: string) => {
    setSelectedReportId(reportId);
    setIsReportResultModalOpen(true);
  };

  // Preview only: /?previewSplash — permanent preview for inspection
  const previewSplash = new URLSearchParams(window.location.search).has('previewSplash');
  if (previewSplash) {
    return (
      <div className="fixed inset-0 z-[9999] flex flex-col items-center justify-center bg-white dark:bg-slate-950 px-4">
        <img
          src={splashPreviewImage}
          alt="QLVB PRO"
          className="w-[260px] h-[260px] max-w-[85vw] max-h-[60dvh] shrink-0 object-contain drop-shadow-xs mb-3"
        />
        <h1 className="text-xl sm:text-2xl font-black text-blue-900 dark:text-blue-200 tracking-wider text-center">
          QLVB PRO
        </h1>
        <p className="text-xs sm:text-sm font-semibold text-slate-500 dark:text-slate-400 tracking-widest uppercase mt-1 text-center">
          QUẢN LÝ VĂN BẢN & BÁO CÁO
        </p>
      </div>
    );
  }

  return (
    <div className="h-[100dvh] w-full bg-slate-100 dark:bg-slate-950 flex flex-col font-sans antialiased text-slate-800 dark:text-slate-100 select-none overflow-hidden relative transition-colors duration-200">
      {/* Top Header */}
      <Header
        unreadAlertsCount={totalAlertsCount}
        isSyncActive={currentTab === 'sync'}
        onOpenNotifications={() => setIsNotificationModalOpen(true)}
        onOpenSync={() => setCurrentTab('sync')}
        onOpenInstallGuide={() => setIsInstallModalOpen(true)}
      />

      {/* Offline Bar */}
      {!isOnline && (
        <div className="bg-amber-600 text-white text-xs font-semibold py-1 px-4 text-center shrink-0 z-20 shadow-xs">
          Chế độ ngoại tuyến (Offline) — Dữ liệu đang lưu trữ trực tiếp trên thiết bị
        </div>
      )}

      {/* Desktop Sidebar + Main Tab Content */}
      <div className="flex-1 flex min-h-0 overflow-hidden">
        <SidebarNav
          currentTab={currentTab}
          onSelectTab={(tab) => {
            setReportsInitialFilter(null);
            setReportsPeriod(null);
            setReportsNavigationId(id => id + 1);
            setCurrentTab(tab);
          }}
          overdueCount={overdueCount}
          periodMode={periodMode}
          selectedYear={selectedYear}
          selectedMonth={selectedMonth}
          selectedQuarter={selectedQuarter}
          onChangePeriodMode={setPeriodMode}
          onChangeYear={setSelectedYear}
          onChangeMonth={setSelectedMonth}
          onChangeQuarter={setSelectedQuarter}
          progress={dashboardProgress}
        />

        <main className="flex-1 min-w-0 overflow-y-auto overflow-x-hidden scroll-touch">
        {currentTab === 'dashboard' && (
          <DashboardTab
            documents={enrichedDocuments}
            reports={enrichedReports}
            periodMode={periodMode}
            selectedYear={selectedYear}
            selectedMonth={selectedMonth}
            selectedQuarter={selectedQuarter}
            onChangePeriodMode={setPeriodMode}
            onChangeYear={setSelectedYear}
            onChangeMonth={setSelectedMonth}
            onChangeQuarter={setSelectedQuarter}
            overdueAlertCount={overdueCount}
            urgentAlertCount={Math.max(0, totalAlertsCount - overdueCount)}
            isBackupReminderDue={isBackupReminderDue}
            onOpenNotifications={() => setIsNotificationModalOpen(true)}
            onOpenSync={() => setCurrentTab('sync')}
            onDismissBackupReminder={dismissScheduledBackupReminder}
            onOpenReportResult={handleOpenReportResult}
            onToggleReportComplete={handleToggleReportComplete}
            onNavigateToTab={(tab, filter, period) => {
              setReportsInitialFilter(tab === 'reports' ? filter ?? null : null);
              setReportsPeriod(tab === 'reports' ? period ?? null : null);
              setReportsNavigationId(id => id + 1);
              setCurrentTab(tab);
            }}
            onAddNewDocument={() => handleOpenDocModal()}
            onQuickScan={handleQuickScanDocument}
            onEditDocument={(doc) => handleOpenDocModal(doc)}
          />
        )}

        {currentTab === 'documents' && (
          <DocumentsTab
            documents={enrichedDocuments}
            documentTypes={appState.documentTypes}
            workFields={appState.workFields}
            onAddNew={() => handleOpenDocModal()}
            onQuickScan={handleQuickScanDocument}
            onEdit={(doc) => handleOpenDocModal(doc)}
            onDelete={handleDeleteDocument}
            onViewReportsForDoc={(docId) => {
              setReportsInitialFilter(null);
              setReportsPeriod(null);
              setReportsNavigationId(id => id + 1);
              setCurrentTab('reports');
            }}
          />
        )}

        {currentTab === 'reports' && (
          <ReportsTab
            key={reportsNavigationId}
            reports={enrichedReports}
            initialPeriod={reportsPeriod}
            initialFilter={reportsInitialFilter}
            onOpenReportResult={handleOpenReportResult}
            onToggleReportComplete={handleToggleReportComplete}
            onEditDocumentById={(docId) => {
              const targetDoc = enrichedDocuments.find((d) => d.id === docId);
              if (targetDoc) handleOpenDocModal(targetDoc);
            }}
          />
        )}

        {currentTab === 'calendar' && (
          <CalendarTab
            reports={enrichedReports}
            onOpenReportResult={handleOpenReportResult}
            onToggleReportComplete={handleToggleReportComplete}
            onViewDocumentById={(docId) => {
              const targetDoc = enrichedDocuments.find((d) => d.id === docId);
              if (targetDoc) handleOpenDocModal(targetDoc, false);
            }}
          />
        )}

        {currentTab === 'sync' && (
          <ErrorBoundary compact fallbackTitle="Sự cố tải màn hình Đồng bộ">
            <Suspense fallback={<TabLoadingFallback />}>
              <SyncTab
                appState={appState}
                onUpdateState={(newState) => {
                  setAppState(ensureSchedulesAndReports(newState));
                }}
                onApplyRemoteState={(newState) => {
                  skipNextAutoSyncRef.current = true;
                  setAppState(ensureSchedulesAndReports(newState));
                }}
              />
            </Suspense>
          </ErrorBoundary>
        )}
        </main>
      </div>

      {/* Android Bottom Navigation Bar */}
      <BottomNav
        currentTab={currentTab}
        onSelectTab={(tab) => {
          setReportsInitialFilter(null);
          setReportsPeriod(null);
          setReportsNavigationId(id => id + 1);
          setCurrentTab(tab);
        }}
        overdueCount={overdueCount}
      />

      {/* Lightweight Modals (instant open) */}
      <ReportResultModal
        isOpen={isReportResultModalOpen}
        onClose={() => {
          setIsReportResultModalOpen(false);
          setSelectedReportId(null);
        }}
        report={currentReportForEditor}
        onSaveResult={(...args) => {
          handleSaveReportResult(...args);
          showToast('Đã lưu kết quả kỳ báo cáo.', 'success');
        }}
        onUndoReport={(id) => {
          handleUndoReport(id);
          showToast('Đã hoàn tác kỳ báo cáo về chưa hoàn thành.', 'info');
        }}
        resultAudits={appState.resultAudits}
      />

      <NotificationModal
        isOpen={isNotificationModalOpen}
        onClose={() => setIsNotificationModalOpen(false)}
        alertReports={alertReports}
        permission={permission}
        onRequestPermission={requestPermission}
        onGoToDashboard={() => setCurrentTab('dashboard')}
        onOpenReportResult={handleOpenReportResult}
      />

      {/* Heavy Modals (lazy-loaded on demand / idle-prefetched) */}
      <Suspense fallback={null}>
        {isDocModalOpen && (
          <DocumentModal
            isOpen={isDocModalOpen}
            onClose={() => {
              setIsDocModalOpen(false);
              setIsDocModalReadOnly(false);
              setQuickScanFile(null);
              setQuickScanAutoCamera(false);
            }}
            onSave={handleSaveDocument}
            documentToEdit={docToEdit}
            existingSchedules={docSchedules}
            existingFieldIds={docFieldIds}
            allDocuments={appState.documents}
            documentTypes={appState.documentTypes}
            workFields={appState.workFields}
            initialScanFile={quickScanFile}
            autoOpenCamera={quickScanAutoCamera}
            readOnly={isDocModalReadOnly}
            onConsumeInitialScan={() => {
              setQuickScanFile(null);
              setQuickScanAutoCamera(false);
            }}
          />
        )}

        {isInstallModalOpen && (
          <InstallApkModal
            isOpen={isInstallModalOpen}
            onClose={() => setIsInstallModalOpen(false)}
          />
        )}
      </Suspense>

      <AppFeedbackHost />
    </div>
  );
}
