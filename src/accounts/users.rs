//! People who *use* published apps.
//!
//! Kept deliberately separate from `auth.rs`, which decides who may *publish*.
//! Conflating the two is how a visitor ends up holding a deploy token.
//!
//! Identity is global and permissions are per app: one account across the
//! site, with a grant naming which apps it may reach. That way a private app
//! is "these people", not "a shared password", and a person has one login.
//!
//! Sessions come in two tiers, because every app shares one origin. A *site*
//! session proves who the person is and nothing else. An *app* session is a
//! separate token, scoped to one app and delivered in a cookie the browser
//! only sends to `/p/<app>/`. That keeps a page from *reading* a neighbour's
//! credential, and the host strips every `ts_` cookie before app code sees a
//! request. It does not stop a script in app A from *sending* a request to
//! `/p/<appB>/`: on one origin the browser attaches B's cookie to it, so A
//! can act as the visitor towards B. Subdomain mode closes that: each app
//! has its own host and a host-only cookie there, which the handoff sets
//! through a one-time code (see `handoff_to_app_host`). In path mode see
//! `platform::shield` for what is closed. Access to an app is granted by the
//! handoff, never assumed from being signed in.

use crate::{accounts::store, config::Config, content::slug::valid_slug};
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::Rng;
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Sessions last a fortnight; long enough not to nag, short enough that a
/// stolen cookie expires.
const SESSION_LIFETIME: Duration = Duration::from_secs(60 * 60 * 24 * 14);
/// An app session is re-minted by a redirect the visitor never sees, so a
/// tight ceiling costs nothing. It is also capped at the site session's own
/// expiry, so signing in once can never keep an app open for longer.
const APP_SESSION_LIFETIME: Duration = Duration::from_secs(60 * 60 * 24);
pub const SESSION_COOKIE: &str = "ts_session";

/// One cookie per app. The name keeps a browser's jar readable; the `Path` is
/// what actually does the work — see `app_cookie_path`.
/// Whether a cookie name is one toolsite itself sets: the site session, an
/// app session, the admin flash. Every one starts `ts_`, and an app may
/// neither read them nor set them.
pub fn is_platform_cookie(name: &str) -> bool {
    // `__Host-ts_app` is ours too: the prefix only tells the browser how
    // to keep the cookie.
    let name = name.trim().to_ascii_lowercase();
    let name = name
        .strip_prefix("__host-")
        .or_else(|| name.strip_prefix("__secure-"))
        .unwrap_or(&name);
    name.starts_with("ts_")
}

/// A `Cookie` header with toolsite's own cookies taken out, or `None` when
/// nothing is left. A handler is the app author's code: it must never see
/// the visitor's site session (which would let it act as them anywhere on
/// the site) or another app's session, only cookies the app set itself.
pub fn without_platform_cookies(header: &str) -> Option<String> {
    let kept: Vec<&str> = header
        .split(';')
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
        .filter(|pair| !is_platform_cookie(pair.split('=').next().unwrap_or("")))
        .collect();
    (!kept.is_empty()).then(|| kept.join("; "))
}

/// Whether a `Set-Cookie` value from a handler names a cookie toolsite owns.
/// Such a header is dropped: an app setting `ts_session` could sign a
/// visitor in as someone else (session fixation) or overwrite another app's
/// session.
///
/// A cookie with an empty name (`=ts_app=x`) counts by its value: a browser
/// sends it back as the bare value, `ts_app=x`, which the server would read
/// as a cookie of that name.
pub fn sets_platform_cookie(set_cookie: &str) -> bool {
    let pair = set_cookie.split(';').next().unwrap_or("");
    let (name, value) = pair.split_once('=').unwrap_or(("", pair));
    let name = if name.trim().is_empty() { value } else { name };
    is_platform_cookie(name.split('=').next().unwrap_or(""))
}

pub fn app_cookie_name(app: &str) -> String {
    format!("ts_app_{app}")
}

/// A cookie is only attached to paths the `Path` prefixes, so app A's pages
/// never see B's cookie. A script in A can still send a request to
/// `/p/appB/...` and the browser attaches B's cookie to it: scoping by path
/// on one origin limits reading, not sending.
fn app_cookie_path(app: &str) -> String {
    format!("/p/{app}/")
}

/// An app session names one app, and its cookie name and `Path` are built
/// from that name. `valid_slug` also admits `a/b`, which would put a slash in
/// a cookie name and a second segment in the path, so a scope is stricter: a
/// single segment, which is exactly what the first segment of `/p/<app>/` is.
fn valid_app_scope(app: &str) -> bool {
    valid_slug(app) && !app.contains('/')
}

#[derive(Debug, Clone, PartialEq)]
pub struct User {
    pub id: String,
    pub email: String,
    /// May see and change other people's access. Not a grant, because it is
    /// not about any one app.
    pub is_admin: bool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Sessions are stored hashed, so a leaked database does not hand over live
/// sessions the way a leaked table of raw tokens would.
pub(crate) fn hash_token(token: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
}

fn new_salt() -> Result<SaltString, String> {
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    SaltString::encode_b64(&bytes).map_err(|e| e.to_string())
}

fn normalise(email: &str) -> String {
    email.trim().to_lowercase()
}

/// The one place a password becomes a hash, so the parameters cannot drift
/// between sign-up, a setup link and a change.
fn hash_password(password: &str) -> Result<String, String> {
    let salt = new_salt()?;
    Ok(Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| e.to_string())?
        .to_string())
}

fn verify_password(stored: &str, password: &str) -> bool {
    PasswordHash::new(stored)
        .map(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
        .unwrap_or(false)
}

/// Whether `password` is the active account's current one: what an action
/// that a stolen session alone must not take asks for.
pub fn password_matches(config: &Config, user_id: &str, password: &str) -> bool {
    let stored = store::of(config).password_hash(user_id).ok().flatten().flatten();
    stored.is_some_and(|stored| verify_password(&stored, password))
}

/// What every password door says on a site that signs in only through its
/// providers, naming them the way the sign-in buttons do.
pub fn passwords_off(config: &Config) -> String {
    format!("This site does not use passwords. Sign in with {}.", provider_names(config))
}

/// The providers' button names, joined for a sentence: "Microsoft", or
/// "Google or Microsoft".
pub fn provider_names(config: &Config) -> String {
    let names: Vec<&str> = config.providers.iter().map(|p| p.name.as_str()).collect();
    match names.as_slice() {
        [] => "a provider".to_string(),
        [only] => only.to_string(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

pub fn sign_up(config: &Config, email: &str, password: &str) -> Result<User, String> {
    sign_up_as(config, email, password, false)
}

/// The admin flag is set here rather than granted later so the first account
/// can be made one at creation, before any admin exists to do it.
pub fn sign_up_as(
    config: &Config,
    email: &str,
    password: &str,
    is_admin: bool,
) -> Result<User, String> {
    let email = normalise(email);
    if !email.contains('@') || email.len() < 3 {
        return Err("Enter a valid email address.".into());
    }
    if password.chars().count() < 8 {
        return Err("Enter a password of at least 8 characters.".into());
    }

    let hash = hash_password(password)?;

    let user = User {
        id: crate::content::slug::random_token(16),
        email,
        is_admin,
    };
    if !store::of(config).insert_user(&user, Some(&hash), now() as i64)? {
        return Err("An account with this email exists.".into());
    }
    Ok(user)
}

/// Checks a password and says whose account it opens. No session comes of
/// this: what follows a correct password is `mfa::after_primary`'s call,
/// since the account may still owe a code. The same message is given whether
/// the email is unknown or the password is wrong, so this cannot be used to
/// enumerate accounts.
pub fn check_password(config: &Config, email: &str, password: &str) -> Result<User, String> {
    if !config.passwords {
        return Err(passwords_off(config));
    }
    let email = normalise(email);
    let found = store::of(config).credentials(&email).ok().flatten();

    // A row with no password signed up through a provider, so there is
    // nothing here to verify against.
    let Some((user, Some(stored))) = found else {
        // Spend comparable time on an unknown address so timing does not leak
        // which half was wrong.
        if let Ok(salt) = new_salt() {
            let _ = Argon2::default().hash_password(password.as_bytes(), &salt);
        }
        return Err("The email or password is not correct.".into());
    };

    if !verify_password(&stored, password) {
        return Err("The email or password is not correct.".into());
    }
    Ok(user)
}

/// A password check and a session at once, with no second step. For tests
/// and tools that stand in for a person who has already proven who they
/// are; no route calls it, since a route must ask `mfa::after_primary`.
pub fn log_in(config: &Config, email: &str, password: &str) -> Result<(User, String), String> {
    let user = check_password(config, email, password)?;
    let token = start_session(config, &user.id)?;
    Ok((user, token))
}

/// Mints a token good for one app, from a proven site session. Returns the
/// token and how long it lives, which is the cookie's `Max-Age`.
///
/// This is the only way an app session comes into being, and it takes a site
/// session to do it — an app session cannot mint another, so holding one for
/// app A is not a step towards holding one for app B.
pub fn create_app_session(
    config: &Config,
    site_token: &str,
    app: &str,
) -> Result<(User, String, u64), String> {
    if !valid_app_scope(app) {
        return Err("invalid app name".into());
    }
    let accounts = store::of(config);
    let now = now();
    let (user, site_expires) = accounts
        .site_session(&hash_token(site_token), now as i64)
        .ok()
        .flatten()
        .ok_or_else(|| "not signed in".to_string())?;

    // Never outlives the site session it descends from — and a site session
    // with nothing left to lend hands back nothing, since `Max-Age=0` is a
    // deletion and the visitor would bounce between gate and handoff until it
    // finally expired.
    let expires = (now + APP_SESSION_LIFETIME.as_secs()).min(site_expires.max(0) as u64);
    if expires <= now {
        return Err("not signed in".into());
    }
    let token = crate::content::slug::random_token(48);
    accounts.insert_session(&hash_token(&token), &user.id, expires as i64, Some(app))?;

    Ok((user, token, expires.saturating_sub(now)))
}

/// An app session for an account with no site session behind it: what a
/// preview render signs in with. Short-lived by the caller's choice and
/// scoped to one app, so the cookie it becomes opens that app and nothing
/// else. Nothing on the request side can mint one; only the screenshot path
/// does, for an account an admin named.
pub fn create_app_session_for(
    config: &Config,
    user_id: &str,
    app: &str,
    lifetime: Duration,
) -> Result<(String, u64), String> {
    if !valid_app_scope(app) {
        return Err("invalid app name".into());
    }
    let accounts = store::of(config);
    if accounts.is_active(user_id)? != Some(true) {
        return Err("no such active account".into());
    }
    let now = now();
    let max_age = lifetime.as_secs().min(APP_SESSION_LIFETIME.as_secs()).max(1);
    let token = crate::content::slug::random_token(48);
    accounts.insert_session(&hash_token(&token), user_id, (now + max_age) as i64, Some(app))?;
    Ok((token, max_age))
}

pub fn log_out(config: &Config, token: &str) -> Result<(), String> {
    // Every app session this person holds descends from a site session, and
    // the browser will not send a `/p/<app>/`-scoped cookie to `/auth/logout`
    // for us to clear, so the server is the only place they can die. Skipping
    // this would leave a scoped cookie working after sign-out.
    store::of(config).end_session(&hash_token(token))
}

/// The account behind an id, if it is still active. What anything holding a
/// user id across a boundary asks before acting on it, so a disabled account
/// is refused wherever its id has been remembered.
pub fn user_by_id(config: &Config, id: &str) -> Option<User> {
    store::of(config).user_by_id(id).ok().flatten()
}

// --- signing in through a provider ---------------------------------------
//
// The provider proves an email; these decide what account that is. Kept
// here because they touch the users and identities tables; the protocol
// itself lives in `providers.rs`.

/// The account a provider identity was linked to before, if any. Nothing for
/// a disabled account: a provider login is still a login.
/// The active account with this email, if there is one.
pub fn user_by_email(config: &Config, email: &str) -> Option<User> {
    store::of(config).user_by_email(&normalise(email)).ok().flatten()
}

pub fn user_by_identity(config: &Config, provider: &str, provider_id: &str) -> Option<User> {
    store::of(config).user_by_identity(provider, provider_id).ok().flatten()
}

/// What stands at an email: an active account, a disabled one, or nothing.
/// Three answers rather than two because a disabled account must be refused
/// outright, not treated as room to create a new one.
pub enum AtEmail {
    Active(User),
    Disabled,
    Nobody,
}

pub fn account_at_email(config: &Config, email: &str) -> Result<AtEmail, String> {
    Ok(match store::of(config).account_by_email(&normalise(email))? {
        None => AtEmail::Nobody,
        Some((_, Some(_))) => AtEmail::Disabled,
        Some((user, None)) => AtEmail::Active(user),
    })
}

/// Remembers that this provider identity is this account, so the next sign-in
/// does not depend on the email staying the same.
pub fn link_identity(config: &Config, provider: &str, provider_id: &str, user_id: &str) -> Result<(), String> {
    store::of(config).link_identity(provider, provider_id, user_id)
}

/// An account with no password, the way an invitation creates one: the
/// provider is how this person signs in. Never an admin.
pub fn create_provider_account(config: &Config, email: &str) -> Result<User, String> {
    let email = normalise(email);
    if !email.contains('@') || email.len() < 3 {
        return Err("Enter a valid email address.".into());
    }
    let user = User {
        id: crate::content::slug::random_token(16),
        email,
        is_admin: false,
    };
    if !store::of(config).insert_user(&user, None, now() as i64)? {
        return Err("An account with this email exists.".into());
    }
    Ok(user)
}

/// Whether the account has a password at all. One made through a provider
/// does not, and has nothing to change.
pub fn has_password(config: &Config, user_id: &str) -> bool {
    store::of(config).has_password(user_id).unwrap_or(false)
}

/// The providers an account signs in through, by name, for the account page.
pub fn identities_for(config: &Config, user_id: &str) -> Vec<String> {
    store::of(config).identities_for(user_id).unwrap_or_default()
}

/// A person changes their own password: the current one has to be right,
/// the new one has to be long enough, and every session but the one they
/// are using ends, so a password changed because of a leak closes whatever
/// the leak opened. `current_session` is the raw site token from the cookie.
pub fn change_password(
    config: &Config,
    user_id: &str,
    current: &str,
    new: &str,
    current_session: &str,
) -> Result<(), String> {
    if !config.passwords {
        return Err(passwords_off(config));
    }
    if new.chars().count() < 8 {
        return Err("Enter a new password of at least 8 characters.".into());
    }
    let accounts = store::of(config);
    let stored = accounts
        .password_hash(user_id)
        .ok()
        .flatten()
        .ok_or_else(|| "no such account".to_string())?;
    let Some(stored) = stored else {
        return Err("This account signs in through a provider. It has no password.".into());
    };
    if !verify_password(&stored, current) {
        return Err("The current password is not correct.".into());
    }
    let hash = hash_password(new)?;
    accounts.set_password_hash(user_id, &hash)?;
    accounts.delete_sessions_for(user_id, Some(&hash_token(current_session)))?;
    // A sign-in that got past the old password and waits for its code is
    // something the leak opened too.
    accounts.delete_pending_for(user_id)?;
    Ok(())
}

/// A site session for an account whose identity was proven some other way
/// than a password. Refuses a disabled account, like every other door.
pub fn start_session(config: &Config, user_id: &str) -> Result<String, String> {
    let accounts = store::of(config);
    let active = accounts
        .is_active(user_id)
        .ok()
        .flatten()
        .ok_or_else(|| "no such account".to_string())?;
    if !active {
        return Err("This account is disabled.".into());
    }
    let token = crate::content::slug::random_token(48);
    let expires = now() + SESSION_LIFETIME.as_secs();
    accounts.insert_session(&hash_token(&token), user_id, expires as i64, None)?;
    Ok(token)
}

/// The apps whose tools this account wants listed on its connector.
pub fn pins_for(config: &Config, user_id: &str) -> Vec<String> {
    store::of(config).pins_for(user_id).unwrap_or_default()
}

/// Pins or unpins an app's tools for this account. Whether the account may
/// open the app is the caller's question; a pin on an app it cannot open
/// lists nothing.
pub fn set_pin(config: &Config, user_id: &str, app: &str, pinned: bool) -> Result<(), String> {
    if !valid_app_scope(app) {
        return Err("invalid app name".into());
    }
    store::of(config).set_pin(user_id, app, pinned, now() as i64)
}

/// Who a *site* session token belongs to. A token scoped to an app is not
/// accepted here: it proves the bearer reached one app, not that it may act
/// site-wide.
pub fn site_session_user(config: &Config, token: &str) -> Option<User> {
    session_user(config, token, None)
}

/// Who an *app* session token belongs to, for that app alone. A token minted
/// for another app fails the scope test, which is the isolation this rests on
/// once a cookie has escaped its path by some other route.
pub fn app_session_user(config: &Config, token: &str, app: &str) -> Option<User> {
    if !valid_app_scope(app) {
        return None;
    }
    session_user(config, token, Some(app))
}

/// Nothing if the token is unknown, expired, or of the wrong tier.
fn session_user(config: &Config, token: &str, scope: Option<&str>) -> Option<User> {
    store::of(config).session_user(&hash_token(token), scope, now() as i64).ok().flatten()
}

pub fn grant(config: &Config, email: &str, app: &str, role: &str) -> Result<(), String> {
    if !valid_slug(app) {
        return Err("invalid app name".into());
    }
    let accounts = store::of(config);
    let email = normalise(email);
    let user_id = account_id(&*accounts, &email)?;
    accounts.set_grant(&user_id, app, role)
}

pub fn revoke(config: &Config, email: &str, app: &str) -> Result<(), String> {
    let accounts = store::of(config);
    match accounts.account_by_email(&normalise(email))? {
        Some((user, _)) => accounts.delete_grant(&user.id, app),
        None => Ok(()),
    }
}

/// The id of the account at an email, active or not.
fn account_id(accounts: &dyn store::AccountStore, email: &str) -> Result<String, String> {
    accounts
        .account_by_email(email)
        .ok()
        .flatten()
        .map(|(user, _)| user.id)
        .ok_or_else(|| format!("no account for {email}"))
}

/// What this account was granted on this app, if anything.
pub fn role_for(config: &Config, user_id: &str, app: &str) -> Option<String> {
    store::of(config).grant_of(user_id, app).ok().flatten()
}

pub fn has_grant(config: &Config, user: &User, app: &str) -> bool {
    store::of(config).grant_of(&user.id, app).is_ok_and(|role| role.is_some())
}

// --- platform scopes ----------------------------------------------------
//
// A grant's role is the app's business. A scope is the platform's: it says
// what an account may do to the platform from one point of the project tree
// down, in three words the platform itself acts on.

/// Ordered: a stronger scope can do everything a weaker one can.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    Viewer,
    Editor,
    Admin,
}

impl Scope {
    pub fn parse(word: &str) -> Option<Scope> {
        match word {
            "viewer" => Some(Scope::Viewer),
            "editor" => Some(Scope::Editor),
            "admin" => Some(Scope::Admin),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Viewer => "viewer",
            Scope::Editor => "editor",
            Scope::Admin => "admin",
        }
    }
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One scope row: who holds what, where.
#[derive(Debug, Clone, PartialEq)]
pub struct ScopeGrant {
    pub email: String,
    pub user_id: String,
    pub prefix: String,
    pub scope: Scope,
}

/// A prefix is the root (empty), a folder path, or an app's path. Segments
/// follow the slug rules, so a prefix can never name `.site` or climb.
pub fn valid_prefix(prefix: &str) -> bool {
    prefix.is_empty() || valid_slug(prefix)
}

/// Whether a scope at `prefix` covers `path`: the root covers everything,
/// otherwise the path is the prefix or sits under it.
pub fn prefix_covers(prefix: &str, path: &str) -> bool {
    prefix.is_empty() || path == prefix || path.starts_with(&format!("{prefix}/"))
}

pub fn grant_scope(
    config: &Config,
    email: &str,
    prefix: &str,
    scope: Scope,
    granted_by: Option<&str>,
) -> Result<(), String> {
    if !valid_prefix(prefix) {
        return Err("prefix must be empty, or path segments of letters, numbers, '-' or '_'".into());
    }
    let accounts = store::of(config);
    let email = normalise(email);
    let user_id = account_id(&*accounts, &email)?;
    accounts.set_scope(&user_id, prefix, scope.as_str(), granted_by, now() as i64)
}

pub fn revoke_scope(config: &Config, email: &str, prefix: &str) -> Result<(), String> {
    let accounts = store::of(config);
    let email = normalise(email);
    let changed = match accounts.account_by_email(&email)? {
        Some((user, _)) => accounts.delete_scope(&user.id, prefix)?,
        None => 0,
    };
    if changed == 0 {
        return Err(format!("{email} holds no scope at '{prefix}'"));
    }
    Ok(())
}

/// Every scope row, with the account's email, ordered by prefix then email.
pub fn list_scopes(config: &Config) -> Result<Vec<ScopeGrant>, String> {
    Ok(store::of(config)
        .list_scopes()?
        .into_iter()
        .filter_map(|row| {
            Scope::parse(&row.scope).map(|scope| ScopeGrant {
                email: row.email,
                user_id: row.user_id,
                prefix: row.prefix,
                scope,
            })
        })
        .collect())
}

/// The scopes one account holds, by prefix.
pub fn scopes_for(config: &Config, user_id: &str) -> Vec<(String, Scope)> {
    store::of(config)
        .scopes_for(user_id)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(prefix, scope)| Scope::parse(&scope).map(|scope| (prefix, scope)))
        .collect()
}

/// The outermost locked project over `path`, if any. A locked project
/// discards every row set inside it, so the outermost lock decides. The
/// empty path is what an unreadable tree answers (see
/// `store::locked_prefixes_blocking`): then only rows for the whole site count.
fn lock_over<'a>(path: &str, locks: &'a [String]) -> Option<&'a str> {
    locks
        .iter()
        .filter(|lock| prefix_covers(lock, path))
        .min_by_key(|lock| lock.len())
        .map(String::as_str)
}

/// Whether a row at `prefix` counts for `path`: it covers the path, and no
/// locked project sits above the row while covering the path.
fn row_counts(prefix: &str, path: &str, lock: Option<&str>) -> bool {
    prefix_covers(prefix, path) && lock.is_none_or(|lock| prefix_covers(prefix, lock))
}

/// Where an account's access at a path comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum AccessSource {
    /// A site admin holds admin everywhere.
    SiteAdmin,
    /// A permission row at this prefix (empty for the whole site).
    Row(String),
    /// Access to one app given on that app, which reads as viewer.
    AppAccess,
}

/// The one question every check asks: what may this account do at `path`?
/// The strongest scope held on the path or any prefix above it; a site admin
/// is admin everywhere. Scopes only add, so nothing below can narrow what a
/// row above grants. `locks` are the locked projects
/// (`store::locked_prefixes_blocking`): under one, rows set inside it are
/// ignored.
pub fn effective_scope(config: &Config, user: &User, path: &str, locks: &[String]) -> Option<Scope> {
    explain_scope(config, user, path, None, locks).map(|(scope, _)| scope)
}

/// What the account may do to one app, which sits in `folder` (empty for
/// the root): the strongest scope over the app's path, or viewer if the
/// account holds access given on the app itself. Under a locked project
/// that app access is ignored, like any row set inside the lock.
pub fn app_scope(config: &Config, user: &User, folder: &str, app: &str, locks: &[String]) -> Option<Scope> {
    let path = if folder.is_empty() { app.to_string() } else { format!("{folder}/{app}") };
    explain_scope(config, user, &path, Some(app), locks).map(|(scope, _)| scope)
}

/// The scope and the place it comes from: the same rule as
/// [`effective_scope`] and [`app_scope`], with the reason kept, for the
/// "check a person" box. Pass `app` when `path` is an app's path.
pub fn explain_scope(
    config: &Config,
    user: &User,
    path: &str,
    app: Option<&str>,
    locks: &[String],
) -> Option<(Scope, AccessSource)> {
    if user.is_admin {
        return Some((Scope::Admin, AccessSource::SiteAdmin));
    }
    let lock = lock_over(path, locks);
    let best = scopes_for(config, &user.id)
        .into_iter()
        .filter(|(prefix, _)| row_counts(prefix, path, lock))
        // The strongest wins; between equals, the nearest row names it.
        .max_by(|(pa, a), (pb, b)| a.cmp(b).then(pa.len().cmp(&pb.len())))
        .map(|(prefix, scope)| (scope, AccessSource::Row(prefix)));
    let app_access = match app {
        Some(app) if lock.is_none() && has_grant(config, user, app) => Some((Scope::Viewer, AccessSource::AppAccess)),
        _ => None,
    };
    match (best, app_access) {
        (Some(row), _) => Some(row),
        (None, other) => other,
    }
}

/// The folder a new app goes in when the caller names none: the one folder
/// the account is editor or admin of. The root if it holds that there;
/// nothing if it holds several folders and must say which.
pub fn default_folder_for(config: &Config, user: &User) -> Option<String> {
    if user.is_admin {
        return Some(String::new());
    }
    let mut folders: Vec<String> = scopes_for(config, &user.id)
        .into_iter()
        .filter(|(_, scope)| *scope >= Scope::Editor)
        .map(|(prefix, _)| prefix)
        .collect();
    if folders.iter().any(String::is_empty) {
        return Some(String::new());
    }
    folders.sort();
    folders.dedup();
    // Folders nested in one another are one choice: the outermost.
    let outermost: Vec<String> = folders
        .iter()
        .filter(|f| !folders.iter().any(|other| other != *f && prefix_covers(other, f)))
        .cloned()
        .collect();
    match outermost.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// Whether the account holds `at_least` anywhere at all. What decides if a
/// client it connects may publish.
pub fn holds_anywhere(config: &Config, user: &User, at_least: Scope) -> bool {
    user.is_admin || scopes_for(config, &user.id).into_iter().any(|(_, scope)| scope >= at_least)
}

/// Whether the account holds any scope strictly inside `prefix`, which is
/// what lets them walk down the tree to it.
pub fn holds_below(config: &Config, user: &User, prefix: &str) -> bool {
    scopes_for(config, &user.id)
        .into_iter()
        .any(|(held, _)| held != prefix && prefix_covers(prefix, &held))
}

/// Moves an app's own scope rows when the app moves in the tree, so a scope
/// given on the app follows it.
/// Moves every scope row at `from` or below it to the same place under
/// `to`, in one transaction. Running it again finds nothing to move, so a
/// rename that stopped halfway can simply be run again.
pub fn move_scope_tree(config: &Config, from: &str, to: &str) -> Result<usize, String> {
    store::of(config).move_scope_tree(from, to)
}

/// Takes every permission an app held away with it: the access rows at its
/// path and below, and its old per-app grants. Returns them, so whoever
/// removes the app can keep a copy with the rest of what was removed. A
/// later app or project at the same path must start with nobody on it.
pub fn forget_app(config: &Config, app: &str, path: &str) -> Result<serde_json::Value, String> {
    store::of(config).forget_app(app, path)
}

/// Removes every scope row at `path` or below it.
pub fn remove_scope_tree(config: &Config, path: &str) -> Result<usize, String> {
    store::of(config).remove_scope_tree(path)
}

pub fn move_scopes(config: &Config, from: &str, to: &str) -> Result<(), String> {
    store::of(config).rename_scope(from, to)
}

/// The site session cookie's name. In subdomain mode over TLS it carries
/// the `__Host-` prefix, which a browser accepts only from the host itself
/// with no `Domain`: an app on a sibling host cannot plant a session of its
/// choosing on the main host by setting a cookie for the parent domain.
pub(crate) fn site_cookie_name(config: &Config) -> &'static str {
    if config.apps.is_some() && !secure_flag(config).is_empty() {
        "__Host-ts_session"
    } else {
        SESSION_COOKIE
    }
}

/// The app session cookie's name on an app host, where the host already
/// says which app it is. `__Host-` for the same reason as the site's.
fn app_host_cookie_name(config: &Config) -> &'static str {
    match &config.apps {
        Some(apps) if apps.secure() => "__Host-ts_app",
        _ => "ts_app",
    }
}

/// The cookie that ties a handoff to the browser that began it. See
/// `begin_handoff`.
fn handoff_cookie_name(config: &Config) -> &'static str {
    match &config.apps {
        Some(apps) if apps.secure() => "__Host-ts_handoff",
        _ => "ts_handoff",
    }
}

/// `Secure;` for an app host's cookies, when the browser will keep one.
fn app_host_secure_flag(config: &Config) -> &'static str {
    match &config.apps {
        Some(apps) if apps.secure() => " Secure;",
        _ => "",
    }
}

pub(crate) fn cookie_value(header: Option<&str>, name: &str) -> Option<String> {
    header?
        .split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(cookie, _)| *cookie == name)
        .map(|(_, value)| value.to_string())
}

/// Reads the site session cookie out of a Cookie header. An app host never
/// receives it, being another host, and nothing there asks for it.
pub fn token_from_cookies(config: &Config, header: Option<&str>) -> Option<String> {
    cookie_value(header, site_cookie_name(config))
}

/// Reads one app's session cookie. In path mode a request under `/p/appB/`
/// never carries app A's cookie, so this returns nothing for a script
/// asking on another app's behalf. In subdomain mode the cookie belongs to
/// the app's host, and a token minted for another app fails the scope test
/// wherever it is presented.
pub fn app_token_from_cookies(config: &Config, header: Option<&str>, app: &str) -> Option<String> {
    match &config.apps {
        Some(_) => cookie_value(header, app_host_cookie_name(config)),
        None => cookie_value(header, &app_cookie_name(app)),
    }
}

/// `Secure` whenever the site is reached over TLS, which is every real
/// deployment. A plain-http address — a LAN box, a laptop — would have the
/// browser drop a Secure cookie on the floor and sign-in would silently do
/// nothing, so there the flag is left off. The address is the deployment's
/// own word for how it is reached; nothing from the request decides this.
pub(crate) fn secure_flag(config: &Config) -> &'static str {
    match config.base_url.as_deref() {
        Some(base) if base.starts_with("http://") => "",
        _ => " Secure;",
    }
}

pub fn set_cookie_header(config: &Config, token: &str) -> String {
    format!(
        "{}={token}; Path=/; HttpOnly; SameSite=Lax;{} Max-Age={}",
        site_cookie_name(config),
        secure_flag(config),
        SESSION_LIFETIME.as_secs()
    )
}

/// Scoped to the app's own subtree. Everything else matches the site cookie:
/// out of reach of script, and never sent over plain HTTP. In subdomain mode
/// it is a host-only cookie of the app's host: no `Domain`, so no other
/// host is ever sent it.
pub fn set_app_cookie_header(config: &Config, app: &str, token: &str, max_age: u64) -> String {
    if config.apps.is_some() {
        return format!(
            "{name}={token}; Path=/; HttpOnly; SameSite=Lax;{secure} Max-Age={max_age}",
            name = app_host_cookie_name(config),
            secure = app_host_secure_flag(config),
        );
    }
    format!(
        "{name}={token}; Path={path}; HttpOnly; SameSite=Lax;{secure} Max-Age={max_age}",
        name = app_cookie_name(app),
        path = app_cookie_path(app),
        secure = secure_flag(config),
    )
}

pub fn clear_cookie_header(config: &Config) -> String {
    format!(
        "{}=; Path=/; HttpOnly; SameSite=Lax;{} Max-Age=0",
        site_cookie_name(config),
        secure_flag(config)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> (tempfile::TempDir, Config) {
        let dir = tempfile::tempdir().unwrap();
        (
            tempfile::tempdir().unwrap(),
            Config::local(dir.keep(), "test-token"),
        )
    }


    // --- scopes -------------------------------------------------------------

    fn person(config: &Config, email: &str) -> User {
        sign_up(config, email, "correct horse battery").unwrap()
    }

    #[test]
    fn the_strongest_scope_above_a_path_applies_and_nothing_narrows_it() {
        let (_t, config) = config();
        let ann = person(&config, "ann@example.com");
        grant_scope(&config, "ann@example.com", "ops", Scope::Admin, None).unwrap();
        grant_scope(&config, "ann@example.com", "ops/yard", Scope::Viewer, None).unwrap();
        assert_eq!(effective_scope(&config, &ann, "ops/yard/checklist", &[]), Some(Scope::Admin), "a weaker row below narrowed an admin above");
        assert_eq!(effective_scope(&config, &ann, "ops", &[]), Some(Scope::Admin));
        assert_eq!(effective_scope(&config, &ann, "finance", &[]), None);
        assert_eq!(effective_scope(&config, &ann, "opsx", &[]), None, "a prefix matched by text, not by segment");
    }

    #[test]
    fn one_person_holds_many_scopes_and_each_applies_in_its_place() {
        let (_t, config) = config();
        let bo = person(&config, "bo@example.com");
        grant_scope(&config, "bo@example.com", "ops/warehouse", Scope::Editor, None).unwrap();
        grant_scope(&config, "bo@example.com", "finance/reports", Scope::Viewer, None).unwrap();
        grant_scope(&config, "bo@example.com", "labs", Scope::Admin, None).unwrap();
        assert_eq!(effective_scope(&config, &bo, "ops/warehouse/tool", &[]), Some(Scope::Editor));
        assert_eq!(effective_scope(&config, &bo, "finance/reports/q3", &[]), Some(Scope::Viewer));
        assert_eq!(effective_scope(&config, &bo, "labs/x/y", &[]), Some(Scope::Admin));
        assert_eq!(effective_scope(&config, &bo, "finance/ledger", &[]), None);
        assert!(holds_anywhere(&config, &bo, Scope::Editor));
        assert!(holds_below(&config, &bo, "finance"));
        assert!(!holds_below(&config, &bo, "ops/warehouse"), "a row at the folder itself is not below it");
        assert_eq!(default_folder_for(&config, &bo), None, "editor in two folders has to say which");
        assert_eq!(scopes_for(&config, &bo.id).len(), 3);
    }

    #[test]
    fn a_grant_on_an_app_is_viewer_on_that_app_wherever_it_sits() {
        let (_t, config) = config();
        let cy = person(&config, "cy@example.com");
        grant(&config, "cy@example.com", "ledger", "editor").unwrap();
        assert_eq!(app_scope(&config, &cy, "finance", "ledger", &[]), Some(Scope::Viewer));
        assert_eq!(app_scope(&config, &cy, "", "ledger", &[]), Some(Scope::Viewer));
        assert_eq!(app_scope(&config, &cy, "finance", "other", &[]), None);
        revoke(&config, "cy@example.com", "ledger").unwrap();
        assert_eq!(app_scope(&config, &cy, "finance", "ledger", &[]), None, "a revoked grant still opened the app");
        // A real scope on the folder is what it is, grant or not.
        grant_scope(&config, "cy@example.com", "finance", Scope::Editor, None).unwrap();
        assert_eq!(app_scope(&config, &cy, "finance", "ledger", &[]), Some(Scope::Editor));
    }

    #[test]
    fn a_site_admin_is_admin_everywhere_and_a_scope_needs_a_valid_prefix() {
        let (_t, config) = config();
        let root = sign_up_as(&config, "root@example.com", "correct horse battery", true).unwrap();
        assert_eq!(effective_scope(&config, &root, "anything/at/all", &[]), Some(Scope::Admin));
        assert_eq!(default_folder_for(&config, &root), Some(String::new()));
        assert!(grant_scope(&config, "root@example.com", "../x", Scope::Viewer, None).is_err());
        assert!(grant_scope(&config, "root@example.com", ".site", Scope::Viewer, None).is_err());
        assert!(grant_scope(&config, "nobody@example.com", "ops", Scope::Viewer, None).is_err());
        assert!(revoke_scope(&config, "root@example.com", "ops").is_err(), "revoking nothing said yes");
    }

    #[test]
    fn an_apps_own_scopes_follow_it_when_it_moves() {
        let (_t, config) = config();
        let di = person(&config, "di@example.com");
        grant_scope(&config, "di@example.com", "tool", Scope::Editor, None).unwrap();
        assert_eq!(effective_scope(&config, &di, "tool", &[]), Some(Scope::Editor));
        move_scopes(&config, "tool", "ops/tool").unwrap();
        assert_eq!(effective_scope(&config, &di, "tool", &[]), None);
        assert_eq!(effective_scope(&config, &di, "ops/tool", &[]), Some(Scope::Editor));
    }

    #[test]
    fn a_password_is_never_stored_in_the_clear() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();

        let conn = crate::accounts::store::sqlite::open(&config).unwrap();
        let stored: String = conn
            .query_row("select password_hash from users", [], |row| row.get(0))
            .unwrap();
        assert!(!stored.contains("correct horse"));
        assert!(stored.starts_with("$argon2"), "got {stored}");
    }

    #[test]
    fn signing_in_needs_the_right_password() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();

        assert!(log_in(&config, "someone@example.com", "wrong").is_err());
        let (user, token) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();
        assert_eq!(user.email, "someone@example.com");
        assert_eq!(site_session_user(&config, &token).unwrap(), user);
    }

    #[test]
    fn a_wrong_password_and_an_unknown_account_are_indistinguishable() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();

        let wrong = log_in(&config, "someone@example.com", "nope").unwrap_err();
        let missing = log_in(&config, "nobody@example.com", "nope").unwrap_err();
        assert_eq!(wrong, missing, "the error tells an attacker which exists");
    }

    #[test]
    fn email_case_and_spacing_do_not_create_a_second_account() {
        let (_t, config) = config();
        sign_up(&config, "Someone@Example.com", "correct horse battery").unwrap();
        assert!(sign_up(&config, "  someone@example.com ", "another password").is_err());
        assert!(log_in(&config, "SOMEONE@EXAMPLE.COM", "correct horse battery").is_ok());
    }

    #[test]
    fn weak_input_is_refused() {
        let (_t, config) = config();
        assert!(sign_up(&config, "not-an-email", "correct horse battery").is_err());
        assert!(sign_up(&config, "someone@example.com", "short").is_err());
    }

    #[test]
    fn sessions_are_stored_hashed_so_the_table_is_not_a_set_of_keys() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, token) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();

        let conn = crate::accounts::store::sqlite::open(&config).unwrap();
        let stored: String = conn
            .query_row("select token_hash from sessions", [], |row| row.get(0))
            .unwrap();
        assert_ne!(stored, token);
        assert_eq!(stored, hash_token(&token));
    }

    #[test]
    fn logging_out_ends_the_session() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, token) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();

        log_out(&config, &token).unwrap();
        assert!(site_session_user(&config, &token).is_none());
    }

    #[test]
    fn an_expired_session_stops_working() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, token) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();

        let conn = crate::accounts::store::sqlite::open(&config).unwrap();
        conn.execute("update sessions set expires_at = 1", []).unwrap();
        assert!(site_session_user(&config, &token).is_none());
    }

    #[test]
    fn an_invented_token_is_worthless() {
        let (_t, config) = config();
        assert!(site_session_user(&config, "not-a-real-token").is_none());
        assert!(app_session_user(&config, "not-a-real-token", "app").is_none());
    }

    /// The tiers are separate credentials, not two names for one.
    #[test]
    fn a_site_session_is_not_an_app_session_and_the_reverse() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, site) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, app, _) = create_app_session(&config, &site, "notes").unwrap();

        assert!(app_session_user(&config, &site, "notes").is_none());
        assert!(site_session_user(&config, &app).is_none());
        assert!(app_session_user(&config, &app, "notes").is_some());
    }

    #[test]
    fn an_app_session_only_speaks_for_its_own_app() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, site) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, notes, _) = create_app_session(&config, &site, "notes").unwrap();

        assert!(app_session_user(&config, &notes, "notes").is_some());
        assert!(app_session_user(&config, &notes, "invoices").is_none());
    }

    /// Otherwise reaching one app would be a step towards reaching the next.
    #[test]
    fn an_app_session_cannot_mint_another_app_session() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, site) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, notes, _) = create_app_session(&config, &site, "notes").unwrap();

        assert!(create_app_session(&config, &notes, "invoices").is_err());
    }

    #[test]
    fn an_app_session_needs_a_live_site_session_and_a_real_app_name() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, site) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();

        assert!(create_app_session(&config, "forged", "notes").is_err());
        for bad in ["../etc", "a/b", "", "with space"] {
            assert!(
                create_app_session(&config, &site, bad).is_err(),
                "minted a session scoped to {bad:?}"
            );
        }
    }

    #[test]
    fn an_app_session_never_outlives_the_site_session() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, site) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();

        // A site session about to expire cannot hand out a longer-lived one.
        let conn = crate::accounts::store::sqlite::open(&config).unwrap();
        let soon = now() + 60;
        conn.execute("update sessions set expires_at = ?", [soon as i64])
            .unwrap();

        let (_, _, max_age) = create_app_session(&config, &site, "notes").unwrap();
        assert!(max_age <= 60, "app session outlived its site session");

        let expires: i64 = conn
            .query_row(
                "select expires_at from sessions where scope = 'notes'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(expires <= soon as i64);
    }

    #[test]
    fn signing_out_takes_every_app_session_with_it() {
        let (_t, config) = config();
        sign_up(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, site) = log_in(&config, "someone@example.com", "correct horse battery").unwrap();
        let (_, notes, _) = create_app_session(&config, &site, "notes").unwrap();
        let (_, invoices, _) = create_app_session(&config, &site, "invoices").unwrap();

        log_out(&config, &site).unwrap();
        assert!(site_session_user(&config, &site).is_none());
        assert!(app_session_user(&config, &notes, "notes").is_none());
        assert!(app_session_user(&config, &invoices, "invoices").is_none());
    }

    #[test]
    fn grants_are_per_app() {
        let (_t, config) = config();
        let user = sign_up(&config, "someone@example.com", "correct horse battery").unwrap();

        assert!(!has_grant(&config, &user, "private"));
        grant(&config, "someone@example.com", "private", "viewer").unwrap();
        assert!(has_grant(&config, &user, "private"));
        // A grant on one app says nothing about another.
        assert!(!has_grant(&config, &user, "other"));

        revoke(&config, "someone@example.com", "private").unwrap();
        assert!(!has_grant(&config, &user, "private"));
    }

    #[test]
    fn the_session_cookie_is_read_from_a_crowded_header() {
        let crowded = Some("theme=dark; ts_session=abc123; ts_app_notes=def456; other=1");
        let (_dir, config) = config();
        assert_eq!(token_from_cookies(&config, crowded).unwrap(), "abc123");
        assert_eq!(app_token_from_cookies(&config, crowded, "notes").unwrap(), "def456");
        // A neighbour's cookie is not this app's, even in the same header.
        assert!(app_token_from_cookies(&config, crowded, "invoices").is_none());
        assert!(token_from_cookies(&config, Some("theme=dark")).is_none());
        assert!(token_from_cookies(&config, None).is_none());
    }

    #[test]
    fn a_prefixed_cookie_of_toolsites_is_still_toolsites() {
        // An app host's session is `__Host-ts_app`: kept from the handler
        // that would read it and from a handler that would set it.
        for name in ["__Host-ts_app", "__host-ts_session", "__Secure-ts_handoff", "ts_app_notes", " ts_session"] {
            assert!(is_platform_cookie(name), "{name}");
        }
        for name in ["theme", "__Host-theme", "app_ts_", "__Host-"] {
            assert!(!is_platform_cookie(name), "{name}");
        }
        assert_eq!(without_platform_cookies("__Host-ts_app=s; theme=dark; __Host-ts_handoff=n").as_deref(), Some("theme=dark"));
        // The pending two-step sign-in is the platform's in every spelling.
        for name in ["ts_mfa", "__Host-ts_mfa", "__HOST-TS_MFA", "__Secure-ts_mfa", " Ts_Mfa"] {
            assert!(is_platform_cookie(name), "{name}");
        }
        assert_eq!(without_platform_cookies("ts_mfa=p; theme=dark; __Host-ts_mfa=q").as_deref(), Some("theme=dark"));
        assert!(sets_platform_cookie("__Host-ts_app=forged; Path=/; Secure"));
    }

    #[test]
    fn a_form_token_cannot_be_worked_out_from_the_account_id() {
        // A site that signs clients in has no static token; the key must
        // still be one only the server holds.
        let dir = tempfile::tempdir().unwrap();
        let config = Config { valid_tokens: Vec::new(), ..Config::local(dir.path().to_path_buf(), "t") };
        let token = derive_form_token(&config, "user-1");
        let guessable = URL_SAFE_NO_PAD.encode(Sha256::digest(b"form::user-1"));
        assert_ne!(token, guessable);
        // Stable for the same site, different for another.
        assert_eq!(token, derive_form_token(&config, "user-1"));
        let other = tempfile::tempdir().unwrap();
        let elsewhere = Config { valid_tokens: Vec::new(), ..Config::local(other.path().to_path_buf(), "t") };
        assert_ne!(token, derive_form_token(&elsewhere, "user-1"));
    }

    fn deployed_at(base: Option<&str>) -> Config {
        Config {
            base_url: base.map(str::to_string),
            ..Config::local(std::env::temp_dir(), "t")
        }
    }

    #[test]
    fn the_cookie_is_not_reachable_from_script_or_plain_http() {
        // A real address is https, and so is an unset one by default.
        for config in [deployed_at(Some("https://site.test")), deployed_at(None)] {
            for header in [
                set_cookie_header(&config, "abc"),
                set_app_cookie_header(&config, "notes", "abc", 60),
                clear_cookie_header(&config),
            ] {
                assert!(header.contains("HttpOnly"), "{header}");
                assert!(header.contains("Secure"), "{header}");
                assert!(header.contains("SameSite=Lax"), "{header}");
            }
        }
    }

    #[test]
    fn a_plain_http_deployment_gets_a_cookie_the_browser_will_keep() {
        // Otherwise sign-in on a LAN box silently does nothing: the browser
        // drops a Secure cookie set over http.
        let config = deployed_at(Some("http://10.0.0.5:8080"));
        for header in [
            set_cookie_header(&config, "abc"),
            set_app_cookie_header(&config, "notes", "abc", 60),
        ] {
            assert!(!header.contains("Secure"), "{header}");
            assert!(header.contains("HttpOnly"), "{header}");
        }
    }

    #[test]
    fn an_apps_cookie_is_confined_to_that_apps_path() {
        let config = deployed_at(None);
        let header = set_app_cookie_header(&config, "notes", "abc", 60);
        assert!(header.contains("Path=/p/notes/"), "{header}");
        assert!(header.starts_with("ts_app_notes=abc;"), "{header}");
        // The site cookie is the one thing that stays origin-wide.
        assert!(set_cookie_header(&config, "abc").contains("Path=/;"));
    }

    #[test]
    fn a_scope_must_be_one_path_segment_so_it_fits_a_cookie() {
        assert!(valid_app_scope("notes"));
        assert!(valid_app_scope("my-app_2"));
        for bad in ["", "a/b", "..", "with space", "semi;colon", ".hidden"] {
            assert!(!valid_app_scope(bad), "accepted {bad:?} as a scope");
        }
    }

    #[test]
    fn a_background_request_is_not_a_visitor_navigating() {
        fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
            let mut map = HeaderMap::new();
            for (name, value) in pairs {
                map.insert(*name, value.parse().unwrap());
            }
            map
        }
        // A real navigation, and a client that sends no fetch metadata.
        assert!(is_visitor_navigation(&headers(&[
            ("sec-fetch-mode", "navigate"),
            ("sec-fetch-dest", "document"),
        ])));
        assert!(is_visitor_navigation(&headers(&[])));
        // What a script gets to send.
        assert!(!is_visitor_navigation(&headers(&[
            ("sec-fetch-mode", "cors"),
            ("sec-fetch-dest", "empty"),
        ])));
        assert!(!is_visitor_navigation(&headers(&[
            ("sec-fetch-mode", "navigate"),
            ("sec-fetch-dest", "iframe"),
        ])));
    }
}

// --- HTTP surface -------------------------------------------------------
//
// Deliberately small: sign-in, sign-out, and "who am I". Accounts are created
// by the owner over MCP rather than by open registration, so there is no
// public signup route to abuse.

use axum::{
    extract::{Form, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    Json,
};
use std::sync::Arc;

#[derive(serde::Deserialize)]
pub struct NextPage {
    next: Option<String>,
}

/// Only same-site paths, so `?next=` cannot bounce a signed-in visitor to
/// somebody else's domain.
pub(crate) fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(path) if path.starts_with('/') && !path.starts_with("//") => path.to_string(),
        _ => "/".to_string(),
    }
}

/// Whether the browser says this request is the visitor navigating, rather
/// than a page fetching something in the background.
///
/// This is what stops the handoff from being a way around the scoping it
/// exists to serve: without it, a script in app A could `fetch('/auth/handoff
/// ?app=appB')`, the browser would attach the site cookie, and app B's cookie
/// would land in the jar for app A to then use. Fetch metadata headers are
/// forbidden header names, so script cannot forge them, and every browser
/// modern enough to be a threat here sends them. A client that sends none at
/// all — curl, a script on the server side — is taken at face value.
pub(crate) fn is_visitor_navigation(headers: &HeaderMap) -> bool {
    let value = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.to_ascii_lowercase())
    };
    if value("sec-fetch-mode").is_some_and(|mode| mode != "navigate") {
        return false;
    }
    // An iframe is `iframe`, not `document`, so app A cannot mint a cookie by
    // framing app B either.
    if value("sec-fetch-dest").is_some_and(|dest| dest != "document") {
        return false;
    }
    true
}

pub async fn login_form(
    State(config): State<Arc<Config>>,
    Query(params): Query<NextPage>,
) -> Response {
    let next = safe_next(params.next.as_deref());
    let encoded_next = urlencoding::encode(&next);
    if !config.passwords {
        return provider_buttons_page(&config, &encoded_next, StatusCode::OK);
    }
    password_page(&config, &next, "", "")
}

fn password_page(config: &Config, next: &str, email: &str, error: &str) -> Response {
    let markup = crate::ui::sign_in_page(
        "Sign in",
        None,
        maud::html! {
            (crate::ui::sign_in_error(error))
            @if !config.providers.is_empty() {
                (provider_buttons(config, &urlencoding::encode(next)))
                div."divider" { "or" }
            }
            form method="post" action="/auth/login" {
                input type="hidden" name="next" value=(next);
                div."field" {
                    label for="email" { "Email" }
                    input id="email" name="email" type="email" autocomplete="username" required
                        value=(email) autofocus[error.is_empty()] autocapitalize="none" spellcheck="false";
                }
                div."field" {
                    label for="password" { "Password" }
                    input id="password" name="password" type="password" autocomplete="current-password" required;
                }
                button type="submit" { "Sign in" }
            }
        },
        maud::html! {
            "If you forgot your password, ask an admin for a setup link."
        },
    );
    Html(markup.into_string()).into_response()
}

fn provider_buttons(config: &Config, encoded_next: &str) -> maud::Markup {
    maud::html! {
        div."column" {
            @for provider in &config.providers {
                a."btn"."quiet"[config.passwords] href={ "/auth/login/" (provider.slug) "?next=" (encoded_next) } {
                    "Sign in with " (provider.name)
                }
            }
        }
    }
}

/// The sign-in page of a site with passwords off.
fn provider_buttons_page(config: &Config, encoded_next: &str, status: StatusCode) -> Response {
    let markup = crate::ui::sign_in_page(
        "Sign in",
        None,
        provider_buttons(config, encoded_next),
        maud::html! {},
    );
    (status, Html(markup.into_string())).into_response()
}

/// Where a setup link lands on a site with passwords off: there is nothing
/// to set, so it points at the provider buttons.
pub fn signed_in_elsewhere(config: &Config, status: StatusCode) -> Response {
    let markup = crate::ui::form_page(
        "Sign in",
        maud::html! {
            div."column" {
                h1 { "No password needed" }
                p { (passwords_off(config)) }
                a."btn" href="/auth/login" { "Go to sign in" }
            }
        },
    );
    (status, Html(markup.into_string())).into_response()
}

#[derive(serde::Deserialize)]
pub struct Credentials {
    email: String,
    password: String,
    next: Option<String>,
}

pub async fn login_submit(
    State(config): State<Arc<Config>>,
    headers: HeaderMap,
    Form(credentials): Form<Credentials>,
) -> Response {
    let next = safe_next(credentials.next.as_deref());
    if !config.passwords {
        tracing::warn!("password sign-in refused: passwords are off on this site");
        return provider_buttons_page(&config, &urlencoding::encode(&next), StatusCode::FORBIDDEN);
    }
    // Keep the plain-text response for non-browser clients.
    let accepts_html = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|item| item.split(';').next().unwrap_or("").trim() == "text/html"));
    let email = credentials.email.trim().to_owned();
    let worker = config.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        check_password(&worker, &credentials.email, &credentials.password)
    })
    .await;

    match outcome {
        // The password is right; a session, a code page or a setup page
        // follows, as the account and the site's policy require.
        Ok(Ok(user)) => crate::accounts::mfa::sign_in(&config, user, crate::accounts::mfa::Primary::Password, &next).await,
        Ok(Err(message)) if accepts_html => {
            (StatusCode::UNAUTHORIZED, password_page(&config, &next, &email, &message)).into_response()
        }
        Ok(Err(message)) => (StatusCode::UNAUTHORIZED, message).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "Sign-in failed.").into_response(),
    }
}

pub async fn logout(State(config): State<Arc<Config>>, headers: HeaderMap) -> Response {
    if let Some(token) = token_from_cookies(
        &config,
        headers
            .get(header::COOKIE)
            .and_then(|value| value.to_str().ok()),
    ) {
        let worker = config.clone();
        let _ = tokio::task::spawn_blocking(move || log_out(&worker, &token)).await;
    }
    (
        [(header::SET_COOKIE, clear_cookie_header(&config))],
        Redirect::to("/"),
    )
        .into_response()
}

pub async fn me(State(config): State<Arc<Config>>, headers: HeaderMap) -> Response {
    match current_site_user(&config, &headers).await {
        Some(user) => Json(serde_json::json!({ "id": user.id, "email": user.email })).into_response(),
        None => (StatusCode::UNAUTHORIZED, "not signed in").into_response(),
    }
}

#[derive(serde::Deserialize)]
pub struct HandoffParams {
    app: String,
    next: Option<String>,
    /// Subdomain mode only: the nonce the app host put in its handoff
    /// cookie, which the code is bound to.
    state: Option<String>,
}

/// A sign-in on its way from the main host to an app host. The app session
/// is minted on the main host, where the site session is; the app host gets
/// it by presenting the code, once, within a minute, from the browser that
/// holds the matching handoff cookie.
///
/// It carries the app session's token, so it is a credential: kept in
/// `state::Tickets` by the digest of its code, sealed with the site key,
/// spent by the first landing, so neither a dump of the store nor a code
/// presented twice yields the session.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct HandoffTicket {
    pub app: String,
    token: String,
    max_age: u64,
    /// Within the app's path, starting `/p/<app>`.
    next: String,
    state: String,
}

/// How long a code waits for the app host to collect it.
const HANDOFF_TTL: Duration = Duration::from_secs(60);
/// How long the app host waits for the visitor to come back signed in.
const HANDOFF_STATE_LIFETIME: Duration = Duration::from_secs(600);

/// A nonce as `begin_handoff` makes them.
fn valid_state(state: &str) -> bool {
    (20..=64).contains(&state.len()) && state.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Where in an app a visitor is sent back to: a path under `/p/<app>`, or
/// the app's root. Only ever used on the app's own host, so it can name no
/// other host or app. Printable ASCII only, since it becomes a `Location`
/// header that a control character would break.
fn next_within_app(app: &str, next: Option<&str>) -> String {
    let root = format!("/p/{app}");
    match next {
        Some(path)
            if (path == root || path.starts_with(&format!("{root}/")))
                && !path.contains("//")
                && !path.contains('\\')
                && path.chars().all(|c| c.is_ascii_graphic()) =>
        {
            path.to_string()
        }
        _ => format!("{root}/"),
    }
}

/// Subdomain mode: sends a visitor on an app host to the main host to be
/// signed in. A nonce goes both in the redirect and in a host-only cookie
/// here, and the code the main host hands back is good only alongside that
/// cookie. Without it, someone could collect a code for their own account
/// and walk a victim's browser to the landing with it, signing the victim
/// into the app as them. An existing nonce is reused, so two tabs signing
/// in at once do not undo each other.
pub fn begin_handoff(config: &Config, app: &str, next: &str, headers: &HeaderMap) -> Response {
    let state = cookie_value(
        headers.get(header::COOKIE).and_then(|v| v.to_str().ok()),
        handoff_cookie_name(config),
    )
    .filter(|state| valid_state(state))
    .unwrap_or_else(|| crate::content::slug::random_token(32));
    let base = config.base_url.as_deref().unwrap_or(&config.local_base);
    let target = format!(
        "{base}/auth/handoff?app={}&next={}&state={state}",
        urlencoding::encode(app),
        urlencoding::encode(next)
    );
    (
        [
            (
                header::SET_COOKIE,
                format!(
                    "{}={state}; Path=/; HttpOnly; SameSite=Lax;{} Max-Age={}",
                    handoff_cookie_name(config),
                    app_host_secure_flag(config),
                    HANDOFF_STATE_LIFETIME.as_secs()
                ),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        Redirect::to(&target),
    )
        .into_response()
}

/// Trades a site session for a session scoped to one app.
///
/// This is the only door between the two tiers. Being signed in does not
/// admit anyone anywhere by itself; walking through here does, for one app,
/// and hands back a cookie the browser will only ever send to that app.
pub async fn handoff(
    State(config): State<Arc<Config>>,
    Query(params): Query<HandoffParams>,
    headers: HeaderMap,
) -> Response {
    let next = safe_next(params.next.as_deref());
    if params.next.as_deref().is_some_and(|asked| asked != next) {
        tracing::warn!("handoff ignored an off-site destination");
    }
    if !valid_app_scope(&params.app) {
        tracing::warn!("handoff refused: not an app name");
        return (StatusCode::BAD_REQUEST, "invalid app name").into_response();
    }
    if !is_visitor_navigation(&headers) {
        tracing::warn!("handoff refused: not a navigation");
        return (
            StatusCode::FORBIDDEN,
            "an app session is issued to a visitor, not to a script",
        )
            .into_response();
    }

    if config.apps.is_some() {
        return handoff_to_app_host(config, params, headers).await;
    }

    let sign_in = || {
        Redirect::to(&format!(
            "/auth/login?next={}",
            urlencoding::encode(&next)
        ))
        .into_response()
    };
    let Some(site_token) = token_from_cookies(
        &config,
        headers
            .get(header::COOKIE)
            .and_then(|value| value.to_str().ok()),
    ) else {
        return sign_in();
    };

    let app = params.app.clone();
    let worker = config.clone();
    let outcome =
        tokio::task::spawn_blocking(move || create_app_session(&worker, &site_token, &app)).await;

    match outcome {
        Ok(Ok((_, token, max_age))) => (
            [(
                header::SET_COOKIE,
                set_app_cookie_header(&config, &params.app, &token, max_age),
            )],
            Redirect::to(&next),
        )
            .into_response(),
        // An expired or forged site session is not an error to report, it is
        // a reason to sign in again.
        Ok(Err(_)) => sign_in(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "handoff failed").into_response(),
    }
}

/// The handoff in subdomain mode, on the main host: mints the app session
/// from the site session and sends a one-time code for it to the app's own
/// host. The host is built from the configuration and the app's stored
/// label, never from anything in the request, so a code cannot be sent to
/// another app or another host.
async fn handoff_to_app_host(config: Arc<Config>, params: HandoffParams, headers: HeaderMap) -> Response {
    let app = params.app.clone();
    let Some(state) = params.state.clone().filter(|state| valid_state(state)) else {
        tracing::warn!(app = %app, "handoff refused: no state from the app host");
        return (StatusCode::BAD_REQUEST, "Open the app again to sign in.").into_response();
    };
    if !valid_app_scope(&app)
        || !crate::content::store::app_exists(&config, &app).await
        || crate::content::store::is_hidden(&config, &app).await
    {
        tracing::warn!(app = %app, "handoff refused: no such app");
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let next = next_within_app(&app, params.next.as_deref());
    let Some(site_token) = token_from_cookies(&config, headers.get(header::COOKIE).and_then(|v| v.to_str().ok())) else {
        // Back here once signed in, with the same state, so the app host's
        // cookie still matches.
        let again = format!(
            "/auth/handoff?app={}&next={}&state={state}",
            urlencoding::encode(&app),
            urlencoding::encode(&next)
        );
        return Redirect::to(&format!("/auth/login?next={}", urlencoding::encode(&again))).into_response();
    };
    let lookup = (config.clone(), site_token.clone());
    let Some(user) = tokio::task::spawn_blocking(move || site_session_user(&lookup.0, &lookup.1)).await.ok().flatten() else {
        let again = format!(
            "/auth/handoff?app={}&next={}&state={state}",
            urlencoding::encode(&app),
            urlencoding::encode(&next)
        );
        return Redirect::to(&format!("/auth/login?next={}", urlencoding::encode(&again))).into_response();
    };
    // Not worth a session for an app that would refuse this person: the app
    // would learn of a visitor it turned away.
    let within = next.strip_prefix(&format!("/p/{app}")).unwrap_or("/").to_string();
    let gate = crate::content::store::effective_gate(&config, &app, &within).await.gate;
    if !crate::content::serve::admits(&config, &gate, &app, Some(&user)).await {
        tracing::warn!(app = %app, user_id = %user.id, "handoff refused: the gate does not admit this account");
        return (StatusCode::FORBIDDEN, "You do not have access to this app.").into_response();
    }
    let worker = (config.clone(), app.clone());
    let minted = tokio::task::spawn_blocking(move || create_app_session(&worker.0, &site_token, &worker.1)).await;
    let (token, max_age) = match minted {
        Ok(Ok((_, token, max_age))) => (token, max_age),
        Ok(Err(_)) => return Redirect::to(&format!("/auth/login?next={}", urlencoding::encode(&next))).into_response(),
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "handoff failed").into_response(),
    };
    let ticket = HandoffTicket { app: app.clone(), token, max_age, next, state };
    let code = match config.stores.tickets.put(crate::state::tickets::Kind::Handoff, HANDOFF_TTL, &ticket).await {
        Ok(code) => code,
        Err(why) => {
            tracing::error!(app = %app, %why, "handoff failed: the code could not be stored");
            return (StatusCode::SERVICE_UNAVAILABLE, "handoff failed").into_response();
        }
    };
    let lookup = (config.clone(), app.clone());
    let Ok(origin) = tokio::task::spawn_blocking(move || crate::content::origins::app_base(&lookup.0, &lookup.1)).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "handoff failed").into_response();
    };
    ([(header::CACHE_CONTROL, "no-store")], Redirect::to(&format!("{origin}/auth/landing?code={code}"))).into_response()
}

#[derive(serde::Deserialize)]
pub struct LandingParams {
    code: String,
}

/// `GET /auth/landing?code=` on an app host: the end of a handoff. Trades
/// the code for the app's host-only cookie, if the code was minted for this
/// app and this browser holds the handoff cookie it was bound to.
pub async fn landing(
    State(config): State<Arc<Config>>,
    host: Option<axum::Extension<crate::content::origins::AppHost>>,
    Query(params): Query<LandingParams>,
    headers: HeaderMap,
) -> Response {
    let Some(axum::Extension(crate::content::origins::AppHost(host_app))) = host else {
        tracing::warn!("landing refused: not on an app host");
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let ticket = config
        .stores
        .tickets
        .take::<HandoffTicket>(crate::state::tickets::Kind::Handoff, &params.code)
        .await
        .unwrap_or_else(|why| {
            tracing::error!(app = %host_app, %why, "handoff code could not be spent");
            None
        });
    let Some(ticket) = ticket else {
        tracing::warn!(app = %host_app, "landing refused: code unknown, expired or already used");
        return (
            StatusCode::BAD_REQUEST,
            Html(format!(
                "This sign-in link was already used or has expired. <a href=\"/p/{}/\">Open the app again</a>.",
                crate::content::slug::escape_html(&host_app)
            )),
        )
            .into_response();
    };
    if ticket.app != host_app {
        tracing::warn!(host = %host_app, code_for = %ticket.app, "landing refused: a code for another app");
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let held = cookie_value(headers.get(header::COOKIE).and_then(|v| v.to_str().ok()), handoff_cookie_name(&config));
    if held.as_deref() != Some(ticket.state.as_str()) {
        tracing::warn!(app = %host_app, has_cookie = held.is_some(), "landing refused: the code was not begun in this browser");
        return (StatusCode::FORBIDDEN, "This sign-in was begun in another browser. Open the app again.").into_response();
    }
    let mut response = Redirect::to(&ticket.next).into_response();
    let headers = response.headers_mut();
    for cookie in [
        set_app_cookie_header(&config, &ticket.app, &ticket.token, ticket.max_age),
        format!(
            "{}=; Path=/; HttpOnly; SameSite=Lax;{} Max-Age=0",
            handoff_cookie_name(&config),
            app_host_secure_flag(&config)
        ),
    ] {
        if let Ok(value) = header::HeaderValue::from_str(&cookie) {
            headers.append(header::SET_COOKIE, value);
        }
    }
    headers.insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    headers.insert(header::REFERRER_POLICY, header::HeaderValue::from_static("no-referrer"));
    response
}

/// Resolves the caller from their *site* session cookie, if any. Says who the
/// person is; says nothing about what they may reach.
pub async fn current_site_user(config: &Arc<Config>, headers: &HeaderMap) -> Option<User> {
    let token = token_from_cookies(
        config,
        headers
            .get(header::COOKIE)
            .and_then(|value| value.to_str().ok()),
    )?;
    let config = config.clone();
    tokio::task::spawn_blocking(move || site_session_user(&config, &token))
        .await
        .ok()
        .flatten()
}

/// Resolves the caller from the cookie scoped to `app`, and only that cookie.
/// This is what an app's gate and its `identity.current-user` import run on.
pub async fn current_app_user(config: &Arc<Config>, app: &str, headers: &HeaderMap) -> Option<User> {
    let token = app_token_from_cookies(
        config,
        headers
            .get(header::COOKIE)
            .and_then(|value| value.to_str().ok()),
        app,
    )?;
    let (config, app) = (config.clone(), app.to_string());
    tokio::task::spawn_blocking(move || app_session_user(&config, &token, &app))
        .await
        .ok()
        .flatten()
}

// --- admin queries ------------------------------------------------------

pub struct Account {
    pub email: String,
    pub created: String,
    pub is_admin: bool,
    pub is_active: bool,
    /// Two-step sign-in is on.
    pub mfa: bool,
}

/// Turns an account off, or back on, and answers its id. Existing sessions
/// are dropped rather than left to expire, so access ends now; the session
/// lookup also refuses a disabled account, which covers anything issued in
/// between. Its MCP clients are the platform's to end, with the id.
pub fn set_active(config: &Config, email: &str, active: bool) -> Result<String, String> {
    let accounts = store::of(config);
    let email = normalise(email);
    let Some(user_id) = accounts.set_disabled(&email, if active { None } else { Some(now() as i64) })? else {
        return Err(format!("no account for {email}"));
    };
    if !active {
        accounts.delete_sessions_for(&user_id, None)?;
    }
    Ok(user_id)
}

/// Makes an account a site admin or takes that away, and answers its id.
/// Takes effect on the account's next request: a session reads the flag
/// from the account each time, so nothing here needs ending. Stopping the
/// account's clients is the platform's to do, as it is for `set_active`.
pub fn set_admin(config: &Config, email: &str, is_admin: bool) -> Result<String, String> {
    let email = normalise(email);
    store::of(config).set_admin(&email, is_admin)?.ok_or_else(|| format!("no account for {email}"))
}

/// Whether `email`, as a form might spell it, is this account's.
pub fn is_same_email(email: &str, user: &User) -> bool {
    normalise(email) == user.email
}

fn account_from_row(row: store::UserRow) -> Account {
    let days = now().saturating_sub(row.created_at as u64) / 86_400;
    Account {
        email: row.email,
        created: match days {
            0 => "Today".into(),
            1 => "1 day ago".into(),
            n => format!("{n} days ago"),
        },
        is_admin: row.is_admin,
        is_active: row.disabled_at.is_none(),
        mfa: row.mfa,
    }
}

pub fn list_accounts(config: &Config) -> Result<Vec<Account>, String> {
    Ok(store::of(config).list_users()?.into_iter().map(account_from_row).collect())
}

pub type AccountPage = store::UserPage<Account>;

pub fn account_page(config: &Config, q: &str, requested: usize, size: usize) -> Result<AccountPage, String> {
    let size = size.clamp(1, i64::MAX as usize);
    let result = store::of(config).user_page(&normalise(q), requested, size)?;
    Ok(AccountPage {
        count: result.count,
        total: result.total,
        page: result.page,
        pages: result.pages,
        rows: result.rows.into_iter().map(account_from_row).collect(),
    })
}

pub fn search_emails(config: &Config, q: &str, limit: usize) -> Result<Vec<String>, String> {
    store::of(config).search_emails(&normalise(q), limit.min(i64::MAX as usize) as i64)
}

pub fn candidate_emails(config: &Config, q: &str, path: &str, app: Option<&str>, limit: usize) -> Result<Vec<String>, String> {
    store::of(config).candidate_emails(&normalise(q), path, app, limit.min(i64::MAX as usize) as i64)
}

pub struct AccountDetail {
    pub account: Account,
    pub grants: Vec<(String, String)>,
    pub scopes: Vec<ScopeGrant>,
}

/// Fetch only this person's access, even when their account is disabled.
pub fn account_detail(config: &Config, email: &str) -> Result<Option<AccountDetail>, String> {
    let accounts = store::of(config);
    let Some((user_id, row)) = accounts.user_detail(&normalise(email))? else {
        return Ok(None);
    };
    let grants = accounts.grants_for(&user_id)?;
    let scopes = accounts.scopes_for(&user_id)?
        .into_iter()
        .filter_map(|(prefix, word)| Scope::parse(&word).map(|scope| ScopeGrant {
            email: row.email.clone(),
            user_id: user_id.clone(),
            prefix,
            scope,
        }))
        .collect();
    Ok(Some(AccountDetail { account: account_from_row(row), grants, scopes }))
}

/// Every grant on the site: app, account, role.
pub fn list_grants(config: &Config) -> Result<Vec<(String, String, String)>, String> {
    store::of(config).list_grants()
}

/// A value only this server can produce for this account, used to tie an
/// admin form to the session that rendered it. Derived from the account and
/// the server's own secret, so it is not the session token and cannot be
/// replayed as one.
pub fn derive_form_token(config: &Config, user_id: &str) -> String {
    let secret = URL_SAFE_NO_PAD.encode(form_secret(config));
    URL_SAFE_NO_PAD.encode(Sha256::digest(format!("form:{secret}:{user_id}").as_bytes()))
}

/// The key form tokens are derived with: 32 random bytes kept in
/// `.site/form.key`, made on first use. It used to be the static MCP token,
/// which a site that signs clients in does not have; then the key was empty
/// and anyone who knew an account's id could work out its form token. An
/// app's own code learns ids through `identity`, and every app shares this
/// origin, so the key has to be one only the server holds.
///
/// On Postgres every runner must derive the same tokens, so the key comes
/// from the site key instead of a file one runner made.
fn form_secret(config: &Config) -> [u8; 32] {
    if config.stores.is_postgres() {
        return crate::seal::form_key(config).unwrap_or_else(|why| {
            // A random key fails every form rather than accepting a guessable one.
            tracing::error!(%why, "no form key: admin forms fail until TOOLSITE_SECRET_KEY is set");
            let mut key = [0u8; 32];
            rand::rng().fill_bytes(&mut key);
            key
        });
    }
    let path = config.data_dir.join(".site").join("form.key");
    if let Ok(bytes) = std::fs::read(&path)
        && let Ok(key) = <[u8; 32]>::try_from(bytes.as_slice())
    {
        return key;
    }
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Written through a temp file so two first requests cannot both win
    // with different keys and leave pages carrying a token that fails.
    let temp = path.with_extension(format!("tmp{}", crate::content::slug::random_token(6)));
    if std::fs::write(&temp, key).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600));
        }
        // Keep whichever key reached the disk first.
        if std::fs::hard_link(&temp, &path).is_err() {
            let _ = std::fs::remove_file(&temp);
            if let Ok(bytes) = std::fs::read(&path)
                && let Ok(existing) = <[u8; 32]>::try_from(bytes.as_slice())
            {
                return existing;
            }
        }
        let _ = std::fs::remove_file(&temp);
    }
    key
}

// --- invitations --------------------------------------------------------

/// Long enough to reach someone by whatever channel, short enough that a
/// forgotten link is not a standing way in.
const INVITE_LIFETIME: Duration = Duration::from_secs(60 * 60 * 48);

/// Creates an account nobody can sign in to yet, and a one-time link for
/// setting its password. The password never passes through whoever is doing
/// the inviting — not their shell history, not their clipboard.
pub fn invite(config: &Config, email: &str, is_admin: bool) -> Result<(User, String), String> {
    let user = add_account(config, email, is_admin)?;
    let token = new_invite(&*store::of(config), &user.id)?;
    Ok((user, token))
}

/// An account with no password and no setup link: on a site with passwords
/// off, the person signs in through a provider with this email and lands
/// on it. An admin may make it one, unlike an account a provider creates.
pub fn add_account(config: &Config, email: &str, is_admin: bool) -> Result<User, String> {
    let email = normalise(email);
    if !email.contains('@') || email.len() < 3 {
        return Err("Enter a valid email address.".into());
    }

    let accounts = store::of(config);
    let user = User {
        id: crate::content::slug::random_token(16),
        email,
        is_admin,
    };
    if !accounts.insert_user(&user, None, now() as i64)? {
        return Err("An account with this email exists.".into());
    }
    Ok(user)
}

/// Issues a fresh invitation for an existing account, replacing any
/// outstanding one so an old link stops working.
pub fn reinvite(config: &Config, email: &str) -> Result<String, String> {
    if !config.passwords {
        return Err(passwords_off(config));
    }
    let accounts = store::of(config);
    let id = account_id(&*accounts, &normalise(email))?;
    new_invite(&*accounts, &id)
}

fn new_invite(accounts: &dyn store::AccountStore, user_id: &str) -> Result<String, String> {
    let token = crate::content::slug::random_token(48);
    accounts.replace_invite(user_id, &hash_token(&token), (now() + INVITE_LIFETIME.as_secs()) as i64)?;
    Ok(token)
}

/// Who an invitation is for, without spending it.
pub fn invited_account(config: &Config, token: &str) -> Option<User> {
    store::of(config).invited(&hash_token(token), now() as i64).ok().flatten()
}

/// Spends an invitation: sets the password. The invitation is consumed
/// whether or not anything else follows, so a link works exactly once. The
/// session that follows is `mfa::after_primary`'s to give, since a setup
/// link is also how someone with two-step sign-in gets back in.
///
/// A setup link is also the reset for a forgotten or leaked password, so
/// every session and pending sign-in of the account ends: whatever the old
/// password opened closes with it.
pub fn accept_invite(config: &Config, token: &str, password: &str) -> Result<User, String> {
    if !config.passwords {
        return Err(passwords_off(config));
    }
    invited_account(config, token).ok_or("This link is not valid.")?;
    if password.chars().count() < 8 {
        return Err("Enter a password of at least 8 characters.".into());
    }

    let hash = hash_password(password)?;

    // Spent before anything is set, in one conditional write: two requests
    // with one link cannot both choose the password.
    let accounts = store::of(config);
    let user = accounts
        .take_invite(&hash_token(token), now() as i64)?
        .ok_or("This link is not valid.")?;
    accounts.set_password_hash(&user.id, &hash)?;
    accounts.delete_sessions_for(&user.id, None)?;
    accounts.delete_pending_for(&user.id)?;
    Ok(user)
}

/// Where to send someone to finish setting up. Absolute when the deployment
/// knows its own address, since this is meant to be pasted into a message.
pub fn invite_url(config: &Config, token: &str) -> String {
    let base = config.base_url.as_deref().unwrap_or(&config.local_base);
    format!("{base}/auth/setup?token={token}")
}

#[derive(serde::Deserialize)]
pub struct InviteToken {
    token: String,
}

pub async fn setup_form(
    State(config): State<Arc<Config>>,
    Query(params): Query<InviteToken>,
) -> Response {
    if !config.passwords {
        return signed_in_elsewhere(&config, StatusCode::GONE);
    }
    let token = params.token.clone();
    let config2 = config.clone();
    let account =
        tokio::task::spawn_blocking(move || invited_account(&config2, &token))
            .await
            .ok()
            .flatten();

    let Some(account) = account else {
        return (
            StatusCode::GONE,
            "This link has expired or was used before.",
        )
            .into_response();
    };

    let markup = crate::ui::form_page(
        "Set a password",
        maud::html! {
            form."column" method="post" action="/auth/setup" {
                h1 { "Set a password" }
                input type="hidden" name="token" value=(params.token);
                // A password manager needs the account name in the same form
                // to save the pair; without it, it stores a password with no
                // username and asks the person to type the email by hand.
                input type="email" name="email" value=(account.email)
                      autocomplete="username" readonly;
                input name="password" type="password" placeholder="Password, at least 8 characters"
                      autocomplete="new-password" required autofocus;
                button type="submit" { "Set password and sign in" }
            }
        },
    );
    Html(markup.into_string()).into_response()
}

