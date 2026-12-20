//! `pa-ai-worker`: tiến trình con chạy inference ONNX Runtime (ADR-02).
//!
//! ```text
//! pa-ai-worker --ep <cpu|dml:N|coreml>   chạy vòng lặp RPC trên stdin/stdout
//! pa-ai-worker --probe                   chỉ gửi Hello (GPU, EP đã biên dịch) rồi thoát
//! ```
//!
//! Giao thức ở `pa_ai::protocol`: gửi `Hello` ngay khi khởi động, rồi mỗi yêu cầu một phản hồi.
//! stdout chỉ chứa khung; log ghi stderr (supervisor giữ đoạn cuối làm lý do khi worker sập).
//!
//! Mở model trên EP được giao; lỗi mềm (thiết bị không có, EP không khởi tạo được) thì mở lại trên
//! CPU và báo `fallback_reason`. Lỗi cứng (driver abort) làm tiến trình chết: đó là việc của
//! supervisor.

mod adapters;
mod session;

use pa_ai::protocol::{
    Envelope, ExecutionProvider, Hello, PROTOCOL_VERSION, Request, Response, read_frame, write_frame,
};
use std::io::{self, BufReader, BufWriter};
use std::process::ExitCode;

/// EP được biên dịch vào bản worker này.
fn compiled_eps() -> Vec<String> {
    let mut eps = vec!["cpu".to_string()];
    if cfg!(windows) {
        eps.push("directml".to_string());
    }
    if cfg!(target_os = "macos") {
        eps.push("coreml".to_string());
    }
    eps
}

/// Chế độ chạy đọc từ dòng lệnh.
enum Mode {
    /// Gửi Hello rồi thoát.
    Probe,
    /// Vòng lặp RPC với EP này.
    Serve(ExecutionProvider),
}

/// Đọc tham số dòng lệnh.
fn parse_args() -> Result<Mode, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--probe" => Ok(Mode::Probe),
        [flag, ep] if flag == "--ep" => ExecutionProvider::from_arg(ep)
            .map(Mode::Serve)
            .ok_or_else(|| format!("EP không hợp lệ: {ep}")),
        _ => Err("cách dùng: pa-ai-worker --ep <cpu|dml:N|coreml> | --probe".to_string()),
    }
}

fn main() -> ExitCode {
    let mode = match parse_args() {
        Ok(m) => m,
        Err(e) => {
            eprintln!("pa-ai-worker: {e}");
            return ExitCode::from(2);
        }
    };
    let ep = match mode {
        Mode::Probe => ExecutionProvider::Cpu,
        Mode::Serve(ep) => ep,
    };
    let mut out = BufWriter::new(io::stdout().lock());
    let hello = Hello {
        protocol_version: PROTOCOL_VERSION,
        worker_version: env!("CARGO_PKG_VERSION").to_string(),
        ep,
        compiled_eps: compiled_eps(),
        adapters: adapters::list(),
    };
    if let Err(e) = write_frame(
        &mut out,
        &Envelope {
            id: 0,
            body: Response::Hello(hello),
        },
    ) {
        eprintln!("pa-ai-worker: không gửi được Hello: {e}");
        return ExitCode::from(3);
    }
    if matches!(mode, Mode::Probe) {
        return ExitCode::SUCCESS;
    }

    let mut worker = match session::Worker::new(ep) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("pa-ai-worker: không khởi tạo được ONNX Runtime: {e}");
            return ExitCode::from(4);
        }
    };
    let mut input = BufReader::new(io::stdin().lock());
    loop {
        let req = match read_frame::<Envelope<Request>, _>(&mut input) {
            Ok(Some(req)) => req,
            // Supervisor đóng pipe: thoát gọn.
            Ok(None) => return ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("pa-ai-worker: khung yêu cầu lỗi: {e}");
                return ExitCode::from(5);
            }
        };
        let stop = matches!(req.body, Request::Shutdown);
        let body = worker.handle(req.body);
        if let Err(e) = write_frame(&mut out, &Envelope { id: req.id, body }) {
            eprintln!("pa-ai-worker: không gửi được phản hồi: {e}");
            return ExitCode::from(6);
        }
        if stop {
            return ExitCode::SUCCESS;
        }
    }
}
