//! What only the user of the service can read, all in the folder `tls`: what HTTPS keeps there
//! itself ([`store`]), and the key of the AI beside it, which costs money.

use std::path::{Path, PathBuf};
use wstack_https::{Store, Token, sealed};

/// The certificate, the account at Let's Encrypt and the token of Cloudflare.
pub fn store(root: &Path) -> Store {
    Store::new(&folder(root))
}

pub fn ai_key(root: &Path) -> Result<Option<Token>, String> {
    let file = ai_file(root);
    let told = |error: &dyn std::fmt::Display| format!("{}: {error}", file.display());
    let Some(secret) = sealed::read(&file).map_err(|e| told(&e))? else {
        return Ok(None);
    };
    // The error itself would have the secret in it.
    let text = String::from_utf8(secret).map_err(|_| told(&"it is no text"))?;
    Token::parse(&text).map(Some).map_err(|e| told(&e))
}

pub fn keep_ai_key(root: &Path, key: &Token) -> Result<(), String> {
    let file = ai_file(root);
    let written = sealed::write(&file, key.secret().as_bytes());
    written.map_err(|e| format!("{}: {e}", file.display()))
}

fn folder(root: &Path) -> PathBuf {
    root.join("tls")
}

fn ai_file(root: &Path) -> PathBuf {
    folder(root).join("ai-key.sealed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_of_the_ai_comes_back_and_is_not_the_token_of_cloudflare() {
        let root = std::env::temp_dir().join(format!("ws-secrets-{}", std::process::id()));
        assert_eq!(ai_key(&root), Ok(None), "there is not even a folder");
        let [key, token] = ["k", "t"].map(|one| Token::parse(&one.repeat(24)).unwrap());
        keep_ai_key(&root, &key).unwrap();
        assert_eq!(store(&root).token(), Ok(None));
        store(&root).keep_token(&token).unwrap();
        assert_eq!(ai_key(&root), Ok(Some(key)));
        // By these names a version before finds them, and this one finds what that one kept.
        for name in ["ai-key.sealed", "cloudflare-token.sealed"] {
            assert!(root.join("tls").join(name).exists(), "{name}");
        }

        for broken in [&b"short"[..], &[0xff; 24]] {
            sealed::write(&ai_file(&root), broken).unwrap();
            let why = ai_key(&root).unwrap_err();
            assert!(why.contains("ai-key.sealed: "), "{why}");
            assert!(!why.contains("short"), "{why}");
        }
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::write(&root, "a file where the folder belongs").unwrap();
        let why = keep_ai_key(&root, &token).unwrap_err();
        assert!(why.contains("ai-key.sealed: "), "{why}");
        std::fs::remove_file(&root).unwrap();
    }
}
