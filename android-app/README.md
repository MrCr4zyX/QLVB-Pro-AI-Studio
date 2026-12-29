# QLVB PRO — Android App (Standalone)

Thư mục dự án **Android APK độc lập**, được tách riêng để giữ nguyên giao diện và cấu hình mobile ổn định, không bị ảnh hưởng khi tùy biến giao diện Desktop App / PWA ở thư mục gốc.

- **Workflow build APK:** `.github/workflows/build-qlvb-apk.yml` (tự chạy trong thư mục `android-app/`).
- **Icon & Splash:** `android-app/assets/` (`ICON_RATIO = 0.635`, nền `#7A0205`, nén PNG lossless).
- **Lưu ý:** Khi cần đồng bộ sửa lỗi logic hoặc thay đổi định dạng dữ liệu từ bản chính sang Android, hãy cập nhật thủ công các file tương ứng trong `android-app/src/`.
