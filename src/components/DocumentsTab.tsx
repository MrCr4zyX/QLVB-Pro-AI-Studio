import { FullTextPopover } from './FullTextPopover';
import { QuickScanFab } from './QuickScanFab';
import React, { useState, useMemo } from 'react';
import {
  Search,
  Filter,
  X,
  Plus,
  ArrowUpDown,
  FileText,
  Calendar,
  Building2,
  Clock,
  Edit2,
  Trash2,
  Shield,
  ChevronDown,
  ChevronUp,
} from 'lucide-react';
import { EnrichedDocument, DocumentType, WorkField } from '../types';
import { searchKey, displayDate, formatDocCode } from '../utils/dateUtils';

type DocumentSortKey = 'issued_desc' | 'issued_asc' | 'number_asc' | 'recent';

interface DocumentsTabProps {
  documents: EnrichedDocument[];
  documentTypes: DocumentType[];
  workFields: WorkField[];
  onAddNew: () => void;
  onQuickScan: (file: File | null) => void;
  onEdit: (doc: EnrichedDocument) => void;
  onDelete: (docId: string) => void;
  onViewReportsForDoc: (docId: string) => void;
}

export const DocumentsTab: React.FC<DocumentsTabProps> = ({
  documents,
  documentTypes,
  workFields,
  onAddNew,
  onQuickScan,
  onEdit,
  onDelete,
  onViewReportsForDoc,
}) => {
  const [searchTerm, setSearchTerm] = useState('');
  const [selectedType, setSelectedType] = useState<string>('Tất cả');
  const [selectedField, setSelectedField] = useState<string>('Tất cả');
  const [selectedEffect, setSelectedEffect] = useState<string>('Tất cả');
  const [sortBy, setSortBy] = useState<DocumentSortKey>('issued_desc');
  const [showFilters, setShowFilters] = useState(false);
  const [expandedDocIds, setExpandedDocIds] = useState<Set<string>>(new Set());

  const toggleExpand = (id: string) => {
    setExpandedDocIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  // Faceted counts per effect_status, document type, and work field
  const { effectCounts, typeCounts, fieldCounts } = useMemo(() => {
    const key = searchKey(searchTerm);
    const eCounts = {
      'Tất cả': 0,
      'Còn hiệu lực': 0,
      'Cần rà soát': 0,
      'Hết hiệu lực': 0,
    };
    const tCounts: { total: number; byName: Record<string, number> } = { total: 0, byName: {} };
    const fCounts: { total: number; byName: Record<string, number> } = { total: 0, byName: {} };

    for (const d of documents) {
      if (key) {
        const haystack = searchKey(
          `${d.number} ${d.symbol} ${d.agency} ${d.summary} ${d.notes} ${d.amendment_text} ${d.fieldNames.join(' ')}`
        );
        if (!haystack.includes(key)) continue;
      }

      const matchType = selectedType === 'Tất cả' || d.typeName === selectedType;
      const matchField = selectedField === 'Tất cả' || d.fieldNames.includes(selectedField);
      const matchEffect = selectedEffect === 'Tất cả' || d.effect_status === selectedEffect;

      if (matchType && matchField) {
        eCounts['Tất cả']++;
        if (d.effect_status === 'Còn hiệu lực') eCounts['Còn hiệu lực']++;
        else if (d.effect_status === 'Cần rà soát') eCounts['Cần rà soát']++;
        else if (d.effect_status === 'Hết hiệu lực') eCounts['Hết hiệu lực']++;
      }

      if (matchField && matchEffect) {
        tCounts.total++;
        tCounts.byName[d.typeName] = (tCounts.byName[d.typeName] || 0) + 1;
      }

      if (matchType && matchEffect) {
        fCounts.total++;
        for (const fname of d.fieldNames) {
          fCounts.byName[fname] = (fCounts.byName[fname] || 0) + 1;
        }
      }
    }

    return { effectCounts: eCounts, typeCounts: tCounts, fieldCounts: fCounts };
  }, [documents, searchTerm, selectedType, selectedField, selectedEffect]);

  const filteredDocs = useMemo(() => {
    const key = searchKey(searchTerm);

    const list = documents.filter((d) => {
      if (selectedType !== 'Tất cả' && d.typeName !== selectedType) return false;
      if (selectedField !== 'Tất cả' && !d.fieldNames.includes(selectedField)) return false;
      if (selectedEffect !== 'Tất cả' && d.effect_status !== selectedEffect) return false;

      if (!key) return true;
      const haystack = searchKey(
        `${d.number} ${d.symbol} ${d.agency} ${d.summary} ${d.notes} ${d.amendment_text} ${d.fieldNames.join(' ')}`
      );
      return haystack.includes(key);
    });

    if (sortBy === 'recent') return list;

    return [...list].sort((a, b) => {
      if (sortBy === 'issued_desc') {
        return (b.issued || '').localeCompare(a.issued || '');
      }
      if (sortBy === 'issued_asc') {
        return (a.issued || '').localeCompare(b.issued || '');
      }
      // number_asc: natural numeric ordering
      return `${a.number}/${a.symbol}`.localeCompare(`${b.number}/${b.symbol}`, 'vi', {
        numeric: true,
        sensitivity: 'base',
      });
    });
  }, [documents, searchTerm, selectedType, selectedField, selectedEffect, sortBy]);

  const activeFilterCount =
    (selectedType !== 'Tất cả' ? 1 : 0) +
    (selectedField !== 'Tất cả' ? 1 : 0) +
    (selectedEffect !== 'Tất cả' ? 1 : 0);

  const clearFilters = () => {
    setSearchTerm('');
    setSelectedType('Tất cả');
    setSelectedField('Tất cả');
    setSelectedEffect('Tất cả');
    setSortBy('issued_desc');
  };

  return (
    <div className="pb-24 lg:pb-6 pt-3 lg:pt-3.5 px-3.5 lg:px-5 w-full space-y-3 flex flex-col min-h-[calc(100vh-100px)]">
      {/* Search Bar + Desktop Actions */}
      <div className="flex items-center gap-2.5">
        <div className="flex-1 min-w-0 bg-white dark:bg-slate-900 rounded-2xl p-2.5 lg:px-3.5 border border-slate-200/90 dark:border-slate-700/80 shadow-xs flex items-center gap-2">
          <Search className="w-4 h-4 lg:w-[18px] lg:h-[18px] animate-golden-blink shrink-0 ml-1" strokeWidth={3} />
          <input
            type="text"
            placeholder="Tìm theo số, ký hiệu, cơ quan, trích yếu..."
            value={searchTerm}
            onChange={(e) => setSearchTerm(e.target.value)}
            className="w-full text-xs lg:text-sm text-slate-800 dark:text-slate-100 placeholder-slate-400 dark:placeholder-slate-500 outline-none bg-transparent"
          />
          {searchTerm && (
            <button
              onClick={() => setSearchTerm('')}
              className="p-1 rounded-full text-slate-400 hover:text-slate-600 dark:hover:text-slate-200 cursor-pointer"
            >
              <X className="w-3.5 h-3.5 lg:w-4 lg:h-4" />
            </button>
          )}
          <button
            onClick={() => setShowFilters(!showFilters)}
            className={`flex items-center gap-1.5 text-xs lg:text-sm font-semibold px-2.5 lg:px-3 py-1.5 rounded-xl transition shrink-0 cursor-pointer ${
              activeFilterCount > 0 || showFilters
                ? 'bg-blue-100 text-blue-700 dark:bg-blue-950/80 dark:text-sky-300'
                : 'bg-slate-100 text-slate-600 hover:bg-slate-200 dark:bg-slate-800 dark:text-slate-300 dark:hover:bg-slate-700'
            }`}
          >
            <Filter className="w-3.5 h-3.5 lg:w-4 lg:h-4" />
            <span>Lọc</span>
            {activeFilterCount > 0 && (
              <span className="w-4 h-4 lg:w-5 lg:h-5 rounded-full bg-blue-600 text-white text-[9px] lg:text-[10px] flex items-center justify-center font-bold">
                {activeFilterCount}
              </span>
            )}
          </button>
        </div>

        {/* Inline Desktop Scan & Add Buttons */}
        <div className="hidden lg:flex items-center gap-2 shrink-0">
          <QuickScanFab onQuickScan={onQuickScan} size="sm" floating={false} menuDirection="down" />
          <button
            type="button"
            onClick={onAddNew}
            className="flex items-center gap-1.5 bg-blue-600 hover:bg-blue-700 text-white text-sm font-semibold px-4 py-2.5 rounded-xl shadow-xs transition active:scale-95 whitespace-nowrap cursor-pointer"
          >
            <Plus className="w-4 h-4 shrink-0" strokeWidth={2.5} />
            <span>Thêm VB</span>
          </button>
        </div>
      </div>

      {/* Quick 1-Tap Status Filter Bar + Sort Selector */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2">
        <div className="flex items-center gap-1 overflow-x-auto pb-0.5 no-scrollbar">
          {(['Tất cả', 'Còn hiệu lực', 'Cần rà soát', 'Hết hiệu lực'] as const).map((status) => {
            const isActive = selectedEffect === status;
            const count = effectCounts[status];
            const activeColors = {
              'Tất cả': 'bg-blue-700 text-white border-blue-700',
              'Còn hiệu lực': 'bg-emerald-600 text-white border-emerald-600',
              'Cần rà soát': 'bg-amber-600 text-white border-amber-600',
              'Hết hiệu lực': 'bg-rose-600 text-white border-rose-600',
            }[status];

            return (
              <button
                key={status}
                type="button"
                onClick={() => setSelectedEffect(status)}
                className={`px-2.5 lg:px-3.5 py-1.5 rounded-xl border text-[11px] lg:text-[13px] font-semibold transition whitespace-nowrap shrink-0 tabular-nums cursor-pointer ${
                  isActive
                    ? `${activeColors} shadow-xs`
                    : 'bg-white text-slate-600 border-slate-200 hover:bg-slate-50 hover:text-slate-900 dark:bg-slate-900 dark:text-slate-300 dark:border-slate-700/80 dark:hover:bg-slate-800 dark:hover:text-white'
                }`}
              >
                {status} <span className={isActive ? 'opacity-90' : 'text-slate-400 dark:text-slate-500'}>({count})</span>
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-1.5 shrink-0 self-end sm:self-auto">
          <ArrowUpDown className="w-3.5 h-3.5 lg:w-4 lg:h-4 text-slate-400 shrink-0" />
          <select
            aria-label="Sắp xếp danh sách văn bản"
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as DocumentSortKey)}
            className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700/80 rounded-xl px-2.5 lg:px-3 py-1.5 text-[11px] lg:text-[13px] font-semibold text-slate-700 dark:text-slate-200 outline-none focus:ring-2 focus:ring-blue-200 dark:focus:ring-blue-800 cursor-pointer"
          >
            <option value="issued_desc">Mới nhất</option>
            <option value="issued_asc">Cũ nhất</option>
            <option value="number_asc">Số văn bản (A → Z)</option>
            <option value="recent">Mới cập nhật</option>
          </select>
        </div>
      </div>

      {/* Filter panel */}
      {showFilters && (
        <div className="bg-white dark:bg-slate-900 rounded-2xl p-3 border border-blue-200 dark:border-blue-800/70 shadow-xs space-y-2.5 animate-fadeIn">
          <div className="flex items-center justify-between text-xs font-bold text-slate-700 dark:text-slate-200">
            <span>Bộ lọc danh sách</span>
            {activeFilterCount > 0 && (
              <button
                onClick={clearFilters}
                className="text-[11px] text-red-600 dark:text-rose-400 hover:underline font-medium"
              >
                Xóa tất cả lọc
              </button>
            )}
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-2 text-xs">
            {/* Loại văn bản */}
            <div>
              <label className="block text-[11px] font-semibold text-slate-500 dark:text-slate-400 mb-1">
                Loại văn bản:
              </label>
              <select
                value={selectedType}
                onChange={(e) => setSelectedType(e.target.value)}
                className="w-full bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg p-1.5 text-slate-700 dark:text-slate-100 font-medium"
              >
                <option value="Tất cả">Tất cả loại ({typeCounts.total})</option>
                {documentTypes.map((t) => (
                  <option key={t.id} value={t.name}>
                    {t.name} ({typeCounts.byName[t.name] || 0})
                  </option>
                ))}
              </select>
            </div>

            {/* Lĩnh vực */}
            <div>
              <label className="block text-[11px] font-semibold text-slate-500 dark:text-slate-400 mb-1">
                Lĩnh vực:
              </label>
              <select
                value={selectedField}
                onChange={(e) => setSelectedField(e.target.value)}
                className="w-full bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg p-1.5 text-slate-700 dark:text-slate-100 font-medium"
              >
                <option value="Tất cả">Tất cả lĩnh vực ({fieldCounts.total})</option>
                {workFields.map((f) => (
                  <option key={f.id} value={f.name}>
                    {f.name} ({fieldCounts.byName[f.name] || 0})
                  </option>
                ))}
              </select>
            </div>

            {/* Trạng thái hiệu lực */}
            <div>
              <label className="block text-[11px] font-semibold text-slate-500 dark:text-slate-400 mb-1">
                Hiệu lực:
              </label>
              <select
                value={selectedEffect}
                onChange={(e) => setSelectedEffect(e.target.value)}
                className="w-full bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-lg p-1.5 text-slate-700 dark:text-slate-100 font-medium"
              >
                <option value="Tất cả">Tất cả trạng thái ({effectCounts['Tất cả']})</option>
                <option value="Còn hiệu lực">Còn hiệu lực ({effectCounts['Còn hiệu lực']})</option>
                <option value="Hết hiệu lực">Hết hiệu lực ({effectCounts['Hết hiệu lực']})</option>
                <option value="Cần rà soát">Cần rà soát ({effectCounts['Cần rà soát']})</option>
              </select>
            </div>
          </div>
        </div>
      )}

      {/* Results Count */}
      <div className="flex items-center justify-between text-xs lg:text-[13px] px-1">
        <span className="text-slate-500 dark:text-slate-400 font-medium">
          Hiển thị <strong className="text-slate-800 dark:text-slate-100">{filteredDocs.length}</strong> / {documents.length} văn bản
        </span>
      </div>

      {/* Document Cards List */}
      <div className="space-y-3 flex-1 flex flex-col">
        {filteredDocs.length === 0 ? (
          <div className="bg-white dark:bg-slate-900 rounded-2xl p-8 text-center border border-slate-200 dark:border-slate-800 text-slate-400 dark:text-slate-500 space-y-2">
            <FileText className="w-10 h-10 mx-auto text-slate-300 dark:text-slate-600" />
            <p className="text-sm font-medium text-slate-600 dark:text-slate-300">Không tìm thấy văn bản phù hợp</p>
            <p className="text-xs">Thử đổi từ khóa hoặc xóa bớt điều kiện lọc</p>
            <button
              onClick={clearFilters}
              className="mt-2 text-xs font-semibold px-3 py-1.5 rounded-lg bg-blue-50 text-blue-700 dark:bg-blue-950/70 dark:text-sky-300"
            >
              Đặt lại bộ lọc
            </button>
          </div>
        ) : (
          filteredDocs.map((doc) => {
            const isExpanded = expandedDocIds.has(doc.id);

            const effectBadgeColors = {
              'Còn hiệu lực': 'bg-emerald-100 text-emerald-800 border-emerald-200 dark:bg-emerald-950/70 dark:text-emerald-300 dark:border-emerald-800/70',
              'Hết hiệu lực': 'bg-rose-100 text-rose-800 border-rose-200 dark:bg-rose-950/70 dark:text-rose-300 dark:border-rose-800/70',
              'Cần rà soát': 'bg-amber-100 text-amber-800 border-amber-200 dark:bg-amber-950/70 dark:text-amber-300 dark:border-amber-800/70',
            }[doc.effect_status] || 'bg-slate-100 text-slate-700 dark:bg-slate-800 dark:text-slate-300';

            const nextTagColors = {
              overdue: 'bg-red-600 text-white',
              urgent: 'bg-amber-500 text-white',
              orange: 'bg-orange-100 text-orange-800 border border-orange-300 dark:bg-orange-950/70 dark:text-orange-300 dark:border-orange-800/70',
              yellow: 'bg-yellow-100 text-yellow-800 border border-yellow-300 dark:bg-yellow-950/70 dark:text-yellow-300 dark:border-yellow-800/70',
              normal: 'bg-emerald-100 text-emerald-800 border border-emerald-200 dark:bg-emerald-950/70 dark:text-emerald-300 dark:border-emerald-800/70',
              done: 'bg-teal-100 text-teal-800 border border-teal-200 dark:bg-teal-950/70 dark:text-teal-300 dark:border-teal-800/70',
              none: 'bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400',
            }[doc.nextReportTag];

            return (
              <div
                key={doc.id}
                className="bg-white dark:bg-slate-900 rounded-2xl p-3.5 lg:px-4 lg:py-3 border border-slate-200/90 dark:border-slate-700/80 shadow-xs hover:border-blue-300 dark:hover:border-sky-700 transition-all space-y-2"
              >
                {/* Row 1: Number/Symbol, Status Badges & Next Deadline */}
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-center gap-1.5 lg:gap-2 flex-wrap min-w-0 flex-1">
                    <span className="text-sm lg:text-base font-black text-blue-900 dark:text-sky-300 font-mono tracking-tight break-all">
                      {formatDocCode(doc.number, doc.symbol)}
                    </span>
                    {doc.security_level !== 'Thường' && (
                      <span className="text-[10px] lg:text-xs font-black px-1.5 lg:px-2 py-0.5 rounded bg-red-100 text-red-700 border border-red-300 dark:bg-rose-950/75 dark:text-rose-300 dark:border-rose-800 flex items-center gap-0.5 shrink-0">
                        <Shield className="w-2.5 h-2.5 lg:w-3 lg:h-3 shrink-0" />
                        {doc.security_level}
                      </span>
                    )}
                    <span
                      className={`text-[10px] lg:text-xs font-semibold px-2 py-0.5 rounded-full border shrink-0 whitespace-nowrap ${effectBadgeColors}`}
                    >
                      {doc.effect_status}
                    </span>
                    <div className="hidden lg:flex items-center gap-2 text-[13px] text-slate-600 dark:text-slate-300 font-medium min-w-0 ml-1">
                      <span className="inline-flex items-center gap-1 shrink-0 whitespace-nowrap text-slate-500 dark:text-slate-400">
                        <Calendar className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                        <span>{displayDate(doc.issued)}</span>
                      </span>
                      <span className="text-slate-300 dark:text-slate-600 shrink-0">•</span>
                      <span className="inline-flex items-center gap-1 text-slate-700 dark:text-slate-200 font-semibold min-w-0">
                        <Building2 className="w-3.5 h-3.5 text-blue-600/80 dark:text-sky-400/80 shrink-0" />
                        <span className="truncate">{doc.agency || 'Chưa rõ cơ quan'}</span>
                      </span>
                    </div>
                  </div>

                  {/* Next Deadline Badge */}
                  <div className="text-right shrink-0">
                    <span className={`text-[10px] lg:text-xs font-bold px-2 py-0.5 rounded-md inline-block whitespace-nowrap ${nextTagColors}`}>
                      {doc.nextReportLabel}
                    </span>
                    {doc.nextReportDue && (
                      <div className="text-[10px] lg:text-xs text-slate-500 dark:text-slate-400 font-medium mt-0.5 whitespace-nowrap">
                        Hạn: {doc.nextReportDue}
                      </div>
                    )}
                  </div>
                </div>

                {/* Row 2 (mobile/tablet only): Full-width Date & Issuing Agency */}
                <div className="flex lg:hidden items-start gap-2 text-xs text-slate-600 dark:text-slate-300 font-medium bg-slate-50/90 dark:bg-slate-800/80 px-2.5 py-1.5 rounded-xl border border-slate-100 dark:border-slate-700/70">
                  <span className="inline-flex items-center gap-1 shrink-0 whitespace-nowrap text-slate-500 dark:text-slate-400">
                    <Calendar className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                    <span>{displayDate(doc.issued)}</span>
                  </span>
                  <span className="text-slate-300 dark:text-slate-600 shrink-0">•</span>
                  <span className="inline-flex items-start gap-1.5 text-slate-600 dark:text-slate-300 font-normal min-w-0 flex-1">
                    <Building2 className="w-3.5 h-3.5 text-blue-600/80 dark:text-sky-400/80 shrink-0 mt-0.5" />
                    <span className="leading-snug break-words">{doc.agency || 'Chưa rõ cơ quan'}</span>
                  </span>
                </div>

                {/* Summary */}
                <FullTextPopover text={doc.summary} className={`text-xs lg:text-[14.5px] text-slate-800 dark:text-slate-100 font-medium leading-relaxed ${isExpanded ? '' : 'line-clamp-2'}`} />

                {/* Tags: Type, Fields */}
                <div className="flex items-center gap-1.5 flex-wrap text-[11px] lg:text-xs">
                  <span className="font-semibold px-2 py-0.5 rounded-md bg-slate-100 text-slate-700 dark:bg-slate-800 dark:text-slate-200">
                    {doc.typeName}
                  </span>
                  {doc.fieldNames.map((f, i) => (
                    <span
                      key={i}
                      className="px-2 py-0.5 rounded-md bg-blue-50 text-blue-700 dark:bg-blue-950/70 dark:text-sky-300 font-medium"
                    >
                      {f}
                    </span>
                  ))}
                </div>
                {doc.notes && (
                  <div className="rounded-lg bg-slate-50 dark:bg-slate-800/80 border border-slate-200 dark:border-slate-700 p-2 text-xs text-slate-700 dark:text-slate-200">
                    <span className="font-bold text-slate-800 dark:text-slate-100">Chú thích: </span>
                    <FullTextPopover text={doc.notes} className="block line-clamp-2 leading-relaxed" />
                  </div>
                )}

                {/* Expanded Details */}
                {isExpanded && (
                  <div className="pt-2 border-t border-slate-100 dark:border-slate-800 space-y-1.5 text-xs text-slate-600 dark:text-slate-300 bg-slate-50/50 dark:bg-slate-800/60 p-2.5 rounded-xl">
                    {doc.expiry_date && (
                      <div>
                        <strong className="text-slate-800 dark:text-slate-100">Ngày hết hiệu lực:</strong> {displayDate(doc.expiry_date)}
                      </div>
                    )}
                    {doc.amendment_text && (
                      <div>
                        <strong className="text-slate-800 dark:text-slate-100">Sửa đổi bổ sung bởi:</strong> {doc.amendment_text}
                      </div>
                    )}
                    {doc.linkedAmendments.length > 0 && (
                      <div>
                        <strong className="text-slate-800 dark:text-slate-100">Văn bản liên kết:</strong> {doc.linkedAmendments.join(', ')}
                      </div>
                    )}
                    {doc.attachment && (
                      <div>
                        <strong className="text-slate-800 dark:text-slate-100">Đường dẫn tệp:</strong> <span className="font-mono text-[11px] text-slate-500 dark:text-slate-400">{doc.attachment}</span>
                      </div>
                    )}
                  </div>
                )}

                {/* Footer Actions */}
                <div className="pt-1 flex items-center justify-between border-t border-slate-100 dark:border-slate-800 text-xs lg:text-[13px]">
                  <button
                    onClick={() => toggleExpand(doc.id)}
                    className="flex items-center gap-1 text-[11px] lg:text-[13px] text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200 font-medium cursor-pointer"
                  >
                    {isExpanded ? (
                      <>
                        <ChevronUp className="w-3.5 h-3.5 lg:w-4 lg:h-4" />
                        <span>Thu gọn</span>
                      </>
                    ) : (
                      <>
                        <ChevronDown className="w-3.5 h-3.5 lg:w-4 lg:h-4" />
                        <span>Chi tiết</span>
                      </>
                    )}
                  </button>

                  <div className="flex items-center gap-1.5">
                    <button
                      onClick={() => onViewReportsForDoc(doc.id)}
                      className="flex items-center gap-1 text-[11px] lg:text-xs font-semibold px-2 lg:px-2.5 py-1 lg:py-1.5 rounded-lg bg-blue-50 hover:bg-blue-100 text-blue-700 dark:bg-blue-950/75 dark:hover:bg-blue-900/75 dark:text-sky-300 cursor-pointer"
                      title="Xem các kỳ hạn báo cáo"
                    >
                      <Clock className="w-3 h-3 lg:w-3.5 lg:h-3.5" />
                      <span>{doc.reportsCount} kỳ hạn</span>
                    </button>
                    <button
                      onClick={() => onEdit(doc)}
                      className="p-1.5 lg:p-2 rounded-lg text-slate-600 dark:text-slate-300 hover:bg-slate-100 hover:text-blue-700 dark:hover:bg-slate-800 dark:hover:text-sky-300 transition cursor-pointer"
                      title="Sửa văn bản"
                    >
                      <Edit2 className="w-3.5 h-3.5 lg:w-4 lg:h-4" />
                    </button>
                    <button
                      onClick={() => onDelete(doc.id)}
                      className="p-1.5 lg:p-2 rounded-lg text-slate-400 hover:bg-red-50 hover:text-red-600 dark:hover:bg-rose-950/70 dark:hover:text-rose-400 transition cursor-pointer"
                      title="Xóa văn bản"
                    >
                      <Trash2 className="w-3.5 h-3.5 lg:w-4 lg:h-4" />
                    </button>
                  </div>
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* Floating Action Buttons (mobile/tablet only — inline in top bar on lg+) */}
      <div
        className="lg:hidden fixed right-4 z-40 flex flex-col items-center gap-3"
        style={{ bottom: 'calc(5.25rem + env(safe-area-inset-bottom, 12px))' }}
      >
        <QuickScanFab onQuickScan={onQuickScan} size="sm" floating={false} />

        <button
          type="button"
          onClick={onAddNew}
          className="w-14 h-14 rounded-full bg-blue-600 hover:bg-blue-700 active:bg-blue-800 text-white shadow-2xl flex items-center justify-center active:scale-95 transition-transform focus:outline-none focus-visible:ring-2 focus-visible:ring-blue-400 ring-4 ring-white/90 dark:ring-slate-950/90"
          aria-label="Thêm văn bản mới"
          title="Thêm văn bản mới"
        >
          <Plus className="w-6 h-6" strokeWidth={2.5} />
        </button>
      </div>
    </div>
  );
};
