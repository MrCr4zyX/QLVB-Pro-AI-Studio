# QLVB PRO — Desktop Calendar Widget (Rust + Tauri v2)

Widget lịch báo cáo dạng **kính mờ trong suốt (Acrylic/Blur)** chạy **Portable (1 file `.exe`)** trên Windows 10/11, ghim trực tiếp sát màn hình nền Desktop (bấm `Win + D` không bị ẩn mất) và đồng bộ trực tiếp với Google Sheets của **QLVB PRO**.

## Tính năng chính

- **Ghim sát màn hình nền Desktop**: Ẩn khỏi thanh Taskbar và `Alt + Tab`, gắn quyền sở hữu vào lớp Desktop (`Progman`/`WorkerW`) để không bị ẩn khi bấm `Win + D` hoặc `Win + M`.
- **Chỉ xem & Cảnh báo**: Hiển thị lịch tháng theo đúng bảng màu QLVB PRO (Đỏ quá hạn · Vàng cam ≤ 7 ngày · Vàng chờ nộp · Xanh hoàn thành), bấm vào từng ngày để xem danh sách báo cáo và bấm vào từng mục để mở chi tiết văn bản chỉ đọc.
- **Thông báo Windows (Toast)**: Tự động gửi cảnh báo trên Windows khi phát hiện báo cáo quá hạn hoặc đến hạn trong 7 ngày.
- **Giao diện kính mờ (Acrylic Blur)**: Hỗ trợ 3 chế độ (`Kính tối`, `Kính sáng`, `Siêu trong`) và thanh trượt chỉnh độ mờ nền.
- **Đồng bộ 1 chạm từ QLVB PRO**: Hỗ trợ dán trực tiếp chuỗi `QLVB_SYNC_V1:...` từ thẻ **Đồng bộ** của QLVB PRO hoặc nhập thủ công URL Apps Script `/exec` + `SYNC_SECRET`.
- **Hoàn toàn Portable**: Cấu hình và dữ liệu offline lưu tại thư mục `QLVB_Widget_Data` nằm cạnh file `.exe`.
- **Khay hệ thống (System Tray)**: Chuột phải vào biểu tượng QLVB ở góc phải Taskbar để hiện/ẩn, đồng bộ ngay, khóa vị trí, đưa về góc phải màn hình hoặc thoát.

## Cách build file `.exe` Portable bằng GitHub Actions

1. Đồng bộ toàn bộ dự án lên GitHub.
2. Vào tab **Actions** trên GitHub → chọn workflow **Build QLVB Desktop Widget (Portable EXE)**.
3. Bấm **Run workflow** (có thể để trống ô phiên bản để tự tăng `1.0.x`).
4. Sau vài phút, tải file `QLVB-Desktop-Widget-v...-Portable.exe` tại mục **Artifacts** hoặc **Releases**.

## Cách sử dụng trên Windows

1. Chép file `QLVB-Desktop-Widget-v...-Portable.exe` vào một thư mục cố định (ví dụ `D:\QLVB_Widget\`) rồi chạy trực tiếp (không cần cài đặt).
2. Bấm biểu tượng **Cài đặt** (bánh răng) trên góc phải widget.
3. Mở app **QLVB PRO** → vào thẻ **Đồng bộ** → sao chép chuỗi `QLVB_SYNC_V1:...` → dán vào widget và bấm **Giải mã & Đồng bộ ngay**.
4. Bật tùy chọn **Khởi động cùng Windows** và **Khóa cố định vị trí trên Desktop** khi đã đặt widget ở góc ưng ý.
