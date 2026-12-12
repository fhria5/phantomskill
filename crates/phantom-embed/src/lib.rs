//! Embedding lokal FastEmbed AllMiniLML6V2Q (blueprint §2).
//! Model dimuat dari file lokal terdaftar di <data_dir>/models/<model>/,
//! bukan diunduh diam-diam. Tanpa model: routing trigger+keyword saja.
use fastembed::{
    InitOptionsUserDefined, Pooling, QuantizationMode, TextEmbedding, TokenizerFiles,
    UserDefinedEmbeddingModel,
};
use phantomskill_core::{sha256_hex, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub const MODEL_NAME: &str = "all-MiniLM-L6-v2-quantized";
pub const MODEL_DIM: usize = 384;
/// File model yang wajib ada di folder model lokal.
pub const MODEL_FILES: &[&str] = &[
    "model_quantized.onnx",
    "tokenizer.json",
    "config.json",
    "special_tokens_map.json",
    "tokenizer_config.json",
];

pub fn model_dir(models_root: &Path) -> PathBuf {
    models_root.join(MODEL_NAME)
}

/// Cari file model di folder sumber (layout datar atau onnx/ seperti HF Xenova).
fn find_model_file(src: &Path, name: &str) -> Option<PathBuf> {
    let flat = src.join(name);
    if flat.is_file() {
        return Some(flat);
    }
    let nested = src.join("onnx").join(name);
    if nested.is_file() {
        return Some(nested);
    }
    None
}

/// Daftarkan model lokal: salin file ke <data_dir>/models/<model>/ dan
/// kembalikan (total_byte, sha256 gabungan) untuk dicatat + diverifikasi.
pub fn register_model(src: &Path, models_root: &Path) -> Result<(u64, String)> {
    let dest = model_dir(models_root);
    fs::create_dir_all(&dest)?;
    let mut total = 0u64;
    let mut hashes = String::new();
    for name in MODEL_FILES {
        let from = find_model_file(src, name)
            .ok_or_else(|| format!("file model {name} tidak ditemukan di {}", src.display()))?;
        let bytes = fs::read(&from)?;
        total += bytes.len() as u64;
        hashes.push_str(&sha256_hex(&bytes));
        fs::write(dest.join(name), &bytes)?;
    }
    // ONNX Runtime dimuat dinamis (ort-load-dynamic): lib ikut bundle model
    // bila ada di folder sumber (libonnxruntime.so / .dylib / onnxruntime.dll).
    for lib in [
        "libonnxruntime.so",
        "libonnxruntime.dylib",
        "onnxruntime.dll",
    ] {
        if let Some(from) = find_model_file(src, lib) {
            let bytes = fs::read(&from)?;
            total += bytes.len() as u64;
            hashes.push_str(&sha256_hex(&bytes));
            fs::write(models_root.join(lib), &bytes)?;
        }
    }
    Ok((total, sha256_hex(hashes.as_bytes())))
}

pub fn model_present(models_root: &Path) -> bool {
    let dir = model_dir(models_root);
    MODEL_FILES.iter().all(|f| dir.join(f).is_file())
}

/// Hash gabungan file model terpasang (untuk doctor/status).
pub fn model_hash(models_root: &Path) -> Option<String> {
    let dir = model_dir(models_root);
    let mut hashes = String::new();
    for name in MODEL_FILES {
        let bytes = fs::read(dir.join(name)).ok()?;
        hashes.push_str(&sha256_hex(&bytes));
    }
    Some(sha256_hex(hashes.as_bytes()))
}

pub struct Embedder {
    inner: TextEmbedding,
}

impl Embedder {
    pub fn load(models_root: &Path) -> Result<Embedder> {
        // Arahkan ort ke lib terdaftar bersama model bila env belum diset.
        if std::env::var_os("ORT_DYLIB_PATH").is_none() {
            for lib in [
                "libonnxruntime.so",
                "libonnxruntime.dylib",
                "onnxruntime.dll",
            ] {
                let candidate = models_root.join(lib);
                if candidate.is_file() {
                    std::env::set_var("ORT_DYLIB_PATH", &candidate);
                    break;
                }
            }
        }
        let dir = model_dir(models_root);
        let read = |name: &str| -> Result<Vec<u8>> {
            fs::read(dir.join(name))
                .map_err(|e| format!("model embedding belum terpasang ({name}: {e}); jalankan init --model-path <folder-model>").into())
        };
        let model = UserDefinedEmbeddingModel::new(
            read("model_quantized.onnx")?,
            TokenizerFiles {
                tokenizer_file: read("tokenizer.json")?,
                config_file: read("config.json")?,
                special_tokens_map_file: read("special_tokens_map.json")?,
                tokenizer_config_file: read("tokenizer_config.json")?,
            },
        )
        .with_pooling(Pooling::Mean)
        .with_quantization(QuantizationMode::Dynamic);
        let inner =
            TextEmbedding::try_new_from_user_defined(model, InitOptionsUserDefined::default())
                .map_err(|e| format!("gagal memuat model embedding lokal: {e}"))?;
        Ok(Embedder { inner })
    }

    /// Embed teks; chunk ≤32 per panggilan (kuantisasi dinamis, Fase 0).
    pub fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let mut out = Vec::with_capacity(texts.len());
        for chunk in texts.chunks(32) {
            let vecs = self
                .inner
                .embed(chunk, Some(32))
                .map_err(|e| format!("embedding gagal: {e}"))?;
            out.extend(vecs);
        }
        Ok(out)
    }

    pub fn embed_one(&mut self, text: &str) -> Result<Vec<f32>> {
        Ok(self
            .embed(&[text.to_string()])?
            .into_iter()
            .next()
            .unwrap_or_default())
    }
}
