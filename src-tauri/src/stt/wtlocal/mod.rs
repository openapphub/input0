//! 微信输入法离线识别：加载官方模型包（`.xnet`），纯 Rust 推理，不依赖官方程序。
//!
//! 来源：Gloridust/WowType 的 `voice/src/wtlocal`（MIT OR Apache-2.0），
//! 上游是 J3n5en/voicekey 的 `crates/wtlocal`（经作者同意引入，见 NOTICE.md）。
//! 适配点：去掉 WowType 的 `AsrChannel` 抽象，直接给 `WtLocalBackend` 用 `Stream`；
//! 模型下载/解包交给 input0 自己的模型管理器（`pack::unpack` 负责解包）。

mod fbank;
mod kernels;
mod model;
pub mod pack;
mod parallel;
mod stream;
mod xnet;

pub use model::Model;
pub use stream::{FinalMode, Stabilizer, Stream};

use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

static CACHE: Mutex<Option<(PathBuf, Arc<Model>)>> = Mutex::new(None);

/// 加载（并缓存）模型。同一目录重复调用只解析一次。
pub fn load(dir: &Path) -> Result<Arc<Model>> {
    let mut cache = CACHE.lock().unwrap();
    if let Some((cached, model)) = cache.as_ref() {
        if cached == dir {
            return Ok(model.clone());
        }
    }
    let model = Arc::new(Model::load(dir)?);
    *cache = Some((dir.to_path_buf(), model.clone()));
    Ok(model)
}

/// 模型与词表是否就位（`*.xnet` + `dict.decoder.utf8.txt`）。
pub fn is_ready(dir: &Path) -> bool {
    pack::has_xnet(dir) && dir.join("dict.decoder.utf8.txt").is_file()
}
