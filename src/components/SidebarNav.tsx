import React from 'react';
import {
  LayoutDashboard,
  FileText,
  Clock,
  Calendar,
  Filter,
  TrendingUp,
} from 'lucide-react';
import { TabType } from '../types';

export type PeriodMode = 'Toàn bộ' | 'Tháng' | 'Quý' | 'Năm';

export interface DashboardProgressSummary {
  totalReports: number;
  completed: number;
  overdue: number;
  upcoming: number;
  completionRate: number;
}

interface SidebarNavProps {
  currentTab: TabType;
  onSelectTab: (tab: TabType) => void;
  overdueCount: number;
  periodMode: PeriodMode;
  selectedYear: number;
  selectedMonth: number;
  selectedQuarter: number;
  onChangePeriodMode: (mode: PeriodMode) => void;
  onChangeYear: (year: number) => void;
  onChangeMonth: (month: number) => void;
  onChangeQuarter: (quarter: number) => void;
  progress: DashboardProgressSummary;
}

export const SidebarNav: React.FC<SidebarNavProps> = ({
  currentTab,
  onSelectTab,
  overdueCount,
  periodMode,
  selectedYear,
  selectedMonth,
  selectedQuarter,
  onChangePeriodMode,
  onChangeYear,
  onChangeMonth,
  onChangeQuarter,
  progress,
}) => {
  const currentYear = new Date().getFullYear();
  const isDashboard = currentTab === 'dashboard';

  const tabs = [
    { id: 'dashboard' as TabType, label: 'Tổng quan', icon: LayoutDashboard },
    { id: 'documents' as TabType, label: 'Văn bản', icon: FileText },
    { id: 'reports' as TabType, label: 'Báo cáo', icon: Clock, badge: overdueCount },
    { id: 'calendar' as TabType, label: 'Lịch tháng', icon: Calendar },
  ];

  return (
    <aside className="hidden lg:flex flex-col w-[248px] xl:w-[272px] shrink-0 bg-slate-50/90 dark:bg-slate-900/60 border-r border-slate-200/90 dark:border-slate-800 p-3 gap-3 overflow-y-auto scroll-touch">
      {/* 1. Main Tabs (Green zone) */}
      <nav
        aria-label="Điều hướng chính"
        className="bg-white dark:bg-slate-900 rounded-2xl p-2 border border-slate-200/90 dark:border-slate-800 shadow-xs space-y-1"
      >
        {tabs.map((tab) => {
          const Icon = tab.icon;
          const isActive = currentTab === tab.id;

          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => onSelectTab(tab.id)}
              className={`w-full flex items-center justify-between gap-2.5 px-3 py-2.5 rounded-xl text-[15px] transition-all cursor-pointer ${
                isActive
                  ? 'bg-blue-50 text-blue-800 font-bold border border-blue-200 shadow-xs dark:bg-blue-950/75 dark:text-sky-300 dark:border-blue-800'
                  : 'text-slate-600 font-semibold border border-transparent hover:bg-slate-100 hover:text-slate-900 dark:text-slate-300 dark:hover:bg-slate-800 dark:hover:text-white'
              }`}
            >
              <span className="flex items-center gap-2.5 min-w-0">
                <span
                  className={`w-8 h-8 rounded-lg flex items-center justify-center shrink-0 transition-colors ${
                    isActive ? 'bg-blue-600 text-white' : 'bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400'
                  }`}
                >
                  <Icon className="w-[18px] h-[18px]" strokeWidth={isActive ? 2.4 : 2} />
                </span>
                <span className="truncate">{tab.label}</span>
              </span>
              {tab.badge && tab.badge > 0 ? (
                <span className="min-w-[22px] h-[22px] px-1.5 rounded-full bg-red-600 text-white text-[11px] font-black tabular-nums flex items-center justify-center shrink-0 shadow-xs">
                  {tab.badge > 99 ? '99+' : tab.badge}
                </span>
              ) : null}
            </button>
          );
        })}
      </nav>

      {/* 2. Period Scope Filter (Blue zone — only visible on Tổng quan) */}
      {isDashboard && (
        <section className="bg-white dark:bg-slate-900 rounded-2xl p-3 border border-slate-200/90 dark:border-slate-800 shadow-xs space-y-2.5">
          <div className="flex items-center justify-between gap-1.5">
            <div className="flex items-center gap-1.5 text-[14px] font-bold text-slate-800 dark:text-slate-100">
              <Filter className="w-4 h-4 text-blue-600 dark:text-sky-400 shrink-0" />
              <span>Phạm vi thống kê</span>
            </div>
            {periodMode !== 'Toàn bộ' && (
              <button
                type="button"
                onClick={() => onChangePeriodMode('Toàn bộ')}
                className="text-xs text-blue-600 hover:text-blue-800 dark:text-sky-400 dark:hover:text-sky-300 font-semibold whitespace-nowrap cursor-pointer"
              >
                Tất cả
              </button>
            )}
          </div>

          <div className="grid grid-cols-2 gap-1.5 bg-slate-100 dark:bg-slate-800 p-1 rounded-xl text-[13px] font-semibold text-slate-600 dark:text-slate-300">
            {(['Toàn bộ', 'Tháng', 'Quý', 'Năm'] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                onClick={() => onChangePeriodMode(mode)}
                className={`py-1.5 px-2 rounded-lg text-center whitespace-nowrap transition-all cursor-pointer ${
                  periodMode === mode
                    ? 'bg-white text-blue-700 font-bold shadow-xs dark:bg-slate-700 dark:text-sky-300'
                    : 'hover:text-slate-900 dark:hover:text-white'
                }`}
              >
                {mode}
              </button>
            ))}
          </div>

          {periodMode !== 'Toàn bộ' && (
            <div className="space-y-2 pt-2 border-t border-slate-100 dark:border-slate-800 text-[13px]">
              {periodMode === 'Tháng' && (
                <label className="flex items-center justify-between gap-2">
                  <span className="text-slate-500 dark:text-slate-400 font-medium shrink-0">Tháng</span>
                  <select
                    value={selectedMonth}
                    onChange={(e) => onChangeMonth(Number(e.target.value))}
                    className="bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg px-2 py-1.5 text-slate-800 dark:text-slate-100 font-semibold w-full max-w-[138px]"
                  >
                    {Array.from({ length: 12 }, (_, i) => i + 1).map((m) => (
                      <option key={m} value={m}>
                        Tháng {m}
                      </option>
                    ))}
                  </select>
                </label>
              )}

              {periodMode === 'Quý' && (
                <label className="flex items-center justify-between gap-2">
                  <span className="text-slate-500 dark:text-slate-400 font-medium shrink-0">Quý</span>
                  <select
                    value={selectedQuarter}
                    onChange={(e) => onChangeQuarter(Number(e.target.value))}
                    className="bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg px-2 py-1.5 text-slate-800 dark:text-slate-100 font-semibold w-full max-w-[138px]"
                  >
                    <option value={1}>Quý 1 (T1–T3)</option>
                    <option value={2}>Quý 2 (T4–T6)</option>
                    <option value={3}>Quý 3 (T7–T9)</option>
                    <option value={4}>Quý 4 (T10–T12)</option>
                  </select>
                </label>
              )}

              <label className="flex items-center justify-between gap-2">
                <span className="text-slate-500 dark:text-slate-400 font-medium shrink-0">Năm</span>
                <select
                  value={selectedYear}
                  onChange={(e) => onChangeYear(Number(e.target.value))}
                  className="bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg px-2 py-1.5 text-slate-800 dark:text-slate-100 font-semibold w-full max-w-[138px]"
                >
                  {Array.from({ length: 9 }, (_, i) => currentYear - 4 + i).map((y) => (
                    <option key={y} value={y}>
                      {y}
                    </option>
                  ))}
                </select>
              </label>
            </div>
          )}
        </section>
      )}

      {/* 3. Completion Progress Card (Red zone — only visible on Tổng quan) */}
      {isDashboard && (
        <section className="bg-white dark:bg-slate-900 rounded-2xl p-3 border border-slate-200/90 dark:border-slate-800 shadow-xs space-y-2.5">
          <div className="flex items-center justify-between gap-1.5">
            <div className="flex items-center gap-1.5 text-[14px] font-bold text-slate-800 dark:text-slate-100 min-w-0">
              <TrendingUp className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0" />
              <span className="truncate">Tiến độ</span>
            </div>
            <span className="text-[13px] font-black text-emerald-700 dark:text-emerald-400 tabular-nums shrink-0">
              {progress.completionRate.toFixed(1)}%
            </span>
          </div>

          <div className="w-full bg-slate-100 dark:bg-slate-800 rounded-full h-2.5 overflow-hidden">
            <div
              className="bg-gradient-to-r from-emerald-500 to-teal-500 h-2.5 rounded-full transition-all duration-500"
              style={{ width: `${Math.min(100, Math.max(0, progress.completionRate))}%` }}
            />
          </div>

          <div className="space-y-1 text-[13px] text-slate-600 dark:text-slate-300 font-medium tabular-nums">
            <div className="flex items-center justify-between">
              <span>Hoàn thành</span>
              <strong className="text-slate-800 dark:text-slate-100">
                {progress.completed}/{progress.totalReports} kỳ
              </strong>
            </div>
            <div className="flex items-center justify-between">
              <span>Đến hạn ≤ 7 ngày</span>
              <strong className="text-amber-700 dark:text-amber-400">{progress.upcoming} kỳ</strong>
            </div>
            <div className="flex items-center justify-between">
              <span>Quá hạn</span>
              <strong className="text-red-600 dark:text-rose-400">{progress.overdue} kỳ</strong>
            </div>
          </div>
        </section>
      )}
    </aside>
  );
};
