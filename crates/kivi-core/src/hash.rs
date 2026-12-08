use md5::Md5;
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinaryHashes {
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
}

pub fn compute_hashes_chunks<'a, I>(chunks: I) -> BinaryHashes
where
    I: IntoIterator<Item = &'a [u8]>,
{
    let mut md5 = Md5::new();
    let mut sha1 = Sha1::new();
    let mut sha256 = Sha256::new();
    for chunk in chunks {
        md5.update(chunk);
        sha1.update(chunk);
        sha256.update(chunk);
    }
    BinaryHashes {
        md5: format!("{:x}", md5.finalize()),
        sha1: format!("{:x}", sha1.finalize()),
        sha256: format!("{:x}", sha256.finalize()),
    }
}

pub fn compute_hashes(data: &[u8]) -> BinaryHashes {
    compute_hashes_chunks([data])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_hashes() {
        let data = b"hello world";
        let hashes = compute_hashes(data);
        assert_eq!(hashes.md5, "5eb63bbbe01eeed093cb22bb8f5acdc3");
        assert_eq!(hashes.sha1, "2aae6c35c94fcfb415dbe95f408b9ce91ee846ed");
        assert_eq!(
            hashes.sha256,
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
    }
}
