# QLVB PRO — Desktop Widget (Thuần Rust, KHÔNG WebView2)

Widget lịch báo cáo **viết 100% bằng Rust + Win32/GDI+ thuần** (không cần Microsoft Edge WebView2).

## 3 chế độ kính mờ
1. **Mờ nền sâu (tùy chỉnh)** *(Mặc định)*: Cắt đúng vùng hình nền Desktop phía sau lịch và làm mờ Gaussian thật theo thanh trượt **`Độ mờ nền (0–36 px)`**, giữ nguyên chữ số lịch sắc nét.
2. **Blur Windows (DWM)**: Nhìn xuyên cả cửa sổ app phía sau qua hiệu ứng `ACCENT_ENABLE_BLURBEHIND`.
3. **Acrylic Win11**: Hiệu ứng Acrylic gốc của Windows 11 (`DWMSBT_TRANSIENTWINDOW`).

## Build file Portable `.exe`
Chạy GitHub Actions workflow **Build QLVB Desktop Widget — Pure Rust (No WebView2)** trong tab **Actions** để tự động đóng gói `QLVB-Desktop-Widget-PureRust-vX.Y.Z-Portable.exe`.
