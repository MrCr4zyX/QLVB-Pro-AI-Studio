# QLVB PRO — Desktop Widget (Thuần Rust, KHÔNG WebView2)

Bản widget lịch báo cáo **viết 100% bằng Rust + Win32/GDI+ thuần** (không dùng Tauri, không chạy ngầm `Microsoft Edge WebView2`) để so sánh trực tiếp về **độ nhẹ RAM**, **dung lượng `.exe`** và **độ mờ kính tùy chỉnh** với bản `desktop-widget/` (Tauri v2).

## So sánh nhanh với bản Tauri v2

| Tiêu chí | `desktop-widget/` (Tauri v2) | `desktop-widget-pure-rust/` (Thuần Rust) |
| --- | --- | --- |
| Tiến trình `msedgewebview2.exe` chạy ngầm | Có | **Không có** |
| RAM thực tế | ~70–150 MB (cộng WebView2) | **~8–25 MB** |
| Kích thước Portable `.exe` | ~8–12 MB | **~3–5 MB** |
| Thanh trượt độ mờ nền (Blur) | Giới hạn bởi DWM Windows | **Làm mờ Gaussian thật `0–36 px`** (mặc định) + vẫn chọn được `Blur Windows` / `Acrylic Win11` |
| Độ nét chữ số ngày trên nền mờ | CSS | **GDI+ khử răng cưa + bóng chữ mảnh siêu nét** |
| Kích thước mặc định | 8 × 7 cm (`302 × 265 px`) | 8 × 7 cm (`302 × 265 px`) |
| Đồng bộ QLVB PRO (`QLVB_SYNC_V1:...`) | Có | Có (cùng định dạng, cùng thư mục portable riêng `QLVB_PureWidget_Data/`) |
| Ghim Desktop (`Win+D` không ẩn) | Có | Có |

## 3 chế độ kính mờ
1. **Mờ nền sâu (tùy chỉnh)** *(Mặc định)*: Cắt đúng vùng hình nền Desktop phía sau lịch và làm mờ Gaussian thật theo thanh trượt **`Độ mờ nền (0–36 px)`**, giữ nguyên chữ số lịch sắc nét.
2. **Blur Windows (DWM)**: Nhìn xuyên cả cửa sổ app phía sau qua hiệu ứng `ACCENT_ENABLE_BLURBEHIND`.
3. **Acrylic Win11**: Hiệu ứng Acrylic gốc của Windows 11 (`DWMSBT_TRANSIENTWINDOW`).

## Build file Portable `.exe`
Chạy GitHub Actions workflow **Build QLVB Desktop Widget — Pure Rust (No WebView2)** trong tab **Actions** để tự động đóng gói `QLVB-Desktop-Widget-PureRust-vX.Y.Z-Portable.exe`.
