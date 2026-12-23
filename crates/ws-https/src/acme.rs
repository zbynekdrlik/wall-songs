//! A new certificate from Let's Encrypt (ACME, RFC 8555). It asks for a proof that the name is
//! ours: a record with a text that only the account can make.

use crate::certificate::Certificate;
use crate::cloudflare::{self, Cloudflare};
use crate::store::Store;
use crate::token::Token;
use crate::{aside, http, reason};
use instant_acme::{
    Account, AuthorizationStatus, ChallengeType, Identifier, LetsEncrypt, NewAccount, NewOrder,
    Order, OrderStatus, RetryPolicy,
};
use std::time::Duration;
use tracing::{info, warn};

/// A new record gets this long to reach all name servers of Cloudflare: whoever asks too early
/// counts as refused.
const SETTLES: Duration = Duration::from_secs(20);
/// How long Let's Encrypt is asked whether it has looked at the proof, and then whether the
/// certificate is there.
const PATIENCE: Duration = Duration::from_secs(120);

pub struct Acme {
    name: String,
    store: Store,
    directory: String,
    cloudflare: String,
    settles: Duration,
    patience: RetryPolicy,
}

impl Acme {
    pub fn new(name: &str, store: Store) -> Acme {
        Acme {
            name: name.into(),
            store,
            directory: LetsEncrypt::Production.url().into(),
            cloudflare: cloudflare::API.into(),
            settles: SETTLES,
            patience: RetryPolicy::new().timeout(PATIENCE),
        }
    }

    /// Asks for a new certificate. It is not kept yet.
    pub async fn order(&self, token: &Token) -> Result<Certificate, String> {
        let dns = Cloudflare::new(&self.cloudflare, token)?;
        let zone = dns.zone(&self.name).await?;
        let place = format!("_acme-challenge.{}", self.name);
        // An attempt that was cut off leaves its record there.
        for id in dns.proofs(&zone, &place).await? {
            dns.remove(&zone, &id).await?;
        }
        let account = self.account().await?;
        let wanted = [Identifier::Dns(self.name.clone())];
        let order = account.new_order(&NewOrder::new(&wanted)).await;
        let mut order = order.map_err(|e| told("the order", &e))?;

        let mut records = Vec::new();
        let proved = self.prove(&mut order, &dns, &zone, &place, &mut records);
        let proved = proved.await;
        for id in &records {
            if let Err(why) = dns.remove(&zone, id).await {
                warn!(
                    why,
                    "the proof stays at Cloudflare until the next certificate"
                );
            }
        }
        proved?;

        let key = order.finalize().await;
        let key = key.map_err(|e| told("the request for the certificate", &e))?;
        let chain = order.poll_certificate(&self.patience).await;
        let chain = chain.map_err(|e| told("the certificate", &e))?;
        Certificate::read(format!("{chain}\n{key}"), &self.name)
    }

    /// Shows the proof. `records` has every record that was written, also after an error.
    async fn prove(
        &self,
        order: &mut Order,
        dns: &Cloudflare<'_>,
        zone: &str,
        place: &str,
        records: &mut Vec<String>,
    ) -> Result<(), String> {
        let mut asked = order.authorizations();
        while let Some(next) = asked.next().await {
            let mut asked = next.map_err(|e| told("what has to be proved", &e))?;
            // A proof counts for some weeks.
            if asked.status == AuthorizationStatus::Valid {
                continue;
            }
            let challenge = asked.challenge(ChallengeType::Dns01);
            let mut challenge = challenge.ok_or("Let's Encrypt does not take a record as proof")?;
            let proof = challenge.key_authorization().dns_value();
            records.push(dns.add_proof(zone, place, &proof).await?);
            tokio::time::sleep(self.settles).await;
            let ready = challenge.set_ready().await;
            ready.map_err(|e| told("the proof", &e))?;
        }
        match order.poll_ready(&self.patience).await {
            Ok(OrderStatus::Ready) => Ok(()),
            Ok(status) => Err(format!("Let's Encrypt, the proof: the order is {status:?}")),
            Err(e) => Err(told("the proof", &e)),
        }
    }

    /// The account of this computer; the first time it is made.
    async fn account(&self) -> Result<Account, String> {
        let builder = || Ok::<_, String>(Account::builder_with_http(Box::new(http::client()?)));
        let store = self.store.clone();
        if let Some(kept) = aside(move || store.account()).await? {
            match serde_json::from_str(&kept) {
                Ok(kept) => {
                    let account = builder()?.from_credentials(kept).await;
                    return account.map_err(|e| told("the account", &e));
                }
                // The error itself can have the key of the account in it.
                Err(e) => warn!(
                    line = e.line(),
                    column = e.column(),
                    "the account cannot be read, a new one is made"
                ),
            }
        }
        let new = NewAccount {
            contact: &[],
            terms_of_service_agreed: true,
            only_return_existing: false,
        };
        let made = builder()?.create(&new, self.directory.clone(), None).await;
        let (account, secret) = made.map_err(|e| told("a new account", &e))?;
        let secret = serde_json::to_string(&secret).map_err(|e| e.to_string())?;
        let store = self.store.clone();
        aside(move || store.keep_account(&secret)).await?;
        info!("there is an account at Let's Encrypt now");
        Ok(account)
    }
}

fn told(what: &str, error: &instant_acme::Error) -> String {
    format!("Let's Encrypt, {what}: {}", reason(error))
}

#[cfg(test)]
pub(crate) mod tests;
