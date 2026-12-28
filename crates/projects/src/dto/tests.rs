use super::*;

#[test]
fn keys_are_safe_folder_names() {
    for key in ["web", "customer-web", "app2"] {
        assert!(is_key(key), "{key}");
    }
    for key in ["", "Web", "a/b", "..", "-a", "a-", "a b"] {
        assert!(!is_key(key), "{key}");
    }
}

#[test]
fn repository_addresses_hold_no_password() {
    for url in [
        "https://github.com/a/b",
        "git@github.com:a/b.git",
        "ssh://git@example.com:22/a.git",
    ] {
        assert!(is_repository_url(url), "{url}");
    }
    for url in [
        "https://token@github.com/a/b",
        "https://me:secret@github.com/a",
        "ssh://git:secret@example.com/a",
        "javascript:alert(1)",
        "https://",
        "https://a b",
        "",
    ] {
        assert!(!is_repository_url(url), "{url}");
    }
}
