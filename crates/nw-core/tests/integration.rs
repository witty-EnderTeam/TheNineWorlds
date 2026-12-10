//! Integration tests for the local account system and MJOD SDK mods index.
//!
//! These tests exercise the public API of `nw_core` so the create →
//! verify → login flow and the mods fetch error path can be checked
//! without spinning up a full server.

use nw_core::{AccountSystem, ModsIndex};

#[test]
fn account_create_and_login_round_trip() {
    let mut sys = AccountSystem::default();

    // create auto-activates for local testing
    let token = sys
        .create("alice@example.com", "alice", "hunter2")
        .expect("create should succeed for a fresh email");
    assert_ne!(token, 0, "session token must be non-zero");

    // login with correct password (each call mints a fresh session token)
    let token2 = sys
        .login("alice@example.com", "hunter2")
        .expect("login should succeed after activation");
    assert_ne!(token, 0, "create token must be non-zero");
    assert_ne!(token2, 0, "login token must be non-zero");

    // login with wrong password
    assert!(
        sys.login("alice@example.com", "wrong").is_err(),
        "wrong password must be rejected"
    );

    // duplicate email
    assert!(
        sys.create("alice@example.com", "alice2", "pw").is_err(),
        "duplicate email must be rejected"
    );

    // session validation
    assert_eq!(
        sys.whoami(token),
        Some("alice@example.com"),
        "whoami should resolve the session token"
    );
    sys.logout(token);
    assert_eq!(
        sys.whoami(token),
        None,
        "logout should invalidate the session token"
    );
}

#[test]
fn account_verify_email_invalid_code() {
    let mut sys = AccountSystem::default();

    // create normally auto-activates, so we manually flip it back to test
    // the verify path.
    let _ = sys.create("bob@example.com", "bob", "pw");
    if let Some(acct) = sys.accounts.last_mut() {
        acct.activated = false;
        acct.verification_code = Some("123456".to_string());
        acct.code_expires_at = Some(9999999999); // far future
    }

    // wrong code
    assert!(
        sys.verify_email("bob@example.com", "000000").is_err(),
        "wrong code must be rejected"
    );

    // correct code
    assert!(
        sys.verify_email("bob@example.com", "123456").is_ok(),
        "correct code must activate"
    );
}

#[test]
fn mods_index_fetch_handles_unreachable_registry() {
    // The MJOD SDK registry URL is stubbed and unreachable in CI; the
    // fetch must not panic and must record an error status instead.
    let mut index = ModsIndex::default();
    index.fetch();

    assert!(
        index.status.starts_with("error:"),
        "fetch against an unreachable registry must report an error, got: {}",
        index.status
    );
    assert!(
        index.entries.is_empty(),
        "entries must be empty when the fetch fails"
    );
}
