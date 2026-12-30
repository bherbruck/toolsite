//! Only the hosted demo may register visitors. Password handles live under
//! .invalid so nobody can pre-register a real person's provider address.
use super::*;
use std::sync::Mutex;
use tokio::sync::Semaphore;

pub(crate) fn enabled(config: &Config) -> bool {
    config.base_url.as_deref() == Some("https://demo.toolsite.ai")
        && config.default_gate == "authenticated"
        && std::env::var("TOOLSITE_DEMO").as_deref() == Ok("1")
}

fn address(name: &str) -> Option<String> {
    let name = name.trim().to_ascii_lowercase();
    ((3..=30).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then(|| format!("{name}@demo.invalid"))
}

pub(super) fn page(config: &Config, next: &str, join: bool, error: &str) -> Response {
    let label = if join {
        "Create demo account"
    } else {
        "Sign in"
    };
    let path = if join { "/auth/join" } else { "/auth/login" };
    let dest = urlencoding::encode(next);
    let html = crate::ui::form_page(
        "Toolsite Demo",
        maud::html! {
            div."column" {
                img src="/favicon.svg" width="36" height="36" alt="";
                h1 { "Toolsite Demo" }
                p."muted" { "Plan a delivery route, schedule a production line or model cash flow with sample data." }
                @if !join {
                    a."btn" href={ "/auth/join?next=" (dest) } { "Create demo account" }
                    @for provider in &config.providers {
                        a."btn quiet" href={ "/auth/login/" (provider.slug) "?next=" (dest) } { "Sign in with " (provider.name) }
                    }
                    h3 { "Sign in with a password" }
                }
                @if !error.is_empty() { p role="alert" { (error) } }
                form."column" method="post" action=(path) {
                    input type="hidden" name="next" value=(next);
                    label for="name" { @if join { "Choose a username" } @else { "Username or account email" } }
                    input id="name" name="email" type="text" autocomplete="username" autocapitalize="none" required;
                    @if join {
                        small { "Use 3–30 letters, digits, hyphens or underscores. No email needed." }
                    }
                    label for="pw" { @if join { "New password (12 or more characters)" } @else { "Password" } }
                    input id="pw" name="password" type="password" required
                        autocomplete=(if join { "new-password" } else { "current-password" }) minlength=(if join { 12 } else { 1 });
                    @if join { small."muted" { "Use a unique password. Demo usernames have no email recovery. Use sample data only." } }
                    button."btn quiet" type="submit" { (label) }
                }
                @if join { a href={ "/auth/login?next=" (dest) } { "Back to sign in" } }
                small."muted" { "Viewer access · " a href="https://github.com/bherbruck/toolsite/tree/demo/toolsite-ai" { "Demo source" } }
            }
        },
    );
    Html(html.into_string()).into_response()
}

pub async fn join_form(State(config): State<Arc<Config>>, Query(p): Query<NextPage>) -> Response {
    if !enabled(&config) || !config.passwords {
        return StatusCode::NOT_FOUND.into_response();
    }
    page(&config, &safe_next(p.next.as_deref()), true, "")
}

pub async fn join(
    State(config): State<Arc<Config>>,
    headers: HeaderMap,
    Form(c): Form<Credentials>,
) -> Response {
    if !enabled(&config) || !config.passwords {
        return StatusCode::NOT_FOUND.into_response();
    }
    if headers.get(header::ORIGIN).and_then(|h| h.to_str().ok()) != config.base_url.as_deref() {
        return StatusCode::FORBIDDEN.into_response();
    }
    submit(config, c, true).await
}

// Bound hashing work on the single small demo instance. Registration has
// its own budget so a busy signup period doesn't consume all login attempts.
static HASHES: Semaphore = Semaphore::const_new(3);
static REGISTRATIONS: Mutex<(u64, u32)> = Mutex::new((0, 0));
static LOGINS: Mutex<(u64, u32)> = Mutex::new((0, 0));

fn admit(join: bool) -> bool {
    let budget = if join { &REGISTRATIONS } else { &LOGINS };
    let mut state = budget.lock().unwrap_or_else(|e| e.into_inner());
    let window = now() / 60;
    if state.0 != window {
        *state = (window, 0);
    }
    if state.1 >= if join { 12 } else { 60 } {
        return false;
    }
    state.1 += 1;
    true
}

pub(super) async fn submit(config: Arc<Config>, c: Credentials, join: bool) -> Response {
    let next = safe_next(c.next.as_deref());
    let fail = |status, msg| (status, page(&config, &next, join, msg)).into_response();
    let email = if !join && c.email.contains('@') {
        c.email.trim().to_lowercase()
    } else if let Some(email) = address(&c.email) {
        email
    } else {
        return fail(
            StatusCode::BAD_REQUEST,
            "Choose a username with 3–30 letters, digits, hyphens or underscores.",
        );
    };
    if join && c.password.chars().count() < 12 {
        return fail(StatusCode::BAD_REQUEST, "Use at least 12 characters.");
    }
    let Ok(permit) = HASHES.try_acquire() else {
        return fail(
            StatusCode::TOO_MANY_REQUESTS,
            "Please try again in a moment.",
        );
    };
    if !admit(join) {
        return fail(
            StatusCode::TOO_MANY_REQUESTS,
            "Please try again in one minute.",
        );
    }
    let worker = config.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if join {
            if list_accounts(&worker)?.len() >= 5000 {
                return Err("Demo full".to_string());
            }
            sign_up(&worker, &email, &c.password)
        } else {
            check_password(&worker, &email, &c.password)
        }
    })
    .await;
    match result {
        Ok(Ok(user)) => {
            crate::accounts::mfa::sign_in(
                &config,
                user,
                crate::accounts::mfa::Primary::Password,
                &next,
            )
            .await
        }
        Ok(Err(e)) if join && e == "An account with this email exists." => {
            fail(StatusCode::CONFLICT, "That username is taken. Try another.")
        }
        Ok(Err(_)) if !join => fail(
            StatusCode::UNAUTHORIZED,
            "Check your username and password.",
        ),
        _ => fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "Demo registration is unavailable. Try again later.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handles_are_separate_from_real_emails() {
        assert_eq!(
            address("Pilot-09").as_deref(),
            Some("pilot-09@demo.invalid")
        );
        for name in ["admin@example.org", "ab", "with spaces", "a.b", "😀", ""] {
            assert_eq!(address(name), None);
        }
    }
}
