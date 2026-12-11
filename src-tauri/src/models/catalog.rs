//! The only files the app will ever download, pinned by revision and SHA-256.

use crate::config::ModelId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSpec {
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

macro_rules! whisper_url {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/",
            "5359861c739e955e79d9a303bcbc70fb988958b1/",
            $file
        )
    };
}

const LARGE_V3_TURBO: ModelSpec = ModelSpec {
    file: "ggml-large-v3-turbo-q5_0.bin",
    url: whisper_url!("ggml-large-v3-turbo-q5_0.bin"),
    sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    bytes: 574_041_195,
};

const SMALL: ModelSpec = ModelSpec {
    file: "ggml-small-q5_1.bin",
    url: whisper_url!("ggml-small-q5_1.bin"),
    sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
    bytes: 190_085_487,
};

const VAD: ModelSpec = ModelSpec {
    file: "ggml-silero-v5.1.2.bin",
    url: concat!(
        "https://huggingface.co/ggml-org/whisper-vad/resolve/",
        "9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v5.1.2.bin"
    ),
    sha256: "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf",
    bytes: 885_098,
};

pub fn spec(id: ModelId) -> &'static ModelSpec {
    match id {
        ModelId::LargeV3Turbo => &LARGE_V3_TURBO,
        ModelId::Small => &SMALL,
    }
}

pub fn vad_spec() -> &'static ModelSpec {
    &VAD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_urls_are_https_and_hashes_64_hex() {
        for s in [
            spec(ModelId::LargeV3Turbo),
            spec(ModelId::Small),
            vad_spec(),
        ] {
            assert!(s.url.starts_with("https://huggingface.co/"), "{}", s.url);
            assert!(s.url.ends_with(s.file), "{}", s.url);
            assert_eq!(s.sha256.len(), 64, "{}", s.file);
            assert!(s.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
        }
    }
}
