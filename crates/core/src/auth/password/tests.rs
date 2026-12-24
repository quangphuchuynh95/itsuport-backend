use rstest::rstest;

use super::*;

#[tokio::test]
async fn only_the_right_password_verifies() -> anyhow::Result<()> {
    let stored = hash("correct horse".to_owned()).await?;
    assert!(stored.starts_with("$argon2id$"));
    assert!(verify("correct horse".to_owned(), Some(stored.clone())).await?);
    assert!(!verify("wrong horse".to_owned(), Some(stored)).await?);
    assert!(!verify("no account has this password".to_owned(), None).await?);
    assert!(!verify("anything".to_owned(), Some("not a hash".to_owned())).await?);
    Ok(())
}

#[rstest]
#[case(9, false)]
#[case(10, true)]
#[case(128, true)]
#[case(129, false)]
fn the_policy_counts_characters(#[case] length: usize, #[case] accepted: bool) {
    assert_eq!(is_acceptable(&"é".repeat(length)), accepted);
}
