//! What outlives a restart: the certificate, the account at Let's Encrypt and the token, all in
//! the folder `tls` and all sealed ([`crate::sealed`]). Each is one file that is replaced whole,
//! so a certificate never stands beside the key of another one.

use crate::certificate::Certificate;
use crate::sealed;
use crate::token::Token;
use std::path::{Path, PathBuf};

const CERTIFICATE: &str = "certificate.sealed";
const ACCOUNT: &str = "account.sealed";
const TOKEN: &str = "cloudflare-token.sealed";

#[derive(Debug, Clone)]
pub struct Store {
    folder: PathBuf,
}

impl Store {
    pub fn new(root: &Path) -> Store {
        let folder = root.join("tls");
        Store { folder }
    }

    pub fn token(&self) -> Result<Option<Token>, String> {
        let Some(text) = self.text(TOKEN)? else {
            return Ok(None);
        };
        let token = Token::parse(&text).map_err(|e| self.told(TOKEN, &e))?;
        Ok(Some(token))
    }

    pub fn keep_token(&self, token: &Token) -> Result<(), String> {
        self.write(TOKEN, token.secret())
    }

    /// The certificate for `name`; an error when there is one that cannot be shown for it.
    pub fn certificate(&self, name: &str) -> Result<Option<Certificate>, String> {
        let Some(pem) = self.text(CERTIFICATE)? else {
            return Ok(None);
        };
        let read = Certificate::read(pem, name).map_err(|e| self.told(CERTIFICATE, &e))?;
        Ok(Some(read))
    }

    pub fn keep_certificate(&self, certificate: &Certificate) -> Result<(), String> {
        self.write(CERTIFICATE, &certificate.pem)
    }

    pub(crate) fn account(&self) -> Result<Option<String>, String> {
        self.text(ACCOUNT)
    }

    pub(crate) fn keep_account(&self, account: &str) -> Result<(), String> {
        self.write(ACCOUNT, account)
    }

    fn text(&self, name: &str) -> Result<Option<String>, String> {
        let secret = sealed::read(&self.folder.join(name)).map_err(|e| self.told(name, &e))?;
        let text = secret.map(String::from_utf8).transpose();
        // The error itself would have the secret in it.
        text.map_err(|_| self.told(name, &"it is no text"))
    }

    fn write(&self, name: &str, text: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.folder)
            .and_then(|()| sealed::write(&self.folder.join(name), text.as_bytes()))
            .map_err(|e| self.told(name, &e))
    }

    fn told(&self, name: &str, error: &dyn std::fmt::Display) -> String {
        format!("{}: {error}", self.folder.join(name).display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{DAY, Folder, NAME, certificate, now, token};

    #[test]
    fn everything_comes_back_after_a_restart() {
        let root = Folder::new("store");
        let store = Store::new(&root.0);
        assert_eq!(store.token(), Ok(None));
        assert_eq!(store.account(), Ok(None));
        assert!(store.certificate(NAME).unwrap().is_none());

        store.keep_token(&token()).unwrap();
        store.keep_account("account").unwrap();
        let certificate = Certificate::read(certificate(&[NAME], now() + DAY), NAME).unwrap();
        store.keep_certificate(&certificate).unwrap();
        let store = Store::new(&root.0);
        assert_eq!(store.token(), Ok(Some(token())));
        assert_eq!(store.account(), Ok(Some("account".into())));
        let kept = store.certificate(NAME).unwrap().unwrap();
        assert_eq!(
            (kept.until, &kept.pem),
            (certificate.until, &certificate.pem)
        );
        // The configuration has another name now.
        let error = store.certificate("other.example.org").unwrap_err();
        assert!(error.contains("certificate.sealed: the certificate is not for other"));
    }

    #[test]
    fn a_file_that_is_wrong_is_named_and_its_text_is_not() {
        let root = Folder::new("store-wrong");
        let store = Store::new(&root.0);
        store.write(TOKEN, "some thing").unwrap();
        let error = store.token().unwrap_err();
        assert!(
            error.contains("cloudflare-token.sealed: a token of"),
            "{error}"
        );
        assert!(!error.contains("some thing"), "{error}");
        sealed::write(&store.folder.join(TOKEN), &[b'x', 0xff]).unwrap();
        let error = store.token().unwrap_err();
        assert!(
            error.ends_with("cloudflare-token.sealed: it is no text"),
            "{error}"
        );
        // A folder where the file should be: neither read nor written.
        std::fs::create_dir(store.folder.join(ACCOUNT)).unwrap();
        for error in [
            store.account().unwrap_err(),
            store.keep_account("x").unwrap_err(),
        ] {
            assert!(error.contains("account.sealed: "), "{error}");
        }
    }
}
