use std::path::Path;
use std::sync::Arc;

use crate::errors::AppError;
use crate::models::registry::BackendKind;
use crate::stt::wtlocal::{self, Model, Stream};
use crate::stt::TranscriberBackend;

/// wtlocal：微信输入法离线模型（卷积前端 + 40 层 Transformer + CTC，int8），
/// 纯 Rust CPU 推理。模型包（.apk）首次加载时用系统 `unzip` 解到 `data_dir`。
pub struct WtLocalBackend {
    model: Arc<Model>,
    model_id: String,
}

impl WtLocalBackend {
    pub fn new(pack_path: &Path, data_dir: &Path, model_id: &str) -> Result<Self, AppError> {
        if !wtlocal::is_ready(data_dir) {
            if !pack_path.is_file() {
                return Err(AppError::Whisper(format!(
                    "wtlocal model pack not found: {}",
                    pack_path.display()
                )));
            }
            wtlocal::pack::unpack(pack_path, data_dir)
                .map_err(|e| AppError::Whisper(format!("wtlocal unpack failed: {e:#}")))?;
        }
        let model = wtlocal::load(data_dir)
            .map_err(|e| AppError::Whisper(format!("wtlocal load failed: {e:#}")))?;
        Ok(Self {
            model,
            model_id: model_id.to_string(),
        })
    }
}

/// input0 gives 16 kHz mono f32 (-1..1); wtlocal consumes 16 kHz mono i16.
fn f32_to_i16(audio: &[f32]) -> Vec<i16> {
    audio
        .iter()
        .map(|&s| (s.clamp(-1.0, 1.0) * 32767.0).round() as i16)
        .collect()
}

impl TranscriberBackend for WtLocalBackend {
    fn transcribe(&self, audio: &[f32], _language: &str) -> Result<String, AppError> {
        if audio.is_empty() {
            return Ok(String::new());
        }
        let pcm = f32_to_i16(audio);
        let mut stream = Stream::new(self.model.clone());
        // 100 ms (1600 samples) per chunk, same as the reference CLI.
        for chunk in pcm.chunks(1600) {
            stream.push(chunk);
        }
        Ok(stream.finish().trim().to_string())
    }

    fn backend_kind(&self) -> BackendKind {
        BackendKind::WtLocal
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }
}

#[cfg(test)]
mod tests {
    use super::f32_to_i16;

    #[test]
    fn f32_to_i16_scales_and_clamps() {
        let pcm = f32_to_i16(&[0.0, 0.5, -0.5, 1.0, -1.0, 2.0, -2.0]);
        assert_eq!(pcm[0], 0);
        assert_eq!(pcm[1], 16384);
        assert_eq!(pcm[2], -16384);
        assert_eq!(pcm[3], 32767);
        assert_eq!(pcm[4], -32767);
        assert_eq!(pcm[5], 32767);
        assert_eq!(pcm[6], -32767);
    }

    #[test]
    fn f32_to_i16_empty() {
        assert!(f32_to_i16(&[]).is_empty());
    }

    /// Manual end-to-end check (needs real model pack + a 16 kHz mono WAV):
    /// `WT_LOCAL_PACK=ime_asr_decoder_model.apk WT_LOCAL_WAV=sample.wav \
    ///  cargo test --lib wtlocal_e2e -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn wtlocal_e2e_unpack_load_transcribe() {
        use crate::stt::TranscriberBackend;
        use std::path::PathBuf;
        let pack = PathBuf::from(std::env::var("WT_LOCAL_PACK").expect("WT_LOCAL_PACK"));
        let wav = PathBuf::from(std::env::var("WT_LOCAL_WAV").expect("WT_LOCAL_WAV"));
        let data_dir = std::env::temp_dir().join(format!("wtlocal_e2e_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data_dir);

        let t_new = std::time::Instant::now();
        let backend = super::WtLocalBackend::new(&pack, &data_dir, "wtlocal").expect("backend new");
        let new_ms = t_new.elapsed().as_millis();

        // Minimal WAV reader: find the `data` chunk, 16-bit PCM mono 16 kHz.
        let bytes = std::fs::read(&wav).expect("read wav");
        let pos = bytes
            .windows(4)
            .position(|w| w == b"data")
            .expect("wav data chunk")
            + 8;
        let audio: Vec<f32> = bytes[pos..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect();

        let t_tr = std::time::Instant::now();
        let text = backend.transcribe(&audio, "zh").expect("transcribe");
        let tr_ms = t_tr.elapsed().as_millis();
        println!(
            "wtlocal e2e text: {text}\n  new(unpack+load)={new_ms}ms transcribe={tr_ms}ms audio={:.1}s",
            audio.len() as f32 / 16000.0
        );
        assert!(!text.is_empty(), "empty transcription");
        assert!(
            text.contains("天气") || text.contains("开会"),
            "unexpected text: {text}"
        );
        let _ = std::fs::remove_dir_all(&data_dir);
    }
}
