//! Browser-only Secrets tab. A listing or a successful write never decrypts
//! anything. Only an explicit reveal, with current Manage access, may do so.

use super::{open, records, seal, valid_app, valid_name};
use crate::{
    accounts::users::Scope,
    config::Config,
    content::catalog,
    platform::{admin, shield::FORM_TOKEN_HEADER},
};
use axum::{
    Json,
    body::{Body, to_bytes},
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use maud::{Markup, PreEscaped, html};
use serde::{Deserialize, Deserializer, de};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Arc};

type Sealed = BTreeMap<String, String>;
type Changes = BTreeMap<String, Option<String>>;

pub(crate) async fn page(State(config): State<Arc<Config>>, headers: HeaderMap, Path(app): Path<String>) -> Response {
    admin::app_tab(config, headers, app, "secrets".into(), None).await
}

// Bind the edit to one app and one state. A revision hashes the randomized
// ciphertext rather than giving the browser a checksum of a secret value.
fn revision(app: &str, sealed: &Sealed) -> String {
    let bytes = serde_json::to_vec(&(app, sealed)).expect("strings serialize");
    data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
}

pub(crate) async fn render(config: &Config, app: &str, token: &str) -> Result<Markup, ()> {
    let sealed = records::of(config).settings(app).await.map_err(|_| ())?;
    let names = serde_json::to_string(&sealed.keys().collect::<Vec<_>>()).map_err(|_| ())?;
    Ok(html! {
        div id="secrets" data-app=(app) data-token=(token) data-revision=(revision(app, &sealed)) data-names=(names) {
            (PreEscaped(include_str!("../../../templates/secrets.html")))
        }
    })
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Reveal {
        revision: String,
        name: String,
    },
    RevealAll {
        revision: String,
    },
    Save {
        revision: String,
        #[serde(deserialize_with = "unique_changes")]
        changes: Changes,
    },
}

// Serde maps usually keep the last value for a repeated key. A bulk edit
// must instead reject ambiguous input before anything is written.
fn unique_changes<'de, D: Deserializer<'de>>(input: D) -> Result<Changes, D::Error> {
    struct Unique;
    impl<'de> de::Visitor<'de> for Unique {
        type Value = Changes;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a map of changes")
        }

        fn visit_map<M: de::MapAccess<'de>>(self, mut entries: M) -> Result<Changes, M::Error> {
            let mut changes = Changes::new();
            while let Some((name, value)) = entries.next_entry::<String, Option<String>>()? {
                if !valid_name(&name) || changes.insert(name, value).is_some() {
                    return Err(de::Error::custom("invalid or duplicate name"));
                }
            }
            Ok(changes)
        }
    }
    input.deserialize_map(Unique)
}

fn same_site(config: &Config, headers: &HeaderMap) -> bool {
    if headers.get("sec-fetch-site").is_some_and(|v| v != "same-origin") {
        return false;
    }
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    if let Some(base) = &config.base_url {
        return url::Url::parse(base).is_ok_and(|url| url.origin().ascii_serialization() == origin);
    }
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    origin == format!("http://{host}") || origin == format!("https://{host}")
}

fn refuse(status: StatusCode, message: &str) -> Response {
    (status, [admin::no_store()], Json(json!({"error": message}))).into_response()
}

fn stale() -> Response {
    refuse(StatusCode::CONFLICT, "Secrets changed. Reload the page before editing.")
}

fn unavailable() -> Response {
    refuse(
        StatusCode::SERVICE_UNAVAILABLE,
        "Secrets are unavailable. Check the site configuration.",
    )
}

pub(crate) async fn action(
    State(config): State<Arc<Config>>,
    Path(app): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let token = headers
        .get(FORM_TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !valid_app(&app) || !same_site(&config, &headers) || token.is_empty() {
        return refuse(StatusCode::FORBIDDEN, "Sign in with Manage access and reload the page.");
    }
    if !headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(';')
                .next()
                .is_some_and(|t| t.trim().eq_ignore_ascii_case("application/json"))
        })
    {
        return refuse(StatusCode::UNSUPPORTED_MEDIA_TYPE, "Expected JSON.");
    }
    let Ok(bytes) = to_bytes(body, 1024 * 1024).await else {
        return refuse(StatusCode::PAYLOAD_TOO_LARGE, "Send at most 1 MiB per update.");
    };
    // Check current permissions after a potentially slow upload. Never reflect
    // validation errors that could include pasted values.
    if admin::checked_app(&config, &headers, token, &app, Scope::Admin).await.is_err() {
        return refuse(StatusCode::FORBIDDEN, "Sign in with Manage access and reload the page.");
    }
    if !catalog::apps(&config).await.contains(&app) {
        return refuse(StatusCode::NOT_FOUND, "App unavailable.");
    }
    let Ok(action) = serde_json::from_slice::<Action>(&bytes) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "Invalid request. Use unique names with letters, numbers or underscores.",
        );
    };
    let expected = match &action {
        Action::Reveal { revision, .. } | Action::RevealAll { revision } | Action::Save { revision, .. } => revision,
    };

    let store = records::of(&config);
    let Ok(mut current) = store.settings(&app).await else {
        return unavailable();
    };
    if revision(&app, &current) != *expected {
        return stale();
    }

    let mut values = None;
    match action {
        Action::Save { changes, .. } => {
            let mut next = current.clone();
            for (key, value) in changes {
                match value {
                    Some(plaintext) => {
                        let Ok(ciphertext) = seal(&config, &plaintext) else {
                            return unavailable();
                        };
                        next.insert(key, ciphertext);
                    }
                    None => {
                        if next.remove(&key).is_none() {
                            return refuse(StatusCode::BAD_REQUEST, "Cannot delete a missing secret.");
                        }
                    }
                }
            }
            match store.replace_settings(&app, &current, &next).await {
                Ok(true) => current = next,
                Ok(false) => return stale(),
                Err(_) => return unavailable(),
            }
        }
        Action::Reveal { name, .. } => {
            let Some(ciphertext) = current.get(&name) else {
                return refuse(StatusCode::NOT_FOUND, "Secret unavailable.");
            };
            let Some(plaintext) = open(&config, ciphertext) else {
                return unavailable();
            };
            values = Some(BTreeMap::from([(name, plaintext)]));
        }
        Action::RevealAll { .. } => {
            let mut all = BTreeMap::new();
            for (key, ciphertext) in &current {
                let Some(plaintext) = open(&config, ciphertext) else {
                    return unavailable();
                };
                all.insert(key.clone(), plaintext);
            }
            values = Some(all);
        }
    }

    let mut result = json!({"revision": revision(&app, &current), "names": current.keys().collect::<Vec<_>>()});
    if let Some(values) = values {
        result["values"] = json!(values);
    }
    ([admin::no_store()], Json(result)).into_response()
}
