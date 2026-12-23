//! The real client against doubles of Let's Encrypt and Cloudflare.

use super::*;
use crate::testing::authority::Double as Authority;
use crate::testing::cloudflare::{Double as Zone, Record};
use crate::testing::{DAY, Folder, NAME, now, token};

const PLACE: &str = "_acme-challenge.songs.example.org";

pub struct Site {
    pub zone: Zone,
    pub authority: Authority,
    pub store: Store,
    pub directory: String,
    cloudflare: String,
    // It is removed last.
    pub root: Folder,
}

impl Site {
    pub async fn new(name: &str) -> Site {
        let (cloudflare, zone) = Zone::start().await;
        let (directory, authority) = Authority::start(zone.clone()).await;
        let root = Folder::new(name);
        Site {
            zone,
            authority,
            store: Store::new(&root.0),
            directory,
            cloudflare,
            root,
        }
    }

    pub fn acme(&self) -> Acme {
        let quick = RetryPolicy::new().initial_delay(Duration::from_millis(5));
        Acme {
            directory: self.directory.clone(),
            cloudflare: self.cloudflare.clone(),
            settles: Duration::ZERO,
            patience: quick.timeout(Duration::from_secs(5)),
            ..Acme::new(NAME, self.store.clone())
        }
    }
}

#[tokio::test]
async fn a_certificate_comes_for_a_proof_that_goes_again() {
    let site = Site::new("acme").await;
    let acme = site.acme();
    let certificate = acme.order(&token()).await.unwrap();
    assert!((now() + 89 * DAY..=now() + 90 * DAY).contains(&certificate.until));
    assert_eq!(certificate.pem.matches("BEGIN CERTIFICATE").count(), 2);
    assert!(site.zone.zone().records.is_empty());
    assert_eq!(site.zone.asked("POST /zones/zone-1/dns_records"), 1);

    // The same account asks again, also after a restart, and its proof still counts.
    let next = site.acme().order(&token()).await.unwrap();
    assert_ne!(next.pem, certificate.pem);
    assert_eq!(site.authority.asked("new-account"), 1);
    assert_eq!(site.authority.asked("new-order"), 2);
    assert_eq!(site.authority.asked("look"), 1);
    assert_eq!(site.zone.asked("POST /zones/zone-1/dns_records"), 1);
}

#[tokio::test]
async fn a_proof_that_was_left_behind_goes_first_and_those_of_others_stay() {
    let site = Site::new("left").await;
    let record = |comment: &str| Record {
        name: PLACE.into(),
        content: "old".into(),
        comment: comment.into(),
    };
    for (id, comment) in [("ours", cloudflare::REMARK), ("foreign", "certbot")] {
        site.zone.zone().records.insert(id.into(), record(comment));
    }
    site.acme().order(&token()).await.unwrap();
    let left: Vec<String> = site.zone.zone().records.keys().cloned().collect();
    assert_eq!(left, ["foreign"]);
}

#[tokio::test]
async fn a_proof_that_is_not_believed_goes_too() {
    let site = Site::new("strict").await;
    site.authority.get().strict = true;
    let error = site.acme().order(&token()).await.unwrap_err();
    assert!(error.starts_with("Let's Encrypt, the proof: "), "{error}");
    assert_eq!(site.zone.asked("POST /zones/zone-1/dns_records"), 1);
    assert!(site.zone.zone().records.is_empty());
    assert_eq!(site.authority.asked("finish"), 0);
}

#[tokio::test]
async fn a_proof_that_cannot_be_removed_costs_no_certificate() {
    let site = Site::new("sticky").await;
    site.zone.zone().sticky = true;
    site.acme().order(&token()).await.unwrap();
    assert_eq!(site.zone.zone().records.len(), 1);
    // The next attempt cannot begin with it there: it says why.
    let error = site.acme().order(&token()).await.unwrap_err();
    assert!(error.ends_with("Record not found"), "{error}");
}

#[tokio::test]
async fn nothing_is_asked_of_lets_encrypt_while_cloudflare_refuses() {
    let site = Site::new("refused").await;
    site.zone.zone().broken = Some("Internal error");
    let error = site.acme().order(&token()).await.unwrap_err();
    assert!(error.ends_with("Internal error"), "{error}");
    assert!(site.authority.get().asked.is_empty());
}

#[tokio::test]
async fn an_account_that_cannot_be_read_is_made_anew() {
    let site = Site::new("account").await;
    site.store.keep_account("{no JSON").unwrap();
    site.acme().order(&token()).await.unwrap();
    assert_eq!(site.authority.asked("new-account"), 1);
    assert!(site.store.account().unwrap().unwrap().contains("key"));
    site.acme().order(&token()).await.unwrap();
    assert_eq!(site.authority.asked("new-account"), 1);
}

#[test]
fn outside_of_tests_it_is_the_real_lets_encrypt_and_the_real_cloudflare() {
    let folder = Folder::new("real");
    let acme = Acme::new(NAME, Store::new(&folder.0));
    let addresses = [acme.directory.as_str(), acme.cloudflare.as_str()];
    let real = [
        "https://acme-v02.api.letsencrypt.org/directory",
        "https://api.cloudflare.com/client/v4",
    ];
    assert_eq!(addresses, real);
}
