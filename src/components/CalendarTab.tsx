import { FullTextPopover } from './FullTextPopover';
import React, { useState, useMemo } from 'react';
import {
  ChevronLeft,
  ChevronRight,
  Calendar as CalendarIcon,
  CheckCircle2,
  Clock,
  AlertTriangle,
  RotateCcw,
  Eye,
} from 'lucide-react';
import { EnrichedReport } from '../types';
import { daysInMonth, displayDate, toLocalIsoDate } from '../utils/dateUtils';

interface CalendarTabProps {
  reports: EnrichedReport[];
  onOpenReportResult: (reportId: string) => void;
  onToggleReportComplete: (reportId: string) => void;
  onViewDocumentById: (docId: string) => void;
}

export const CalendarTab: React.FC<CalendarTabProps> = ({
  reports,
  onOpenReportResult,
  onToggleReportComplete,
  onViewDocumentById,
}) => {
  const today = new Date();
  const [currentYear, setCurrentYear] = useState(today.getFullYear());
  const [currentMonth, setCurrentMonth] = useState(today.getMonth() + 1); // 1-12
  const [selectedDateIso, setSelectedDateIso] = useState<string>(
    toLocalIsoDate(today)
  );

  const prevMonth = () => {
    if (currentMonth === 1) {
      setCurrentMonth(12);
      setCurrentYear((y) => y - 1);
    } else {
      setCurrentMonth((m) => m - 1);
    }
  };

  const nextMonth = () => {
    if (currentMonth === 12) {
      setCurrentMonth(1);
      setCurrentYear((y) => y + 1);
    } else {
      setCurrentMonth((m) => m + 1);
    }
  };

  const goToday = () => {
    const t = new Date();
    setCurrentYear(t.getFullYear());
    setCurrentMonth(t.getMonth() + 1);
    setSelectedDateIso(toLocalIsoDate(t));
  };

  // Group reports by due date in this month
  const reportsByDay = useMemo(() => {
    const map = new Map<string, EnrichedReport[]>();
    const monthPrefix = `${currentYear}-${String(currentMonth).padStart(2, '0')}`;

    reports.forEach((r) => {
      if (r.precision === 'day' && r.due_date.startsWith(monthPrefix)) {
        const list = map.get(r.due_date) || [];
        list.push(r);
        map.set(r.due_date, list);
      }
    });

    return map;
  }, [reports, currentYear, currentMonth]);

  // Calendar cells generation (Monday to Sunday)
  const calendarCells = useMemo(() => {
    const firstDayIndex = new Date(currentYear, currentMonth - 1, 1).getDay(); // 0 is Sunday
    // Convert so Monday is 0, Sunday is 6
    const mondayBasedFirstDay = (firstDayIndex + 6) % 7;
    const totalDays = daysInMonth(currentYear, currentMonth);

    const cells: { dateIso: string; dayNum: number; isCurrentMonth: boolean }[] = [];

    // Leading empty days from prev month
    const prevMonthDays = daysInMonth(
      currentMonth === 1 ? currentYear - 1 : currentYear,
      currentMonth === 1 ? 12 : currentMonth - 1
    );

    for (let i = mondayBasedFirstDay - 1; i >= 0; i--) {
      const d = prevMonthDays - i;
      const m = currentMonth === 1 ? 12 : currentMonth - 1;
      const y = currentMonth === 1 ? currentYear - 1 : currentYear;
      cells.push({
        dateIso: `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`,
        dayNum: d,
        isCurrentMonth: false,
      });
    }

    // Days in current month
    for (let d = 1; d <= totalDays; d++) {
      cells.push({
        dateIso: `${currentYear}-${String(currentMonth).padStart(2, '0')}-${String(d).padStart(2, '0')}`,
        dayNum: d,
        isCurrentMonth: true,
      });
    }

    // Trailing days to complete weeks
    const remainder = cells.length % 7;
    if (remainder > 0) {
      const fillCount = 7 - remainder;
      const nextM = currentMonth === 12 ? 1 : currentMonth + 1;
      const nextY = currentMonth === 12 ? currentYear + 1 : currentYear;
      for (let d = 1; d <= fillCount; d++) {
        cells.push({
          dateIso: `${nextY}-${String(nextM).padStart(2, '0')}-${String(d).padStart(2, '0')}`,
          dayNum: d,
          isCurrentMonth: false,
        });
      }
    }

    return cells;
  }, [currentYear, currentMonth]);

  const selectedReports = useMemo(() => {
    return reports.filter((r) => r.precision === 'day' && r.due_date === selectedDateIso);
  }, [reports, selectedDateIso]);

  const todayIso = toLocalIsoDate(today);

  return (
    <div className="pb-24 lg:pb-6 pt-2.5 lg:pt-3.5 px-3 lg:px-5 w-full">
      {/* Side-by-side Calendar Column & Selected Day Panel on Desktop */}
      <div className="space-y-2.5 lg:space-y-0 lg:grid lg:grid-cols-[1.35fr_1fr] lg:gap-4 lg:items-start">
        <div className="space-y-2.5">
          {/* Month Navigator Header */}
          <div className="bg-white dark:bg-slate-900 rounded-2xl py-2 lg:py-2.5 px-3 lg:px-4 border border-slate-200/90 dark:border-slate-700/80 shadow-xs flex items-center justify-between">
            <button
              onClick={prevMonth}
              className="p-1.5 lg:p-2 rounded-lg hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-600 dark:text-slate-300 transition cursor-pointer"
              aria-label="Tháng trước"
            >
              <ChevronLeft className="w-5 h-5" />
            </button>

            <div className="text-center">
              <h2 className="text-[13px] sm:text-lg lg:text-xl font-bold text-slate-800 dark:text-slate-100 tracking-tight leading-tight">
                THÁNG {String(currentMonth).padStart(2, '0')}/{currentYear}
              </h2>
              <span className="text-[11px] lg:text-xs text-slate-500 dark:text-slate-400 font-medium leading-none block mt-0.5">
                Lịch báo cáo tổng hợp
              </span>
            </div>

            <div className="flex items-center gap-1.5">
              <button
                onClick={goToday}
                className="text-[12px] lg:text-sm font-semibold px-2.5 lg:px-3 py-1 lg:py-1.5 rounded-lg bg-blue-50 text-blue-700 hover:bg-blue-100 dark:bg-blue-950/75 dark:text-sky-300 dark:hover:bg-blue-900/75 transition cursor-pointer"
              >
                Hôm nay
              </button>
              <button
                onClick={nextMonth}
                className="p-1.5 lg:p-2 rounded-xl hover:bg-slate-100 dark:hover:bg-slate-800 text-slate-600 dark:text-slate-300 transition cursor-pointer"
                aria-label="Tháng sau"
              >
                <ChevronRight className="w-5 h-5" />
              </button>
            </div>
          </div>

          {/* Legend */}
          <div className="flex items-center justify-center gap-3 lg:gap-5 text-[11px] lg:text-[13px] font-semibold text-slate-700 dark:text-slate-300 flex-wrap px-1">
            <span className="flex items-center gap-1.5">
              <span className="w-2.5 h-2.5 rounded-full bg-red-500 shrink-0" />
              Quá hạn
            </span>
            <span className="flex items-center gap-1.5">
              <span className="w-2.5 h-2.5 rounded-full bg-amber-500 shrink-0" />
              ≤ 7 ngày
            </span>
            <span className="flex items-center gap-1.5">
              <span className="w-2.5 h-2.5 rounded-full bg-yellow-400 shrink-0" />
              30 ngày
            </span>
            <span className="flex items-center gap-1.5">
              <span className="w-2.5 h-2.5 rounded-full bg-emerald-500 shrink-0" />
              Hoàn thành
            </span>
          </div>

          {/* Calendar Grid */}
          <div className="bg-white dark:bg-slate-900 rounded-2xl border border-slate-200/90 dark:border-slate-700/80 shadow-xs overflow-hidden">
            {/* Weekday headers */}
            <div className="grid grid-cols-7 bg-blue-50/70 dark:bg-slate-800/85 border-b border-blue-100 dark:border-slate-700 text-center py-2 lg:py-2.5 text-[12px] lg:text-sm font-bold text-blue-900 dark:text-sky-200">
              <span>T2</span>
              <span>T3</span>
              <span>T4</span>
              <span>T5</span>
              <span>T6</span>
              <span className="text-blue-700 dark:text-sky-300">T7</span>
              <span className="text-red-600 dark:text-rose-400">CN</span>
            </div>

            {/* Days grid */}
            <div className="grid grid-cols-7 gap-px bg-slate-200 dark:bg-slate-800">
              {calendarCells.map((cell) => {
                const dayReports = reportsByDay.get(cell.dateIso) || [];
                const isSelected = cell.dateIso === selectedDateIso;
                const isToday = cell.dateIso === todayIso;

                const pending = dayReports.filter((r) => !r.completed_date);
                const hasOverdue = pending.some((r) => r.due_date < todayIso);
                const hasUrgent = pending.some((r) => {
                  const diff = (new Date(r.due_date).getTime() - new Date(todayIso).getTime()) / (1000 * 3600 * 24);
                  return diff >= 0 && diff <= 7;
                });
                const hasCompleted = dayReports.length > 0 && pending.length === 0;

                let indicatorBg = '';
                if (hasOverdue) indicatorBg = 'bg-red-500';
                else if (hasUrgent) indicatorBg = 'bg-amber-500';
                else if (pending.length > 0) indicatorBg = 'bg-yellow-400';
                else if (hasCompleted) indicatorBg = 'bg-emerald-500';

                return (
                  <div
                    key={cell.dateIso}
                    onClick={() => setSelectedDateIso(cell.dateIso)}
                    className={`h-[45px] min-h-[45px] lg:h-[68px] lg:min-h-[68px] p-1 lg:p-2 flex flex-col justify-between transition cursor-pointer ${
                      isSelected
                        ? 'bg-blue-100 ring-2 ring-blue-600 ring-inset dark:bg-blue-950/85 dark:ring-sky-400'
                        : cell.isCurrentMonth
                        ? 'bg-white hover:bg-slate-50 dark:bg-slate-900 dark:hover:bg-slate-800/80'
                        : 'bg-slate-50/70 text-slate-300 dark:bg-slate-950/75 dark:text-slate-600'
                    }`}
                  >
                    <div className="flex items-center justify-between">
                      {/* Kích thước ngày Lịch */}
                      <span
                        className={`text-[13px] lg:text-[15px] font-bold rounded-full w-5 h-5 lg:w-7 lg:h-7 flex items-center justify-center ${
                          isToday
                            ? 'bg-blue-600 text-white'
                            : isSelected
                            ? 'text-blue-900 dark:text-sky-200 font-black'
                            : cell.isCurrentMonth
                            ? 'text-slate-800 dark:text-slate-100'
                            : 'text-slate-400 dark:text-slate-600'
                        }`}
                      >
                        {cell.dayNum}
                      </span>
                      {/* Kích thước số lượng báo cáo */}
                      {dayReports.length > 0 && (
                        <span
                          className={`text-[12px] lg:text-xs leading-[15px] lg:leading-[18px] font-bold px-1 lg:px-1.5 rounded-sm shrink-0 min-w-[16px] lg:min-w-[20px] text-center ${
                            hasOverdue
                              ? 'bg-red-100 text-red-700 dark:bg-red-950/80 dark:text-rose-300'
                              : hasUrgent
                              ? 'bg-orange-100 text-orange-700 dark:bg-orange-950/80 dark:text-orange-300'
                              : hasCompleted
                              ? 'bg-green-100 text-green-700 dark:bg-emerald-950/80 dark:text-emerald-300'
                              : 'bg-yellow-100 text-yellow-700 dark:bg-yellow-950/80 dark:text-yellow-300'
                          }`}
                        >
                          {dayReports.length}
                        </span>
                      )}
                    </div>

                    {/* Status Dot / Mini Badge */}
                    {dayReports.length > 0 && (
                      <div className="flex items-center gap-1 w-full overflow-hidden leading-tight">
                        <span className={`w-2 h-2 lg:w-2.5 lg:h-2.5 rounded-full ${indicatorBg} shrink-0`} />
                        <span className="text-[9px] lg:text-[11px] font-bold text-slate-800 dark:text-slate-200 tracking-tight whitespace-nowrap overflow-hidden">
                          {hasOverdue ? 'Quá' : hasUrgent ? 'Sắp' : hasCompleted ? 'Xong' : 'Chờ'}
                        </span>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        </div>

        {/* Selected Day Reports List */}
        <div className="bg-white dark:bg-slate-900 rounded-2xl p-3.5 lg:p-4 border border-slate-200/90 dark:border-slate-700/80 shadow-xs space-y-2.5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-xs lg:text-sm font-bold text-slate-800 dark:text-slate-100 flex items-center gap-1.5 uppercase">
            <CalendarIcon className="w-4 h-4 text-blue-600 dark:text-sky-400 shrink-0" />
            <span>Báo cáo ngày {displayDate(selectedDateIso)}</span>
          </h3>
          <span className="text-xs font-semibold px-2.5 py-0.5 rounded-full bg-blue-50 text-blue-700 dark:bg-blue-950/75 dark:text-sky-300 shrink-0 tabular-nums">
            {selectedReports.length} kỳ
          </span>
        </div>

        {selectedReports.length === 0 ? (
          <p className="text-xs lg:text-sm text-slate-400 dark:text-slate-500 italic py-4 text-center">
            Không có kỳ hạn báo cáo nào vào ngày này.
          </p>
        ) : (
          <div className="space-y-2">
            {selectedReports.map((report) => {
              const isDone = Boolean(report.completed_date);
              const isOverdue = report.tag === 'overdue';
              const isUrgent = report.tag === 'urgent';

              return (
                <div
                  key={report.id}
                  className={`p-3 rounded-xl border transition ${
                    isDone
                      ? 'bg-emerald-50/40 border-emerald-200 dark:bg-emerald-950/35 dark:border-emerald-800/70'
                      : isOverdue
                      ? 'bg-red-50/60 border-red-200 dark:bg-red-950/45 dark:border-red-800/70'
                      : isUrgent
                      ? 'bg-amber-50/60 border-amber-200 dark:bg-amber-950/45 dark:border-amber-800/70'
                      : 'bg-slate-50 border-slate-200 dark:bg-slate-800/70 dark:border-slate-700'
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="space-y-0.5 flex-1 min-w-0">
                      <div className="flex items-center gap-1.5 flex-wrap">
                        <span className="text-xs lg:text-sm font-bold text-slate-900 dark:text-slate-100 font-mono">
                          {report.number}/{report.symbol}
                        </span>
                        <span className="text-[10px] lg:text-xs font-semibold px-1.5 py-0.5 rounded bg-white dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-slate-700 dark:text-slate-200">
                          {report.kind}
                        </span>
                        <span
                          className={`text-[10px] lg:text-xs font-bold px-1.5 py-0.5 rounded ${
                            isDone
                              ? 'bg-emerald-100 text-emerald-800 dark:bg-emerald-950/80 dark:text-emerald-300'
                              : isOverdue
                              ? 'bg-red-600 text-white'
                              : 'bg-amber-500 text-white'
                          }`}
                        >
                          {report.countLabel}
                        </span>
                      </div>
                      <FullTextPopover text={report.summary} className="text-xs lg:text-[14px] text-slate-700 dark:text-slate-200 font-medium line-clamp-2 leading-snug" />
                    </div>

                    <div className="flex flex-col items-end gap-1 shrink-0">
                      <button
                        onClick={() => onToggleReportComplete(report.id)}
                        className={`w-full text-[11px] font-bold px-2.5 py-1 rounded-lg transition active:scale-95 ${
                          isDone
                            ? 'bg-amber-100 text-amber-800 hover:bg-amber-200 dark:bg-amber-950/75 dark:text-amber-300 dark:hover:bg-amber-900/80'
                            : 'bg-emerald-600 text-white hover:bg-emerald-700'
                        }`}
                      >
                        {isDone ? 'Hoàn tác' : 'Xong'}
                      </button>
                      {isDone && (
                        <button
                          onClick={() => onOpenReportResult(report.id)}
                          className="w-full text-[10px] font-medium px-2 py-0.5 rounded bg-white dark:bg-slate-800 border border-slate-300 dark:border-slate-700 text-slate-600 dark:text-slate-200 hover:bg-slate-50 dark:hover:bg-slate-700 transition"
                        >
                          Kết quả
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => onViewDocumentById(report.document_id)}
                        className="w-full inline-flex items-center justify-center gap-1 text-[10px] font-semibold px-2 py-1 rounded-lg bg-white dark:bg-slate-800 border border-slate-300 dark:border-slate-700 text-slate-700 dark:text-slate-200 hover:bg-blue-50 hover:text-blue-700 hover:border-blue-300 dark:hover:bg-blue-950/60 dark:hover:text-sky-300 dark:hover:border-blue-800 transition active:scale-95"
                        title="Xem và chỉnh sửa văn bản"
                        aria-label="Xem và chỉnh sửa văn bản"
                      >
                        <Eye className="w-3.5 h-3.5 shrink-0" />
                        <span>Xem</span>
                      </button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
      </div>
    </div>
  );
};
