//! The default faces: the pictures a digital employee without one of its own is given, and the
//! person can choose from. They are built in by `janus-assets` (`FACES`); who gets which is the
//! library's (`Library::face_for`).

use sha2::{Digest, Sha256};

/// A picture as an employee's record knows it (`avatar`): the first 16 hex digits of its SHA-256.
pub fn picture_hash(bytes: &[u8]) -> String {
    janus_base::util::hex(&Sha256::digest(bytes)[..8])
}

/// One default face: a square PNG, and the hash the record of whoever has it holds.
pub struct DefaultFace {
    pub hash: String,
    pub png: &'static [u8],
}

impl DefaultFace {
    /// Every face of `files`, in their order.
    pub fn all(files: &[&'static [u8]]) -> Vec<DefaultFace> {
        files.iter().map(|png| DefaultFace { hash: picture_hash(png), png }).collect()
    }
}
