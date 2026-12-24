(function () {
  'use strict';

  const tauriGlobal = window.__TAURI__ || null;
  const invoke = tauriGlobal && tauriGlobal.core ? tauriGlobal.core.invoke : null;
  const listen = tauriGlobal && tauriGlobal.event ? tauriGlobal.event.listen : null;
  const getCurrentWindow =
    tauriGlobal && tauriGlobal.window ? tauriGlobal.window.getCurrentWindow : null;

  // ---------------------------------------------------------------------------
  // Date & Schedule Logic (100% parity with QLVB PRO src/utils/dateUtils.ts)
  // ---------------------------------------------------------------------------
  function toLocalIsoDate(date) {
    const d = date || new Date();
    const y = d.getFullYear();
    const m = String(d.getMonth() + 1).padStart(2, '0');
    const day = String(d.getDate()).padStart(2, '0');
    return `${y}-${m}-${day}`;
  }

  function daysInMonth(year, month) {
    return new Date(year, month, 0).getDate();
  }

  function parseIsoToLocalDate(iso) {
    if (!iso || typeof iso !== 'string') return null;
    const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso.trim());
    if (!match) return null;
    const y = parseInt(match[1], 10);
    const m = parseInt(match[2], 10);
    const d = parseInt(match[3], 10);
    if (m < 1 || m > 12 || d < 1 || d > 31) return null;
    const dt = new Date(y, m - 1, d);
    return Number.isNaN(dt.getTime()) ? null : dt;
  }

  function normalizeDateValue(val) {
    if (val === null || val === undefined) return '';
    const s = String(val).trim();
    if (!s) return '';
    if (/^\d{4}-\d{2}-\d{2}$/.test(s) || /^\d{4}-\d{2}$/.test(s) || /^\d{4}$/.test(s)) {
      return s;
    }
    if (/^\d{4}-\d{2}-\d{2}T/.test(s)) {
      const dt = new Date(s);
      if (!Number.isNaN(dt.getTime())) return toLocalIsoDate(dt);
      return s.slice(0, 10);
    }
    const dmy = /^(\d{1,2})\/(\d{1,2})\/(\d{4})$/.exec(s);
    if (dmy) {
      return `${dmy[3]}-${dmy[2].padStart(2, '0')}-${dmy[1].padStart(2, '0')}`;
    }
    return s;
  }

  function displayDate(iso) {
    const clean = normalizeDateValue(iso);
    if (!clean) return '—';
    const parts = clean.split('-');
    if (parts.length === 3) {
      return `${parts[2].padStart(2, '0')}/${parts[1].padStart(2, '0')}/${parts[0]}`;
    }
    return clean;
  }

  function periodProjection(iso) {
    const clean = String(iso || '').trim();
    if (clean.length === 4) return `${clean}-12-31`;
    if (clean.length === 7) {
      const [yStr, mStr] = clean.split('-');
      const lastDay = daysInMonth(parseInt(yStr, 10), parseInt(mStr, 10));
      return `${clean}-${String(lastDay).padStart(2, '0')}`;
    }
    return clean;
  }

  function addMonths(d, months) {
    const targetMonth = d.getMonth() + months;
    const targetYear = d.getFullYear() + Math.floor(targetMonth / 12);
    const normalizedMonth = ((targetMonth % 12) + 12) % 12;
    const maxDay = daysInMonth(targetYear, normalizedMonth + 1);
    return new Date(targetYear, normalizedMonth, Math.min(d.getDate(), maxDay));
  }

  function formatDocCode(number, symbol) {
    const num = String(number || '').trim();
    const sym = String(symbol || '').trim();
    if (!sym) return num || 'Chưa có số hiệu';
    if (!num) return sym;
    if (
      num.toLowerCase() === sym.toLowerCase() ||
      num.toLowerCase().endsWith(`/${sym.toLowerCase()}`)
    ) {
      return num;
    }
    return `${num}/${sym}`;
  }

  function generateDueDates(schedule, todayInput) {
    const today = todayInput || new Date();
    const todayYear = today.getFullYear();
    const kind = String(schedule.kind || '');

    if (kind.startsWith('Định kỳ')) {
      const day = Math.min(31, Math.max(1, Number(schedule.day_of_month) || 15));
      const startIso = schedule.start_date || toLocalIsoDate(today);
      const startDate = parseIsoToLocalDate(periodProjection(startIso));
      if (!startDate) return [];
      const result = [];

      if (schedule.repeat_rule === 'Hằng năm') {
        const startYear = startDate.getFullYear();
        const maxYear = Math.max(startYear, todayYear) + 3;
        const targetMonth = startDate.getMonth() + 1;
        for (let y = startYear; y <= maxYear; y++) {
          const actualD = Math.min(day, daysInMonth(y, targetMonth));
          const dObj = new Date(y, targetMonth - 1, actualD);
          if (dObj >= startDate) {
            result.push(
              `${y}-${String(targetMonth).padStart(2, '0')}-${String(actualD).padStart(2, '0')}`
            );
          }
        }
      } else if (schedule.repeat_rule === 'Hằng quý') {
        const startMonthIndex = startDate.getFullYear() * 12 + startDate.getMonth();
        const currentMonthIndex = todayYear * 12 + today.getMonth();
        const beginIndex = Math.max(startMonthIndex, currentMonthIndex - 2);
        const endIndex = currentMonthIndex + 14;
        for (let idx = beginIndex; idx <= endIndex; idx++) {
          const y = Math.floor(idx / 12);
          const m = (idx % 12) + 1;
          if (![3, 6, 9, 12].includes(m)) continue;
          const actualD = Math.min(day, daysInMonth(y, m));
          const dueDate = new Date(y, m - 1, actualD);
          if (dueDate >= startDate) {
            result.push(`${y}-${String(m).padStart(2, '0')}-${String(actualD).padStart(2, '0')}`);
          }
        }
      } else {
        const startMonthIndex = startDate.getFullYear() * 12 + startDate.getMonth();
        const currentMonthIndex = todayYear * 12 + today.getMonth();
        const beginIndex = Math.max(startMonthIndex, currentMonthIndex - 2);
        const endIndex = currentMonthIndex + 14;
        for (let idx = beginIndex; idx <= endIndex; idx++) {
          const y = Math.floor(idx / 12);
          const m = (idx % 12) + 1;
          const actualD = Math.min(day, daysInMonth(y, m));
          const dObj = new Date(y, m - 1, actualD);
          if (dObj >= startDate) {
            result.push(`${y}-${String(m).padStart(2, '0')}-${String(actualD).padStart(2, '0')}`);
          }
        }
      }
      return result;
    }

    if (!schedule.start_date) return [];
    const projectedIso = periodProjection(schedule.start_date);
    const baseDate = parseIsoToLocalDate(projectedIso);
    if (!baseDate) return [];
    const rule = String(schedule.repeat_rule || 'Không lặp');

    if (rule === 'Không lặp') return [projectedIso];
    if (rule === 'Năm sau') {
      const nextYear = baseDate.getFullYear() + 1;
      const m = baseDate.getMonth() + 1;
      const nextIso = `${nextYear}-${String(m).padStart(2, '0')}-${String(
        Math.min(baseDate.getDate(), daysInMonth(nextYear, m))
      ).padStart(2, '0')}`;
      return [projectedIso, nextIso];
    }
    if (rule.startsWith('Năm:')) {
      const customYear = parseInt(rule.split(':')[1], 10);
      if (!Number.isNaN(customYear) && customYear !== baseDate.getFullYear()) {
        const m = baseDate.getMonth() + 1;
        const customIso = `${customYear}-${String(m).padStart(2, '0')}-${String(
          Math.min(baseDate.getDate(), daysInMonth(customYear, m))
        ).padStart(2, '0')}`;
        return [projectedIso, customIso];
      }
      return [projectedIso];
    }

    const res = [];
    const startYear = baseDate.getFullYear();
    const maxYear = Math.max(startYear, todayYear) + 3;
    const m = baseDate.getMonth() + 1;
    const targetDay = baseDate.getDate();
    for (let y = startYear; y <= maxYear; y++) {
      res.push(
        `${y}-${String(m).padStart(2, '0')}-${String(Math.min(targetDay, daysInMonth(y, m))).padStart(2, '0')}`
      );
    }
    return res;
  }

  function getRemainingText(dueIso, completedIso, todayIso) {
    if (completedIso) {
      return { label: 'Hoàn thành', tag: 'done', diffDays: 9999 };
    }
    const todayStr = todayIso || toLocalIsoDate();
    const due = parseIsoToLocalDate(periodProjection(dueIso));
    const today = parseIsoToLocalDate(todayStr);
    if (!due || !today) {
      return { label: 'Chưa xác định', tag: 'normal', diffDays: 9999 };
    }

    const diffDays = Math.round((due.getTime() - today.getTime()) / (1000 * 60 * 60 * 24));
    if (diffDays < 0) return { label: `Quá hạn ${-diffDays} ngày`, tag: 'overdue', diffDays };
    if (diffDays === 0) return { label: 'Đến hạn hôm nay', tag: 'urgent', diffDays };
    if (diffDays <= 7) return { label: `Còn ${diffDays} ngày`, tag: 'urgent', diffDays };
    if (diffDays <= 15) return { label: `Còn ${diffDays} ngày`, tag: 'orange', diffDays };
    if (diffDays <= 30) return { label: `Còn ${diffDays} ngày`, tag: 'yellow', diffDays };

    let months = (due.getFullYear() - today.getFullYear()) * 12 + (due.getMonth() - today.getMonth());
    if (months > 0 && addMonths(today, months) > due) months -= 1;
    const intermediate = addMonths(today, months);
    const days = Math.round((due.getTime() - intermediate.getTime()) / (1000 * 60 * 60 * 24));
    if (months <= 0) return { label: `Còn ${diffDays} ngày`, tag: 'normal', diffDays };
    return { label: `Còn ${months} tháng ${days} ngày`, tag: 'normal', diffDays };
  }

  function buildEnrichedReports(rawData) {
    if (!rawData || typeof rawData !== 'object') return [];
    const arr = (key) => (Array.isArray(rawData[key]) ? rawData[key] : []);

    const typeMap = new Map();
    for (const t of arr('LOAI_VAN_BAN')) {
      const id = Number(t.id);
      if (Number.isFinite(id) && t.name) typeMap.set(id, String(t.name).trim());
    }

    const fieldMap = new Map();
    for (const f of arr('LINH_VUC')) {
      const id = Number(f.id);
      if (Number.isFinite(id) && f.name) fieldMap.set(id, String(f.name).trim());
    }

    const docFieldsMap = new Map();
    for (const df of arr('VAN_BAN_LINH_VUC')) {
      const docId = String(df.document_id || '').trim();
      const fieldName = fieldMap.get(Number(df.field_id));
      if (!docId || !fieldName) continue;
      if (!docFieldsMap.has(docId)) docFieldsMap.set(docId, []);
      const list = docFieldsMap.get(docId);
      if (!list.includes(fieldName)) list.push(fieldName);
    }

    const docMap = new Map();
    for (const d of arr('VAN_BAN')) {
      const id = String(d.id || '').trim();
      if (!id) continue;
      const typeId = d.type_id !== undefined && d.type_id !== '' ? Number(d.type_id) : null;
      docMap.set(id, {
        id,
        issued: normalizeDateValue(d.issued),
        number: String(d.number || '').trim(),
        symbol: String(d.symbol || '').trim(),
        agency: String(d.agency || '').trim(),
        summary: String(d.summary || '').trim(),
        notes: String(d.notes || '').trim(),
        security_level: String(d.security_level || 'Thường').trim(),
        effect_status: String(d.effect_status || 'Cần rà soát').trim(),
        expiry_date: normalizeDateValue(d.expiry_date),
        type_name: typeId && typeMap.has(typeId) ? typeMap.get(typeId) : '',
        fields: docFieldsMap.get(id) || [],
      });
    }

    const schedules = arr('LICH_BAO_CAO')
      .map((s) => ({
        id: String(s.id || '').trim(),
        document_id: String(s.document_id || '').trim(),
        kind: String(s.kind || 'Định kỳ 1').trim(),
        start_date: normalizeDateValue(s.start_date) || null,
        day_of_month: s.day_of_month !== undefined && s.day_of_month !== '' ? Number(s.day_of_month) : null,
        repeat_rule: String(s.repeat_rule || 'Không lặp').trim(),
        precision: ['day', 'month', 'year'].includes(String(s.precision))
          ? String(s.precision)
          : 'day',
      }))
      .filter((s) => s.id && s.document_id);

    const schedMap = new Map(schedules.map((s) => [s.id, s]));

    const rawReports = arr('LICH_SU')
      .map((r) => ({
        id: String(r.id || '').trim(),
        schedule_id: String(r.schedule_id || '').trim(),
        due_date: normalizeDateValue(r.due_date),
        completed_date: normalizeDateValue(r.completed_date) || null,
        notes: String(r.notes || '').trim(),
        result_symbol: String(r.result_symbol || '').trim(),
        result_notes: String(r.result_notes || '').trim(),
      }))
      .filter((r) => r.id && r.schedule_id && r.due_date);

    // Ensure recurring schedule due dates exist even if sheet hasn't materialized future rows
    const existingKeys = new Set(rawReports.map((r) => `${r.schedule_id}_${r.due_date}`));
    const today = new Date();
    const todayIso = toLocalIsoDate(today);
    const mergedReports = rawReports.slice();
    let genIndex = 1;

    for (const sched of schedules) {
      const dates = generateDueDates(sched, today);
      for (const due of dates) {
        const key = `${sched.id}_${due}`;
        if (!existingKeys.has(key)) {
          existingKeys.add(key);
          mergedReports.push({
            id: `gen-${genIndex++}-${sched.id}`,
            schedule_id: sched.id,
            due_date: due,
            completed_date: null,
            notes: '',
            result_symbol: '',
            result_notes: '',
          });
        }
      }
    }

    const enriched = [];
    for (const r of mergedReports) {
      const sched = schedMap.get(r.schedule_id);
      if (!sched) continue;
      const doc = docMap.get(sched.document_id);
      if (!doc) continue;

      let countLabel = 'Dự kiến...';
      let tag = 'yellow';
      let diffDays = 9999;
      let displayDue = displayDate(r.due_date);

      if (sched.precision === 'day') {
        const rem = getRemainingText(r.due_date, r.completed_date, todayIso);
        countLabel = rem.label;
        tag = rem.tag;
        diffDays = rem.diffDays;
      } else {
        const parts = r.due_date.split('-');
        displayDue = sched.precision === 'year' ? parts[0] : `${parts[1]}/${parts[0]}`;
        if (r.completed_date) {
          countLabel = 'Hoàn thành';
          tag = 'done';
        }
      }

      enriched.push({
        id: r.id,
        due_date: r.due_date,
        completed_date: r.completed_date,
        notes: r.notes,
        result_symbol: r.result_symbol,
        result_notes: r.result_notes,
        kind: sched.kind,
        repeat_rule: sched.repeat_rule,
        precision: sched.precision,
        docCode: formatDocCode(doc.number, doc.symbol),
        doc,
        displayDue,
        countLabel,
        tag,
        diffDays,
      });
    }

    enriched.sort((a, b) => a.due_date.localeCompare(b.due_date));
    return enriched;
  }

  // ---------------------------------------------------------------------------
  // Application State
  // ---------------------------------------------------------------------------
  const nowInit = new Date();
  const state = {
    config: {
      webAppUrl: '',
      secret: '',
      theme: 'dark',
      blurMode: 'deep',
      opacityPct: 52,
      syncIntervalMin: 10,
      locked: false,
      notifyEnabled: true,
      spreadsheetName: null,
      lastSyncedAt: null,
      lastRevision: 0,
    },
    autostart: false,
    dataDir: '',
    rawSheetData: null,
    reports: [],
    currentYear: nowInit.getFullYear(),
    currentMonth: nowInit.getMonth() + 1,
    selectedDateIso: toLocalIsoDate(nowInit),
    listMode: 'day', // 'day' | 'overdue' | 'urgent' | 'month'
    syncing: false,
    lastSyncError: '',
    syncTimerId: null,
    lastNotifiedSignature: '',
  };

  // ---------------------------------------------------------------------------
  // DOM References
  // ---------------------------------------------------------------------------
  const el = {
    dragSurface: document.getElementById('dragSurface'),
    syncSubtitle: document.getElementById('syncSubtitle'),
    btnSync: document.getElementById('btnSync'),
    btnLock: document.getElementById('btnLock'),
    iconUnlocked: document.getElementById('iconUnlocked'),
    iconLocked: document.getElementById('iconLocked'),
    btnSettings: document.getElementById('btnSettings'),

    btnFilterOverdue: document.getElementById('btnFilterOverdue'),
    btnFilterUrgent: document.getElementById('btnFilterUrgent'),
    btnFilterMonth: document.getElementById('btnFilterMonth'),
    countOverdue: document.getElementById('countOverdue'),
    countUrgent: document.getElementById('countUrgent'),
    countMonthPending: document.getElementById('countMonthPending'),

    btnPrevMonth: document.getElementById('btnPrevMonth'),
    btnNextMonth: document.getElementById('btnNextMonth'),
    btnToday: document.getElementById('btnToday'),
    monthLabel: document.getElementById('monthLabel'),
    calendarGrid: document.getElementById('calendarGrid'),

    listDrawer: document.getElementById('listDrawer'),
    btnCloseList: document.getElementById('btnCloseList'),
    listTitle: document.getElementById('listTitle'),
    listCount: document.getElementById('listCount'),
    statusBanner: document.getElementById('statusBanner'),
    reportList: document.getElementById('reportList'),

    detailDrawer: document.getElementById('detailDrawer'),
    detailStatusTag: document.getElementById('detailStatusTag'),
    detailTitle: document.getElementById('detailTitle'),
    detailBody: document.getElementById('detailBody'),
    btnCloseDetail: document.getElementById('btnCloseDetail'),

    settingsDrawer: document.getElementById('settingsDrawer'),
    btnCloseSettings: document.getElementById('btnCloseSettings'),
    inputQuickBundle: document.getElementById('inputQuickBundle'),
    btnApplyBundle: document.getElementById('btnApplyBundle'),
    inputWebAppUrl: document.getElementById('inputWebAppUrl'),
    inputSecret: document.getElementById('inputSecret'),
    btnToggleSecret: document.getElementById('btnToggleSecret'),
    btnSaveSync: document.getElementById('btnSaveSync'),
    settingsFeedback: document.getElementById('settingsFeedback'),
    themeButtons: Array.from(document.querySelectorAll('[data-theme-choice]')),
    blurModeButtons: Array.from(document.querySelectorAll('[data-blur-mode]')),
    inputOpacity: document.getElementById('inputOpacity'),
    opacityValueLabel: document.getElementById('opacityValueLabel'),
    selectSyncInterval: document.getElementById('selectSyncInterval'),
    checkNotify: document.getElementById('checkNotify'),
    checkAutostart: document.getElementById('checkAutostart'),
    checkLocked: document.getElementById('checkLocked'),
    btnResetPosition: document.getElementById('btnResetPosition'),
    metaSheetName: document.getElementById('metaSheetName'),
    metaDataDir: document.getElementById('metaDataDir'),
  };

  // ---------------------------------------------------------------------------
  // Theme & Visual State
  // ---------------------------------------------------------------------------
  function applyVisualTheme() {
    const theme = state.config.theme || 'dark';
    const blurMode = state.config.blurMode === 'acrylic' ? 'acrylic' : 'deep';
    const pct = Math.max(10, Math.min(100, Number(state.config.opacityPct) || 52));
    document.body.setAttribute('data-theme', theme);
    document.documentElement.style.setProperty('--glass-alpha', (pct / 100).toFixed(2));

    el.inputOpacity.value = String(pct);
    el.opacityValueLabel.textContent = `${pct}%`;

    el.themeButtons.forEach((btn) => {
      btn.classList.toggle('is-active', btn.getAttribute('data-theme-choice') === theme);
    });
    el.blurModeButtons.forEach((btn) => {
      btn.classList.toggle('is-active', btn.getAttribute('data-blur-mode') === blurMode);
    });

    const locked = Boolean(state.config.locked);
    el.btnLock.classList.toggle('is-active', locked);
    el.iconLocked.classList.toggle('hidden', !locked);
    el.iconUnlocked.classList.toggle('hidden', locked);
    el.dragSurface.classList.toggle('is-locked', locked);
    el.dragSurface.title = locked
      ? 'Đã khóa vị trí trên Desktop (bấm biểu tượng ổ khóa để mở)'
      : 'Kéo để di chuyển vị trí lịch trên Desktop';
    el.checkLocked.checked = locked;
  }

  function formatSyncTimestamp(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return '';
    const hh = String(d.getHours()).padStart(2, '0');
    const mm = String(d.getMinutes()).padStart(2, '0');
    const dd = String(d.getDate()).padStart(2, '0');
    const mo = String(d.getMonth() + 1).padStart(2, '0');
    return `${hh}:${mm} · ${dd}/${mo}`;
  }

  function updateHeaderSubtitle() {
    if (state.syncing) {
      el.syncSubtitle.textContent = 'Đang đồng bộ...';
      return;
    }
    if (!state.config.webAppUrl) {
      el.syncSubtitle.textContent = 'Chưa kết nối';
      return;
    }
    const stamp = formatSyncTimestamp(state.config.lastSyncedAt);
    el.syncSubtitle.textContent = stamp || 'Sẵn sàng';
  }

  function setStatusBanner(message, isError) {
    if (!message) {
      el.statusBanner.textContent = '';
      el.statusBanner.classList.add('hidden');
      el.statusBanner.classList.remove('is-error');
      return;
    }
    el.statusBanner.textContent = message;
    el.statusBanner.classList.remove('hidden');
    el.statusBanner.classList.toggle('is-error', Boolean(isError));
  }

  function setSettingsFeedback(message, tone) {
    if (!message) {
      el.settingsFeedback.textContent = '';
      el.settingsFeedback.classList.add('hidden');
      el.settingsFeedback.classList.remove('is-error', 'is-success');
      return;
    }
    el.settingsFeedback.textContent = message;
    el.settingsFeedback.classList.remove('hidden', 'is-error', 'is-success');
    if (tone === 'error') el.settingsFeedback.classList.add('is-error');
    if (tone === 'success') el.settingsFeedback.classList.add('is-success');
  }

  // ---------------------------------------------------------------------------
  // Rendering Calendar & Report List (strictly safe DOM textContent bindings)
  // ---------------------------------------------------------------------------
  function getOverdueReports() {
    return state.reports.filter(
      (r) => r.precision === 'day' && !r.completed_date && r.tag === 'overdue'
    );
  }

  function getUrgentReports() {
    return state.reports.filter(
      (r) => r.precision === 'day' && !r.completed_date && r.tag === 'urgent'
    );
  }

  function getCurrentMonthPendingReports() {
    const prefix = `${state.currentYear}-${String(state.currentMonth).padStart(2, '0')}`;
    return state.reports.filter(
      (r) => r.precision === 'day' && !r.completed_date && r.due_date.startsWith(prefix)
    );
  }

  function renderAlertStrip() {
    const overdueCount = getOverdueReports().length;
    const urgentCount = getUrgentReports().length;
    const monthPendingCount = getCurrentMonthPendingReports().length;

    el.countOverdue.textContent = String(overdueCount);
    el.countUrgent.textContent = String(urgentCount);
    el.countMonthPending.textContent = String(monthPendingCount);

    el.btnFilterOverdue.classList.toggle('has-items', overdueCount > 0);
    el.btnFilterUrgent.classList.toggle('has-items', urgentCount > 0);

    el.btnFilterOverdue.classList.toggle('is-selected', state.listMode === 'overdue');
    el.btnFilterUrgent.classList.toggle('is-selected', state.listMode === 'urgent');
    el.btnFilterMonth.classList.toggle('is-selected', state.listMode === 'month');
  }

  function renderCalendar() {
    const year = state.currentYear;
    const month = state.currentMonth;
    const todayIso = toLocalIsoDate();

    el.monthLabel.textContent = `THÁNG ${String(month).padStart(2, '0')}/${year}`;

    // Index all day-precision reports by due_date
    const byDate = new Map();
    for (const rep of state.reports) {
      if (rep.precision !== 'day') continue;
      if (!byDate.has(rep.due_date)) byDate.set(rep.due_date, []);
      byDate.get(rep.due_date).push(rep);
    }

    const firstDayIndex = new Date(year, month - 1, 1).getDay();
    const mondayOffset = (firstDayIndex + 6) % 7;
    const totalDays = daysInMonth(year, month);

    const prevMonth = month === 1 ? 12 : month - 1;
    const prevYear = month === 1 ? year - 1 : year;
    const prevDays = daysInMonth(prevYear, prevMonth);

    const cells = [];
    for (let i = mondayOffset - 1; i >= 0; i--) {
      const d = prevDays - i;
      cells.push({
        dateIso: `${prevYear}-${String(prevMonth).padStart(2, '0')}-${String(d).padStart(2, '0')}`,
        dayNum: d,
        isCurrentMonth: false,
      });
    }
    for (let d = 1; d <= totalDays; d++) {
      cells.push({
        dateIso: `${year}-${String(month).padStart(2, '0')}-${String(d).padStart(2, '0')}`,
        dayNum: d,
        isCurrentMonth: true,
      });
    }
    const remainder = cells.length % 7;
    if (remainder > 0) {
      const nextMonth = month === 12 ? 1 : month + 1;
      const nextYear = month === 12 ? year + 1 : year;
      for (let d = 1; d <= 7 - remainder; d++) {
        cells.push({
          dateIso: `${nextYear}-${String(nextMonth).padStart(2, '0')}-${String(d).padStart(2, '0')}`,
          dayNum: d,
          isCurrentMonth: false,
        });
      }
    }

    const frag = document.createDocumentFragment();
    for (const cell of cells) {
      const dayReports = byDate.get(cell.dateIso) || [];
      const pending = dayReports.filter((r) => !r.completed_date);
      const hasOverdue = pending.some((r) => r.tag === 'overdue');
      const hasUrgent = pending.some((r) => r.tag === 'urgent');
      const hasDoneOnly = dayReports.length > 0 && pending.length === 0;

      let statusClass = '';
      if (hasOverdue) statusClass = 'overdue';
      else if (hasUrgent) statusClass = 'urgent';
      else if (pending.length > 0) statusClass = 'pending';
      else if (hasDoneOnly) statusClass = 'done';

      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'day-cell';
      if (!cell.isCurrentMonth) btn.classList.add('is-outside');
      if (cell.dateIso === todayIso) btn.classList.add('is-today');
      if (cell.dateIso === state.selectedDateIso && state.listMode === 'day') {
        btn.classList.add('is-selected');
      }
      btn.setAttribute('aria-label', `Ngày ${displayDate(cell.dateIso)}`);

      const numEl = document.createElement('span');
      numEl.className = 'day-num';
      numEl.textContent = String(cell.dayNum);
      btn.appendChild(numEl);

      const indicatorRow = document.createElement('span');
      indicatorRow.className = 'day-indicator-row';
      if (statusClass) {
        const bar = document.createElement('span');
        bar.className = `day-bar ${statusClass}`;
        indicatorRow.appendChild(bar);
        if (dayReports.length > 1) {
          const countEl = document.createElement('span');
          countEl.className = 'day-badge-count';
          countEl.textContent = String(dayReports.length);
          indicatorRow.appendChild(countEl);
        }
      }
      btn.appendChild(indicatorRow);

      btn.addEventListener('click', () => {
        state.selectedDateIso = cell.dateIso;
        state.listMode = 'day';
        if (!cell.isCurrentMonth) {
          const parts = cell.dateIso.split('-');
          state.currentYear = parseInt(parts[0], 10);
          state.currentMonth = parseInt(parts[1], 10);
        }
        renderAll();
        openListDrawer();
      });

      frag.appendChild(btn);
    }

    el.calendarGrid.replaceChildren(frag);
  }

  function renderReportList() {
    let items = [];
    if (state.listMode === 'overdue') {
      items = getOverdueReports();
      el.listTitle.textContent = 'Báo cáo quá hạn';
    } else if (state.listMode === 'urgent') {
      items = getUrgentReports();
      el.listTitle.textContent = 'Sắp đến hạn (≤ 7 ngày)';
    } else if (state.listMode === 'month') {
      items = getCurrentMonthPendingReports();
      el.listTitle.textContent = `Chờ nộp T${String(state.currentMonth).padStart(2, '0')}/${state.currentYear}`;
    } else {
      items = state.reports.filter(
        (r) => r.precision === 'day' && r.due_date === state.selectedDateIso
      );
      el.listTitle.textContent = `Ngày ${displayDate(state.selectedDateIso)}`;
    }

    el.listCount.textContent = `${items.length} báo cáo`;

    if (!state.config.webAppUrl && state.reports.length === 0) {
      const box = document.createElement('div');
      box.className = 'empty-state';

      const t = document.createElement('div');
      t.className = 'empty-state-title';
      t.textContent = 'Chưa kết nối dữ liệu QLVB PRO';
      box.appendChild(t);

      const d = document.createElement('div');
      d.className = 'empty-state-desc';
      d.textContent = 'Dán mã QLVB_SYNC_V1:... từ QLVB PRO để tự động cập nhật lịch báo cáo trên màn hình Desktop.';
      box.appendChild(d);

      const actionBtn = document.createElement('button');
      actionBtn.type = 'button';
      actionBtn.className = 'primary-btn';
      actionBtn.textContent = 'Kết nối Google Sheets';
      actionBtn.addEventListener('click', openSettingsDrawer);
      box.appendChild(actionBtn);

      el.reportList.replaceChildren(box);
      return;
    }

    if (items.length === 0) {
      const box = document.createElement('div');
      box.className = 'empty-state';

      const t = document.createElement('div');
      t.className = 'empty-state-title';
      t.textContent =
        state.listMode === 'overdue'
          ? 'Không có báo cáo quá hạn'
          : state.listMode === 'urgent'
          ? 'Không có báo cáo đến hạn trong 7 ngày tới'
          : 'Không có lịch báo cáo';
      box.appendChild(t);

      const d = document.createElement('div');
      d.className = 'empty-state-desc';
      d.textContent =
        state.listMode === 'day'
          ? 'Chọn các ngày có vạch màu trên lịch để xem danh sách báo cáo.'
          : 'Mọi đầu việc trong nhóm này đều ổn định.';
      box.appendChild(d);

      el.reportList.replaceChildren(box);
      return;
    }

    const frag = document.createDocumentFragment();
    for (const item of items) {
      const card = document.createElement('button');
      card.type = 'button';
      card.className = 'report-card';

      const top = document.createElement('div');
      top.className = 'report-card-top';

      const code = document.createElement('span');
      code.className = 'report-doc-code';
      code.textContent = item.docCode;
      top.appendChild(code);

      const tag = document.createElement('span');
      tag.className = `report-tag ${item.tag}`;
      tag.textContent = item.countLabel;
      top.appendChild(tag);

      card.appendChild(top);

      const summary = document.createElement('div');
      summary.className = 'report-summary';
      summary.textContent = item.doc.summary || '(Không có trích yếu)';
      card.appendChild(summary);

      const meta = document.createElement('div');
      meta.className = 'report-meta';

      const agency = document.createElement('span');
      agency.className = 'report-agency';
      agency.textContent = item.doc.agency || 'Chưa rõ cơ quan';
      meta.appendChild(agency);

      const kind = document.createElement('span');
      kind.className = 'report-kind';
      kind.textContent =
        state.listMode === 'day' ? item.kind : `${displayDate(item.due_date)} · ${item.kind}`;
      meta.appendChild(kind);

      card.appendChild(meta);

      card.addEventListener('click', () => openDetailDrawer(item));
      frag.appendChild(card);
    }

    el.reportList.replaceChildren(frag);
  }

  function openListDrawer() {
    closeDetailDrawer();
    closeSettingsDrawer();
    el.listDrawer.classList.remove('hidden');
    el.listDrawer.setAttribute('aria-hidden', 'false');
  }

  function closeListDrawer() {
    el.listDrawer.classList.add('hidden');
    el.listDrawer.setAttribute('aria-hidden', 'true');
  }

  function renderAll() {
    applyVisualTheme();
    updateHeaderSubtitle();
    renderAlertStrip();
    renderCalendar();
    renderReportList();
  }

  // ---------------------------------------------------------------------------
  // Read-Only Report Detail Drawer
  // ---------------------------------------------------------------------------
  function appendDetailField(grid, label, value, fullWidth) {
    const box = document.createElement('div');
    box.className = fullWidth ? 'detail-field full' : 'detail-field';

    const lbl = document.createElement('div');
    lbl.className = 'detail-label';
    lbl.textContent = label;
    box.appendChild(lbl);

    const val = document.createElement('div');
    val.className = 'detail-value';
    val.textContent = value && String(value).trim() ? String(value).trim() : '—';
    box.appendChild(val);

    grid.appendChild(box);
  }

  function openDetailDrawer(report) {
    el.detailTitle.textContent = report.docCode;
    el.detailStatusTag.textContent = `${report.kind} · ${report.countLabel}`;
    el.detailStatusTag.className = `detail-status-tag ${report.tag}`;

    const grid = document.createElement('div');
    grid.className = 'detail-grid';

    appendDetailField(grid, 'Hạn báo cáo', report.displayDue, false);
    appendDetailField(grid, 'Chu kỳ lặp', report.repeat_rule || 'Không lặp', false);
    appendDetailField(grid, 'Ngày ban hành', displayDate(report.doc.issued), false);
    appendDetailField(grid, 'Độ mật', report.doc.security_level || 'Thường', false);
    appendDetailField(grid, 'Cơ quan ban hành', report.doc.agency, true);
    appendDetailField(grid, 'Trích yếu nội dung', report.doc.summary, true);

    if (report.doc.type_name) {
      appendDetailField(grid, 'Loại văn bản', report.doc.type_name, false);
    }
    appendDetailField(grid, 'Hiệu lực', report.doc.effect_status, !report.doc.type_name);

    if (report.doc.fields && report.doc.fields.length > 0) {
      appendDetailField(grid, 'Lĩnh vực công tác', report.doc.fields.join(', '), true);
    }
    if (report.doc.notes) {
      appendDetailField(grid, 'Ghi chú văn bản', report.doc.notes, true);
    }
    if (report.completed_date) {
      appendDetailField(grid, 'Ngày hoàn thành', displayDate(report.completed_date), false);
      appendDetailField(grid, 'Số báo cáo kết quả', report.result_symbol || '—', false);
      if (report.result_notes) {
        appendDetailField(grid, 'Ghi chú kết quả', report.result_notes, true);
      }
    } else if (report.notes) {
      appendDetailField(grid, 'Ghi chú kỳ báo cáo', report.notes, true);
    }

    el.detailBody.replaceChildren(grid);
    el.detailDrawer.classList.remove('hidden');
    el.detailDrawer.setAttribute('aria-hidden', 'false');
  }

  function closeDetailDrawer() {
    el.detailDrawer.classList.add('hidden');
    el.detailDrawer.setAttribute('aria-hidden', 'true');
  }

  // ---------------------------------------------------------------------------
  // Settings Drawer
  // ---------------------------------------------------------------------------
  function populateSettingsFields() {
    el.inputWebAppUrl.value = state.config.webAppUrl || '';
    el.inputSecret.value = state.config.secret || '';
    el.selectSyncInterval.value = String(state.config.syncIntervalMin || 10);
    el.checkNotify.checked = Boolean(state.config.notifyEnabled);
    el.checkAutostart.checked = Boolean(state.autostart);
    el.checkLocked.checked = Boolean(state.config.locked);
    el.metaSheetName.textContent = `Bảng tính: ${
      state.config.spreadsheetName || 'Chưa kết nối'
    }${state.config.lastRevision ? ` (Phiên bản #${state.config.lastRevision})` : ''}`;
    el.metaDataDir.textContent = `Thư mục Portable: ${state.dataDir || 'QLVB_Widget_Data'}`;
  }

  function openSettingsDrawer() {
    closeDetailDrawer();
    populateSettingsFields();
    setSettingsFeedback('', '');
    el.settingsDrawer.classList.remove('hidden');
    el.settingsDrawer.setAttribute('aria-hidden', 'false');
  }

  function closeSettingsDrawer() {
    el.settingsDrawer.classList.add('hidden');
    el.settingsDrawer.setAttribute('aria-hidden', 'true');
  }

  // ---------------------------------------------------------------------------
  // Sync & Windows Desktop Alert Notifications
  // ---------------------------------------------------------------------------
  async function maybeSendWindowsAlert() {
    if (!invoke || !state.config.notifyEnabled) return;
    const overdue = getOverdueReports();
    const urgent = getUrgentReports();
    if (overdue.length === 0 && urgent.length === 0) return;

    const todayIso = toLocalIsoDate();
    const sig = `${todayIso}|o:${overdue.map((r) => r.id).join(',')}|u:${urgent
      .map((r) => r.id)
      .join(',')}`;
    if (sig === state.lastNotifiedSignature) return;
    state.lastNotifiedSignature = sig;

    const parts = [];
    if (overdue.length > 0) parts.push(`${overdue.length} báo cáo quá hạn`);
    if (urgent.length > 0) parts.push(`${urgent.length} báo cáo đến hạn trong 7 ngày`);

    const firstItem = overdue[0] || urgent[0];
    const body = `${parts.join(' và ')}. Ưu tiên: ${firstItem.docCode} (${firstItem.countLabel}).`;

    try {
      await invoke('send_desktop_alert', {
        title: 'QLVB PRO — Cảnh báo hạn báo cáo',
        body,
      });
    } catch (_err) {
      // Ignore notification denial silently on systems with Focus Assist enabled
    }
  }

  async function saveConfigPatch(patch) {
    state.config = Object.assign({}, state.config, patch);
    applyVisualTheme();
    if (!invoke) return;
    try {
      const updated = await invoke('update_widget_config', { patch });
      if (updated) {
        state.config = updated;
        applyVisualTheme();
      }
    } catch (err) {
      setSettingsFeedback(String(err), 'error');
    }
  }

  async function performSync(overrideUrl, overrideSecret, fromSettings) {
    if (!invoke || state.syncing) return;
    const targetUrl = (overrideUrl !== undefined ? overrideUrl : state.config.webAppUrl || '').trim();
    const targetSecret = (
      overrideSecret !== undefined ? overrideSecret : state.config.secret || ''
    ).trim();

    if (!targetUrl || !targetSecret) {
      if (fromSettings) {
        setSettingsFeedback('Vui lòng nhập đầy đủ URL Apps Script và Mã bí mật.', 'error');
      } else {
        openSettingsDrawer();
      }
      return;
    }

    state.syncing = true;
    el.btnSync.classList.add('is-spinning');
    updateHeaderSubtitle();
    setStatusBanner('', false);
    if (fromSettings) setSettingsFeedback('Đang tải dữ liệu từ Google Sheets...', '');

    try {
      const res = await invoke('sync_google_sheets', {
        webAppUrl: targetUrl,
        secret: targetSecret,
      });

      state.config.webAppUrl = targetUrl;
      state.config.secret = targetSecret;
      state.config.lastSyncedAt = res.fetchedAt || new Date().toISOString();
      state.config.lastRevision = res.revision || 0;
      if (res.spreadsheetName) state.config.spreadsheetName = res.spreadsheetName;

      if (res.data) {
        state.rawSheetData = res.data;
        state.reports = buildEnrichedReports(res.data);
      }

      state.lastSyncError = '';
      renderAll();
      populateSettingsFields();

      if (fromSettings) {
        setSettingsFeedback(res.message || 'Đồng bộ thành công.', 'success');
      }
      await maybeSendWindowsAlert();
    } catch (err) {
      const msg = typeof err === 'string' ? err : err && err.message ? err.message : 'Đồng bộ thất bại.';
      state.lastSyncError = msg;
      if (fromSettings) {
        setSettingsFeedback(msg, 'error');
      } else {
        setStatusBanner(msg, true);
      }
    } finally {
      state.syncing = false;
      el.btnSync.classList.remove('is-spinning');
      updateHeaderSubtitle();
    }
  }

  function restartAutoSyncTimer() {
    if (state.syncTimerId) {
      clearInterval(state.syncTimerId);
      state.syncTimerId = null;
    }
    const mins = Math.max(1, Number(state.config.syncIntervalMin) || 10);
    state.syncTimerId = setInterval(() => {
      if (state.config.webAppUrl && state.config.secret) {
        performSync(undefined, undefined, false);
      }
    }, mins * 60 * 1000);
  }

  // Refresh countdown labels automatically when day rolls past midnight
  let lastRenderedDayIso = toLocalIsoDate();
  setInterval(() => {
    const currentDayIso = toLocalIsoDate();
    if (currentDayIso !== lastRenderedDayIso) {
      lastRenderedDayIso = currentDayIso;
      if (state.rawSheetData) {
        state.reports = buildEnrichedReports(state.rawSheetData);
      }
      renderAll();
      maybeSendWindowsAlert();
    }
  }, 60 * 1000);

  // ---------------------------------------------------------------------------
  // Event Wiring
  // ---------------------------------------------------------------------------
  function bindEvents() {
    // Drag window from header when unlocked
    el.dragSurface.addEventListener('mousedown', (evt) => {
      if (evt.button !== 0 || state.config.locked) return;
      if (getCurrentWindow) {
        getCurrentWindow().startDragging().catch(() => {});
      }
    });

    el.btnSync.addEventListener('click', () => performSync(undefined, undefined, false));

    el.btnLock.addEventListener('click', () => {
      saveConfigPatch({ locked: !state.config.locked });
    });

    el.btnSettings.addEventListener('click', openSettingsDrawer);
    el.btnCloseSettings.addEventListener('click', closeSettingsDrawer);
    el.btnCloseDetail.addEventListener('click', closeDetailDrawer);
    el.btnCloseList.addEventListener('click', closeListDrawer);

    el.btnFilterOverdue.addEventListener('click', () => {
      state.listMode = 'overdue';
      renderAll();
      openListDrawer();
    });

    el.btnFilterUrgent.addEventListener('click', () => {
      state.listMode = 'urgent';
      renderAll();
      openListDrawer();
    });

    el.btnFilterMonth.addEventListener('click', () => {
      state.listMode = 'month';
      renderAll();
      openListDrawer();
    });

    el.btnPrevMonth.addEventListener('click', () => {
      if (state.currentMonth === 1) {
        state.currentMonth = 12;
        state.currentYear -= 1;
      } else {
        state.currentMonth -= 1;
      }
      renderAll();
    });

    el.btnNextMonth.addEventListener('click', () => {
      if (state.currentMonth === 12) {
        state.currentMonth = 1;
        state.currentYear += 1;
      } else {
        state.currentMonth += 1;
      }
      renderAll();
    });

    el.btnToday.addEventListener('click', () => {
      const today = new Date();
      state.currentYear = today.getFullYear();
      state.currentMonth = today.getMonth() + 1;
      state.selectedDateIso = toLocalIsoDate(today);
      state.listMode = 'day';
      renderAll();
    });

    // Quick Sync Bundle 1-tap decode + sync
    el.btnApplyBundle.addEventListener('click', async () => {
      const raw = el.inputQuickBundle.value.trim();
      if (!raw) {
        setSettingsFeedback('Hãy dán chuỗi QLVB_SYNC_V1:... vào ô phía trên.', 'error');
        return;
      }
      if (!invoke) return;
      try {
        const decoded = await invoke('decode_quick_sync_bundle', { raw });
        el.inputWebAppUrl.value = decoded.webAppUrl;
        el.inputSecret.value = decoded.secret;
        el.inputQuickBundle.value = '';
        await performSync(decoded.webAppUrl, decoded.secret, true);
      } catch (err) {
        setSettingsFeedback(String(err), 'error');
      }
    });

    el.btnToggleSecret.addEventListener('click', () => {
      const isHidden = el.inputSecret.type === 'password';
      el.inputSecret.type = isHidden ? 'text' : 'password';
      el.btnToggleSecret.textContent = isHidden ? 'Ẩn' : 'Hiện';
    });

    el.btnSaveSync.addEventListener('click', () => {
      performSync(el.inputWebAppUrl.value.trim(), el.inputSecret.value.trim(), true);
    });

    el.themeButtons.forEach((btn) => {
      btn.addEventListener('click', () => {
        const theme = btn.getAttribute('data-theme-choice') || 'dark';
        saveConfigPatch({ theme });
      });
    });

    el.blurModeButtons.forEach((btn) => {
      btn.addEventListener('click', () => {
        const blurMode = btn.getAttribute('data-blur-mode') === 'acrylic' ? 'acrylic' : 'deep';
        saveConfigPatch({ blurMode });
      });
    });

    let opacityDebounce = null;
    el.inputOpacity.addEventListener('input', () => {
      const val = parseInt(el.inputOpacity.value, 10) || 52;
      state.config.opacityPct = val;
      applyVisualTheme();
      if (opacityDebounce) clearTimeout(opacityDebounce);
      opacityDebounce = setTimeout(() => {
        saveConfigPatch({ opacityPct: val });
      }, 120);
    });

    el.selectSyncInterval.addEventListener('change', () => {
      const mins = parseInt(el.selectSyncInterval.value, 10) || 10;
      saveConfigPatch({ syncIntervalMin: mins });
      restartAutoSyncTimer();
    });

    el.checkNotify.addEventListener('change', () => {
      saveConfigPatch({ notifyEnabled: el.checkNotify.checked });
    });

    el.checkLocked.addEventListener('change', () => {
      saveConfigPatch({ locked: el.checkLocked.checked });
    });

    el.checkAutostart.addEventListener('change', async () => {
      if (!invoke) return;
      try {
        const enabled = await invoke('set_windows_autostart', {
          enable: el.checkAutostart.checked,
        });
        state.autostart = Boolean(enabled);
        el.checkAutostart.checked = state.autostart;
      } catch (err) {
        el.checkAutostart.checked = state.autostart;
        setSettingsFeedback(String(err), 'error');
      }
    });

    el.btnResetPosition.addEventListener('click', async () => {
      if (!invoke) return;
      try {
        await invoke('reset_widget_position');
        setSettingsFeedback('Đã đưa lịch về góc phải phía trên màn hình.', 'success');
      } catch (err) {
        setSettingsFeedback(String(err), 'error');
      }
    });

    // Keyboard Escape closes active overlay
    document.addEventListener('keydown', (evt) => {
      if (evt.key === 'Escape') {
        if (!el.detailDrawer.classList.contains('hidden')) closeDetailDrawer();
        else if (!el.settingsDrawer.classList.contains('hidden')) closeSettingsDrawer();
        else if (!el.listDrawer.classList.contains('hidden')) closeListDrawer();
      }
    });

    // System Tray event listeners from Rust backend
    if (listen) {
      listen('tray-trigger-sync', () => {
        performSync(undefined, undefined, false);
      });
      listen('tray-toggle-lock', () => {
        saveConfigPatch({ locked: !state.config.locked });
      });
      listen('tray-open-settings', () => {
        openSettingsDrawer();
      });
    }
  }

  // ---------------------------------------------------------------------------
  // Startup Bootstrap
  // ---------------------------------------------------------------------------
  async function init() {
    bindEvents();
    renderAll();

    if (!invoke) return;

    try {
      const payload = await invoke('get_bootstrap_state');
      if (payload && payload.config) {
        state.config = Object.assign({}, state.config, payload.config);
      }
      state.autostart = Boolean(payload && payload.autostart);
      state.dataDir = (payload && payload.dataDir) || '';

      if (payload && payload.cache && payload.cache.data) {
        state.rawSheetData = payload.cache.data;
        state.reports = buildEnrichedReports(payload.cache.data);
        if (payload.cache.fetchedAt && !state.config.lastSyncedAt) {
          state.config.lastSyncedAt = payload.cache.fetchedAt;
        }
        if (payload.cache.spreadsheetName && !state.config.spreadsheetName) {
          state.config.spreadsheetName = payload.cache.spreadsheetName;
        }
      }

      renderAll();
      restartAutoSyncTimer();

      if (state.reports.length > 0) {
        maybeSendWindowsAlert();
      }
      if (state.config.webAppUrl && state.config.secret) {
        performSync(undefined, undefined, false);
      }
    } catch (err) {
      setStatusBanner(`Không tải được cấu hình khởi động: ${String(err)}`, true);
    }
  }

  init();
})();
