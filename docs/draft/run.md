$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
$env:PA_AI_MODELS = 'D:\dev\models'   # model cho nút Phân tích AI
# $env:PA_PRESET_UPLOAD = '0'   # bỏ dấu # để tắt gửi preset .xmp lên server (mặc định bật)
mise exec -- pnpm --filter @photo-auto/desktop tauri:dev
