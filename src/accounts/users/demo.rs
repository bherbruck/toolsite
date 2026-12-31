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

pub(super) fn page(config: &Config, next: &str, join: bool, error: &str, name: &str) -> Response {
    let path = if join { "/auth/join" } else { "/auth/login" };
    let dest = urlencoding::encode(next);
    let html = crate::ui::sign_in_page(
        if join {
            "Create a demo account"
        } else {
            "Sign in to the demo"
        },
        Some("Demo"),
        maud::html! {
            p."intro" {
                @if join { "Choose a username to try all three apps. No email required." }
                @else { "Plan a delivery route, schedule a production line or explore cash flow with sample data." }
            }
            (crate::ui::sign_in_error(error))
            @if !join && !config.providers.is_empty() {
                div."column" {
                    @for provider in &config.providers {
                        a."btn quiet" href={ "/auth/login/" (provider.slug) "?next=" (dest) } {
                            "Sign in with " (provider.name)
                        }
                    }
                }
                div."divider" { "or" }
            }
            form method="post" action=(path) {
                input type="hidden" name="next" value=(next);
                div."field" {
                    label for="name" { @if join || config.providers.is_empty() { "Username" } @else { "Username or account email" } }
                    input id="name" name="email" type="text" value=(name) autocomplete="username"
                        autocapitalize="none" spellcheck="false" required
                        aria-describedby=[join.then_some("name-help")];
                    @if join {
                        small."help" id="name-help" { "3–30 letters, digits, hyphens or underscores." }
                    }
                }
                div."field" {
                    label for="pw" { "Password" }
                    input id="pw" name="password" type="password" required
                        autocomplete=(if join { "new-password" } else { "current-password" })
                        minlength=(if join { 12 } else { 1 }) aria-describedby=[join.then_some("pw-help")];
                    @if join {
                        small."help" id="pw-help" { "Use a unique password of at least 12 characters. Demo passwords can’t be reset." }
                    }
                }
                button type="submit" { @if join { "Create demo account" } @else { "Sign in" } }
            }
            p."switch" {
                @if join {
                    "Already have an account? " a href={ "/auth/login?next=" (dest) } { "Sign in" }
                } @else {
                    "New here? " a href={ "/auth/join?next=" (dest) } { "Create demo account" }
                }
            }
        },
        maud::html! {
            "Viewer access · " a href="https://github.com/bherbruck/toolsite/tree/demo/toolsite-ai" { "Demo source" }
        },
    );
    Html(html.into_string()).into_response()
}

pub async fn join_form(State(config): State<Arc<Config>>, Query(p): Query<NextPage>) -> Response {
    if !enabled(&config) || !config.passwords {
        return StatusCode::NOT_FOUND.into_response();
    }
    page(&config, &safe_next(p.next.as_deref()), true, "", "")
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
        let next = safe_next(c.next.as_deref());
        return (
            StatusCode::FORBIDDEN,
            page(
                &config,
                &next,
                true,
                "We couldn’t verify this request. Open the demo in a new tab and try again.",
                "",
            ),
        )
            .into_response();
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
    let fail =
        |status, msg| (status, page(&config, &next, join, msg, c.email.trim())).into_response();
    let email = if !join && c.email.contains('@') {
        c.email.trim().to_lowercase()
    } else if let Some(email) = address(&c.email) {
        email
    } else if !join {
        return fail(
            StatusCode::UNAUTHORIZED,
            "Incorrect username or password. Try again.",
        );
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
            "Incorrect username or password. Try again.",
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
