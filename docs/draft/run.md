$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'
$env:PA_AI_MODELS = 'D:\dev\models'   # model cho nút Phân tích AI
mise exec -- pnpm --filter @photo-auto/desktop tauri:dev
