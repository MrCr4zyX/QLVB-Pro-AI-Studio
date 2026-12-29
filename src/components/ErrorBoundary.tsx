import React from 'react';
import { AlertTriangle, RefreshCw } from 'lucide-react';

interface ErrorBoundaryProps {
  children: React.ReactNode;
  fallbackTitle?: string;
  compact?: boolean;
}

interface ErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
  isChunkError: boolean;
}

export class ErrorBoundary extends React.Component<ErrorBoundaryProps, ErrorBoundaryState> {
  constructor(props: ErrorBoundaryProps) {
    super(props);
    this.state = {
      hasError: false,
      errorMessage: '',
      isChunkError: false,
    };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    const msg = error?.message || String(error || 'Lỗi không xác định');
    const isChunkError =
      /Failed to fetch dynamically imported module|Importing a module script failed|Loading chunk|ChunkLoadError/i.test(
        msg
      );
    return {
      hasError: true,
      errorMessage: msg,
      isChunkError,
    };
  }

  componentDidCatch(error: Error, errorInfo: React.ErrorInfo): void {
    console.error('QLVB ErrorBoundary caught an error:', error, errorInfo);
  }

  private handleReload = () => {
    window.location.reload();
  };

  private handleRetry = () => {
    this.setState({ hasError: false, errorMessage: '', isChunkError: false });
  };

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }

    const title = this.props.fallbackTitle || 'Đã xảy ra sự cố hiển thị';
    const description = this.state.isChunkError
      ? 'Ứng dụng vừa có bản cập nhật mới hoặc kết nối mạng bị gián đoạn khi tải màn hình này. Vui lòng tải lại ứng dụng.'
      : 'Dữ liệu văn bản của bạn vẫn an toàn trên thiết bị. Hãy thử tải lại màn hình này.';

    return (
      <div
        className={`flex items-center justify-center p-4 ${
          this.props.compact ? 'py-12' : 'min-h-[100dvh] bg-slate-100 dark:bg-slate-950'
        }`}
      >
        <div className="w-full max-w-md bg-white dark:bg-slate-900 rounded-2xl border border-slate-200 dark:border-slate-700 shadow-lg p-5 text-center space-y-3.5">
          <div className="w-12 h-12 rounded-2xl bg-rose-50 dark:bg-rose-950/70 border border-rose-200 dark:border-rose-800/70 text-rose-600 dark:text-rose-400 flex items-center justify-center mx-auto">
            <AlertTriangle className="w-6 h-6" />
          </div>
          <div className="space-y-1">
            <h2 className="text-base font-bold text-slate-900 dark:text-slate-100">{title}</h2>
            <p className="text-xs text-slate-600 dark:text-slate-300 leading-relaxed">{description}</p>
          </div>
          {this.state.errorMessage && (
            <div className="bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-xl px-3 py-2 text-[11px] text-slate-500 dark:text-slate-400 font-mono break-words text-left max-h-24 overflow-y-auto">
              {this.state.errorMessage}
            </div>
          )}
          <div className="flex items-center justify-center gap-2 pt-1">
            <button
              type="button"
              onClick={this.handleRetry}
              className="px-3.5 py-2 rounded-xl text-xs font-bold text-slate-700 dark:text-slate-200 bg-slate-100 dark:bg-slate-800 hover:bg-slate-200 dark:hover:bg-slate-700 transition"
            >
              Thử lại
            </button>
            <button
              type="button"
              onClick={this.handleReload}
              className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-bold text-white bg-blue-600 hover:bg-blue-700 transition shadow-xs"
            >
              <RefreshCw className="w-3.5 h-3.5" />
              Tải lại ứng dụng
            </button>
          </div>
        </div>
      </div>
    );
  }
}
