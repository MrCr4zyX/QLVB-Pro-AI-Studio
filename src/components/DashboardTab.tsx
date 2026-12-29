import { FullTextPopover } from './FullTextPopover';
import { QuickScanFab } from './QuickScanFab';
import React, { useState, useMemo } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  FileText,
  Filter,
  ArrowRight,
  TrendingUp,
  PlusCircle,
  CalendarDays,
  Edit2,
  DatabaseBackup,
  X,
} from 'lucide-react';
import { EnrichedReport, EnrichedDocument } from '../types';
import { formatDocCode, displayDate, toLocalIsoDate } from '../utils/dateUtils';

interface DashboardTabProps {
  documents: EnrichedDocument[];
  reports: EnrichedReport[];
  periodMode: 'Toàn bộ' | 'Tháng' | 'Quý' | 'Năm';
  selectedYear: number;
  selectedMonth: number;
  selectedQuarter: number;
  onChangePeriodMode: (mode: 'Toàn bộ' | 'Tháng' | 'Quý' | 'Năm') => void;
  onChangeYear: (year: number) => void;
  onChangeMonth: (month: number) => void;
  onChangeQuarter: (quarter: number) => void;
  overdueAlertCount?: number;
  urgentAlertCount?: number;
  isBackupReminderDue?: boolean;
  onOpenNotifications?: () => void;
  onOpenSync?: () => void;
  onDismissBackupReminder?: () => void;
  onOpenReportResult: (reportId: string) => void;
  onToggleReportComplete: (reportId: string) => void;
  onNavigateToTab: (tab: 'documents' | 'reports' | 'calendar', filter?: string, period?: { mode: 'Toàn bộ' | 'Tháng' | 'Quý' | 'Năm'; year: number; month: number; quarter: number }) => void;
  onAddNewDocument: () => void;
  onQuickScan: (file: File | null) => void;
  onEditDocument: (doc: EnrichedDocument) => void;
}

export const DashboardTab: React.FC<DashboardTabProps> = ({
  documents,
  reports,
  periodMode,
  selectedYear,
  selectedMonth,
  selectedQuarter,
  onChangePeriodMode: setPeriodMode,
  onChangeYear: setSelectedYear,
  onChangeMonth: setSelectedMonth,
  onChangeQuarter: setSelectedQuarter,
  overdueAlertCount = 0,
  urgentAlertCount = 0,
  isBackupReminderDue = false,
  onOpenNotifications,
  onOpenSync,
  onDismissBackupReminder,
  onOpenReportResult,
  onToggleReportComplete,
  onNavigateToTab,
  onAddNewDocument,
  onQuickScan,
  onEditDocument,
}) => {
  const [alertDismissed, setAlertDismissed] = useState(false);
  const now = new Date();

  // Filter reports according to periodMode
  const filteredReports = useMemo(() => {
    return reports.filter((r) => {
      if (periodMode === 'Toàn bộ') return true;
      const raw = r.due_date;
      if (!raw) return false;
      const reportYear = parseInt(raw.slice(0, 4), 10);
      if (reportYear !== selectedYear) return false;

      if (periodMode === 'Năm') return true;

      const reportMonth = raw.length >= 7 ? parseInt(raw.slice(5, 7), 10) : null;
      if (periodMode === 'Tháng') {
        return reportMonth === selectedMonth;
      }
      if (periodMode === 'Quý') {
        if (!reportMonth) return false;
        const q = Math.floor((reportMonth - 1) / 3) + 1;
        return q === selectedQuarter;
      }
      return true;
    });
  }, [reports, periodMode, selectedYear, selectedMonth, selectedQuarter]);

  // Statistics calculation
  const stats = useMemo(() => {
    const todayStr = toLocalIsoDate();
    const totalReports = filteredReports.length;
    const completed = filteredReports.filter((r) => r.completed_date).length;
    const pending = totalReports - completed;

    // Overdue: precision == 'day', incomplete, due_date < today
    const overdueList = filteredReports.filter(
      (r) => !r.completed_date && r.precision === 'day' && r.due_date < todayStr
    );

    // Upcoming in 7 days
    const sevenDaysLater = toLocalIsoDate(new Date(Date.now() + 7 * 24 * 60 * 60 * 1000));
    const upcomingList = filteredReports.filter(
      (r) => !r.completed_date && r.precision === 'day' && r.due_date >= todayStr && r.due_date <= sevenDaysLater
    );

    const completionRate = totalReports > 0 ? (completed / totalReports) * 100 : 0;
    const priorityList = [...overdueList, ...upcomingList].sort((a, b) => a.due_date.localeCompare(b.due_date));

    return {
      totalDocs: documents.length,
      totalReports,
      completed,
      pending,
      overdue: overdueList.length,
      upcoming: upcomingList.length,
      completionRate,
      priorityList,
    };
  }, [filteredReports, documents.length]);

  return (
    <div className="pb-24 lg:pb-6 pt-2.5 lg:pt-3.5 px-3.5 lg:px-5 w-full space-y-3 lg:space-y-3.5">
      {/* Title, Centered Alert Strip (>= 1140px) & Quick Add Banner */}
      <div className="flex flex-wrap items-center justify-between gap-2.5 lg:gap-3">
        <div className="order-1 min-w-0 flex-1 min-[1140px]:flex-none min-[1140px]:shrink-0">
          <h2 className="text-[15px] sm:text-base lg:text-xl font-extrabold text-slate-800 dark:text-slate-100 tracking-tight leading-snug truncate">
            TỔNG QUAN CÔNG VIỆC
          </h2>
          <p className="text-[11px] lg:text-[13px] text-slate-500 dark:text-slate-400 font-medium leading-tight mt-0.5 truncate">
            Theo Dõi Tiến Độ & Hạn Báo Cáo
          </p>
        </div>

        {/* Unified Compact Alert Strip (centered & compact in header gap on >= 1140px, 2 rows below so text is never clipped on mobile APK) */}
        {!alertDismissed && (overdueAlertCount > 0 || urgentAlertCount > 0 || isBackupReminderDue) && (
          <div
            className={`order-3 w-full min-[1140px]:order-2 min-[1140px]:w-fit min-[1140px]:max-w-[460px] min-[1140px]:shrink min-[1140px]:mx-auto rounded-2xl px-3 min-[1140px]:px-2.5 py-2.5 min-[1140px]:py-1.5 border flex flex-col min-[1140px]:flex-row min-[1140px]:items-center justify-between min-[1140px]:justify-center gap-2 min-[1140px]:gap-3 text-xs shadow-xs ${
              overdueAlertCount > 0
                ? 'bg-rose-50/95 border-rose-200 text-rose-950 dark:bg-rose-950/60 dark:border-rose-800/70 dark:text-rose-100'
                : 'bg-amber-50/95 border-amber-200 text-amber-950 dark:bg-amber-950/55 dark:border-amber-800/70 dark:text-amber-100'
            }`}
          >
            {/* Row 1: Alert Icon, Details & Top-Right Backup Button (mobile/Android) */}
            <div className="flex items-start min-[1140px]:items-center gap-2 min-w-0 w-full min-[1140px]:w-auto min-[1140px]:flex-initial">
              {overdueAlertCount > 0 || urgentAlertCount > 0 ? (
                <span className="relative inline-flex shrink-0 mt-0.5 min-[1140px]:mt-0 items-center justify-center">
                  <span
                    className={`absolute -inset-1 rounded-full animate-ping opacity-60 ${
                      overdueAlertCount > 0 ? 'bg-rose-500' : 'bg-amber-500'
                    }`}
                  />
                  <AlertTriangle
                    className={`relative w-4 h-4 animate-pulse ${
                      overdueAlertCount > 0 ? 'text-rose-600 dark:text-rose-400' : 'text-amber-600 dark:text-amber-400'
                    }`}
                  />
                </span>
              ) : (
                <span className="relative inline-flex shrink-0 mt-0.5 min-[1140px]:mt-0 items-center justify-center">
                  <span className="absolute -inset-1 rounded-full bg-amber-500 animate-ping opacity-60" />
                  <DatabaseBackup className="relative w-4 h-4 text-amber-600 dark:text-amber-400 animate-pulse" />
                </span>
              )}
              <div className="min-w-0 flex-1 leading-snug min-[1140px]:leading-tight space-y-0.5">
                {(overdueAlertCount > 0 || urgentAlertCount > 0) && (
                  <div className="font-semibold text-[12px] min-[1140px]:text-[12.5px] tabular-nums min-[1140px]:truncate">
                    {overdueAlertCount > 0 && (
                      <span className="text-rose-700 dark:text-rose-300 font-bold">{overdueAlertCount} quá hạn</span>
                    )}
                    {overdueAlertCount > 0 && urgentAlertCount > 0 && (
                      <span className="mx-1.5 text-slate-400 dark:text-slate-500">·</span>
                    )}
                    {urgentAlertCount > 0 && (
                      <span className="text-amber-800 dark:text-amber-300 font-bold">{urgentAlertCount} hạn gấp (≤ 7 ngày)</span>
                    )}
                  </div>
                )}
                {isBackupReminderDue && (
                  <div className="text-xs lg:text-[13px] font-semibold text-slate-700 dark:text-slate-200 min-[1140px]:truncate">
                    Hãy sao lưu dữ liệu định kỳ!
                  </div>
                )}
              </div>
              {isBackupReminderDue && onOpenSync && (
                <button
                  type="button"
                  onClick={onOpenSync}
                  className="min-[1140px]:hidden shrink-0 px-3 py-1.5 rounded-lg text-[11px] font-bold bg-gradient-to-r from-blue-600 to-indigo-600 hover:from-blue-700 hover:to-indigo-700 text-white shadow-xs transition active:scale-95 whitespace-nowrap cursor-pointer"
                >
                  Sao lưu
                </button>
              )}
            </div>

            {/* Row 2 (mobile/tablet) / Right inline (>= 1140px): Action Buttons */}
            <div className="flex items-center gap-2 min-[1140px]:gap-1.5 w-full min-[1140px]:w-auto shrink-0 pl-6 min-[1140px]:pl-0">
              {(overdueAlertCount > 0 || urgentAlertCount > 0) && onOpenNotifications && (
                <button
                  type="button"
                  onClick={onOpenNotifications}
                  className={`px-3 min-[1140px]:px-2.5 py-1.5 rounded-lg text-[11px] font-bold text-white transition active:scale-95 whitespace-nowrap cursor-pointer ${
                    overdueAlertCount > 0
                      ? 'bg-rose-600 hover:bg-rose-700'
                      : 'bg-amber-600 hover:bg-amber-700'
                  }`}
                >
                  Xem
                </button>
              )}
              {isBackupReminderDue && onOpenSync && (
                <button
                  type="button"
                  onClick={onOpenSync}
                  className="hidden min-[1140px]:inline-flex px-2.5 py-1.5 rounded-lg text-[11px] font-bold bg-gradient-to-r from-blue-600 to-indigo-600 hover:from-blue-700 hover:to-indigo-700 text-white shadow-xs transition active:scale-95 whitespace-nowrap cursor-pointer"
                >
                  Sao lưu
                </button>
              )}
              <button
                type="button"
                onClick={() => {
                  setAlertDismissed(true);
                  if (isBackupReminderDue) onDismissBackupReminder?.();
                }}
                className="ml-auto min-[1140px]:ml-0 p-1 rounded-lg text-slate-400 hover:text-slate-700 hover:bg-black/5 dark:hover:text-slate-200 dark:hover:bg-white/10 transition cursor-pointer"
                aria-label="Ẩn thông báo"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        )}

        <div className="order-2 min-[1140px]:order-3 flex items-center gap-2 shrink-0">
          <div className="hidden lg:block">
            <QuickScanFab onQuickScan={onQuickScan} size="sm" floating={false} menuDirection="down" />
          </div>
          <button
            onClick={onAddNewDocument}
            className="shrink-0 whitespace-nowrap flex items-center gap-1.5 bg-blue-600 hover:bg-blue-700 text-white text-xs lg:text-sm font-semibold px-3 lg:px-4 py-2 lg:py-2.5 rounded-xl shadow-xs transition active:scale-95 cursor-pointer"
          >
            <PlusCircle className="w-3.5 h-3.5 lg:w-4 lg:h-4 shrink-0" />
            <span>Thêm VB</span>
          </button>
        </div>
      </div>

      {/* Period Filter Card (mobile/tablet only — shown in left SidebarNav on lg+) */}
      <div className="lg:hidden bg-white dark:bg-slate-900 rounded-2xl p-2.5 border border-slate-200/80 dark:border-slate-800 shadow-xs space-y-2">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-slate-700 dark:text-slate-200">
            <Filter className="w-3.5 h-3.5 text-blue-600 dark:text-sky-400 shrink-0" />
            <span>Phạm vi thống kê</span>
          </div>
          {periodMode !== 'Toàn bộ' && (
            <button
              onClick={() => setPeriodMode('Toàn bộ')}
              className="text-[11px] text-blue-600 hover:text-blue-800 dark:text-sky-400 dark:hover:text-sky-300 font-medium whitespace-nowrap"
            >
              Xem tất cả
            </button>
          )}
        </div>

        {/* Mode selector pills */}
        <div className="grid grid-cols-4 gap-1 bg-slate-100 dark:bg-slate-800 p-1 rounded-xl text-xs font-medium text-slate-600 dark:text-slate-300">
          {(['Toàn bộ', 'Tháng', 'Quý', 'Năm'] as const).map((mode) => (
            <button
              key={mode}
              onClick={() => setPeriodMode(mode)}
              className={`py-1.5 px-1 rounded-lg text-center whitespace-nowrap transition-all ${
                periodMode === mode
                  ? 'bg-white text-blue-700 font-bold shadow-xs dark:bg-slate-700 dark:text-sky-300'
                  : 'hover:text-slate-800 dark:hover:text-white'
              }`}
            >
              {mode}
            </button>
          ))}
        </div>

        {/* Dynamic sub-filters for Month / Quarter / Year */}
        {periodMode !== 'Toàn bộ' && (
          <div className="flex items-center gap-2 pt-1 border-t border-slate-100 dark:border-slate-800 text-xs">
            {periodMode === 'Tháng' && (
              <div className="flex-1 flex items-center gap-1.5">
                <span className="text-slate-500 dark:text-slate-400 font-medium shrink-0">Tháng:</span>
                <select
                  value={selectedMonth}
                  onChange={(e) => setSelectedMonth(Number(e.target.value))}
                  className="bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg px-2 py-1 text-slate-700 dark:text-slate-100 font-medium w-full"
                >
                  {Array.from({ length: 12 }, (_, i) => i + 1).map((m) => (
                    <option key={m} value={m}>
                      Tháng {m}
                    </option>
                  ))}
                </select>
              </div>
            )}

            {periodMode === 'Quý' && (
              <div className="flex-1 flex items-center gap-1.5">
                <span className="text-slate-500 dark:text-slate-400 font-medium shrink-0">Quý:</span>
                <select
                  value={selectedQuarter}
                  onChange={(e) => setSelectedQuarter(Number(e.target.value))}
                  className="bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg px-2 py-1 text-slate-700 dark:text-slate-100 font-medium w-full"
                >
                  <option value={1}>Quý 1 (Tháng 1-3)</option>
                  <option value={2}>Quý 2 (Tháng 4-6)</option>
                  <option value={3}>Quý 3 (Tháng 7-9)</option>
                  <option value={4}>Quý 4 (Tháng 10-12)</option>
                </select>
              </div>
            )}

            <div className="flex-1 flex items-center gap-1.5">
              <span className="text-slate-500 dark:text-slate-400 font-medium shrink-0">Năm:</span>
              <select
                value={selectedYear}
                onChange={(e) => setSelectedYear(Number(e.target.value))}
                className="bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg px-2 py-1 text-slate-700 dark:text-slate-100 font-medium w-full"
              >
                {Array.from({ length: 9 }, (_, i) => now.getFullYear() - 4 + i).map((y) => (
                  <option key={y} value={y}>
                    {y}
                  </option>
                ))}
              </select>
            </div>
          </div>
        )}
      </div>

      {/* 4 Interactive KPI Cards - 2x2 on mobile, single 4-column row on desktop */}
      <div className="grid grid-cols-2 lg:grid-cols-4 gap-2.5 lg:gap-3.5">
        {/* Total Documents */}
        <div
          onClick={() => onNavigateToTab('documents')}
          className="bg-gradient-to-br from-blue-50 to-indigo-50/60 dark:from-blue-950/65 dark:to-indigo-950/45 border border-blue-200/80 dark:border-blue-800/70 rounded-2xl p-3 lg:p-3.5 shadow-xs cursor-pointer hover:border-blue-300 dark:hover:border-blue-600 active:scale-98 transition flex flex-col justify-between"
        >
          <div className="flex items-center justify-between gap-1">
            <span className="text-[10px] sm:text-[11px] lg:text-xs font-extrabold text-blue-700 dark:text-sky-300 tracking-tight uppercase whitespace-nowrap truncate">
              Tổng văn bản
            </span>
            <FileText className="w-3.5 h-3.5 lg:w-4 lg:h-4 text-blue-600 dark:text-sky-400 shrink-0" />
          </div>
          <div className="text-2xl lg:text-3xl font-black text-blue-900 dark:text-sky-100 leading-none my-1.5 tabular-nums">
            {stats.totalDocs}
          </div>
          <div className="text-[10px] lg:text-xs text-blue-600/90 dark:text-sky-300/85 font-medium flex items-center justify-between gap-1">
            <span className="truncate">Toàn hệ thống</span>
            <ArrowRight className="w-3 h-3 lg:w-3.5 lg:h-3.5 shrink-0" />
          </div>
        </div>

        {/* Overdue Reports */}
        <div
          onClick={() => onNavigateToTab('reports', 'Quá hạn', { mode: periodMode, year: selectedYear, month: selectedMonth, quarter: selectedQuarter })}
          className="bg-gradient-to-br from-red-50 to-rose-50/60 dark:from-red-950/65 dark:to-rose-950/45 border border-red-200/80 dark:border-red-800/70 rounded-2xl p-3 lg:p-3.5 shadow-xs cursor-pointer hover:border-red-300 dark:hover:border-red-600 active:scale-98 transition flex flex-col justify-between"
        >
          <div className="flex items-center justify-between gap-1">
            <span className="text-[10px] sm:text-[11px] lg:text-xs font-extrabold text-red-700 dark:text-rose-300 tracking-tight uppercase whitespace-nowrap truncate">
              Quá hạn
            </span>
            <AlertTriangle className="w-3.5 h-3.5 lg:w-4 lg:h-4 text-red-600 dark:text-rose-400 shrink-0" />
          </div>
          <div className="text-2xl lg:text-3xl font-black text-red-700 dark:text-rose-200 leading-none my-1.5 tabular-nums">
            {stats.overdue}
          </div>
          <div className="text-[10px] lg:text-xs text-red-600 dark:text-rose-300/85 font-medium flex items-center justify-between gap-1">
            <span className="truncate">Cần ưu tiên xử lý</span>
            <ArrowRight className="w-3 h-3 lg:w-3.5 lg:h-3.5 shrink-0" />
          </div>
        </div>

        {/* Pending Reports */}
        <div
          onClick={() => onNavigateToTab('reports', 'Chưa hoàn thành', { mode: periodMode, year: selectedYear, month: selectedMonth, quarter: selectedQuarter })}
          className="bg-gradient-to-br from-amber-50 to-yellow-50/60 dark:from-amber-950/60 dark:to-yellow-950/40 border border-amber-200/80 dark:border-amber-800/70 rounded-2xl p-3 lg:p-3.5 shadow-xs cursor-pointer hover:border-amber-300 dark:hover:border-amber-600 active:scale-98 transition flex flex-col justify-between"
        >
          <div className="flex items-center justify-between gap-1">
            <span className="text-[10px] sm:text-[11px] lg:text-xs font-extrabold text-amber-700 dark:text-amber-300 tracking-tight uppercase whitespace-nowrap truncate">
              Chưa hoàn thành
            </span>
            <Clock className="w-3.5 h-3.5 lg:w-4 lg:h-4 text-amber-600 dark:text-amber-400 shrink-0" />
          </div>
          <div className="text-2xl lg:text-3xl font-black text-amber-900 dark:text-amber-100 leading-none my-1.5 tabular-nums">
            {stats.pending}
          </div>
          <div className="text-[10px] lg:text-xs text-amber-700 dark:text-amber-300/85 font-medium flex items-center justify-between gap-1">
            <span className="truncate">{stats.totalReports} kỳ trong phạm vi</span>
            <ArrowRight className="w-3 h-3 lg:w-3.5 lg:h-3.5 shrink-0" />
          </div>
        </div>

        {/* Completed Reports */}
        <div
          onClick={() => onNavigateToTab('reports', 'Hoàn thành', { mode: periodMode, year: selectedYear, month: selectedMonth, quarter: selectedQuarter })}
          className="bg-gradient-to-br from-emerald-50 to-teal-50/60 dark:from-emerald-950/60 dark:to-teal-950/40 border border-emerald-200/80 dark:border-emerald-800/70 rounded-2xl p-3 lg:p-3.5 shadow-xs cursor-pointer hover:border-emerald-300 dark:hover:border-emerald-600 active:scale-98 transition flex flex-col justify-between"
        >
          <div className="flex items-center justify-between gap-1">
            <span className="text-[10px] sm:text-[11px] lg:text-xs font-extrabold text-emerald-700 dark:text-emerald-300 tracking-tight uppercase whitespace-nowrap truncate">
              Đã hoàn thành
            </span>
            <CheckCircle2 className="w-3.5 h-3.5 lg:w-4 lg:h-4 text-emerald-600 dark:text-emerald-400 shrink-0" />
          </div>
          <div className="text-2xl lg:text-3xl font-black text-emerald-800 dark:text-emerald-100 leading-none my-1.5 tabular-nums">
            {stats.completed}
          </div>
          <div className="text-[10px] lg:text-xs text-emerald-600 dark:text-emerald-300/85 font-medium flex items-center justify-between gap-1">
            <span className="truncate">Tiến độ: {stats.completionRate.toFixed(1)}%</span>
            <ArrowRight className="w-3 h-3 lg:w-3.5 lg:h-3.5 shrink-0" />
          </div>
        </div>
      </div>

      {/* Progress Bar Card (mobile/tablet only — shown in left SidebarNav on lg+) */}
      <div className="lg:hidden bg-white dark:bg-slate-900 rounded-2xl p-3 border border-slate-200/80 dark:border-slate-800 shadow-xs space-y-1.5">
        <div className="flex items-center justify-between gap-2 text-xs font-bold text-slate-800 dark:text-slate-100">
          <div className="flex items-center gap-1.5 min-w-0">
            <TrendingUp className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0" />
            <span className="truncate">Tiến độ hoàn thành: {stats.completionRate.toFixed(1)}%</span>
          </div>
          <span className="text-slate-500 dark:text-slate-400 font-medium shrink-0 whitespace-nowrap">
            {stats.completed}/{stats.totalReports} kỳ
          </span>
        </div>
        <div className="w-full bg-slate-100 dark:bg-slate-800 rounded-full h-2 overflow-hidden">
          <div
            className="bg-gradient-to-r from-emerald-500 to-teal-500 h-2 rounded-full transition-all duration-500"
            style={{ width: `${Math.min(100, Math.max(0, stats.completionRate))}%` }}
          />
        </div>
        <div className="flex justify-between text-[11px] text-slate-500 dark:text-slate-400 font-medium pt-0.5">
          <span>Đến hạn ≤ 7 ngày: <strong className="text-amber-700 dark:text-amber-400">{stats.upcoming} kỳ</strong></span>
          <span>Quá hạn: <strong className="text-red-600 dark:text-rose-400">{stats.overdue} kỳ</strong></span>
        </div>
      </div>

      {/* Priority Tasks List */}
      <div className="space-y-2.5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-xs sm:text-sm lg:text-base font-extrabold text-red-700 dark:text-rose-400 tracking-tight flex items-center gap-1.5 uppercase min-w-0">
            <AlertTriangle className="w-3.5 h-3.5 lg:w-4 lg:h-4 text-red-600 dark:text-rose-400 shrink-0" />
            <span className="truncate">Ưu tiên (Quá hạn / ≤ 7 ngày)</span>
          </h3>
          <span className="shrink-0 whitespace-nowrap text-[11px] lg:text-xs font-bold px-2.5 py-0.5 rounded-full bg-red-100 text-red-800 border border-red-200/60 dark:bg-rose-950/70 dark:text-rose-300 dark:border-rose-800/70 tabular-nums">
            {stats.priorityList.length} việc
          </span>
        </div>

        {stats.priorityList.length === 0 ? (
          <div className="bg-white dark:bg-slate-900 rounded-2xl p-5 lg:p-8 text-center border border-slate-200/80 dark:border-slate-800 text-slate-500 dark:text-slate-400 space-y-1.5">
            <CheckCircle2 className="w-7 h-7 lg:w-9 lg:h-9 text-emerald-500 mx-auto" />
            <p className="text-xs lg:text-sm font-medium text-slate-700 dark:text-slate-200">Tuyệt vời! Không có báo cáo nào bị quá hạn hoặc sắp đến hạn trong 7 ngày tới.</p>
            <p className="text-[11px] lg:text-xs text-slate-400 dark:text-slate-500">Bạn có thể kiểm tra danh sách đầy đủ ở tab Báo cáo.</p>
          </div>
        ) : (
          <div className="space-y-2">
            {stats.priorityList.slice(0, 15).map((item) => {
              const isOverdue = item.tag === 'overdue';
              const isUrgent = item.tag === 'urgent';

              return (
                <div
                  key={item.id}
                  className={`rounded-2xl p-3 lg:px-4 lg:py-2.5 border transition shadow-xs ${
                    isOverdue
                      ? 'bg-red-50/80 border-red-200 dark:bg-red-950/45 dark:border-red-800/70'
                      : isUrgent
                      ? 'bg-amber-50/80 border-amber-200 dark:bg-amber-950/45 dark:border-amber-800/70'
                      : 'bg-white border-slate-200 dark:bg-slate-900 dark:border-slate-700/80'
                  }`}
                >
                  <div className="flex items-start lg:items-center justify-between gap-2.5 lg:gap-4">
                    <div className="space-y-1 flex-1 min-w-0">
                      {/* Top row: doc code, kind, status tag + inline deadline & agency on lg+ */}
                      <div className="flex items-center flex-wrap gap-x-2 gap-y-1">
                        <FullTextPopover
                          text={formatDocCode(item.number, item.symbol)}
                          popupContent={`Ngày ban hành: ${displayDate(item.issued) || 'Chưa rõ'}`}
                          fitWidth
                          className="text-xs lg:text-[15px] font-bold text-slate-900 dark:text-slate-100 hover:text-blue-700 dark:hover:text-sky-400 font-mono underline decoration-dotted decoration-slate-400 dark:decoration-slate-500 underline-offset-2 transition-colors"
                        />
                        <span className="text-[10px] lg:text-xs font-semibold px-1.5 lg:px-2 py-0.5 rounded-md bg-white/85 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-slate-600 dark:text-slate-300">
                          {item.kind}
                        </span>
                        <span
                          className={`text-[10px] lg:text-xs font-bold px-2 py-0.5 rounded-md ${
                            isOverdue
                              ? 'bg-red-600 text-white'
                              : isUrgent
                              ? 'bg-amber-500 text-white'
                              : 'bg-slate-200 text-slate-800 dark:bg-slate-700 dark:text-slate-200'
                          }`}
                        >
                          {item.countLabel}
                        </span>
                        <div className="hidden lg:flex items-center gap-2 text-[13px] text-slate-500 dark:text-slate-400 font-medium min-w-0 ml-1">
                          <span className="inline-flex items-center gap-1 shrink-0 whitespace-nowrap">
                            <CalendarDays className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                            Hạn: <strong className="text-slate-800 dark:text-slate-200">{item.displayDue}</strong>
                          </span>
                          <span className="text-slate-300 dark:text-slate-600">•</span>
                          <span className="text-slate-700 dark:text-slate-200 font-semibold truncate">{item.agency}</span>
                        </div>
                      </div>

                      <FullTextPopover
                        text={item.summary}
                        className="text-xs lg:text-[14.5px] text-slate-700 dark:text-slate-200 font-medium line-clamp-2 leading-snug"
                      />

                      {/* Mobile/tablet deadline & agency row */}
                      <div className="flex lg:hidden flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[11px] text-slate-500 dark:text-slate-400 font-medium pt-0.5">
                        <span className="inline-flex items-center gap-1 shrink-0 whitespace-nowrap">
                          <CalendarDays className="w-3 h-3 text-slate-400 shrink-0" />
                          Hạn: <strong className="text-slate-700 dark:text-slate-200">{item.displayDue}</strong>
                        </span>
                        <span className="text-slate-300 dark:text-slate-600">•</span>
                        <span className="text-slate-600 dark:text-slate-300 font-semibold break-words min-w-0">{item.agency}</span>
                      </div>
                    </div>

                    {/* Actions */}
                    <div className="flex flex-col lg:flex-row items-end lg:items-center gap-1.5 shrink-0">
                      <button
                        onClick={() => onToggleReportComplete(item.id)}
                        className="w-full lg:w-auto text-[11px] lg:text-xs font-semibold px-2.5 lg:px-3 py-1.5 lg:py-2 rounded-lg bg-emerald-600 hover:bg-emerald-700 text-white shadow-xs transition active:scale-95 whitespace-nowrap cursor-pointer"
                      >
                        Hoàn thành
                      </button>
                      {Boolean(item.completed_date) && (
                        <button
                          onClick={() => onOpenReportResult(item.id)}
                          className="w-full lg:w-auto text-[10px] lg:text-xs font-medium px-2 py-1 lg:py-1.5 rounded-lg bg-white dark:bg-slate-800 border border-slate-300 dark:border-slate-700 text-slate-700 dark:text-slate-200 hover:bg-slate-50 dark:hover:bg-slate-700 transition whitespace-nowrap cursor-pointer"
                        >
                          Kết quả...
                        </button>
                      )}
                      <button
                        onClick={() => {
                          const targetDoc = documents.find((d) => d.id === item.document_id);
                          if (targetDoc) onEditDocument(targetDoc);
                        }}
                        className="p-1.5 lg:p-2 rounded-lg bg-white/85 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-slate-600 dark:text-slate-300 hover:bg-blue-50 hover:text-blue-700 hover:border-blue-200 dark:hover:bg-blue-950/60 dark:hover:text-sky-300 dark:hover:border-blue-800 transition active:scale-95 cursor-pointer"
                        title="Chỉnh sửa văn bản"
                        aria-label="Chỉnh sửa văn bản"
                      >
                        <Edit2 className="w-3.5 h-3.5 lg:w-4 lg:h-4" />
                      </button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Floating Quick Scan FAB (mobile/tablet only — inline in top bar on lg+) */}
      <div className="lg:hidden">
        <QuickScanFab onQuickScan={onQuickScan} size="md" floating />
      </div>
    </div>
  );
};
