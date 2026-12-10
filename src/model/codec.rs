//! Compact forms of big data in the project file: base64 text instead of long
//! JSON lists (MIDI files, loudness envelopes).

pub mod base64 {
    use serde::{Deserialize, Deserializer, Serializer};
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(data: &[u8]) -> String {
        let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
        for c in data.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                if i <= c.len() {
                    out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }
    pub fn decode(s: &str) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(s.len() / 4 * 3);
        let (mut acc, mut bits) = (0u32, 0u32);
        for b in s.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=') {
            let v = ABC.iter().position(|x| *x == b).ok_or_else(|| format!("carattere base64 non valido: {}", b as char))? as u32;
            acc = acc << 6 | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
                acc &= (1 << bits) - 1;
            }
        }
        Ok(out)
    }
    pub fn serialize<S: Serializer>(data: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode(data))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        decode(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn round_trip() {
            for n in 0..20 {
                let data: Vec<u8> = (0..n).map(|i| (i * 37 + 200) as u8).collect();
                assert_eq!(super::decode(&super::encode(&data)).unwrap(), data);
            }
            assert_eq!(super::encode(b"Man"), "TWFu");
            assert_eq!(super::encode(b"Ma"), "TWE=");
        }
    }
}

/// Loudness envelopes (0..1) as base64 of quantized values: `BYTES` = 1 (256 levels,
/// enough to draw) or 2 (65536 levels, for the show generator). Older files have a
/// plain list of numbers: still read.
mod env_codec {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn encode<const BYTES: usize>(env: &[f32]) -> String {
        let max = ((1u32 << (8 * BYTES)) - 1) as f32;
        let mut raw = Vec::with_capacity(env.len() * BYTES);
        for v in env {
            let q = (v.clamp(0.0, 1.0) * max).round() as u32;
            raw.extend(&q.to_be_bytes()[4 - BYTES..]);
        }
        super::base64::encode(&raw)
    }
    pub fn decode<const BYTES: usize>(s: &str) -> Result<Vec<f32>, String> {
        let max = ((1u32 << (8 * BYTES)) - 1) as f32;
        let raw = super::base64::decode(s)?;
        Ok(raw.as_chunks::<BYTES>().0.iter().map(|c| c.iter().fold(0u32, |a, b| a << 8 | *b as u32) as f32 / max).collect())
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Repr {
        Text(String),
        List(Vec<f32>),
    }

    pub fn serialize<const BYTES: usize, S: Serializer>(env: &[f32], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode::<BYTES>(env))
    }
    pub fn deserialize<'de, const BYTES: usize, D: Deserializer<'de>>(d: D) -> Result<Vec<f32>, D::Error> {
        match Repr::deserialize(d)? {
            Repr::Text(s) => decode::<BYTES>(&s).map_err(serde::de::Error::custom),
            Repr::List(v) => Ok(v),
        }
    }
}

/// Envelopes for drawing: 1 byte per value.
pub mod env8 {
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(env: &[f32], s: S) -> Result<S::Ok, S::Error> {
        super::env_codec::serialize::<1, S>(env, s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f32>, D::Error> {
        super::env_codec::deserialize::<1, D>(d)
    }
}

/// Envelopes the show generator reads: 2 bytes per value.
pub mod env16 {
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(env: &[f32], s: S) -> Result<S::Ok, S::Error> {
        super::env_codec::serialize::<2, S>(env, s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f32>, D::Error> {
        super::env_codec::deserialize::<2, D>(d)
    }
}

#[cfg(test)]
mod env_tests {
    use super::env_codec::{decode, encode};

    #[test]
    fn envelopes_keep_their_shape() {
        let env: Vec<f32> = (0..500).map(|i| ((i as f32) * 0.37).sin().abs()).chain([0.0, 1.0, 1.5, -0.2]).collect();
        let back = decode::<1>(&encode::<1>(&env)).unwrap();
        assert_eq!(back.len(), env.len());
        assert!(env.iter().zip(&back).all(|(a, b)| (a.clamp(0.0, 1.0) - b).abs() <= 0.5 / 255.0 + 1e-6));
        let back = decode::<2>(&encode::<2>(&env)).unwrap();
        assert!(env.iter().zip(&back).all(|(a, b)| (a.clamp(0.0, 1.0) - b).abs() <= 0.5 / 65535.0 + 1e-6));
        assert!(decode::<2>("").unwrap().is_empty());
    }

    #[test]
    fn old_files_with_lists_still_open() {
        #[derive(serde::Deserialize, serde::Serialize)]
        struct T {
            #[serde(with = "super::env8")]
            env: Vec<f32>,
        }
        let old: T = serde_json::from_str(r#"{"env":[0.0,0.5,1.0]}"#).unwrap();
        assert_eq!(old.env, vec![0.0, 0.5, 1.0]);
        let text = serde_json::to_string(&old).unwrap();
        assert!(text.contains(r#""env":""#));
        let again: T = serde_json::from_str(&text).unwrap();
        assert!((again.env[1] - 0.5).abs() < 0.003);
    }
}
