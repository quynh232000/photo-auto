//! Binding C của LibRaw do bindgen sinh lúc build (xem `build.rs`). Chỉ module này và
//! `file.rs` được dùng trực tiếp; phần còn lại của crate chỉ thấy API an toàn.
#![allow(
    missing_docs,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    unsafe_op_in_unsafe_fn,
    clippy::all
)]

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
