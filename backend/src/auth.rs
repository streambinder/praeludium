//! Email and password authentication: account registration
//! with a pending row, confirmation and reset tokens, the
//! server-side session cookie, mail sending through Resend,
//! send caps, suppressions, and the profile gate.
//!
//! The mail surface derives from complete configuration in
//! the environment; no dedicated mail flag exists. Login
//! stays active without mail configuration, because email
//! login is the only login in this application.

#![allow(clippy::result_large_err)]

use crate::db::App;
use crate::handlers::{OpError, cookie_value, req_lang};
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use base64ct::{Base64, Base64UrlUnpadded, Encoding};
use chrono::{DateTime, Duration, Utc};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use utoipa::ToSchema;

pub type Shared = Arc<App>;
pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

pub const SESSION_COOKIE: &str = "praeludium_session";
const SESSION_MAX_AGE_SEC: i64 = 30 * 24 * 3600;
/// A precomputed Argon2id hash with the production
/// parameters. Login compares against it when no real hash
/// applies, so every failure costs one comparison.
const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$GqasdJd8mhxZsaj28cS1hA$fIvk5LLjYIRmeFPPNw/c0o9BZYrm+KCKVqC7UR0bFFI";

// ---------- configuration ----------

/// Complete mail configuration. The surface opens only
/// when every field validates. The webhook secret is
/// optional and lives on `AuthSettings`, not here.
#[derive(Debug, Clone)]
pub struct MailConfig {
    pub api_key: String,
    pub from: String,
    pub reply_to: String,
    pub hash_key: String,
    pub frontend_url: String,
}

/// The mail surface state derived from the environment.
#[derive(Debug, Clone)]
pub enum MailState {
    /// No mail variable is set: the surface is closed.
    Closed,
    /// Some variables are set and the set is incomplete or
    /// invalid. The classes name the missing or invalid
    /// variables, never their values.
    Partial(Vec<&'static str>),
    /// The full set validates: the surface is open.
    Open(Box<MailConfig>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillSwitch {
    Off,
    On,
    Invalid,
}

/// One trusted proxy address or CIDR range.
#[derive(Debug, Clone, Copy)]
pub struct IpNet {
    addr: IpAddr,
    prefix: u8,
}

impl IpNet {
    fn parse(raw: &str) -> Option<IpNet> {
        let (addr_raw, prefix_raw) = match raw.split_once('/') {
            Some((addr, prefix)) => (addr, Some(prefix)),
            None => (raw, None),
        };
        let addr: IpAddr = addr_raw.trim().parse().ok()?;
        let max = if addr.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix_raw {
            Some(text) => text.trim().parse::<u8>().ok()?,
            None => max,
        };
        if prefix > max {
            return None;
        }
        Some(IpNet { addr, prefix })
    }

    fn contains(&self, ip: IpAddr) -> bool {
        let (a, b) = match (self.addr, ip) {
            (IpAddr::V4(a), IpAddr::V4(b)) => (u128::from(u32::from(a)), u128::from(u32::from(b))),
            (IpAddr::V6(a), IpAddr::V6(b)) => (u128::from(a), u128::from(b)),
            _ => return false,
        };
        let bits = if self.addr.is_ipv4() { 32 } else { 128 };
        if self.prefix == 0 {
            return true;
        }
        let shift = bits - u32::from(self.prefix);
        (a >> shift) == (b >> shift)
    }
}

/// Authentication settings: the derived mail state, the
/// kill switch, the registrations override for tests, and
/// the trusted proxies. In production the registrations
/// gate reads the environment at every request.
#[derive(Debug, Clone)]
pub struct AuthSettings {
    pub mail: MailState,
    pub kill_switch: KillSwitch,
    /// Test override; `None` reads the environment.
    pub registrations_override: Option<bool>,
    pub trusted_proxies: Vec<IpNet>,
    /// The webhook secret and hash key when both validate,
    /// even when the rest of the mail set is incomplete:
    /// the webhook route sits outside the mail gate.
    pub webhook: Option<(String, String)>,
    /// The hash key when it validates on its own. Login
    /// attempt keys use it when present.
    pub hash_key: Option<String>,
}

impl Default for AuthSettings {
    fn default() -> AuthSettings {
        AuthSettings {
            mail: MailState::Closed,
            kill_switch: KillSwitch::Off,
            registrations_override: None,
            trusted_proxies: Vec::new(),
            webhook: None,
            hash_key: None,
        }
    }
}

impl AuthSettings {
    pub fn mail_config(&self) -> Option<&MailConfig> {
        match &self.mail {
            MailState::Open(config) => Some(config),
            _ => None,
        }
    }

    pub fn email_auth_enabled(&self) -> bool {
        self.mail_config().is_some()
    }

    /// The registrations gate: the test override when set,
    /// otherwise the environment, read at every request.
    /// An invalid value closes registrations.
    pub fn registrations_enabled(&self) -> bool {
        if let Some(value) = self.registrations_override {
            return value;
        }
        parse_registrations(std::env::var("REGISTRATIONS_ENABLED").ok().as_deref()).0
    }
}

/// Parse the registrations gate. Absent opens; the second
/// value reports an invalid input for the startup log.
pub fn parse_registrations(raw: Option<&str>) -> (bool, bool) {
    let Some(raw) = raw else {
        return (true, false);
    };
    match raw.trim().to_lowercase().as_str() {
        "" | "1" | "true" | "yes" => (true, false),
        "0" | "false" | "no" => (false, false),
        _ => (false, true),
    }
}

fn parse_kill_switch(raw: Option<&str>) -> KillSwitch {
    match raw.map(|v| v.trim().to_lowercase()).as_deref() {
        None | Some("" | "0" | "false" | "no") => KillSwitch::Off,
        Some("1" | "true" | "yes") => KillSwitch::On,
        Some(_) => KillSwitch::Invalid,
    }
}

/// A frontend URL is an origin only: http or https, a
/// host, an optional port, and no userinfo, path (one
/// trailing slash is fine), query, or fragment. The link
/// builder appends the page path, so anything beyond the
/// origin would corrupt every emailed link.
fn frontend_url_valid(raw: &str) -> bool {
    if raw
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>' | '`'))
    {
        return false;
    }
    let Some((scheme, rest)) = raw.split_once("://") else {
        return false;
    };
    if scheme != "http" && scheme != "https" {
        return false;
    }
    if rest.contains('?') || rest.contains('#') {
        return false;
    }
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path),
        None => (rest, ""),
    };
    if !path.is_empty() {
        return false;
    }
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        // An IPv6 literal host, with an optional port.
        let Some((host, after)) = rest.split_once(']') else {
            return false;
        };
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        match after {
            "" => (host, None),
            _ => match after.strip_prefix(':') {
                Some(port) => (host, Some(port)),
                None => return false,
            },
        }
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    if let Some(port) = port
        && (port.is_empty()
            || !port.chars().all(|c| c.is_ascii_digit())
            || port.parse::<u32>().is_ok_and(|n| n == 0 || n > 65535))
    {
        return false;
    }
    // The bracketed form already parsed as an IPv6 host.
    if authority.starts_with('[') {
        return true;
    }
    !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && !host.contains("..")
}

/// A mail address in bare form or `Name <address>` form.
/// The address itself must pass the same validation as a
/// registration address; the display name carries no
/// quote, angle bracket, or control character.
fn mail_address_valid(raw: &str) -> bool {
    if raw.chars().any(|c| c.is_control() || c == '"') {
        return false;
    }
    let address = if raw.contains('<') || raw.contains('>') {
        let Some((name, rest)) = raw.split_once('<') else {
            return false;
        };
        let Some(address) = rest.strip_suffix('>') else {
            return false;
        };
        let name = name.trim();
        if name.is_empty() || name.contains('@') || address.contains(['<', '>']) {
            return false;
        }
        address.trim()
    } else {
        raw.trim()
    };
    !address.contains(char::is_whitespace) && email_valid(&address.to_lowercase())
}

fn webhook_secret_valid(raw: &str) -> bool {
    raw.strip_prefix("whsec_")
        .is_some_and(|rest| Base64::decode_vec(rest).is_ok_and(|bytes| !bytes.is_empty()))
}

/// Derive the settings from an environment map and return
/// the startup log lines. The function is pure: tests feed
/// maps, production feeds the process environment. Log
/// lines name classes only, never values.
pub fn settings_from_env_map(env: &HashMap<String, String>) -> (AuthSettings, Vec<String>) {
    let get = |key: &str| {
        env.get(key)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let mut logs = Vec::new();

    let (_, registrations_invalid) = parse_registrations(get("REGISTRATIONS_ENABLED").as_deref());
    if registrations_invalid {
        logs.push(
            "error: REGISTRATIONS_ENABLED holds an invalid value; registrations are closed"
                .to_string(),
        );
    }
    let kill_switch = parse_kill_switch(get("MAIL_KILL_SWITCH").as_deref());
    if kill_switch == KillSwitch::Invalid {
        logs.push("error: MAIL_KILL_SWITCH holds an invalid value; mail requests fail".to_string());
    }

    let mut trusted_proxies = Vec::new();
    if let Some(raw) = get("TRUSTED_PROXIES") {
        for entry in raw.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            match IpNet::parse(entry) {
                Some(net) => trusted_proxies.push(net),
                None => logs.push(
                    "error: TRUSTED_PROXIES holds an invalid entry; the entry is dropped"
                        .to_string(),
                ),
            }
        }
    }

    let provider = get("MAIL_PROVIDER");
    let api_key = get("MAIL_API_KEY");
    let from = get("MAIL_FROM");
    let reply_to = get("MAIL_REPLY_TO");
    let webhook_secret = get("MAIL_WEBHOOK_SECRET");
    let hash_key = get("MAIL_HASH_KEY").filter(|v| v.chars().count() >= 16);
    let frontend_url = get("FRONTEND_URL");

    let webhook = match (&webhook_secret, &hash_key) {
        (Some(secret), Some(key)) if webhook_secret_valid(secret) => {
            Some((secret.clone(), key.clone()))
        }
        _ => None,
    };

    let mail_vars_present = [
        &provider,
        &api_key,
        &from,
        &reply_to,
        &webhook_secret,
        &get("MAIL_HASH_KEY"),
    ]
    .iter()
    .any(|v| v.is_some());

    let mail = if !mail_vars_present {
        logs.push("info: mail is not configured; the mail surface is closed".to_string());
        MailState::Closed
    } else {
        let mut bad: Vec<&'static str> = Vec::new();
        if provider.as_deref() != Some("resend") {
            bad.push("MAIL_PROVIDER");
        }
        if api_key.is_none() {
            bad.push("MAIL_API_KEY");
        }
        if !from.as_deref().is_some_and(mail_address_valid) {
            bad.push("MAIL_FROM");
        }
        if !reply_to.as_deref().is_some_and(mail_address_valid) {
            bad.push("MAIL_REPLY_TO");
        }
        if webhook_secret
            .as_deref()
            .is_some_and(|secret| !webhook_secret_valid(secret))
        {
            bad.push("MAIL_WEBHOOK_SECRET");
        }
        if hash_key.is_none() {
            bad.push("MAIL_HASH_KEY");
        }
        if !frontend_url.as_deref().is_some_and(frontend_url_valid) {
            bad.push("FRONTEND_URL");
        }
        if bad.is_empty() {
            if webhook_secret.is_none() {
                logs.push(
                    "info: mail webhook is not configured; suppressions are disabled".to_string(),
                );
            }
            MailState::Open(Box::new(MailConfig {
                api_key: api_key.unwrap_or_default(),
                from: from.unwrap_or_default(),
                reply_to: reply_to.unwrap_or_default(),
                hash_key: hash_key.clone().unwrap_or_default(),
                frontend_url: frontend_url
                    .unwrap_or_default()
                    .trim_end_matches('/')
                    .to_string(),
            }))
        } else {
            logs.push(format!(
                "error: mail configuration is partial or invalid ({}); the mail surface is closed",
                bad.join(", ")
            ));
            MailState::Partial(bad)
        }
    };

    let settings = AuthSettings {
        mail,
        kill_switch,
        registrations_override: None,
        trusted_proxies,
        webhook,
        hash_key,
    };
    (settings, logs)
}

/// The environment keys the settings derivation reads.
pub const ENV_KEYS: [&str; 10] = [
    "MAIL_PROVIDER",
    "MAIL_API_KEY",
    "MAIL_FROM",
    "MAIL_REPLY_TO",
    "MAIL_WEBHOOK_SECRET",
    "MAIL_HASH_KEY",
    "FRONTEND_URL",
    "MAIL_KILL_SWITCH",
    "REGISTRATIONS_ENABLED",
    "TRUSTED_PROXIES",
];

// ---------- address and password rules ----------

/// Normalize an address: trim and lowercase, nothing else.
pub fn normalize_email(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// Validate a normalized address.
pub fn email_valid(email: &str) -> bool {
    if email.chars().count() > 254 || email.contains(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || local.chars().count() > 64
        || domain.contains('@')
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
    {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    if labels
        .iter()
        .any(|label| label.is_empty() || label.starts_with('-') || label.ends_with('-'))
    {
        return false;
    }
    let tld = labels[labels.len() - 1];
    tld.chars().count() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
}

/// The password policy: 12 to 128 runes, different from
/// the email local part, case-insensitive. No composition
/// rule applies.
pub fn password_valid(password: &str, email: &str) -> bool {
    let runes = password.chars().count();
    if !(12..=128).contains(&runes) {
        return false;
    }
    let local = email.split('@').next().unwrap_or("");
    !password.eq_ignore_ascii_case(local)
}

// ---------- hashing and tokens ----------

fn argon2() -> argon2::Argon2<'static> {
    let params = argon2::Params::new(19456, 2, 1, Some(32)).expect("fixed argon2 parameters");
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
}

/// Hash a password to a PHC string: Argon2id with the
/// OWASP minimum parameters, a 16-byte salt, and a 32-byte
/// key. The call is CPU-bound; async callers run it off
/// the runtime threads under the hash semaphore.
pub fn hash_password(password: &str) -> Result<String, String> {
    use argon2::PasswordHasher;
    let mut salt = [0u8; 16];
    rand::fill(&mut salt[..]);
    argon2()
        .hash_password_with_salt(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|err| err.to_string())
}

/// Compare a password with a PHC hash. The parameters come
/// from the hash string itself.
pub fn verify_password(password: &str, phc: &str) -> bool {
    use argon2::PasswordVerifier;
    argon2::Argon2::default()
        .verify_password(password.as_bytes(), phc)
        .is_ok()
}

/// The SHA-256 hash of a token, hex encoded. Only the
/// hash reaches the database.
pub fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A fresh opaque token: 32 random bytes, base64url
/// without padding.
pub fn random_token() -> String {
    let mut buf = [0u8; 32];
    rand::fill(&mut buf[..]);
    Base64UrlUnpadded::encode_string(&buf)
}

fn hmac_hex(key: &str, message: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("hmac accepts any key");
    mac.update(message.as_bytes());
    hex(&mac.finalize().into_bytes())
}

/// The ledger key of an address: HMAC-SHA256 under the
/// stable hash key, never the address in clear. When no
/// hash key is configured the login cap still needs a
/// key, so the fallback is an HMAC under the random
/// per-process key the application generated at
/// construction; an unsalted hash would let anyone with
/// the attempt table test addresses offline. Ledger and
/// suppression keys exist only with mail configured,
/// where the hash key is always present. Caps keyed
/// under the fallback reset on restart.
pub fn address_key(app: &App, email: &str) -> String {
    match &app.auth.hash_key {
        Some(key) => hmac_hex(key, email),
        None => hmac_hex(
            &app.fallback_hash_key,
            &format!("praeludium-login-address-key\0{email}"),
        ),
    }
}

/// The ledger key of a client address, under the same
/// rule as the address key. No clear client address
/// reaches the ledger or the attempt table.
pub fn ip_key(app: &App, ip: IpAddr) -> String {
    match &app.auth.hash_key {
        Some(key) => hmac_hex(key, &ip.to_string()),
        None => hmac_hex(
            &app.fallback_hash_key,
            &format!("praeludium-login-ip-key\0{ip}"),
        ),
    }
}

/// Format a timestamp for storage. Every stored timestamp
/// uses this form, so text comparison is time comparison.
pub fn ts(time: DateTime<Utc>) -> String {
    time.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

// ---------- mail sending ----------

/// One outgoing authentication email.
#[derive(Debug, Clone)]
pub struct MailMessage {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub html: String,
    /// The purpose tag: `verify` or `reset`. The tag
    /// carries no address.
    pub tag: &'static str,
    pub idempotency_key: String,
}

/// The mail sender behind a trait, so tests record sends
/// without a network.
pub trait MailSender: Send + Sync {
    fn send<'a>(
        &'a self,
        message: MailMessage,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;
}

/// The sender when mail is unconfigured. The mail gate
/// answers before any send, so this sender never runs in
/// production flow; it exists so the state has no hole.
pub struct NoopMailer;

impl MailSender for NoopMailer {
    fn send<'a>(
        &'a self,
        _message: MailMessage,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async { Err("mail is not configured".to_string()) })
    }
}

/// The Resend sender: one POST per email, a 15-second
/// timeout, an idempotency key, and a purpose tag.
pub struct ResendMailer {
    client: reqwest::Client,
    api_key: String,
    from: String,
    reply_to: String,
    base_url: String,
}

impl ResendMailer {
    pub fn new(config: &MailConfig) -> ResendMailer {
        ResendMailer::with_base_url(config, "https://api.resend.com".to_string())
    }

    pub(crate) fn with_base_url(config: &MailConfig, base_url: String) -> ResendMailer {
        ResendMailer {
            client: reqwest::Client::new(),
            api_key: config.api_key.clone(),
            from: config.from.clone(),
            reply_to: config.reply_to.clone(),
            base_url,
        }
    }
}

impl MailSender for ResendMailer {
    fn send<'a>(
        &'a self,
        message: MailMessage,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "from": self.from,
                "to": [message.to],
                "reply_to": self.reply_to,
                "subject": message.subject,
                "text": message.text,
                "html": message.html,
                "tags": [{"name": "purpose", "value": message.tag}],
            });
            let response = self
                .client
                .post(format!("{}/emails", self.base_url))
                .bearer_auth(&self.api_key)
                .header("Idempotency-Key", &message.idempotency_key)
                .timeout(std::time::Duration::from_secs(15))
                .json(&body)
                .send()
                .await
                .map_err(|err| format!("mail provider request failed: {err}"))?;
            if response.status().is_success() {
                Ok(())
            } else {
                Err(format!(
                    "mail provider answered status {}",
                    response.status().as_u16()
                ))
            }
        })
    }
}

// ---------- email templates ----------

/// Render one authentication email in a language: subject,
/// text, and HTML. The copy is fixed text with no
/// user-supplied content: the link, the expiry, and an
/// ignore-this-email line. English is the fallback.
pub fn email_template(lang: &str, purpose: &str, link: &str) -> (String, String, String) {
    let (subject, intro, expiry, ignore) = match (lang, purpose) {
        ("it", "reset") => (
            "Reimposta la password",
            "Apri questo link per scegliere una nuova password:",
            "Il link scade tra 60 minuti.",
            "Se non hai richiesto questa email, ignorala.",
        ),
        ("it", _) => (
            "Conferma il tuo account",
            "Apri questo link per confermare il tuo account:",
            "Il link scade tra 24 ore.",
            "Se non hai richiesto questa email, ignorala.",
        ),
        ("de", "reset") => (
            "Passwort zurücksetzen",
            "Öffne diesen Link, um ein neues Passwort zu wählen:",
            "Der Link läuft in 60 Minuten ab.",
            "Wenn du diese E-Mail nicht angefordert hast, ignoriere sie.",
        ),
        ("de", _) => (
            "Bestätige dein Konto",
            "Öffne diesen Link, um dein Konto zu bestätigen:",
            "Der Link läuft in 24 Stunden ab.",
            "Wenn du diese E-Mail nicht angefordert hast, ignoriere sie.",
        ),
        ("fr", "reset") => (
            "Réinitialise ton mot de passe",
            "Ouvre ce lien pour choisir un nouveau mot de passe :",
            "Le lien expire dans 60 minutes.",
            "Si tu n'as pas demandé cet e-mail, ignore-le.",
        ),
        ("fr", _) => (
            "Confirme ton compte",
            "Ouvre ce lien pour confirmer ton compte :",
            "Le lien expire dans 24 heures.",
            "Si tu n'as pas demandé cet e-mail, ignore-le.",
        ),
        ("es", "reset") => (
            "Restablece tu contraseña",
            "Abre este enlace para elegir una contraseña nueva:",
            "El enlace caduca en 60 minutos.",
            "Si no pediste este correo, ignóralo.",
        ),
        ("es", _) => (
            "Confirma tu cuenta",
            "Abre este enlace para confirmar tu cuenta:",
            "El enlace caduca en 24 horas.",
            "Si no pediste este correo, ignóralo.",
        ),
        ("pt", "reset") => (
            "Redefine a tua palavra-passe",
            "Abre esta ligação para escolheres uma palavra-passe nova:",
            "A ligação expira dentro de 60 minutos.",
            "Se não pediste este e-mail, ignora-o.",
        ),
        ("pt", _) => (
            "Confirma a tua conta",
            "Abre esta ligação para confirmares a tua conta:",
            "A ligação expira dentro de 24 horas.",
            "Se não pediste este e-mail, ignora-o.",
        ),
        (_, "reset") => (
            "Reset your password",
            "Open this link to choose a new password:",
            "The link expires in 60 minutes.",
            "If you did not request this email, ignore it.",
        ),
        _ => (
            "Confirm your account",
            "Open this link to confirm your account:",
            "The link expires in 24 hours.",
            "If you did not request this email, ignore it.",
        ),
    };
    let text = format!("{intro}\n\n{link}\n\n{expiry}\n{ignore}\n");
    let html =
        format!("<p>{intro}</p><p><a href=\"{link}\">{link}</a></p><p>{expiry}</p><p>{ignore}</p>");
    (subject.to_string(), text, html)
}

// ---------- session user ----------

/// One selected instrument of a user.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq)]
pub struct InstrumentRef {
    pub id: i64,
    pub name: String,
}

/// The session user, resolved by the guard middleware and
/// handed to handlers through request extensions.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: i64,
    pub email: String,
    pub email_verified: bool,
    pub instruments: Vec<InstrumentRef>,
    pub session_token_hash: String,
}

impl AuthUser {
    pub fn profile_complete(&self) -> bool {
        !self.instruments.is_empty()
    }
}

/// The client address of a request, after the trusted
/// proxy rule. The guard middleware inserts it.
#[derive(Debug, Clone, Copy)]
pub struct ClientIp(pub IpAddr);

fn user_instruments(db: &rusqlite::Connection, user_id: i64) -> Vec<InstrumentRef> {
    let Ok(mut stmt) = db.prepare(
        "SELECT i.id, i.name FROM user_instruments ui
         JOIN instruments i ON i.id = ui.instrument_id
         WHERE ui.user_id = ? ORDER BY i.id",
    ) else {
        return Vec::new();
    };
    stmt.query_map([user_id], |row| {
        Ok(InstrumentRef {
            id: row.get(0)?,
            name: row.get(1)?,
        })
    })
    .map(|rows| rows.filter_map(Result::ok).collect())
    .unwrap_or_default()
}

/// Resolve the session cookie to a user. An expired
/// session row deletes opportunistically and resolves to
/// no session.
pub fn resolve_session(app: &App, headers: &HeaderMap) -> Option<AuthUser> {
    let token = cookie_value(headers, SESSION_COOKIE)?;
    if token.is_empty() {
        return None;
    }
    let hash = token_hash(&token);
    let db = app.conn();
    let row: Option<(i64, Option<String>, Option<String>, String)> = db
        .query_row(
            "SELECT u.id, u.email, u.email_verified_at, ls.expires_at
             FROM login_sessions ls JOIN users u ON u.id = ls.user_id
             WHERE ls.token_hash = ?",
            [&hash],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .ok();
    let (user_id, email, verified_at, expires_at) = row?;
    if expires_at <= ts(app.now()) {
        let _ = db.execute("DELETE FROM login_sessions WHERE token_hash = ?", [&hash]);
        return None;
    }
    Some(AuthUser {
        user_id,
        email: email.unwrap_or_default(),
        email_verified: verified_at.is_some(),
        instruments: user_instruments(&db, user_id),
        session_token_hash: hash,
    })
}

/// The client address for rate limits: the forwarded
/// header counts only when the direct peer sits in the
/// trusted proxies. The chain walks right to left,
/// skipping trusted hops; the first untrusted entry is
/// the client, because every entry to its left is
/// whatever that client claimed. When every entry is
/// trusted the leftmost entry is the client. An invalid
/// entry on the trusted side of the walk fails safe to
/// the peer address. Without a peer (in-process tests)
/// the loopback address stands in.
pub fn client_ip(settings: &AuthSettings, headers: &HeaderMap, peer: Option<SocketAddr>) -> IpAddr {
    let peer_ip = peer
        .map(|addr| addr.ip())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]));
    let trusted = |ip: IpAddr| settings.trusted_proxies.iter().any(|net| net.contains(ip));
    if !trusted(peer_ip) {
        return peer_ip;
    }
    let Some(forwarded) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) else {
        return peer_ip;
    };
    let mut leftmost = None;
    for entry in forwarded.rsplit(',') {
        let Ok(ip) = entry.trim().parse::<IpAddr>() else {
            eprintln!("auth: invalid x-forwarded-for entry; the peer address stands");
            return peer_ip;
        };
        leftmost = Some(ip);
        if !trusted(ip) {
            return ip;
        }
    }
    leftmost.unwrap_or(peer_ip)
}

/// The origin check: the Origin header is required on
/// mutating API routes, and its host must equal the Host
/// header. A missing Origin or Host fails the check.
pub fn origin_ok(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Some((scheme, authority)) = origin.split_once("://") else {
        return false;
    };
    if scheme != "http" && scheme != "https" {
        return false;
    }
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    if authority.contains('/') || authority.contains('@') {
        return false;
    }
    authority.eq_ignore_ascii_case(host.trim())
}

fn unauthorized(lang: &str) -> Response {
    crate::api::error_response(OpError::new(
        lang,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
        "err.unauthorized",
        &[],
    ))
}

/// The API guard: origin check on mutating routes (the
/// webhook is exempt; its signature is the defense),
/// session resolution, the 401 and profile-incomplete 403
/// gates, and `Cache-Control: no-store` on auth answers.
pub async fn api_guard(State(app): State<Shared>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let lang = req_lang(req.headers());
    let peer = req
        .extensions()
        .get::<axum::extract::ConnectInfo<SocketAddr>>()
        .map(|info| info.0);
    let ip = client_ip(&app.auth, req.headers(), peer);
    req.extensions_mut().insert(ClientIp(ip));

    let mutating = matches!(
        *req.method(),
        axum::http::Method::POST
            | axum::http::Method::PUT
            | axum::http::Method::PATCH
            | axum::http::Method::DELETE
    );
    let auth_path = path.starts_with("/api/auth/") || path == "/api/instruments";
    let finish = |mut response: Response| {
        if auth_path {
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
        }
        response
    };
    if mutating && path != "/api/auth/email/webhook" && !origin_ok(req.headers()) {
        return finish(crate::api::error_response(OpError::new(
            &lang,
            StatusCode::FORBIDDEN,
            "origin_forbidden",
            "err.origin_forbidden",
            &[],
        )));
    }

    let user = resolve_session(&app, req.headers());
    let public = matches!(
        path.as_str(),
        "/api/auth/config"
            | "/api/auth/register"
            | "/api/auth/resend"
            | "/api/auth/verify"
            | "/api/auth/login"
            | "/api/auth/logout"
            | "/api/auth/password/reset"
            | "/api/auth/password/reset/confirm"
            | "/api/auth/email/webhook"
    );
    let session_only = matches!(
        path.as_str(),
        "/api/auth/me"
            | "/api/instruments"
            | "/api/auth/profile/instruments"
            | "/api/auth/password"
    );
    if !public {
        match &user {
            None => return finish(unauthorized(&lang)),
            Some(user) if !session_only && !user.profile_complete() => {
                return finish(crate::api::error_response(OpError::new(
                    &lang,
                    StatusCode::FORBIDDEN,
                    "profile_incomplete",
                    "err.profile_incomplete",
                    &[],
                )));
            }
            Some(_) => {}
        }
    }
    if let Some(user) = user {
        req.extensions_mut().insert(user);
    }
    finish(next.run(req).await)
}

// ---------- wire types ----------

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthConfig {
    pub email_auth_enabled: bool,
    pub registrations_enabled: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    pub email: String,
    pub email_verified: bool,
    pub instruments: Vec<InstrumentRef>,
    pub profile_complete: bool,
}

impl From<&AuthUser> for Me {
    fn from(user: &AuthUser) -> Me {
        Me {
            email: user.email.clone(),
            email_verified: user.email_verified,
            profile_complete: user.profile_complete(),
            instruments: user.instruments.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Message {
    pub message: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VerifyResult {
    /// `verified` or `already_registered`.
    pub status: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterInput {
    pub email: String,
    pub password: String,
    pub language: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct EmailInput {
    pub email: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TokenInput {
    pub token: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginInput {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResetConfirmInput {
    pub token: String,
    pub password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PasswordChangeInput {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ProfileInstrumentsInput {
    pub instrument_ids: Vec<i64>,
}

fn json_ok<T: Serialize>(value: &T) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string()),
        ))
        .unwrap()
}

fn error(lang: &str, status: StatusCode, code: &'static str, key: &'static str) -> Response {
    crate::api::error_response(OpError::new(lang, status, code, key, &[]))
}

/// The 500 answer for a failed write. A handler never
/// answers success for a write that did not land.
fn internal(lang: &str) -> Response {
    error(
        lang,
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "err.internal",
    )
}

fn generic_message(lang: &str) -> Response {
    json_ok(&Message {
        message: crate::i18n::tr(lang, "auth.generic_message", &[]),
    })
}

async fn read_json<T: serde::de::DeserializeOwned>(req: Request) -> Option<(HeaderMap, T)> {
    let (parts, body) = req.into_parts();
    let bytes = axum::body::to_bytes(body, 1 << 20).await.ok()?;
    let value = serde_json::from_slice(&bytes).ok()?;
    Some((parts.headers, value))
}

async fn hash_async(app: &App, password: String) -> Result<String, Response> {
    let permit = app.hash_sem.clone().acquire_owned().await.map_err(|_| {
        error(
            "en",
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "err.internal",
        )
    })?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        hash_password(&password)
    })
    .await
    .map_err(|_| {
        error(
            "en",
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "err.internal",
        )
    })?
    .map_err(|_| {
        error(
            "en",
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "err.internal",
        )
    })
}

async fn verify_async(app: &App, password: String, phc: String) -> bool {
    let Ok(permit) = app.hash_sem.clone().acquire_owned().await else {
        return false;
    };
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        verify_password(&password, &phc)
    })
    .await
    .unwrap_or(false)
}

/// The mail gate shared by register, resend, and reset
/// request. Returns the configuration, or the gate answer:
/// 404 when the surface is closed, 500 when the kill
/// switch holds an invalid value.
fn mail_gate<'a>(app: &'a App, lang: &str) -> Result<&'a MailConfig, Response> {
    let Some(config) = app.auth.mail_config() else {
        return Err(error(
            lang,
            StatusCode::NOT_FOUND,
            "mail_unavailable",
            "err.mail_unavailable",
        ));
    };
    if app.auth.kill_switch == KillSwitch::Invalid {
        return Err(error(
            lang,
            StatusCode::INTERNAL_SERVER_ERROR,
            "mail_not_configured",
            "err.mail_not_configured",
        ));
    }
    Ok(config)
}

// ---------- send core ----------

struct PreparedSend {
    message: MailMessage,
    ledger_id: i64,
    token_id: i64,
}

/// The pending-registration write a send carries:
/// registration replaces the pending row, a resend
/// extends its expiry so the fresh 24-hour link never
/// outlives the pending row, a reset writes nothing.
enum PendingWrite<'a> {
    Replace(&'a str, &'a str),
    Extend,
    None,
}

/// Delete expired pending registrations. Register and
/// resend call this opportunistically, so dead rows do
/// not accumulate between the sends that clean tokens
/// and ledger rows.
fn cleanup_expired_pending(app: &App) {
    let db = app.conn();
    let _ = db.execute(
        "DELETE FROM pending_registrations WHERE expires_at <= ?",
        [ts(app.now())],
    );
}

fn count_since(db: &rusqlite::Connection, sql: &str, params: &[&dyn rusqlite::ToSql]) -> i64 {
    db.query_row(sql, params, |row| row.get(0)).unwrap_or(0)
}

/// The send caps: a 15-minute cooldown per address across
/// purposes, 3 per address per day, 5 per client address
/// per hour, 20 per client address per day, 100 per day
/// in total. Day and hour windows roll.
fn caps_ok(db: &rusqlite::Connection, addr_key: &str, ip_key: &str, now: DateTime<Utc>) -> bool {
    let cooldown = ts(now - Duration::minutes(15));
    let hour = ts(now - Duration::hours(1));
    let day = ts(now - Duration::hours(24));
    count_since(
        db,
        "SELECT COUNT(*) FROM email_send_ledger WHERE address_key = ? AND sent_at > ?",
        &[&addr_key, &cooldown],
    ) == 0
        && count_since(
            db,
            "SELECT COUNT(*) FROM email_send_ledger WHERE address_key = ? AND sent_at > ?",
            &[&addr_key, &day],
        ) < 3
        && count_since(
            db,
            "SELECT COUNT(*) FROM email_send_ledger WHERE ip_key = ? AND sent_at > ?",
            &[&ip_key, &hour],
        ) < 5
        && count_since(
            db,
            "SELECT COUNT(*) FROM email_send_ledger WHERE ip_key = ? AND sent_at > ?",
            &[&ip_key, &day],
        ) < 20
        && count_since(
            db,
            "SELECT COUNT(*) FROM email_send_ledger WHERE sent_at > ?",
            &[&day],
        ) < 100
}

/// Prepare one authentication email under the database
/// lock: suppression and cap checks, the eligibility
/// check of the caller, the optional pending write, the
/// token (earlier tokens for the address and purpose die,
/// so one live link exists per purpose), and the ledger
/// reservation. `None` is the generic answer: nothing was
/// written. The reservation commits before the provider
/// call, which `spawn_delivery` makes after the lock
/// drops and after the generic answer is on its way.
#[allow(clippy::too_many_arguments)]
fn prepare_send(
    app: &App,
    config: &MailConfig,
    email: &str,
    purpose: &'static str,
    language: &str,
    ip: IpAddr,
    pending: PendingWrite<'_>,
    eligible: impl FnOnce(&rusqlite::Connection) -> bool,
) -> Option<PreparedSend> {
    let now = app.now();
    let addr_key = address_key(app, email);
    let client_key = ip_key(app, ip);
    let db = app.conn();
    let _ = db.execute(
        "DELETE FROM email_send_ledger WHERE sent_at < ?",
        [ts(now - Duration::days(30))],
    );
    let _ = db.execute("DELETE FROM email_tokens WHERE expires_at < ?", [ts(now)]);
    let suppressed: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM email_suppressions WHERE address_key = ?",
            [&addr_key],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if suppressed > 0 || !caps_ok(&db, &addr_key, &client_key, now) || !eligible(&db) {
        return None;
    }
    match pending {
        PendingWrite::Replace(password_hash, pending_language) => {
            let expires = ts(now + Duration::days(7));
            db.execute(
                "INSERT INTO pending_registrations(email, password_hash, language, created_at, expires_at)
                 VALUES(?, ?, ?, ?, ?)
                 ON CONFLICT(email) DO UPDATE SET password_hash = excluded.password_hash,
                    language = excluded.language, expires_at = excluded.expires_at",
                rusqlite::params![email, password_hash, pending_language, ts(now), expires],
            )
            .ok()?;
        }
        PendingWrite::Extend => {
            // The resend extends the pending expiry to
            // seven days from the resend: the emailed
            // link promises 24 hours, and the pending
            // row must outlive it.
            let updated = db.execute(
                "UPDATE pending_registrations SET expires_at = ?
                 WHERE email = ? AND expires_at > ?",
                rusqlite::params![ts(now + Duration::days(7)), email, ts(now)],
            );
            if !matches!(updated, Ok(1)) {
                return None;
            }
        }
        PendingWrite::None => {}
    }
    db.execute(
        "DELETE FROM email_tokens WHERE email = ? AND purpose = ? AND used_at IS NULL",
        rusqlite::params![email, purpose],
    )
    .ok()?;
    let token = random_token();
    let token_ttl = if purpose == "verify" {
        Duration::hours(24)
    } else {
        Duration::minutes(60)
    };
    db.execute(
        "INSERT INTO email_tokens(email, purpose, token_hash, created_at, expires_at)
         VALUES(?, ?, ?, ?, ?)",
        rusqlite::params![
            email,
            purpose,
            token_hash(&token),
            ts(now),
            ts(now + token_ttl)
        ],
    )
    .ok()?;
    let token_id = db.last_insert_rowid();
    db.execute(
        "INSERT INTO email_send_ledger(address_key, ip_key, sent_at) VALUES(?, ?, ?)",
        rusqlite::params![addr_key, client_key, ts(now)],
    )
    .ok()?;
    let ledger_id = db.last_insert_rowid();
    let page = if purpose == "verify" {
        "verify"
    } else {
        "reset"
    };
    let link = format!("{}/auth/{page}#token={token}", config.frontend_url);
    let (subject, text, html) = email_template(language, purpose, &link);
    Some(PreparedSend {
        message: MailMessage {
            to: email.to_string(),
            subject,
            text,
            html,
            tag: purpose,
            idempotency_key: format!("{purpose}-{token_id}"),
        },
        ledger_id,
        token_id,
    })
}

/// Send a prepared email in a spawned task. The generic
/// answer never waits for the provider: an eligible
/// address and an ineligible one answer in the same
/// time, so response timing separates no address class
/// (FR-029). The reservation already committed in
/// `prepare_send`, so caps and the one-live-link rule
/// hold before the send starts. A provider error
/// deletes the ledger row and kills the token inside
/// the spawned task; a pending registration stays, so a
/// new-link request can retry.
fn spawn_delivery(app: Shared, prepared: Option<PreparedSend>) {
    let Some(prepared) = prepared else {
        return;
    };
    tokio::spawn(async move {
        if let Err(err) = app.mailer.send(prepared.message).await {
            eprintln!("auth mail send failed: {err}");
            let db = app.conn();
            let _ = db.execute(
                "DELETE FROM email_send_ledger WHERE id = ?",
                [prepared.ledger_id],
            );
            let _ = db.execute("DELETE FROM email_tokens WHERE id = ?", [prepared.token_id]);
        }
    });
}

fn supported_language(raw: Option<&str>) -> String {
    match raw {
        Some(lang) if crate::i18n::lang_supported(lang) => lang.to_string(),
        _ => "en".to_string(),
    }
}

// ---------- handlers ----------

/// Public authentication configuration: exactly two
/// booleans.
#[utoipa::path(get, path = "/api/auth/config", responses(
    (status = 200, body = AuthConfig),
))]
pub async fn get_config(State(app): State<Shared>) -> Response {
    json_ok(&AuthConfig {
        email_auth_enabled: app.auth.email_auth_enabled(),
        registrations_enabled: app.auth.registrations_enabled(),
    })
}

/// The session state of the current user.
#[utoipa::path(get, path = "/api/auth/me", responses(
    (status = 200, body = Me),
    (status = 401, body = crate::api::ErrorBody),
))]
pub async fn get_me(
    State(app): State<Shared>,
    headers: HeaderMap,
    user: Option<axum::extract::Extension<AuthUser>>,
) -> Response {
    match user {
        Some(axum::extract::Extension(user)) => json_ok(&Me::from(&user)),
        None => {
            let _ = &app;
            unauthorized(&req_lang(&headers))
        }
    }
}

/// Register a pending account and send the confirmation
/// email. The answer is generic for every address class.
#[utoipa::path(post, path = "/api/auth/register", request_body = RegisterInput, responses(
    (status = 200, body = Message),
    (status = 400, body = crate::api::ErrorBody),
    (status = 403, body = crate::api::ErrorBody),
    (status = 404, body = crate::api::ErrorBody),
    (status = 500, body = crate::api::ErrorBody),
))]
pub async fn post_register(
    State(app): State<Shared>,
    axum::extract::Extension(client): axum::extract::Extension<ClientIp>,
    req: Request,
) -> Response {
    let lang = req_lang(req.headers());
    if !app.auth.registrations_enabled() {
        return error(
            &lang,
            StatusCode::FORBIDDEN,
            "registrations_disabled",
            "err.registrations_disabled",
        );
    }
    let config = match mail_gate(&app, &lang) {
        Ok(config) => config.clone(),
        Err(response) => return response,
    };
    cleanup_expired_pending(&app);
    let Some((_, input)) = read_json::<RegisterInput>(req).await else {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_body",
            "err.invalid_body",
        );
    };
    let email = normalize_email(&input.email);
    if !email_valid(&email) {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_email",
            "err.invalid_email",
        );
    }
    if !password_valid(&input.password, &email) {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "weak_password",
            "err.weak_password",
        );
    }
    let language = supported_language(input.language.as_deref());
    // The password hashes before any address lookup, so
    // timing separates no address class.
    let password_hash = match hash_async(&app, input.password).await {
        Ok(hash) => hash,
        Err(response) => return response,
    };
    if app.auth.kill_switch == KillSwitch::On {
        return generic_message(&language);
    }
    let lookup_email = email.clone();
    let prepared = prepare_send(
        &app,
        &config,
        &email,
        "verify",
        &language,
        client.0,
        PendingWrite::Replace(&password_hash, &language),
        |db| {
            // An existing account, a case-only duplicate
            // included, refuses silently.
            db.query_row(
                "SELECT COUNT(*) FROM users WHERE lower(email) = ?",
                [&lookup_email],
                |row| row.get::<_, i64>(0),
            )
            .unwrap_or(1)
                == 0
        },
    );
    spawn_delivery(app.clone(), prepared);
    generic_message(&language)
}

/// Request a new confirmation link. Mail goes only to a
/// live pending registration; every other case answers
/// the same generic success.
#[utoipa::path(post, path = "/api/auth/resend", request_body = EmailInput, responses(
    (status = 200, body = Message),
    (status = 400, body = crate::api::ErrorBody),
    (status = 404, body = crate::api::ErrorBody),
    (status = 500, body = crate::api::ErrorBody),
))]
pub async fn post_resend(
    State(app): State<Shared>,
    axum::extract::Extension(client): axum::extract::Extension<ClientIp>,
    req: Request,
) -> Response {
    let lang = req_lang(req.headers());
    let config = match mail_gate(&app, &lang) {
        Ok(config) => config.clone(),
        Err(response) => return response,
    };
    cleanup_expired_pending(&app);
    let Some((_, input)) = read_json::<EmailInput>(req).await else {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_body",
            "err.invalid_body",
        );
    };
    let email = normalize_email(&input.email);
    if !email_valid(&email) {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_email",
            "err.invalid_email",
        );
    }
    if app.auth.kill_switch == KillSwitch::On {
        return generic_message(&lang);
    }
    let now = ts(app.now());
    let language: Option<String> = {
        let db = app.conn();
        db.query_row(
            "SELECT language FROM pending_registrations WHERE email = ? AND expires_at > ?",
            rusqlite::params![email, now],
            |row| row.get(0),
        )
        .ok()
    };
    let Some(language) = language else {
        return generic_message(&lang);
    };
    let prepared = prepare_send(
        &app,
        &config,
        &email,
        "verify",
        &language,
        client.0,
        PendingWrite::Extend,
        |_| true,
    );
    spawn_delivery(app.clone(), prepared);
    generic_message(&lang)
}

/// Consume a confirmation token. The route is not
/// mail-gated: a pending confirmation works with
/// registrations closed and with mail unconfigured.
#[utoipa::path(post, path = "/api/auth/verify", request_body = TokenInput, responses(
    (status = 200, body = VerifyResult),
    (status = 400, body = crate::api::ErrorBody),
))]
pub async fn post_verify(State(app): State<Shared>, req: Request) -> Response {
    let lang = req_lang(req.headers());
    let invalid = || {
        error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_link",
            "err.invalid_link",
        )
    };
    let Some((_, input)) = read_json::<TokenInput>(req).await else {
        return invalid();
    };
    let now = app.now();
    let hash = token_hash(input.token.trim());
    let mut db = app.conn();
    let Ok(tx) = db.transaction() else {
        return internal(&lang);
    };
    // Every write error answers 500 and the transaction
    // rolls back on drop, so the token stays live for a
    // retry. Only a token that matches no live row is
    // the invalid-link answer.
    let consumed = tx.execute(
        "UPDATE email_tokens SET used_at = ?
         WHERE token_hash = ? AND purpose = 'verify' AND used_at IS NULL AND expires_at > ?",
        rusqlite::params![ts(now), hash, ts(now)],
    );
    match consumed {
        Ok(1) => {}
        Ok(_) => return invalid(),
        Err(_) => return internal(&lang),
    }
    let email: Option<String> = match tx.query_row(
        "SELECT email FROM email_tokens WHERE token_hash = ?",
        [&hash],
        |row| row.get(0),
    ) {
        Ok(email) => Some(email),
        Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(_) => return internal(&lang),
    };
    let Some(email) = email else {
        return invalid();
    };
    let existing: i64 = match tx.query_row(
        "SELECT COUNT(*) FROM users WHERE lower(email) = ?",
        [&email],
        |row| row.get(0),
    ) {
        Ok(count) => count,
        Err(_) => return internal(&lang),
    };
    if existing > 0 {
        // The address gained an account in the meantime:
        // the pending row dies and its password never
        // applies.
        if tx
            .execute(
                "DELETE FROM pending_registrations WHERE email = ?",
                [&email],
            )
            .is_err()
            || tx.commit().is_err()
        {
            return internal(&lang);
        }
        return json_ok(&VerifyResult {
            status: "already_registered".to_string(),
        });
    }
    let pending: Option<(String, String)> = match tx.query_row(
        "SELECT password_hash, language FROM pending_registrations
         WHERE email = ? AND expires_at > ?",
        rusqlite::params![email, ts(now)],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ) {
        Ok(pending) => Some(pending),
        Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(_) => return internal(&lang),
    };
    let Some((password_hash, language)) = pending else {
        return invalid();
    };
    if tx
        .execute(
            "INSERT INTO users(name, email, password_hash, email_verified_at, language, created_at)
             VALUES('', ?, ?, ?, ?, ?)",
            rusqlite::params![email, password_hash, ts(now), language, ts(now)],
        )
        .is_err()
        || tx
            .execute(
                "DELETE FROM pending_registrations WHERE email = ?",
                [&email],
            )
            .is_err()
        || tx.commit().is_err()
    {
        return internal(&lang);
    }
    json_ok(&VerifyResult {
        status: "verified".to_string(),
    })
}

/// Log in with email and password. Every failure answers
/// the same generic 401 after exactly one comparison.
#[utoipa::path(post, path = "/api/auth/login", request_body = LoginInput, responses(
    (status = 200, body = Me),
    (status = 401, body = crate::api::ErrorBody),
))]
pub async fn post_login(
    State(app): State<Shared>,
    axum::extract::Extension(client): axum::extract::Extension<ClientIp>,
    req: Request,
) -> Response {
    let lang = req_lang(req.headers());
    let (email, password, old_session) = match read_json::<LoginInput>(req).await {
        Some((headers, input)) => (
            normalize_email(&input.email),
            input.password,
            cookie_value(&headers, SESSION_COOKIE),
        ),
        None => (String::new(), String::new(), None),
    };
    let now = app.now();
    let addr_key = address_key(&app, &email);
    let client_key = ip_key(&app, client.0);
    let (prior, user) = {
        let db = app.conn();
        let _ = db.execute(
            "DELETE FROM auth_attempts WHERE attempted_at < ?",
            [ts(now - Duration::hours(24))],
        );
        let prior: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM auth_attempts
                 WHERE address_key = ? AND ip_key = ? AND attempted_at > ?",
                rusqlite::params![addr_key, client_key, ts(now - Duration::minutes(15))],
                |row| row.get(0),
            )
            .unwrap_or(0);
        let _ = db.execute(
            "INSERT INTO auth_attempts(address_key, ip_key, attempted_at) VALUES(?, ?, ?)",
            rusqlite::params![addr_key, client_key, ts(now)],
        );
        let user: Option<(i64, String, String)> = if email_valid(&email) {
            db.query_row(
                "SELECT id, email, password_hash FROM users
                 WHERE lower(email) = ? AND email_verified_at IS NOT NULL
                   AND password_hash IS NOT NULL",
                [&email],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .ok()
        } else {
            None
        };
        (prior, user)
    };
    // Over the cap, and for every unknown, pending, or
    // malformed address, the dummy comparison runs.
    let over_cap = prior >= 10;
    let phc = match &user {
        Some((_, _, hash)) if !over_cap => hash.clone(),
        _ => DUMMY_HASH.to_string(),
    };
    let matches = verify_async(&app, password, phc).await;
    let Some((user_id, user_email, _)) = user.filter(|_| matches && !over_cap) else {
        return error(
            &lang,
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
            "err.invalid_credentials",
        );
    };
    let token = random_token();
    let instruments = {
        let mut db = app.conn();
        let Ok(tx) = db.transaction() else {
            return internal(&lang);
        };
        // Session rotation: a session cookie the request
        // already carried dies as the new session starts,
        // in the same transaction. A failed write answers
        // 500 and sets no cookie.
        if let Some(old) = &old_session
            && tx
                .execute(
                    "DELETE FROM login_sessions WHERE token_hash = ?",
                    [token_hash(old)],
                )
                .is_err()
        {
            return internal(&lang);
        }
        if tx
            .execute(
                "INSERT INTO login_sessions(token_hash, user_id, created_at, expires_at)
                 VALUES(?, ?, ?, ?)",
                rusqlite::params![
                    token_hash(&token),
                    user_id,
                    ts(now),
                    ts(now + Duration::seconds(SESSION_MAX_AGE_SEC))
                ],
            )
            .is_err()
        {
            return internal(&lang);
        }
        let instruments = user_instruments(&tx, user_id);
        if tx.commit().is_err() {
            return internal(&lang);
        }
        instruments
    };
    let me = Me {
        email: user_email,
        email_verified: true,
        profile_complete: !instruments.is_empty(),
        instruments,
    };
    let mut response = json_ok(&me);
    if let Ok(cookie) = format!(
        "{SESSION_COOKIE}={token}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age={SESSION_MAX_AGE_SEC}"
    )
    .parse()
    {
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    response
}

/// Log out: delete the session row and expire the
/// cookie. The answer is 204 with or without a session.
#[utoipa::path(post, path = "/api/auth/logout", responses(
    (status = 204),
))]
pub async fn post_logout(State(app): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(token) = cookie_value(&headers, SESSION_COOKIE) {
        let db = app.conn();
        let _ = db.execute(
            "DELETE FROM login_sessions WHERE token_hash = ?",
            [token_hash(&token)],
        );
    }
    Response::builder()
        .status(StatusCode::NO_CONTENT)
        .header(
            header::SET_COOKIE,
            format!("{SESSION_COOKIE}=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0"),
        )
        .body(Body::empty())
        .unwrap()
}

/// Request a password reset email. The answer is generic
/// for every address, a malformed one included; mail goes
/// only to a verified account.
#[utoipa::path(post, path = "/api/auth/password/reset", request_body = EmailInput, responses(
    (status = 200, body = Message),
    (status = 404, body = crate::api::ErrorBody),
    (status = 500, body = crate::api::ErrorBody),
))]
pub async fn post_password_reset(
    State(app): State<Shared>,
    axum::extract::Extension(client): axum::extract::Extension<ClientIp>,
    req: Request,
) -> Response {
    let lang = req_lang(req.headers());
    let config = match mail_gate(&app, &lang) {
        Ok(config) => config.clone(),
        Err(response) => return response,
    };
    let email = match read_json::<EmailInput>(req).await {
        Some((_, input)) => normalize_email(&input.email),
        None => return generic_message(&lang),
    };
    if !email_valid(&email) || app.auth.kill_switch == KillSwitch::On {
        return generic_message(&lang);
    }
    let language: Option<String> = {
        let db = app.conn();
        db.query_row(
            "SELECT language FROM users
             WHERE lower(email) = ? AND email_verified_at IS NOT NULL
               AND password_hash IS NOT NULL",
            [&email],
            |row| row.get(0),
        )
        .ok()
    };
    let Some(language) = language else {
        return generic_message(&lang);
    };
    let prepared = prepare_send(
        &app,
        &config,
        &email,
        "reset",
        &language,
        client.0,
        PendingWrite::None,
        |_| true,
    );
    spawn_delivery(app.clone(), prepared);
    generic_message(&lang)
}

/// Confirm a password reset. The new password validates
/// before the token consumes, so a weak password answers
/// 400 and the token stays live. Consumption revokes
/// every session; no automatic login follows.
#[utoipa::path(post, path = "/api/auth/password/reset/confirm", request_body = ResetConfirmInput, responses(
    (status = 200, body = Message),
    (status = 400, body = crate::api::ErrorBody),
))]
pub async fn post_password_reset_confirm(State(app): State<Shared>, req: Request) -> Response {
    let lang = req_lang(req.headers());
    let invalid = || {
        error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_link",
            "err.invalid_link",
        )
    };
    let Some((_, input)) = read_json::<ResetConfirmInput>(req).await else {
        return invalid();
    };
    let now = app.now();
    let hash = token_hash(input.token.trim());
    let email: Option<String> = {
        let db = app.conn();
        db.query_row(
            "SELECT email FROM email_tokens
             WHERE token_hash = ? AND purpose = 'reset' AND used_at IS NULL AND expires_at > ?",
            rusqlite::params![hash, ts(now)],
            |row| row.get(0),
        )
        .ok()
    };
    let Some(email) = email else {
        return invalid();
    };
    if !password_valid(&input.password, &email) {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "weak_password",
            "err.weak_password",
        );
    }
    let password_hash = match hash_async(&app, input.password).await {
        Ok(hash) => hash,
        Err(response) => return response,
    };
    let mut db = app.conn();
    let Ok(tx) = db.transaction() else {
        return internal(&lang);
    };
    // Write errors answer 500 and roll back, so the
    // token stays live; only a token or account that no
    // longer matches is the invalid-link answer.
    let consumed = tx.execute(
        "UPDATE email_tokens SET used_at = ?
         WHERE token_hash = ? AND purpose = 'reset' AND used_at IS NULL AND expires_at > ?",
        rusqlite::params![ts(now), hash, ts(now)],
    );
    match consumed {
        Ok(1) => {}
        Ok(_) => return invalid(),
        Err(_) => return internal(&lang),
    }
    let updated = tx.execute(
        "UPDATE users SET password_hash = ? WHERE lower(email) = ?",
        rusqlite::params![password_hash, email],
    );
    match updated {
        Ok(1) => {}
        Ok(_) => return invalid(),
        Err(_) => return internal(&lang),
    }
    if tx
        .execute(
            "DELETE FROM login_sessions WHERE user_id IN
             (SELECT id FROM users WHERE lower(email) = ?)",
            [&email],
        )
        .is_err()
        || tx.commit().is_err()
    {
        return internal(&lang);
    }
    json_ok(&Message {
        message: crate::i18n::tr(&lang, "auth.password_changed", &[]),
    })
}

/// Change the password with the current password. Every
/// other session revokes; the current one stays. The
/// route works with an incomplete profile.
#[utoipa::path(post, path = "/api/auth/password", request_body = PasswordChangeInput, responses(
    (status = 200, body = Message),
    (status = 400, body = crate::api::ErrorBody),
    (status = 401, body = crate::api::ErrorBody),
))]
pub async fn post_password_change(
    State(app): State<Shared>,
    user: Option<axum::extract::Extension<AuthUser>>,
    req: Request,
) -> Response {
    let lang = req_lang(req.headers());
    let Some(axum::extract::Extension(user)) = user else {
        return unauthorized(&lang);
    };
    let Some((_, input)) = read_json::<PasswordChangeInput>(req).await else {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_body",
            "err.invalid_body",
        );
    };
    if !password_valid(&input.new_password, &user.email) {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "weak_password",
            "err.weak_password",
        );
    }
    let current_hash: Option<String> = {
        let db = app.conn();
        db.query_row(
            "SELECT password_hash FROM users WHERE id = ?",
            [user.user_id],
            |row| row.get(0),
        )
        .ok()
        .flatten()
    };
    let phc = current_hash.unwrap_or_else(|| DUMMY_HASH.to_string());
    if !verify_async(&app, input.current_password, phc).await {
        return error(
            &lang,
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
            "err.invalid_credentials",
        );
    }
    let password_hash = match hash_async(&app, input.new_password).await {
        Ok(hash) => hash,
        Err(response) => return response,
    };
    // The password update and the revocation of the
    // other sessions land in one transaction; a failed
    // write answers 500, never a success that did not
    // happen.
    let mut db = app.conn();
    let Ok(tx) = db.transaction() else {
        return internal(&lang);
    };
    let updated = tx.execute(
        "UPDATE users SET password_hash = ? WHERE id = ?",
        rusqlite::params![password_hash, user.user_id],
    );
    if !matches!(updated, Ok(1))
        || tx
            .execute(
                "DELETE FROM login_sessions WHERE user_id = ? AND token_hash <> ?",
                rusqlite::params![user.user_id, user.session_token_hash],
            )
            .is_err()
        || tx.commit().is_err()
    {
        return internal(&lang);
    }
    json_ok(&Message {
        message: crate::i18n::tr(&lang, "auth.password_changed", &[]),
    })
}

/// The seeded instrument list, for the setup page. A
/// session is required; an incomplete profile is fine.
#[utoipa::path(get, path = "/api/instruments", responses(
    (status = 200, body = Vec<InstrumentRef>),
    (status = 401, body = crate::api::ErrorBody),
))]
pub async fn get_instruments(State(app): State<Shared>) -> Response {
    let db = app.conn();
    let mut stmt = match db.prepare("SELECT id, name FROM instruments ORDER BY id") {
        Ok(stmt) => stmt,
        Err(_) => {
            return error(
                "en",
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "err.internal",
            );
        }
    };
    let rows: Vec<InstrumentRef> = stmt
        .query_map([], |row| {
            Ok(InstrumentRef {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default();
    json_ok(&rows)
}

/// Save the instrument selection. At least one instrument
/// is required; unknown ids answer 400; duplicates
/// collapse.
#[utoipa::path(put, path = "/api/auth/profile/instruments", request_body = ProfileInstrumentsInput, responses(
    (status = 200, body = Me),
    (status = 400, body = crate::api::ErrorBody),
    (status = 401, body = crate::api::ErrorBody),
))]
pub async fn put_profile_instruments(
    State(app): State<Shared>,
    user: Option<axum::extract::Extension<AuthUser>>,
    req: Request,
) -> Response {
    let lang = req_lang(req.headers());
    let Some(axum::extract::Extension(mut user)) = user else {
        return unauthorized(&lang);
    };
    let Some((_, input)) = read_json::<ProfileInstrumentsInput>(req).await else {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_body",
            "err.invalid_body",
        );
    };
    let mut ids: Vec<i64> = Vec::new();
    for id in input.instrument_ids {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_instruments",
            "err.invalid_instruments",
        );
    }
    let mut db = app.conn();
    let known: i64 = {
        let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        match db.query_row(
            &format!("SELECT COUNT(*) FROM instruments WHERE id IN ({placeholders})"),
            rusqlite::params_from_iter(ids.iter()),
            |row| row.get(0),
        ) {
            Ok(count) => count,
            Err(_) => return internal(&lang),
        }
    };
    if known != ids.len() as i64 {
        return error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_instruments",
            "err.invalid_instruments",
        );
    }
    // The delete and the inserts land in one
    // transaction; a failed write answers 500 and the
    // previous selection stays.
    let Ok(tx) = db.transaction() else {
        return internal(&lang);
    };
    if tx
        .execute(
            "DELETE FROM user_instruments WHERE user_id = ?",
            [user.user_id],
        )
        .is_err()
    {
        return internal(&lang);
    }
    for id in &ids {
        if tx
            .execute(
                "INSERT INTO user_instruments(user_id, instrument_id) VALUES(?, ?)",
                rusqlite::params![user.user_id, id],
            )
            .is_err()
        {
            return internal(&lang);
        }
    }
    user.instruments = user_instruments(&tx, user.user_id);
    if tx.commit().is_err() {
        return internal(&lang);
    }
    json_ok(&Me::from(&user))
}

// ---------- webhook ----------

/// Verify a Svix signature over the raw body: the signed
/// content is `id.timestamp.body`, the key is the base64
/// secret after the `whsec_` prefix, and the timestamp
/// tolerance is five minutes.
pub fn svix_valid(
    secret: &str,
    id: &str,
    timestamp: &str,
    signature_header: &str,
    body: &[u8],
    now: DateTime<Utc>,
) -> bool {
    let Ok(sent) = timestamp.parse::<i64>() else {
        return false;
    };
    if (now.timestamp() - sent).abs() > 300 {
        return false;
    }
    let Some(key) = secret
        .strip_prefix("whsec_")
        .and_then(|rest| Base64::decode_vec(rest).ok())
    else {
        return false;
    };
    let mut signed = format!("{id}.{timestamp}.").into_bytes();
    signed.extend_from_slice(body);
    signature_header.split_whitespace().any(|entry| {
        let Some((version, encoded)) = entry.split_once(',') else {
            return false;
        };
        if version != "v1" {
            return false;
        }
        let Ok(tag) = Base64::decode_vec(encoded) else {
            return false;
        };
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(&key) else {
            return false;
        };
        mac.update(&signed);
        mac.verify_slice(&tag).is_ok()
    })
}

/// The optional Resend webhook, outside the mail gate: a
/// complaint and a permanent bounce suppress the address;
/// transient bounces do nothing; an unknown well-formed
/// event is a no-op. Without a webhook secret the route
/// is closed and answers a generic 404.
#[utoipa::path(post, path = "/api/auth/email/webhook",
    request_body(content = String, content_type = "application/json"), responses(
    (status = 200, body = Message),
    (status = 400, body = crate::api::ErrorBody),
    (status = 401, body = crate::api::ErrorBody),
    (status = 404, body = crate::api::ErrorBody),
))]
pub async fn post_email_webhook(
    State(app): State<Shared>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let lang = req_lang(&headers);
    let Some((secret, hash_key)) = app.auth.webhook.clone() else {
        // No webhook secret: the optional webhook is
        // disabled and the route is closed.
        return error(&lang, StatusCode::NOT_FOUND, "not_found", "err.not_found");
    };
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string()
    };
    if !svix_valid(
        &secret,
        &header("svix-id"),
        &header("svix-timestamp"),
        &header("svix-signature"),
        &body,
        app.now(),
    ) {
        return error(
            &lang,
            StatusCode::UNAUTHORIZED,
            "invalid_signature",
            "err.invalid_signature",
        );
    }
    let malformed = || {
        error(
            &lang,
            StatusCode::BAD_REQUEST,
            "invalid_event",
            "err.invalid_event",
        )
    };
    let Ok(event) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return malformed();
    };
    let Some(kind) = event.get("type").and_then(|v| v.as_str()) else {
        return malformed();
    };
    let reason = match kind {
        "email.complained" => Some("complaint"),
        "email.bounced" => match event.pointer("/data/bounce/type").and_then(|v| v.as_str()) {
            Some("Permanent") => Some("permanent_bounce"),
            Some(_) => None,
            None => return malformed(),
        },
        _ => None,
    };
    if let Some(reason) = reason {
        let Some(recipients) = event.pointer("/data/to").and_then(|v| v.as_array()) else {
            return malformed();
        };
        let addresses: Vec<String> = recipients
            .iter()
            .filter_map(|v| v.as_str().map(normalize_email))
            .collect();
        if addresses.is_empty() {
            return malformed();
        }
        let db = app.conn();
        for address in addresses {
            let _ = db.execute(
                "INSERT OR IGNORE INTO email_suppressions(address_key, reason, created_at)
                 VALUES(?, ?, ?)",
                rusqlite::params![hmac_hex(&hash_key, &address), reason, ts(app.now())],
            );
        }
    }
    json_ok(&Message {
        message: "ok".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn complete_env() -> HashMap<String, String> {
        env(&[
            ("MAIL_PROVIDER", "resend"),
            ("MAIL_API_KEY", "fixture-api-key"),
            ("MAIL_FROM", "noreply@example.test"),
            ("MAIL_REPLY_TO", "support@example.test"),
            (
                "MAIL_WEBHOOK_SECRET",
                crate::test_support::FIXTURE_WEBHOOK_SECRET,
            ),
            ("MAIL_HASH_KEY", "fixture-hash-key-0123456789"),
            ("FRONTEND_URL", "https://app.example.test/"),
        ])
    }

    #[test]
    fn config_none_partial_and_complete() {
        let (settings, logs) = settings_from_env_map(&env(&[]));
        assert!(matches!(settings.mail, MailState::Closed));
        assert_eq!(logs.len(), 1);
        assert!(logs[0].starts_with("info:"));

        // The frontend URL and the kill switch alone are not
        // a partial mail configuration.
        let (settings, _) = settings_from_env_map(&env(&[
            ("FRONTEND_URL", "https://app.example.test"),
            ("MAIL_KILL_SWITCH", "1"),
        ]));
        assert!(matches!(settings.mail, MailState::Closed));
        assert_eq!(settings.kill_switch, KillSwitch::On);

        // One mail variable opens the partial state and the
        // log names classes, never values.
        let (settings, logs) =
            settings_from_env_map(&env(&[("MAIL_API_KEY", "fixture-secret-value")]));
        match &settings.mail {
            MailState::Partial(bad) => {
                assert!(bad.contains(&"MAIL_PROVIDER"));
                assert!(bad.contains(&"FRONTEND_URL"));
                assert!(!bad.contains(&"MAIL_API_KEY"));
            }
            other => panic!("expected partial, got {other:?}"),
        }
        assert!(logs.iter().all(|l| !l.contains("fixture-secret-value")));

        let (settings, logs) = settings_from_env_map(&complete_env());
        assert!(settings.email_auth_enabled());
        assert!(logs.is_empty());
        let config = settings.mail_config().unwrap();
        assert_eq!(config.frontend_url, "https://app.example.test");
        assert!(settings.webhook.is_some());
    }

    #[test]
    fn config_each_invalid_class_closes_the_surface() {
        for (key, value, class) in [
            ("MAIL_PROVIDER", "other", "MAIL_PROVIDER"),
            ("MAIL_FROM", "not-an-address", "MAIL_FROM"),
            ("MAIL_REPLY_TO", "not-an-address", "MAIL_REPLY_TO"),
            ("MAIL_WEBHOOK_SECRET", "whsec_!!!", "MAIL_WEBHOOK_SECRET"),
            ("MAIL_WEBHOOK_SECRET", "plain", "MAIL_WEBHOOK_SECRET"),
            ("MAIL_HASH_KEY", "short", "MAIL_HASH_KEY"),
            ("FRONTEND_URL", "app.example.test", "FRONTEND_URL"),
            (
                "FRONTEND_URL",
                "https://app.example.test/?x=1",
                "FRONTEND_URL",
            ),
            ("FRONTEND_URL", "ftp://app.example.test", "FRONTEND_URL"),
            // Userinfo, a non-root path, a fragment, and
            // characters that would break the emailed
            // link or its HTML form.
            (
                "FRONTEND_URL",
                "https://user@app.example.test",
                "FRONTEND_URL",
            ),
            (
                "FRONTEND_URL",
                "https://user:pass@app.example.test/",
                "FRONTEND_URL",
            ),
            (
                "FRONTEND_URL",
                "https://app.example.test/app",
                "FRONTEND_URL",
            ),
            ("FRONTEND_URL", "https://app.example.test//", "FRONTEND_URL"),
            (
                "FRONTEND_URL",
                "https://app.example.test/#frag",
                "FRONTEND_URL",
            ),
            (
                "FRONTEND_URL",
                "https://app.example.test/\"x",
                "FRONTEND_URL",
            ),
            (
                "FRONTEND_URL",
                "https://app.example.test/<x>",
                "FRONTEND_URL",
            ),
            ("FRONTEND_URL", "https://app .example.test", "FRONTEND_URL"),
            ("FRONTEND_URL", "https://", "FRONTEND_URL"),
            ("FRONTEND_URL", "https://:8443", "FRONTEND_URL"),
            (
                "FRONTEND_URL",
                "https://app.example.test:99999",
                "FRONTEND_URL",
            ),
            (
                "FRONTEND_URL",
                "https://app.example.test:http",
                "FRONTEND_URL",
            ),
            ("FRONTEND_URL", "https://-app.example.test", "FRONTEND_URL"),
            ("FRONTEND_URL", "https://app..example.test", "FRONTEND_URL"),
            // Mail addresses: a plausible shape in bare
            // or Name <address> form, nothing else.
            ("MAIL_FROM", "a b@example.test", "MAIL_FROM"),
            ("MAIL_FROM", "a@@example.test", "MAIL_FROM"),
            ("MAIL_FROM", "noreply@example", "MAIL_FROM"),
            ("MAIL_FROM", "Name <not-an-address>", "MAIL_FROM"),
            ("MAIL_FROM", "<noreply@example.test>", "MAIL_FROM"),
            ("MAIL_FROM", "Name <noreply@example.test", "MAIL_FROM"),
            ("MAIL_FROM", "\"Name\" <noreply@example.test>", "MAIL_FROM"),
            ("MAIL_REPLY_TO", "support@example.test>", "MAIL_REPLY_TO"),
            ("MAIL_REPLY_TO", "Name <support@example>", "MAIL_REPLY_TO"),
        ] {
            let mut map = complete_env();
            map.insert(key.to_string(), value.to_string());
            let (settings, _) = settings_from_env_map(&map);
            match &settings.mail {
                MailState::Partial(bad) => assert!(bad.contains(&class), "{key}={value}"),
                other => panic!("{key}={value}: expected partial, got {other:?}"),
            }
        }
        // An empty value counts as unset.
        let mut map = complete_env();
        map.insert("MAIL_API_KEY".to_string(), "  ".to_string());
        let (settings, _) = settings_from_env_map(&map);
        assert!(matches!(settings.mail, MailState::Partial(_)));

        // The valid shapes: a display name, a port, a
        // local origin, an IPv6 literal.
        for (key, value) in [
            ("MAIL_FROM", "Praeludium <noreply@example.test>"),
            ("MAIL_REPLY_TO", "Support Team <support@example.test>"),
            ("FRONTEND_URL", "https://app.example.test:8443/"),
            ("FRONTEND_URL", "http://localhost:5173"),
            ("FRONTEND_URL", "http://[::1]:5173/"),
        ] {
            let mut map = complete_env();
            map.insert(key.to_string(), value.to_string());
            let (settings, logs) = settings_from_env_map(&map);
            assert!(settings.email_auth_enabled(), "{key}={value}: {logs:?}");
        }
    }

    #[test]
    fn config_webhook_secret_is_optional() {
        // Absent: the surface opens, the webhook stays
        // unset, and start logs the disabled webhook.
        let mut map = complete_env();
        map.remove("MAIL_WEBHOOK_SECRET");
        let (settings, logs) = settings_from_env_map(&map);
        assert!(settings.email_auth_enabled());
        assert!(settings.webhook.is_none());
        assert_eq!(logs.len(), 1);
        assert!(logs[0].starts_with("info:"));
        assert!(logs[0].contains("webhook"));

        // Empty counts as absent.
        map.insert("MAIL_WEBHOOK_SECRET".to_string(), "  ".to_string());
        let (settings, _) = settings_from_env_map(&map);
        assert!(settings.email_auth_enabled());
        assert!(settings.webhook.is_none());

        // Present and malformed: an invalid class, the
        // surface stays closed, the log names the class.
        map.insert(
            "MAIL_WEBHOOK_SECRET".to_string(),
            "not-a-secret".to_string(),
        );
        let (settings, logs) = settings_from_env_map(&map);
        match &settings.mail {
            MailState::Partial(bad) => assert!(bad.contains(&"MAIL_WEBHOOK_SECRET")),
            other => panic!("expected partial, got {other:?}"),
        }
        assert!(logs.iter().any(|l| l.contains("MAIL_WEBHOOK_SECRET")));
        assert!(logs.iter().all(|l| !l.contains("not-a-secret")));
    }

    #[test]
    fn registrations_and_kill_switch_parsing() {
        assert_eq!(parse_registrations(None), (true, false));
        assert_eq!(parse_registrations(Some("")), (true, false));
        assert_eq!(parse_registrations(Some(" TRUE ")), (true, false));
        assert_eq!(parse_registrations(Some("yes")), (true, false));
        assert_eq!(parse_registrations(Some("0")), (false, false));
        assert_eq!(parse_registrations(Some("No")), (false, false));
        assert_eq!(parse_registrations(Some("maybe")), (false, true));

        let (_, logs) = settings_from_env_map(&env(&[("REGISTRATIONS_ENABLED", "maybe")]));
        assert!(logs.iter().any(|l| l.contains("REGISTRATIONS_ENABLED")));
        let (settings, logs) = settings_from_env_map(&env(&[("MAIL_KILL_SWITCH", "maybe")]));
        assert_eq!(settings.kill_switch, KillSwitch::Invalid);
        assert!(logs.iter().any(|l| l.contains("MAIL_KILL_SWITCH")));
        assert_eq!(parse_kill_switch(None), KillSwitch::Off);
        assert_eq!(parse_kill_switch(Some("off")), KillSwitch::Invalid);
    }

    #[test]
    fn trusted_proxy_parsing_and_matching() {
        let (settings, logs) = settings_from_env_map(&env(&[(
            "TRUSTED_PROXIES",
            "10.0.0.0/8, 192.168.1.1, 2001:db8::/32, bogus, 10.0.0.0/33",
        )]));
        assert_eq!(settings.trusted_proxies.len(), 3);
        assert_eq!(
            logs.iter()
                .filter(|l| l.contains("TRUSTED_PROXIES"))
                .count(),
            2
        );
        let nets = &settings.trusted_proxies;
        assert!(nets[0].contains("10.9.8.7".parse().unwrap()));
        assert!(!nets[0].contains("11.0.0.1".parse().unwrap()));
        assert!(nets[1].contains("192.168.1.1".parse().unwrap()));
        assert!(!nets[1].contains("192.168.1.2".parse().unwrap()));
        assert!(nets[2].contains("2001:db8::1".parse().unwrap()));
        assert!(!nets[2].contains("2001:db9::1".parse().unwrap()));
        assert!(!nets[2].contains("10.0.0.1".parse().unwrap()));
    }

    #[test]
    fn email_validation_table() {
        for good in [
            "user@example.test",
            "first.last+tag@sub.example.co",
            "a@b.co",
            "user_name@example-domain.test",
        ] {
            assert!(email_valid(good), "{good}");
        }
        for bad in [
            "",
            "user",
            "user@",
            "@example.test",
            "user@example",
            "user@example.t",
            "user@example.123",
            ".user@example.test",
            "user.@example.test",
            "us..er@example.test",
            "user@-example.test",
            "user@example-.test",
            "user@exam ple.test",
            "user name@example.test",
            "user@@example.test",
            "user@example..test",
        ] {
            assert!(!email_valid(bad), "{bad}");
        }
        let long_local = format!("{}@example.test", "a".repeat(65));
        assert!(!email_valid(&long_local));
        let long_total = format!("a@{}.test", "b".repeat(250));
        assert!(!email_valid(&long_total));
        assert_eq!(normalize_email("  User@Example.TEST "), "user@example.test");
    }

    #[test]
    fn password_policy_boundaries() {
        let email = "someone@example.test";
        assert!(!password_valid(&"a".repeat(11), email));
        assert!(password_valid(&"a".repeat(12), email));
        assert!(password_valid(&"a".repeat(128), email));
        assert!(!password_valid(&"a".repeat(129), email));
        // Runes, not bytes.
        assert!(password_valid(&"à".repeat(12), email));
        assert!(!password_valid("SOMEONE", email));
        assert!(!password_valid("someone", "someone@example.test"));
        assert!(password_valid("someone-else-123", email));
    }

    #[test]
    fn hash_round_trip_and_dummy() {
        let phc = hash_password("fixture-password-123").unwrap();
        assert!(phc.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify_password("fixture-password-123", &phc));
        assert!(!verify_password("fixture-password-124", &phc));
        assert!(!verify_password("anything", "not-a-phc-string"));
        // The dummy carries the same parameters and verifies
        // only its own password, so a dummy comparison costs
        // the same work as a real one.
        assert!(DUMMY_HASH.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify_password("dummy-password-for-timing", DUMMY_HASH));
        assert!(!verify_password("fixture-password-123", DUMMY_HASH));
    }

    #[test]
    fn tokens_and_keys() {
        let token = random_token();
        assert_eq!(token.len(), 43);
        assert_ne!(token, random_token());
        assert_eq!(token_hash(&token).len(), 64);
        let mut with_key = crate::test_support::test_app();
        with_key.auth.hash_key = Some("fixture-hash-key-0123456789".to_string());
        let without = crate::test_support::test_app();
        let without_again = crate::test_support::test_app();
        let a = address_key(&with_key, "user@example.test");
        assert_eq!(a.len(), 64);
        assert_ne!(a, address_key(&with_key, "other@example.test"));
        assert_ne!(a, address_key(&without, "user@example.test"));
        // The fallback key is random per application
        // instance: stable inside one process, different
        // across restarts, never an unsalted hash anyone
        // can recompute offline.
        assert_eq!(
            address_key(&without, "user@example.test"),
            address_key(&without, "user@example.test")
        );
        assert_ne!(
            address_key(&without, "user@example.test"),
            address_key(&without_again, "user@example.test")
        );
        assert_ne!(
            address_key(&without, "user@example.test"),
            token_hash("user@example.test")
        );
        let ip: IpAddr = "192.0.2.1".parse().unwrap();
        assert_ne!(ip_key(&with_key, ip), a);
        assert_ne!(ip_key(&without, ip), ip_key(&without_again, ip));
    }

    #[test]
    fn templates_render_in_six_languages() {
        for lang in ["it", "en", "de", "fr", "es", "pt"] {
            for purpose in ["verify", "reset"] {
                let link = format!("https://app.example.test/auth/{purpose}#token=abc");
                let (subject, text, html) = email_template(lang, purpose, &link);
                assert!(!subject.is_empty(), "{lang} {purpose}");
                assert!(text.contains(&link), "{lang} {purpose}");
                assert!(html.contains(&link), "{lang} {purpose}");
                let expiry = if purpose == "reset" { "60" } else { "24" };
                assert!(text.contains(expiry), "{lang} {purpose}");
            }
        }
        let (subject, _, _) = email_template("xx", "verify", "https://app.example.test/x");
        let (english, _, _) = email_template("en", "verify", "https://app.example.test/x");
        assert_eq!(subject, english);
        assert_eq!(supported_language(Some("it")), "it");
        assert_eq!(supported_language(Some("xx")), "en");
        assert_eq!(supported_language(None), "en");
    }

    #[test]
    fn origin_rules() {
        let headers = |origin: Option<&str>, host: Option<&str>| {
            let mut map = HeaderMap::new();
            if let Some(value) = origin {
                map.insert(header::ORIGIN, value.parse().unwrap());
            }
            if let Some(value) = host {
                map.insert(header::HOST, value.parse().unwrap());
            }
            map
        };
        assert!(origin_ok(&headers(
            Some("http://localhost"),
            Some("localhost")
        )));
        assert!(origin_ok(&headers(
            Some("https://app.example.test:8443"),
            Some("app.example.test:8443")
        )));
        assert!(origin_ok(&headers(
            Some("https://APP.example.test"),
            Some("app.example.test")
        )));
        assert!(!origin_ok(&headers(None, Some("localhost"))));
        assert!(!origin_ok(&headers(Some("http://localhost"), None)));
        assert!(!origin_ok(&headers(
            Some("https://evil.example.test"),
            Some("app.example.test")
        )));
        assert!(!origin_ok(&headers(
            Some("https://app.example.test/path"),
            Some("app.example.test")
        )));
        assert!(!origin_ok(&headers(
            Some("https://user@app.example.test"),
            Some("app.example.test")
        )));
        assert!(!origin_ok(&headers(
            Some("ftp://app.example.test"),
            Some("app.example.test")
        )));
    }

    #[test]
    fn client_ip_trust_rules() {
        let (settings, _) = settings_from_env_map(&env(&[("TRUSTED_PROXIES", "10.0.0.0/8")]));
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "192.0.2.9, 10.0.0.2".parse().unwrap());
        let trusted_peer: SocketAddr = "10.0.0.1:443".parse().unwrap();
        let plain_peer: SocketAddr = "198.51.100.1:443".parse().unwrap();
        assert_eq!(
            client_ip(&settings, &headers, Some(trusted_peer)),
            "192.0.2.9".parse::<IpAddr>().unwrap()
        );
        assert_eq!(
            client_ip(&settings, &headers, Some(plain_peer)),
            "198.51.100.1".parse::<IpAddr>().unwrap()
        );
        headers.insert("x-forwarded-for", "not-an-ip".parse().unwrap());
        assert_eq!(
            client_ip(&settings, &headers, Some(trusted_peer)),
            "10.0.0.1".parse::<IpAddr>().unwrap()
        );
        assert_eq!(
            client_ip(&settings, &HeaderMap::new(), None),
            "127.0.0.1".parse::<IpAddr>().unwrap()
        );

        // The walk goes right to left over trusted hops:
        // a spoofed entry the client prepended sits left
        // of the first untrusted entry and never counts.
        let forwarded = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert("x-forwarded-for", value.parse().unwrap());
            client_ip(&settings, &headers, Some(trusted_peer))
        };
        assert_eq!(
            forwarded("203.0.113.66, 192.0.2.9, 10.0.0.2"),
            "192.0.2.9".parse::<IpAddr>().unwrap(),
            "spoofed first entry ignored"
        );
        assert_eq!(
            forwarded("192.0.2.9, 10.0.0.2, 10.0.0.3"),
            "192.0.2.9".parse::<IpAddr>().unwrap(),
            "appended trusted chain"
        );
        // Every entry trusted: the leftmost is the client.
        assert_eq!(
            forwarded("10.0.0.9, 10.0.0.2"),
            "10.0.0.9".parse::<IpAddr>().unwrap()
        );
        assert_eq!(forwarded("10.0.0.9"), "10.0.0.9".parse::<IpAddr>().unwrap());
        // An invalid entry on the trusted side fails safe
        // to the peer; garbage left of the client is the
        // client's own claim and is never read.
        assert_eq!(
            forwarded("192.0.2.9, bogus"),
            "10.0.0.1".parse::<IpAddr>().unwrap()
        );
        assert_eq!(
            forwarded("bogus, 192.0.2.9, 10.0.0.2"),
            "192.0.2.9".parse::<IpAddr>().unwrap()
        );
        assert_eq!(
            forwarded("192.0.2.9, "),
            "10.0.0.1".parse::<IpAddr>().unwrap()
        );
    }
}

#[cfg(test)]
mod mailer_tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn config() -> MailConfig {
        MailConfig {
            api_key: "fixture-api-key".to_string(),
            from: "noreply@example.test".to_string(),
            reply_to: "support@example.test".to_string(),
            hash_key: "fixture-hash-key-0123456789".to_string(),
            frontend_url: "https://app.example.test".to_string(),
        }
    }

    fn message() -> MailMessage {
        MailMessage {
            to: "user@example.test".to_string(),
            subject: "Verify your email".to_string(),
            text: "link".to_string(),
            html: "<p>link</p>".to_string(),
            tag: "verify",
            idempotency_key: "verify-42".to_string(),
        }
    }

    /// Serve one HTTP response and return the request text.
    async fn serve_once(status: &str) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let status = status.to_string();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let mut read = 0;
            loop {
                let n = socket.read(&mut buf[read..]).await.unwrap();
                if n == 0 {
                    break;
                }
                read += n;
                let text = String::from_utf8_lossy(&buf[..read]).to_string();
                if let Some(split) = text.find("\r\n\r\n") {
                    let length: usize = text[..split]
                        .lines()
                        .find_map(|line| {
                            line.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if read >= split + 4 + length {
                        break;
                    }
                }
            }
            let response = format!(
                "HTTP/1.1 {status}\r\ncontent-length: 2\r\ncontent-type: application/json\r\n\r\n{{}}"
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&buf[..read]).to_string()
        });
        (format!("http://{addr}"), handle)
    }

    #[tokio::test]
    async fn resend_wire_shape_and_status_handling() {
        let (base, server) = serve_once("200 OK").await;
        let mailer = ResendMailer::with_base_url(&config(), base);
        mailer.send(message()).await.unwrap();
        let request = server.await.unwrap();
        assert!(request.starts_with("POST /emails "), "{request}");
        assert!(
            request.contains("authorization: Bearer fixture-api-key"),
            "{request}"
        );
        assert!(request.contains("idempotency-key: verify-42"), "{request}");
        let body: serde_json::Value =
            serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(body["from"], "noreply@example.test");
        assert_eq!(body["to"], serde_json::json!(["user@example.test"]));
        assert_eq!(body["reply_to"], "support@example.test");
        assert_eq!(
            body["tags"],
            serde_json::json!([{"name": "purpose", "value": "verify"}])
        );

        let (base, server) = serve_once("422 Unprocessable Entity").await;
        let mailer = ResendMailer::with_base_url(&config(), base);
        let err = mailer.send(message()).await.unwrap_err();
        assert!(err.contains("422"), "{err}");
        server.await.unwrap();
    }
}
