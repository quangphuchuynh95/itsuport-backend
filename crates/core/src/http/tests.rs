use rstest::rstest;

use super::*;

#[rstest]
#[case::direct("10.0.0.5", None, "10.0.0.5")]
#[case::forged_by_a_client("10.0.0.5", Some("1.1.1.1"), "10.0.0.5")]
#[case::through_the_proxy("127.0.0.1", Some("1.1.1.1, 2.2.2.2"), "2.2.2.2")]
#[case::proxy_without_header("127.0.0.1", None, "127.0.0.1")]
fn only_a_trusted_proxy_names_the_client(
    #[case] peer: IpAddr,
    #[case] forwarded: Option<&str>,
    #[case] expected: IpAddr,
) -> anyhow::Result<()> {
    let mut headers = HeaderMap::new();
    if let Some(value) = forwarded {
        headers.insert("x-forwarded-for", value.parse()?);
    }
    let mut extensions = Extensions::new();
    extensions.insert(ConnectInfo(SocketAddr::new(peer, 1)));
    let trusted = ["127.0.0.1".parse()?];
    assert_eq!(client_ip(&headers, &extensions, &trusted), Some(expected));
    Ok(())
}

#[test]
fn every_problem_is_reported() {
    let result = Problems::new()
        .require(false, "a")
        .require(true, "b")
        .require(false, "c")
        .finish();
    let fields: Vec<_> = result
        .err()
        .into_iter()
        .flat_map(|error| error.body().errors)
        .filter_map(|entry| entry.field)
        .collect();
    assert_eq!(fields, ["a", "c"]);
}
