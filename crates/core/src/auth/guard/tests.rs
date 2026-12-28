use std::collections::BTreeSet;

use rstest::rstest;

use super::*;

fn user(permissions: &[&str]) -> CurrentUser {
    CurrentUser {
        id: "u".to_owned(),
        session_id: "s".to_owned(),
        permissions: permissions.iter().map(|&key| key.to_owned()).collect::<BTreeSet<_>>(),
        is_admin: false,
    }
}

#[rstest]
#[case::public_needs_nothing(Guard::Public, None, Ok(()))]
#[case::signed_in_needs_a_user(Guard::SignedIn, None, Err(ErrorCode::Unauthorized))]
#[case::signed_in_accepts_any_user(Guard::SignedIn, Some(user(&[])), Ok(()))]
#[case::permission_needs_a_user(Guard::AnyOf(&["a"]), None, Err(ErrorCode::Unauthorized))]
#[case::permission_missing(Guard::AnyOf(&["a", "b"]), Some(user(&["c"])), Err(ErrorCode::Forbidden))]
#[case::one_of_them_is_enough(Guard::AnyOf(&["a", "b"]), Some(user(&["b"])), Ok(()))]
fn guards_decide(#[case] guard: Guard, #[case] caller: Option<CurrentUser>, #[case] expected: Result<(), ErrorCode>) {
    assert_eq!(guard.check(caller.as_ref()), expected);
}
