# wtlocal（微信输入法离线模型）STT 后端

## 需求

给 input0 增加第 7 个本地 STT 引擎 `wtlocal`：微信输入法的离线语音识别模型，纯 Rust CPU 推理、体积小（.apk 98 MB / 解包 136 MB `.xnet`）、中文口语短句流式识别快。模型从腾讯官方 CDN 下载，不随仓库分发。

## 技术方案

- **模型来源**：`~Projects/WowType` 的 `voice/src/wtlocal`（MIT OR Apache-2.0，上游 J3n5en/voicekey `crates/wtlocal`，经作者同意引入），见 `src-tauri/src/stt/wtlocal/NOTICE.md`。
  结构：卷积前端（32/64/192 通道）+ 40 层 pre-norm Transformer（d=512, 8 heads, FF=2048）+ CTC 输出层，int8 权重 `.xnet`（135.6 MB），词表 10,502 token。
- **模型包**：`https://download.z.weixin.qq.com/publish_words/v1/ime_asr_decoder_model/20260710220526250_ime_asr_decoder_model.apk`（102,920,639 B）。外层 zip 套内层 `ime_asr_decoder_model.zip`，解出 `*.xnet` + `dict.decoder.utf8.txt`。
- **下载**：复用 input0 模型管理器（`registry::WT_LOCAL_FILES` → `models/wtlocal/ime_asr_decoder_model.apk`）。
- **解包/加载**：`WtLocalBackend::new` 先看 `models/wtlocal/wtlocal/` 是否就位（`*.xnet` + 词表），没有就用系统 `unzip` 解包（`wtlocal::pack::unpack`，解出后先试加载再整体改名），再 `wtlocal::load`（全局缓存 `Arc<Model>`）。
- **推理**：`TranscriberBackend::transcribe` 把 16 kHz mono f32 转 i16，按 1600 样本（100 ms）分块喂 `Stream::push`，`Stream::finish()` 取文本（短句整段定稿）。
- **前端**：`settings-store.ts` 的 backend 联合类型、`SettingsPage.tsx` 的标签三元组补 `wt_local` / `fire_red_asr` / `zipformer_ctc`。

## 改动清单

| 文件 | 说明 |
|---|---|
| `src-tauri/src/stt/wtlocal/` | 从 WowType 移植的 wtlocal 模块（fbank / kernels / model / xnet / parallel / stream / pack / NOTICE.md）；`mod.rs` 去掉 `AsrChannel`，只留 `load` + `is_ready` + `Stream` |
| `src-tauri/src/stt/wtlocal_backend.rs` | 新增 `WtLocalBackend`（解包 → 加载 → f32→i16 → Stream） |
| `src-tauri/src/stt/mod.rs` | 声明 `wtlocal`、`wtlocal_backend` |
| `src-tauri/src/models/registry.rs` | `BackendKind::WtLocal`（serde `wt_local`）、`WT_LOCAL_FILES`、`wtlocal` 模型条目（best_for_languages `["zh"]`） |
| `src-tauri/src/models/manager.rs` | `wtlocal_paths(model_id)` → (apk, 解包目录) |
| `src-tauri/src/lib.rs` | `load_stt_model` 加 `BackendKind::WtLocal` 分支 |
| `src-tauri/src/commands/models.rs` | `switch_model` 加 `BackendKind::WtLocal` 分支 |
| `src-tauri/Cargo.toml` | 加 `anyhow = "1"`（wtlocal 模块用到） |
| `src/stores/settings-store.ts`、`src/components/SettingsPage.tsx` | backend 类型与显示标签 |
| `src-tauri/src/models/tests.rs` | `test_wtlocal_model_registered` |

## 状态

- [x] 后端代码接入，`cargo check --lib` 通过（无新增 warning）
- [x] 单元测试（f32→i16、registry 条目）
- [x] e2e（ignored 测试，真模型 + TTS 16 kHz wav）通过，文本完全一致
- [x] 实机跑过完整流程（设置里下载/选择 wtlocal → 热键录音 → 上屏）
- 性能实测（3.8s 音频，M2）：**debug 构建 `transcribe` 19.2s**（`pnpm tauri dev` 未优化，wtlocal 的量化 GEMM 内核在 debug 下慢 ~100×）；**release 构建 0.198s**（`cargo test --release --lib wtlocal_e2e -- --ignored`）；`new(unpack+load)` 首次 ~2.1s，之后进程内缓存 `Arc<Model>` 不再加载。测速要用 release：`pnpm tauri build --bundles app`（产物 `src-tauri/target/release/bundle/macos/Input0.app`；末尾 updater 私钥报错不影响 .app 生成）。
- 备注：模型是腾讯资产，下载自官方 CDN；公开再分发有风险，仅本机/个人使用。
