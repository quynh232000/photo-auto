//! Thư viện của app desktop: dựng ứng dụng Tauri và đăng ký lệnh cho UI.
//!
//! Tách khỏi `main.rs` để test và để sau này dùng chung cho bản mobile (nếu có). Mọi logic
//! nghiệp vụ nằm trong các crate `pa-*`; crate này chỉ nối chúng với UI qua lệnh, event,
//! `pa://` và kênh khung ảnh (ADR-09).

mod ai;
mod baseline;
mod batch_edit;
mod body_serial;
mod ceremony;
mod commands;
mod culling;
mod delivery;
#[cfg(test)]
mod delivery_report;
mod delivery_tone;
mod develop;
mod engine;
mod export;
mod find_by_image;
mod frame_server;
mod import;
mod job_groups;
mod logging;
mod luts;
mod measure;
mod normalize;
#[cfg(test)]
mod normalize_report;
mod people;
mod person;
mod photo_codes;
mod preset_upload;
mod presets;
mod project_settings;
mod protocol;
mod proxy;
mod recipe_rows;
mod retouch;
mod sidecar;
mod skin;
mod skin_batch;
mod state;

use state::AppState;
use tauri::{Manager, RunEvent};

/// Khởi tạo và chạy app (chặn tới khi cửa sổ cuối cùng đóng).
///
/// # Panics
/// Khi Tauri không khởi tạo được (thiếu WebView2 runtime, cấu hình hỏng): app không thể
/// chạy tiếp, nên dừng với thông báo rõ ràng.
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
        .setup(|app| {
            // Không có log thì app vẫn chạy: chỉ báo ra stderr (thấy được ở bản dev).
            if let Err(e) = app
                .path()
                .app_log_dir()
                .map_err(|e| e.to_string())
                .and_then(|d| logging::init(&d))
            {
                eprintln!("không bật được log: {e}");
            }
            tracing::info!(
                version = %app.package_info().version,
                os = std::env::consts::OS,
                arch = std::env::consts::ARCH,
                "khởi động"
            );
            let cfg = ai::AiConfig::for_app(app.path().resource_dir().ok(), app.path().app_config_dir().ok());
            app.state::<AppState>().set_ai(ai::AiService::new(cfg));
            Ok(())
        })
        .register_uri_scheme_protocol("pa", protocol::handle_pa_protocol)
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::pick_folder,
            commands::reveal_folder,
            commands::project_current,
            commands::project_create,
            commands::project_open,
            commands::project_close,
            commands::project_sources,
            commands::project_settings_get,
            commands::project_settings_set,
            commands::library_import_source,
            commands::library_list_photos,
            commands::library_set_flag,
            commands::library_set_rating,
            commands::library_set_color_label,
            commands::library_match_codes,
            commands::library_pick_client_photos,
            commands::library_client_files,
            commands::library_find_by_image,
            commands::library_cameras,
            commands::library_set_camera_clocks,
            commands::library_collections,
            commands::library_create_collection,
            commands::library_add_to_collection,
            commands::library_remove_from_collection,
            commands::library_delete_collection,
            commands::library_sidecar_candidates,
            commands::library_restore_sidecars,
            commands::jobs_counts,
            commands::develop_prepare_frame,
            commands::develop_skin_map,
            commands::develop_person_mask,
            commands::develop_retouch,
            commands::develop_retouch_prepare,
            commands::develop_get_recipes,
            commands::develop_save_recipe,
            commands::develop_save_followers,
            commands::develop_scene_photos,
            commands::engine_status,
            commands::engine_upgrade,
            commands::develop_history,
            commands::develop_load_history,
            commands::develop_pick_cube_lut,
            commands::develop_load_lut,
            commands::develop_write_sidecar,
            commands::presets_list,
            commands::presets_save,
            commands::presets_delete,
            commands::presets_apply,
            commands::presets_import_xmp,
            commands::export_start_batch,
            commands::export_ceremony_folders,
            commands::export_pause,
            commands::export_resume,
            commands::export_cancel,
            commands::export_retry_failed,
            commands::export_batches,
            commands::export_clear_finished,
            commands::delivery_check,
            commands::delivery_ignore,
            commands::delivery_restore,
            commands::ai_status,
            commands::ai_restart,
            commands::analysis_start,
            commands::analysis_cancel,
            commands::analysis_progress,
            commands::analysis_photo,
            commands::culling_run,
            commands::culling_clear,
            commands::culling_overview,
            commands::culling_burst,
            commands::normalize_measure_start,
            commands::normalize_measure_cancel,
            commands::normalize_measure_progress,
            commands::normalize_overview,
            commands::normalize_scene,
            commands::normalize_run,
            commands::normalize_settings_set,
            commands::normalize_reference_set,
            commands::normalize_reference_clear,
            commands::normalize_scene_update,
            commands::normalize_regroup,
            commands::ceremony_overview,
            commands::ceremony_assign,
            commands::ceremony_save_list,
            commands::normalize_clear,
            commands::normalize_apply_from_photo,
            commands::batch_edit_apply,
            commands::batch_edit_undo,
            commands::batch_edit_reports,
            commands::skin_batch_targets,
            commands::skin_batch_apply,
            commands::skin_batch_undo,
            commands::skin_batch_cancel,
            commands::skin_batch_retry,
            commands::skin_batch_reports,
            commands::people_status,
            commands::people_identify,
            commands::people_stop,
            commands::people_find,
            commands::people_apply,
            commands::people_forget,
        ])
        .build(tauri::generate_context!())
        .expect("không khởi tạo được ứng dụng Tauri");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            let state = handle.state::<AppState>();
            tauri::async_runtime::block_on(state.close_project());
            // Thả worker AI (supervisor gửi Shutdown) thay vì để nó tự thoát khi pipe đóng.
            state.ai().restart();
        }
    });
}
