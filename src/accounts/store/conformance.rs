//! One suite every account store must pass, run on SQLite always and on
//! Postgres when `TOOLSITE_TEST_DATABASE_URL` names a server
//! (`scripts/test-postgres.sh` starts one). The rules above the store have
//! their own tests; these pin what the rules rely on: rows come back as
//! they went in, one account's rows never answer for another's, and every
//! single-use write lets exactly one of many concurrent callers through.

use super::{postgres::PostgresAccounts, sqlite::SqliteAccounts, AccountStore};
use crate::{accounts::users::User, config::Config, state};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    LazyLock,
};

const NOW: i64 = 1_800_000_000;

fn person(store: &dyn AccountStore, email: &str) -> User {
    let user = User { id: crate::content::slug::random_token(16), email: email.into(), is_admin: false };
    assert!(store.insert_user(&user, Some("$argon2id$stand-in"), NOW).unwrap(), "{email} was taken");
    user
}

/// Runs `attempt` on `n` threads at once and counts the ones answered
/// `true`.
fn race(n: usize, attempt: impl Fn() -> bool + Sync) -> usize {
    let wins = AtomicUsize::new(0);
    let gate = std::sync::Barrier::new(n);
    std::thread::scope(|scope| {
        for _ in 0..n {
            scope.spawn(|| {
                gate.wait();
                if attempt() {
                    wins.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
    });
    wins.into_inner()
}

pub(crate) fn run(store: &dyn AccountStore) {
    people_come_back_as_they_went_in(store);
    a_disabled_account_answers_nowhere(store);
    the_admin_flag_moves_both_ways_and_nothing_else_does(store);
    hostile_text_is_data(store);
    sessions_answer_only_for_their_own_scope_and_account(store);
    an_invitation_is_spent_once(store);
    grants_and_scopes_stay_with_their_account_and_path(store);
    a_scope_tree_is_matched_by_its_text_never_as_a_pattern(store);
    two_step_rows_belong_to_one_account(store);
    single_use_writes_let_exactly_one_caller_through(store);
    directory_queries_apply_filters_before_limits(store);
    every_row_comes_back_and_goes_in_as_it_is(store);
}

fn directory_queries_apply_filters_before_limits(store: &dyn AccountStore) {
    let before = store.list_users().unwrap().len();
    let d = person(store, "d@dir.example");
    let c = person(store, "c@dir.example");
    let b = person(store, "b_@dir.example");
    let a = person(store, "a%@dir.example");
    store.set_disabled(&a.email, Some(NOW)).unwrap();
    store.set_scope(&b.id, "sales", "viewer", None, NOW).unwrap();
    store.set_grant(&c.id, "report", "viewer").unwrap();
    store.begin_mfa(&d.id, "sealed", "setup").unwrap();
    assert!(store.enable_mfa(&d.id, NOW).unwrap());

    let first = store.user_page("@dir.example", 0, 3).unwrap();
    assert_eq!((first.count, first.total, first.page, first.pages), (before + 4, 4, 1, 2));
    assert_eq!(first.rows.len(), 3);
    assert_eq!((&first.rows[0].email, first.rows[0].disabled_at), (&a.email, Some(NOW)));
    let last = store.user_page("@dir.example", usize::MAX, 3).unwrap();
    assert_eq!((last.page, last.pages, last.rows.len()), (2, 2, 1));
    assert_eq!(last.rows[0].email, d.email);
    assert!(last.rows[0].mfa);
    let empty = store.user_page("@missing.example", 2, 3).unwrap();
    assert_eq!((empty.count, empty.total, empty.page, empty.pages, empty.rows.len()), (before + 4, 0, 1, 1, 0));
    let all = store.user_page("", 1, 3).unwrap();
    assert_eq!((all.count, all.total, all.rows.len()), (before + 4, before + 4, 3));

    assert_eq!(store.user_detail(&a.email).unwrap(), Some((a.id, first.rows[0].clone())));
    assert_eq!(store.user_detail("missing@example.com").unwrap(), None);
    assert_eq!(store.grants_for(&c.id).unwrap(), vec![("report".to_owned(), "viewer".to_owned())]);
    assert!(store.grants_for(&d.id).unwrap().is_empty());
    assert_eq!(store.search_emails("@dir.example", 2).unwrap(), vec![a.email.clone(), b.email.clone()]);
    assert_eq!(store.search_emails("_@dir.example", 2).unwrap(), vec![b.email]);
    assert_eq!(store.user_page("%@dir.example", 1, 5).unwrap().total, 1);
    assert_eq!(store.candidate_emails("@dir.example", "sales", Some("report"), 1).unwrap(), vec![d.email]);
    assert_eq!(store.candidate_emails("@dir.example", "sales", None, 1).unwrap(), vec![c.email]);
}

fn people_come_back_as_they_went_in(store: &dyn AccountStore) {
    let ann = person(store, "ann@example.com");
    let twin = User { id: crate::content::slug::random_token(16), email: "ann@example.com".into(), is_admin: true };
    assert!(!store.insert_user(&twin, None, NOW).unwrap(), "a second account took a used email");

    assert_eq!(store.user_by_id(&ann.id).unwrap(), Some(ann.clone()));
    assert_eq!(store.user_by_email("ann@example.com").unwrap(), Some(ann.clone()));
    assert_eq!(store.account_by_email("ann@example.com").unwrap(), Some((ann.clone(), None)));
    assert_eq!(store.credentials("ann@example.com").unwrap(), Some((ann.clone(), Some("$argon2id$stand-in".into()))));
    assert_eq!(store.password_hash(&ann.id).unwrap(), Some(Some("$argon2id$stand-in".into())));
    assert!(store.has_password(&ann.id).unwrap());
    assert_eq!(store.is_active(&ann.id).unwrap(), Some(true));
    assert_eq!(store.is_active("nobody").unwrap(), None);
    assert_eq!(store.user_by_email("ANN@example.com").unwrap(), None, "the store matched an email it was not given");

    let root = User { id: crate::content::slug::random_token(16), email: "root@example.com".into(), is_admin: true };
    assert!(store.insert_user(&root, None, NOW).unwrap());
    assert_eq!(store.user_by_id(&root.id).unwrap(), Some(root.clone()));
    assert!(!store.has_password(&root.id).unwrap());
    assert_eq!(store.password_hash(&root.id).unwrap(), Some(None));

    store.set_password_hash(&root.id, "$argon2id$new").unwrap();
    assert_eq!(store.password_hash(&root.id).unwrap(), Some(Some("$argon2id$new".into())));
    assert_eq!(store.password_hash(&ann.id).unwrap(), Some(Some("$argon2id$stand-in".into())), "a change reached another account");

    store.link_identity("github", "42", &ann.id).unwrap();
    store.link_identity("google", "x", &ann.id).unwrap();
    assert_eq!(store.user_by_identity("github", "42").unwrap(), Some(ann.clone()));
    assert_eq!(store.user_by_identity("github", "43").unwrap(), None);
    assert_eq!(store.identities_for(&ann.id).unwrap(), vec!["github".to_string(), "google".to_string()]);
    store.link_identity("github", "42", &root.id).unwrap();
    assert_eq!(store.user_by_identity("github", "42").unwrap(), Some(root.clone()), "a link was not replaced");

    let listed = store.list_users().unwrap();
    let emails: Vec<&str> = listed.iter().map(|row| row.email.as_str()).collect();
    assert!(emails.windows(2).all(|w| w[0] <= w[1]), "not ordered by email: {emails:?}");
    let ann_row = listed.iter().find(|row| row.email == "ann@example.com").unwrap();
    assert_eq!((ann_row.created_at, ann_row.is_admin, ann_row.disabled_at, ann_row.mfa), (NOW, false, None, false));
}

fn a_disabled_account_answers_nowhere(store: &dyn AccountStore) {
    let bo = person(store, "bo@example.com");
    store.insert_session("bo-site", &bo.id, NOW + 100, None).unwrap();
    store.insert_session("bo-app", &bo.id, NOW + 100, Some("notes")).unwrap();
    store.link_identity("oidc", "bo", &bo.id).unwrap();
    store.replace_invite(&bo.id, "bo-invite", NOW + 100).unwrap();
    store.insert_pending("bo-pending", &bo.id, "code", "/", NOW + 100, NOW).unwrap();

    assert_eq!(store.set_disabled("bo@example.com", Some(NOW)).unwrap(), Some(bo.id.clone()));
    assert_eq!(store.set_disabled("nobody@example.com", Some(NOW)).unwrap(), None);
    assert_eq!(store.user_by_id(&bo.id).unwrap(), None);
    assert_eq!(store.user_by_email("bo@example.com").unwrap(), None);
    assert_eq!(store.credentials("bo@example.com").unwrap(), None);
    assert_eq!(store.password_hash(&bo.id).unwrap(), None);
    assert_eq!(store.is_active(&bo.id).unwrap(), Some(false));
    assert_eq!(store.account_by_email("bo@example.com").unwrap(), Some((bo.clone(), Some(NOW))));
    assert_eq!(store.user_by_identity("oidc", "bo").unwrap(), None);
    assert_eq!(store.session_user("bo-site", None, NOW).unwrap(), None);
    assert_eq!(store.session_user("bo-app", Some("notes"), NOW).unwrap(), None);
    assert_eq!(store.site_session("bo-site", NOW).unwrap(), None);
    assert_eq!(store.invited("bo-invite", NOW).unwrap(), None);
    assert_eq!(store.take_invite("bo-invite", NOW).unwrap(), None);
    assert_eq!(store.pending("bo-pending", NOW).unwrap(), None);

    store.set_disabled("bo@example.com", None).unwrap();
    assert_eq!(store.user_by_id(&bo.id).unwrap(), Some(bo.clone()));
    assert_eq!(store.invited("bo-invite", NOW).unwrap(), Some(bo), "a refused take spent the invitation");
}

fn the_admin_flag_moves_both_ways_and_nothing_else_does(store: &dyn AccountStore) {
    let flo = person(store, "flo@example.com");
    store.insert_session("flo-site", &flo.id, NOW + 100, None).unwrap();
    let raised = User { is_admin: true, ..flo.clone() };

    assert_eq!(store.set_admin("flo@example.com", true).unwrap(), Some(flo.id.clone()));
    assert_eq!(store.user_by_id(&flo.id).unwrap(), Some(raised.clone()));
    assert_eq!(store.session_user("flo-site", None, NOW).unwrap(), Some(raised), "a live session kept the old standing");

    assert_eq!(store.set_admin("flo@example.com", false).unwrap(), Some(flo.id.clone()));
    assert_eq!(store.user_by_id(&flo.id).unwrap(), Some(flo.clone()));
    assert_eq!(store.session_user("flo-site", None, NOW).unwrap(), Some(flo.clone()), "a live session kept the old standing");

    assert_eq!(store.set_admin("nobody@example.com", true).unwrap(), None);
    assert_eq!(store.user_by_email("bo@example.com").unwrap().map(|bo| bo.is_admin), Some(false), "another account moved");
}

fn hostile_text_is_data(store: &dyn AccountStore) {
    let long = "a".repeat(64 * 1024);
    for email in [
        "'); drop table users; --@example.com".to_string(),
        "\u{0430}nn@example.com".to_string(), // a Cyrillic а
        "x\"y`z\\@example.com".to_string(),
        format!("{long}@example.com"),
    ] {
        let user = person(store, &email);
        assert_eq!(store.user_by_email(&email).unwrap(), Some(user.clone()), "{:.40}", email);
        store.set_grant(&user.id, "app", &email).unwrap();
        assert_eq!(store.grant_of(&user.id, "app").unwrap(), Some(email.clone()));
    }
    assert!(store.user_by_email("ann@example.com").unwrap().is_some(), "a lookalike replaced the real account");
    assert!(store.list_users().unwrap().iter().any(|row| row.email == "ann@example.com"), "the users table is gone");

    // A NUL is refused or kept whole: never cut short into another value.
    let nul = "nul\0@example.com";
    let user = User { id: crate::content::slug::random_token(16), email: nul.into(), is_admin: false };
    if store.insert_user(&user, None, NOW).unwrap_or(false) {
        assert_eq!(store.user_by_email(nul).unwrap(), Some(user));
    }
    assert_eq!(store.user_by_email("nul").unwrap(), None);
}

fn sessions_answer_only_for_their_own_scope_and_account(store: &dyn AccountStore) {
    let cy = person(store, "cy@example.com");
    let di = person(store, "di@example.com");
    store.insert_session("cy-site", &cy.id, NOW + 100, None).unwrap();
    store.insert_session("cy-notes", &cy.id, NOW + 50, Some("notes")).unwrap();
    store.insert_session("cy-old", &cy.id, NOW - 1, None).unwrap();
    store.insert_session("di-site", &di.id, NOW + 100, None).unwrap();
    store.insert_session("di-notes", &di.id, NOW + 100, Some("notes")).unwrap();

    assert_eq!(store.session_user("cy-site", None, NOW).unwrap(), Some(cy.clone()));
    assert_eq!(store.session_user("cy-site", Some("notes"), NOW).unwrap(), None, "a site session spoke for an app");
    assert_eq!(store.session_user("cy-notes", None, NOW).unwrap(), None, "an app session spoke for the site");
    assert_eq!(store.session_user("cy-notes", Some("notes"), NOW).unwrap(), Some(cy.clone()));
    assert_eq!(store.session_user("cy-notes", Some("ledger"), NOW).unwrap(), None);
    assert_eq!(store.session_user("cy-old", None, NOW).unwrap(), None, "an expired session worked");
    assert_eq!(store.session_user("di-site", None, NOW).unwrap(), Some(di.clone()));
    assert_eq!(store.site_session("cy-site", NOW).unwrap(), Some((cy.clone(), NOW + 100)));
    assert_eq!(store.site_session("cy-notes", NOW).unwrap(), None);
    assert_eq!(store.session_user("cy-notes", Some("notes"), NOW + 51).unwrap(), None, "expiry is not checked against now");

    // Ending a site session takes this account's app sessions, no one else's.
    store.insert_session("cy-notes2", &cy.id, NOW + 50, Some("notes")).unwrap();
    store.insert_session("cy-site2", &cy.id, NOW + 100, None).unwrap();
    store.end_session("cy-site").unwrap();
    assert_eq!(store.session_user("cy-site", None, NOW).unwrap(), None);
    assert_eq!(store.session_user("cy-notes2", Some("notes"), NOW).unwrap(), None);
    assert_eq!(store.session_user("cy-site2", None, NOW).unwrap(), Some(cy.clone()), "another site session ended");
    assert_eq!(store.session_user("di-notes", Some("notes"), NOW).unwrap(), Some(di.clone()), "another account's session ended");
    store.end_session("never-was").unwrap();

    store.insert_session("cy-keep", &cy.id, NOW + 100, None).unwrap();
    store.delete_sessions_for(&cy.id, Some("cy-keep")).unwrap();
    assert_eq!(store.session_user("cy-keep", None, NOW).unwrap(), Some(cy.clone()));
    assert_eq!(store.session_user("cy-site2", None, NOW).unwrap(), None);
    store.delete_sessions_for(&cy.id, None).unwrap();
    assert_eq!(store.session_user("cy-keep", None, NOW).unwrap(), None);
    assert_eq!(store.session_user("di-site", None, NOW).unwrap(), Some(di));
}

fn an_invitation_is_spent_once(store: &dyn AccountStore) {
    let ed = person(store, "ed@example.com");
    store.replace_invite(&ed.id, "ed-1", NOW + 100).unwrap();
    store.replace_invite(&ed.id, "ed-2", NOW + 100).unwrap();
    assert_eq!(store.invited("ed-1", NOW).unwrap(), None, "a replaced invitation still works");
    assert_eq!(store.invited("ed-2", NOW).unwrap(), Some(ed.clone()));
    assert_eq!(store.invited("ed-2", NOW + 101).unwrap(), None, "an expired invitation works");
    assert_eq!(store.take_invite("ed-2", NOW + 101).unwrap(), None);
    assert_eq!(store.take_invite("ed-2", NOW).unwrap(), Some(ed));
    assert_eq!(store.take_invite("ed-2", NOW).unwrap(), None, "an invitation was spent twice");
    assert_eq!(store.invited("ed-2", NOW).unwrap(), None);
}

fn grants_and_scopes_stay_with_their_account_and_path(store: &dyn AccountStore) {
    let fay = person(store, "fay@example.com");
    let gus = person(store, "gus@example.com");
    store.set_grant(&fay.id, "ledger", "editor").unwrap();
    store.set_grant(&fay.id, "ledger", "viewer").unwrap();
    store.set_grant(&gus.id, "ledger", "admin").unwrap();
    assert_eq!(store.grant_of(&fay.id, "ledger").unwrap(), Some("viewer".into()));
    assert_eq!(store.grant_of(&fay.id, "other").unwrap(), None);
    let ledger: Vec<_> = store.list_grants().unwrap().into_iter().filter(|g| g.0 == "ledger").collect();
    assert_eq!(
        ledger,
        vec![
            ("ledger".into(), "fay@example.com".into(), "viewer".into()),
            ("ledger".into(), "gus@example.com".into(), "admin".into())
        ]
    );
    store.delete_grant(&fay.id, "ledger").unwrap();
    assert_eq!(store.grant_of(&fay.id, "ledger").unwrap(), None);
    assert_eq!(store.grant_of(&gus.id, "ledger").unwrap(), Some("admin".into()), "a revoke reached another account");

    store.set_scope(&fay.id, "ops", "viewer", None, NOW).unwrap();
    store.set_scope(&fay.id, "ops", "admin", Some("root"), NOW).unwrap();
    store.set_scope(&fay.id, "ops/yard", "editor", None, NOW).unwrap();
    store.set_scope(&fay.id, "opsx", "viewer", None, NOW).unwrap();
    store.set_scope(&gus.id, "ops/yard/tool", "viewer", None, NOW).unwrap();
    store.set_scope(&gus.id, "", "viewer", None, NOW).unwrap();
    assert_eq!(
        store.scopes_for(&fay.id).unwrap(),
        vec![("ops".into(), "admin".into()), ("ops/yard".into(), "editor".into()), ("opsx".into(), "viewer".into())]
    );
    let all = store.list_scopes().unwrap();
    let order: Vec<(&str, &str)> = all.iter().map(|r| (r.prefix.as_str(), r.email.as_str())).collect();
    assert!(order.windows(2).all(|w| w[0] <= w[1]), "not ordered: {order:?}");
    assert!(all.iter().any(|r| r.user_id == gus.id && r.prefix.is_empty()));

    // A move takes the tree, not its text-alike neighbour, and a moved row
    // replaces the one it lands on.
    store.set_scope(&fay.id, "labs/yard", "viewer", None, NOW).unwrap();
    assert_eq!(store.move_scope_tree("ops", "labs").unwrap(), 3);
    assert_eq!(
        store.scopes_for(&fay.id).unwrap(),
        vec![("labs".into(), "admin".into()), ("labs/yard".into(), "editor".into()), ("opsx".into(), "viewer".into())]
    );
    assert_eq!(store.scopes_for(&gus.id).unwrap(), vec![("".into(), "viewer".into()), ("labs/yard/tool".into(), "viewer".into())]);
    assert_eq!(store.move_scope_tree("ops", "labs").unwrap(), 0, "a finished move moved again");

    store.set_scope(&gus.id, "tool", "editor", None, NOW).unwrap();
    store.set_scope(&gus.id, "ops/tool", "viewer", None, NOW).unwrap();
    store.rename_scope("tool", "ops/tool").unwrap();
    assert!(store.scopes_for(&gus.id).unwrap().contains(&("ops/tool".into(), "editor".into())));
    assert!(!store.scopes_for(&gus.id).unwrap().iter().any(|(p, _)| p == "tool"));

    assert_eq!(store.delete_scope(&fay.id, "opsx").unwrap(), 1);
    assert_eq!(store.delete_scope(&fay.id, "opsx").unwrap(), 0);

    store.set_grant(&fay.id, "yard", "editor").unwrap();
    store.set_grant(&gus.id, "yardx", "editor").unwrap();
    let kept = store.forget_app("yard", "labs/yard").unwrap();
    assert_eq!(kept["app"], "yard");
    assert_eq!(kept["path"], "labs/yard");
    let mut access: Vec<String> = kept["access"].as_array().unwrap().iter().map(|r| format!("{} {} {}", r["email"], r["path"], r["scope"])).collect();
    access.sort();
    assert_eq!(
        access,
        vec![
            "\"fay@example.com\" \"labs/yard\" \"editor\"".to_string(),
            "\"gus@example.com\" \"labs/yard/tool\" \"viewer\"".to_string()
        ]
    );
    assert_eq!(kept["grants"], serde_json::json!([{ "email": "fay@example.com", "role": "editor" }]));
    assert_eq!(store.grant_of(&gus.id, "yardx").unwrap(), Some("editor".into()));
    assert_eq!(store.scopes_for(&fay.id).unwrap(), vec![("labs".into(), "admin".into())]);
    assert_eq!(store.remove_scope_tree("labs").unwrap(), 1);
    assert!(store.scopes_for(&fay.id).unwrap().is_empty());

    store.set_pin(&fay.id, "ledger", true, NOW).unwrap();
    store.set_pin(&fay.id, "ledger", true, NOW).unwrap();
    store.set_pin(&fay.id, "board", true, NOW).unwrap();
    assert_eq!(store.pins_for(&fay.id).unwrap(), vec!["board".to_string(), "ledger".to_string()]);
    assert!(store.pins_for(&gus.id).unwrap().is_empty());
    store.set_pin(&fay.id, "ledger", false, NOW).unwrap();
    assert_eq!(store.pins_for(&fay.id).unwrap(), vec!["board".to_string()]);
}

/// The rules only ever pass slugs here, but the store's promise is "this
/// path and below", whatever the text: a wildcard, an escape, a quote or a
/// letter of more than one byte is matched as itself, on both backends.
fn a_scope_tree_is_matched_by_its_text_never_as_a_pattern(store: &dyn AccountStore) {
    let kim = person(store, "kim@example.com");
    for (path, neighbour) in [("a%", "ab"), ("a_", "ab"), ("a\\", "a\\x"), ("o'k", "ok"), ("caf\u{e9}", "cafe"), ("\u{e9}t\u{e9}", "\u{e9}t")] {
        let below = format!("{path}/x");
        let lookalike = format!("{neighbour}/x");
        for prefix in [path, below.as_str(), neighbour, lookalike.as_str()] {
            store.set_scope(&kim.id, prefix, "viewer", None, NOW).unwrap();
        }
        assert_eq!(store.move_scope_tree(path, "moved").unwrap(), 2, "{path:?}");
        let mut held: Vec<String> = store.scopes_for(&kim.id).unwrap().into_iter().map(|(p, _)| p).collect();
        held.sort();
        let mut want = vec!["moved".to_string(), "moved/x".to_string(), neighbour.to_string(), lookalike.clone()];
        want.sort();
        assert_eq!(held, want, "a move of {path:?} took the wrong rows");
        store.rename_scope("moved", path).unwrap();
        assert_eq!(store.remove_scope_tree("moved").unwrap(), 1, "{path:?}");
        assert_eq!(store.remove_scope_tree(path).unwrap(), 1, "{path:?}");
        let kept = store.forget_app("none", neighbour).unwrap();
        assert_eq!(kept["access"].as_array().unwrap().len(), 2, "{path:?}: {kept}");
        assert!(store.scopes_for(&kim.id).unwrap().is_empty(), "{path:?}");
    }
}

fn two_step_rows_belong_to_one_account(store: &dyn AccountStore) {
    let hal = person(store, "hal@example.com");
    let ivy = person(store, "ivy@example.com");
    assert_eq!(store.mfa_enabled(&hal.id).unwrap(), None);

    store.begin_mfa(&hal.id, "sealed-1", "by-a").unwrap();
    assert_eq!(store.mfa_enabled(&hal.id).unwrap(), Some(false));
    assert_eq!(store.mfa_secret(&hal.id, Some("by-a")).unwrap(), Some(("sealed-1".into(), 0)));
    assert_eq!(store.mfa_secret(&hal.id, Some("by-b")).unwrap(), None, "someone else's setup was shown");
    assert_eq!(store.mfa_secret(&hal.id, None).unwrap(), None, "a setup counted as enabled");
    assert_eq!(store.mfa_secret(&ivy.id, Some("by-a")).unwrap(), None);
    store.begin_mfa(&hal.id, "sealed-2", "by-b").unwrap();
    assert_eq!(store.mfa_secret(&hal.id, Some("by-a")).unwrap(), None, "a replaced setup still answers");
    store.cancel_mfa_setup(&hal.id).unwrap();
    assert_eq!(store.mfa_enabled(&hal.id).unwrap(), None);

    store.begin_mfa(&hal.id, "sealed-3", "by-c").unwrap();
    assert!(store.enable_mfa(&hal.id, NOW).unwrap());
    assert!(!store.enable_mfa(&hal.id, NOW).unwrap(), "enabled twice");
    assert_eq!(store.mfa_secret(&hal.id, None).unwrap(), Some(("sealed-3".into(), 0)));
    assert_eq!(store.mfa_secret(&hal.id, Some("by-c")).unwrap(), None, "the setup secret is still shown once on");
    store.begin_mfa(&hal.id, "sealed-evil", "by-d").unwrap();
    assert_eq!(store.mfa_secret(&hal.id, None).unwrap(), Some(("sealed-3".into(), 0)), "a new setup replaced an enabled secret");
    store.cancel_mfa_setup(&hal.id).unwrap();
    assert_eq!(store.mfa_enabled(&hal.id).unwrap(), Some(true), "cancelling a setup turned two-step off");
    assert!(store.list_users().unwrap().iter().any(|row| row.email == "hal@example.com" && row.mfa));

    assert!(store.advance_step(&hal.id, 10).unwrap());
    assert!(!store.advance_step(&hal.id, 10).unwrap(), "a step was spent twice");
    assert!(!store.advance_step(&hal.id, 9).unwrap(), "an earlier step was accepted");
    assert!(!store.advance_step(&ivy.id, 11).unwrap(), "a step moved for an account with no secret");
    assert_eq!(store.mfa_secret(&hal.id, None).unwrap(), Some(("sealed-3".into(), 10)));

    store.replace_recovery_codes(&hal.id, &["h1".into(), "h2".into()]).unwrap();
    store.replace_recovery_codes(&ivy.id, &["i1".into()]).unwrap();
    assert_eq!(store.recovery_left(&hal.id).unwrap(), 2);
    assert!(!store.spend_recovery_code(&ivy.id, "h1", NOW).unwrap(), "one account spent another's code");
    assert!(store.spend_recovery_code(&hal.id, "h1", NOW).unwrap());
    assert!(!store.spend_recovery_code(&hal.id, "h1", NOW).unwrap(), "a code was spent twice");
    assert_eq!(store.recovery_left(&hal.id).unwrap(), 1);
    store.replace_recovery_codes(&hal.id, &["h3".into()]).unwrap();
    assert!(!store.spend_recovery_code(&hal.id, "h2", NOW).unwrap(), "a replaced code still works");
    assert_eq!(store.recovery_left(&ivy.id).unwrap(), 1);

    assert!(store.try_attempt(&hal.id, NOW - 1000, NOW - 2000, 3).unwrap());
    assert!(store.try_attempt(&hal.id, NOW, NOW - 900, 3).unwrap());
    assert!(store.try_attempt(&hal.id, NOW, NOW - 900, 3).unwrap());
    assert_eq!(store.failures_since(&hal.id, NOW - 900).unwrap(), 2);
    assert_eq!(store.failures_since(&hal.id, NOW - 5000).unwrap(), 2, "a count from before the window was kept");
    assert_eq!(store.failures_since(&ivy.id, NOW - 900).unwrap(), 0);
    assert!(store.try_attempt(&hal.id, NOW, NOW - 900, 3).unwrap());
    assert!(!store.try_attempt(&hal.id, NOW, NOW - 900, 3).unwrap(), "a count past the limit was made");
    assert!(store.try_attempt(&ivy.id, NOW, NOW - 900, 3).unwrap(), "one account's limit stopped another");
    store.release_attempt(&hal.id, NOW).unwrap();
    assert_eq!(store.failures_since(&hal.id, NOW - 900).unwrap(), 2, "a release took back more than one count");
    store.release_attempt(&hal.id, NOW).unwrap();
    store.release_attempt(&hal.id, NOW).unwrap();
    store.release_attempt(&hal.id, NOW).unwrap();
    assert_eq!(store.failures_since(&hal.id, NOW - 900).unwrap(), 0);
    assert_eq!(store.failures_since(&ivy.id, NOW - 900).unwrap(), 1, "a release reached another account");
    assert!(!store.try_attempt("nobody", NOW, NOW - 900, 3).unwrap_or(false));

    store.insert_pending("p-old", &hal.id, "code", "/", NOW - 1, NOW - 10).unwrap();
    store.insert_pending("p-1", &hal.id, "code", "/after", NOW + 300, NOW).unwrap();
    assert_eq!(store.pending("p-old", NOW).unwrap(), None);
    let pending = store.pending("p-1", NOW).unwrap().unwrap();
    assert_eq!((pending.user, pending.stage.as_str(), pending.next.as_str(), pending.failures), (hal.clone(), "code", "/after", 0));
    assert_eq!(store.try_pending("p-1", 3).unwrap(), Some(1));
    assert_eq!(store.try_pending("p-1", 3).unwrap(), Some(2));
    assert_eq!(store.try_pending("p-1", 3).unwrap(), Some(3));
    assert_eq!(store.try_pending("p-1", 3).unwrap(), None, "a try past the limit was given");
    assert_eq!(store.try_pending("nope", 3).unwrap(), None);
    assert_eq!(store.pending("p-1", NOW + 301).unwrap(), None, "an expired pending sign-in answered");
    assert!(store.insert_pending("p-bad", &hal.id, "session", "/", NOW + 300, NOW).is_err(), "a stage outside code and setup was stored");
    store.insert_pending("p-ivy", &ivy.id, "setup", "/", NOW + 300, NOW).unwrap();
    store.delete_pending_for(&hal.id).unwrap();
    assert_eq!(store.pending("p-1", NOW).unwrap(), None);
    assert!(store.pending("p-ivy", NOW).unwrap().is_some(), "another account's pending sign-in ended");
    store.delete_pending("p-ivy").unwrap();
    assert_eq!(store.pending("p-ivy", NOW).unwrap(), None);

    store.insert_pending("p-2", &hal.id, "code", "/", NOW + 300, NOW).unwrap();
    store.remove_mfa(&hal.id).unwrap();
    assert_eq!(store.mfa_enabled(&hal.id).unwrap(), None);
    assert_eq!(store.recovery_left(&hal.id).unwrap(), 0);
    assert_eq!(store.pending("p-2", NOW).unwrap(), None);
    assert_eq!(store.recovery_left(&ivy.id).unwrap(), 1, "a removal reached another account");
}

fn single_use_writes_let_exactly_one_caller_through(store: &dyn AccountStore) {
    const CALLERS: usize = 8;
    let jo = person(store, "jo@example.com");
    store.begin_mfa(&jo.id, "sealed", "by").unwrap();
    assert_eq!(race(CALLERS, || store.enable_mfa(&jo.id, NOW).unwrap()), 1, "enabled more than once");
    assert_eq!(race(CALLERS, || store.advance_step(&jo.id, 100).unwrap()), 1, "one TOTP step let several in");
    store.replace_recovery_codes(&jo.id, &["j1".into()]).unwrap();
    assert_eq!(race(CALLERS, || store.spend_recovery_code(&jo.id, "j1", NOW).unwrap()), 1, "one recovery code let several in");
    store.replace_invite(&jo.id, "jo-invite", NOW + 100).unwrap();
    assert_eq!(race(CALLERS, || store.take_invite("jo-invite", NOW).unwrap().is_some()), 1, "one invitation was spent several times");
    store.insert_pending("jo-pending", &jo.id, "code", "/", NOW + 300, NOW).unwrap();
    race(CALLERS, || store.try_pending("jo-pending", 100).unwrap().is_some());
    assert_eq!(store.pending("jo-pending", NOW).unwrap().unwrap().failures, CALLERS as i64, "concurrent tries were lost");
    store.insert_pending("jo-limited", &jo.id, "code", "/", NOW + 300, NOW).unwrap();
    assert_eq!(race(CALLERS * 2, || store.try_pending("jo-limited", 3).unwrap().is_some()), 3, "tries at once passed the limit");
    assert_eq!(race(CALLERS * 2, || store.try_attempt(&jo.id, NOW, NOW - 900, 3).unwrap()), 3, "counts at once passed the limit");
}

/// What the migration commands rest on: a table read whole and written back
/// changes nothing, a row written over its key replaces it, and a table
/// without a key never doubles a row.
fn every_row_comes_back_and_goes_in_as_it_is(store: &dyn AccountStore) {
    use crate::state::rows::Cell;
    let kit = person(store, "kit@example.com");
    store.begin_mfa(&kit.id, "sealed-kit", "by-kit").unwrap();
    store.enable_mfa(&kit.id, NOW).unwrap();
    store.replace_recovery_codes(&kit.id, &["rc-kit".into()]).unwrap();
    store.insert_session("s-kit", &kit.id, NOW + 60, Some("shop")).unwrap();
    store.try_attempt(&kit.id, NOW, NOW - 900, 5).unwrap();
    let before: Vec<Vec<_>> = super::TABLES.iter().map(|table| sorted(store.rows(table).unwrap())).collect();
    for (table, rows) in super::TABLES.iter().zip(&before) {
        assert!(!rows.is_empty() || !["users", "mfa", "recovery_codes", "sessions", "mfa_failures"].contains(&table.name));
        store.put_rows(table, rows).unwrap();
    }
    let after: Vec<Vec<_>> = super::TABLES.iter().map(|table| sorted(store.rows(table).unwrap())).collect();
    assert_eq!(before, after, "writing every row back changed a table");

    let users = &super::TABLES[0];
    let mut row = store.rows(users).unwrap().into_iter().find(|row| row[1] == Cell::Text("kit@example.com".into())).unwrap();
    row[4] = Cell::Bool(true);
    row[5] = Cell::Int(NOW);
    store.put_rows(users, &[row]).unwrap();
    assert_eq!(store.account_by_email("kit@example.com").unwrap(), Some((User { is_admin: true, ..kit.clone() }, Some(NOW))));
    let wrong = vec![Cell::Text("x".into())];
    assert!(store.put_rows(users, &[wrong]).is_err(), "a row that does not fit was written");
}

fn sorted<T: Ord>(mut rows: Vec<T>) -> Vec<T> {
    rows.sort();
    rows
}

/// The tables the migration copies are every table the account database
/// has, with every column, on both backends.
#[test]
fn the_copied_tables_are_the_whole_schema_on_both_backends() {
    use crate::state::rows::Kind;
    let dir = tempfile::tempdir().unwrap();
    drop(super::sqlite::open(&Config::local(dir.path().to_path_buf(), "t")).unwrap());
    // The file itself, past the authorizer, which refuses the catalog.
    let conn = rusqlite::Connection::open(dir.path().join(".site/auth.db")).unwrap();
    let mut tables: Vec<String> = conn
        .prepare("select name from sqlite_master where type = 'table' and name not like 'sqlite_%'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    tables.sort();
    let mut described: Vec<String> = super::TABLES.iter().map(|table| table.name.to_string()).collect();
    described.sort();
    assert_eq!(tables, described);
    let schema = include_str!("../../../migrations/postgres/schema.sql");
    for table in super::TABLES {
        let columns: Vec<String> = conn
            .prepare(&format!("select name from pragma_table_info('{}')", table.name))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut listed: Vec<&str> = table.columns.iter().map(|(name, _)| *name).collect();
        let mut columns: Vec<&str> = columns.iter().map(String::as_str).collect();
        listed.sort();
        columns.sort();
        assert_eq!(listed, columns, "{} on SQLite", table.name);
        let prefix = format!("column accounts.{}.", table.name);
        let mut on_postgres: Vec<(String, String)> = schema
            .lines()
            .filter_map(|line| line.strip_prefix(&prefix))
            .map(|rest| {
                let (name, kind) = rest.split_once(' ').unwrap();
                (name.to_string(), kind.split(' ').next().unwrap().to_string())
            })
            .collect();
        on_postgres.sort();
        let mut expected: Vec<(String, String)> = table
            .columns
            .iter()
            .map(|(name, kind)| {
                let kind = match kind {
                    Kind::Text => "text",
                    Kind::Int => "bigint",
                    Kind::Bool => "boolean",
                };
                (name.to_string(), kind.to_string())
            })
            .collect();
        expected.sort();
        assert_eq!(on_postgres, expected, "{} on Postgres", table.name);
    }
}

#[test]
fn the_sqlite_store_conforms() {
    let dir = tempfile::tempdir().unwrap();
    let config = Config::local(dir.path().to_path_buf(), "t");
    run(&SqliteAccounts::new(&config));
}

/// A runtime for the Postgres store to wait on from plain test threads.
static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    state::keep_runtime(runtime.handle().clone());
    runtime
});

/// A pool on a database of its own, with every ladder applied, and its name
/// for dropping. `None` without a server to use.
pub(crate) fn postgres_database() -> (deadpool_postgres::Pool, String) {
    let server = std::env::var("TOOLSITE_TEST_DATABASE_URL")
        .expect("needs TOOLSITE_TEST_DATABASE_URL; scripts/test-postgres.sh starts one");
    let name = format!("t_{}", crate::content::slug::random_token(12).to_lowercase());
    RUNTIME.block_on(async {
        let (client, connection) = tokio_postgres::connect(&server, tokio_postgres::NoTls).await.unwrap();
        tokio::spawn(connection);
        client.batch_execute(&format!("create database {name}")).await.unwrap();
        let mut url = url::Url::parse(&server).unwrap();
        url.set_path(&name);
        let postgres = state::pg::connect(url.as_str(), 16).await.unwrap();
        state::pg::migrate(&postgres.pool, state::pg::LADDERS).await.unwrap();
        (postgres.pool, name)
    })
}

pub(crate) fn drop_postgres_database(pool: deadpool_postgres::Pool, name: &str) {
    let server = std::env::var("TOOLSITE_TEST_DATABASE_URL").unwrap();
    pool.close();
    RUNTIME.block_on(async {
        let (client, connection) = tokio_postgres::connect(&server, tokio_postgres::NoTls).await.unwrap();
        tokio::spawn(connection);
        client.batch_execute(&format!("drop database if exists {name} with (force)")).await.unwrap();
    });
}

#[test]
#[ignore = "needs TOOLSITE_TEST_DATABASE_URL; scripts/test-postgres.sh starts one"]
fn the_postgres_store_conforms() {
    let (pool, name) = postgres_database();
    run(&PostgresAccounts::new(pool.clone()));
    drop_postgres_database(pool, &name);
}

/// Every statement the Postgres store sends is a literal: a value can only
/// ever arrive as a bound parameter, never spliced into SQL text.
#[test]
fn every_postgres_statement_is_a_literal() {
    let source = include_str!("postgres.rs");
    let mut calls = 0;
    for call in [".query(", ".query_opt(", ".query_one(", ".execute(", ".batch_execute("] {
        for (at, _) in source.match_indices(call) {
            let argument = source[at + call.len()..].trim_start();
            // A whole-table copy's statements are built from `TABLES`,
            // which is constant, and run prepared.
            assert!(
                argument.starts_with('"')
                    || argument.starts_with("sql,")
                    || argument.starts_with("&table.postgres_")
                    || argument.starts_with("&statement,"),
                "a statement that is not a literal: {}",
                &source[at..(at + 120).min(source.len())]
            );
            calls += 1;
        }
    }
    assert!(calls > 40, "the scan found only {calls} statements");
}
