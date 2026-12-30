//! Settings checks use disposable directories and synthetic values only.
use std::process::Command;
use tempfile::TempDir;

fn deployment() -> (TempDir, Command) {
    let dir = tempfile::tempdir().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_toolsite"));
    cmd.env_clear()
        .current_dir(dir.path())
        .env("TOOLSITE_DATA_DIR", dir.path().join("unopened"))
        .env("TOOLSITE_BASE_URL", "https://staff.example.org")
        .env("TOOLSITE_APPS_DOMAIN", "apps.staff.example.org")
        .env("TOOLSITE_SECRET_KEY", "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=");
    (dir, cmd)
}

#[test]
fn checking_settings_never_opens_a_site_or_connects_to_its_database() {
    for profile in ["internal", "demo", ""] {
        let (dir, mut cmd) = deployment();
        let out = cmd
            .arg("check-security")
            .env("TOOLSITE_SECURITY_PROFILE", profile)
            .env("DATABASE_URL", "unused")
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(!dir.path().join("unopened").exists());
        assert!(String::from_utf8_lossy(&out.stdout).contains("restricted"));
    }
}

#[test]
fn production_settings_are_required_before_any_writes() {
    for (name, value) in [
        ("TOOLSITE_SECURITY_PROFILE", "unknown"),
        ("TOOLSITE_BASE_URL", "http://staff.example.org"),
        ("TOOLSITE_APPS_DOMAIN", ""),
        ("TOOLSITE_APPS_DOMAIN", "staff.example.org"),
        ("TOOLSITE_REQUIRE_MFA", "off"),
        ("TOOLSITE_DEFAULT_ACCESS", "public"),
        ("TOOLSITE_DEFAULT_ACCESS", "authenticated"),
        ("TOOLSITE_MCP_TOKEN", "sample-private-value"),
        ("BEARER_TOKEN", "sample-private-value"),
        ("OAUTH_CLIENT_SECRET", "sample-private-value"),
        ("TOOLSITE_SECRET_KEY", ""),
        ("TOOLSITE_SECRET_KEY", "sample-private-value"),
        ("TOOLSITE_PASSWORDS", "off"),
    ] {
        let (dir, mut cmd) = deployment();
        let out = cmd.arg("check-security").env(name, value).output().unwrap();
        assert!(!out.status.success(), "{name}");
        assert!(!dir.path().join("unopened").exists());
        for log in [&out.stdout, &out.stderr] {
            let text = String::from_utf8_lossy(log);
            assert!(!text.contains("sample-private-value") && !text.contains("AAECAwQFBgc"));
        }
    }
}

#[test]
fn a_profile_refuses_a_key_left_on_the_data_volume() {
    let (dir, mut cmd) = deployment();
    let site = dir.path().join("unopened/.site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("secret.key"), [1; 32]).unwrap();
    let out = cmd.arg("check-security").output().unwrap();
    assert!(!out.status.success());
    assert_eq!(std::fs::read_dir(site).unwrap().count(), 1);
}

#[test]
fn a_demo_can_explicitly_choose_public_and_provider_mfa_remains_separate() {
    let (_dir, mut cmd) = deployment();
    let out = cmd
        .arg("check-security")
        .env("TOOLSITE_SECURITY_PROFILE", "demo")
        .env("TOOLSITE_DEFAULT_ACCESS", "public")
        .env("TOOLSITE_PASSWORDS", "off")
        .env("TOOLSITE_LOGIN_GOOGLE_CLIENT_ID", "example")
        .env("TOOLSITE_LOGIN_GOOGLE_CLIENT_SECRET", "sample-private-value")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("confirm admin MFA"));
    assert!(!text.contains("sample-private-value"));
}

#[test]
fn provider_mfa_guidance_tracks_the_effective_policy_in_both_profiles() {
    for profile in ["internal", "demo"] {
        for setting in [None, Some("0"), Some("1")] {
            let (dir, mut cmd) = deployment();
            cmd.arg("check-security")
                .env("TOOLSITE_SECURITY_PROFILE", profile)
                .env("TOOLSITE_LOGIN_ENTRA_TENANT", "example.org")
                .env("TOOLSITE_LOGIN_ENTRA_CLIENT_ID", "example")
                .env("TOOLSITE_LOGIN_ENTRA_CLIENT_SECRET", "sample-private-value");
            if let Some(value) = setting {
                cmd.env("TOOLSITE_MFA_FOR_PROVIDERS", value);
            }
            let out = cmd.output().unwrap();
            assert!(out.status.success());
            assert!(!dir.path().join("unopened").exists());
            let stdout = String::from_utf8_lossy(&out.stdout);
            assert_eq!(stdout.contains("confirm admin MFA"), setting != Some("1"));
            for output in [&out.stdout, &out.stderr] {
                assert!(!String::from_utf8_lossy(output).contains("sample-private-value"));
            }
        }
    }
}

#[test]
fn render_uses_the_assigned_origin_unless_the_operator_configures_one() {
    let assigned = "https://toolsite-example.onrender.com";
    for (name, origin) in [
        ("TOOLSITE_BASE_URL", "https://staff.example.org"),
        ("PUBLIC_BASE_URL", "https://legacy.example.org"),
        ("RENDER_EXTERNAL_URL", assigned),
    ] {
        let configured = || {
            let (dir, mut cmd) = deployment();
            cmd.env_remove("TOOLSITE_BASE_URL")
                .env("RENDER_EXTERNAL_URL", assigned)
                .env(name, origin);
            (dir, cmd)
        };
        let (_check_dir, mut check) = configured();
        assert!(check.arg("check-security").output().unwrap().status.success());

        let (_dir, mut cmd) = configured();
        let out = cmd
            .args(["user", "add", "admin@example.org", "--admin"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let prefix = format!("{origin}/auth/setup?");
        assert!([out.stdout, out.stderr].iter().any(|s| String::from_utf8_lossy(s).contains(&prefix)));
    }
}
