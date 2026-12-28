use itsuport_core::clock::SystemClock;
use itsuport_core::config::DatabaseConfig;

use super::*;

const VPN: &str =
    "# VPN guide\n\nUse the company VPN.\n\n## Reconnect\n\nTurn the client off and on.\n\n```\n# not a heading\n```\n";

async fn setup() -> anyhow::Result<(KnowledgeServices, tempfile::TempDir)> {
    let folder = tempfile::tempdir()?;
    let db = Db::open(&DatabaseConfig::at(folder.path().join("app.db"))).await?;
    itsuport_migration::up(db.writer()).await?;
    std::fs::create_dir_all(folder.path().join("docs/network"))?;
    std::fs::write(folder.path().join("docs/README.md"), "# About")?;
    std::fs::write(folder.path().join("docs/network/vpn.md"), VPN)?;
    std::fs::write(folder.path().join("docs/printer.txt"), "Máy in ở tầng 2 cần mã PIN.")?;
    Ok((KnowledgeServices::new(db, Arc::new(SystemClock)), folder))
}

#[test]
fn documents_split_at_headings_and_long_parts_at_paragraphs() {
    let parts = split::passages("VPN guide", VPN);
    let headings: Vec<&str> = parts.iter().map(|(heading, _)| heading.as_str()).collect();
    assert_eq!(headings, ["VPN guide", "Reconnect"]);
    assert!(parts[1].1.contains("# not a heading"));
    let long = format!("{}\n\n{}", "a".repeat(1000), "b".repeat(1000));
    assert_eq!(split::passages("x", &long).len(), 2);
}

#[tokio::test]
async fn an_import_follows_the_folder() -> anyhow::Result<()> {
    let (knowledge, folder) = setup().await?;
    let docs = folder.path().join("docs");
    let first = knowledge.import(&docs).await?;
    assert_eq!(first.changed, ["network/vpn.md", "printer.txt"]);
    std::fs::remove_file(docs.join("printer.txt"))?;
    let second = knowledge.import(&docs).await?;
    assert_eq!((second.unchanged, second.removed), (1, vec!["printer.txt".to_owned()]));
    assert_eq!(knowledge.reindex().await?, 1);
    assert_eq!(knowledge.list().await?[0].title, "VPN guide");
    assert_eq!(knowledge.search("web", "mã PIN", 3).await?, []);
    Ok(())
}

#[tokio::test]
async fn search_ranks_passages_and_takes_any_text() -> anyhow::Result<()> {
    let (knowledge, folder) = setup().await?;
    knowledge.import(&folder.path().join("docs")).await?;
    let found = knowledge
        .search("network", "How do I reconnect the VPN client?", 1)
        .await?;
    assert_eq!(
        (found[0].heading.as_str(), found[0].title.as_str()),
        ("Reconnect", "VPN guide")
    );
    assert_eq!(
        knowledge.search("web", "may in", 3).await?[0].source,
        "printer.txt",
        "accents do not matter"
    );
    assert_eq!(
        knowledge.search("web", "reconnect", 3).await?,
        [],
        "a document of another project"
    );
    for odd in ["", "?!", "\"NEAR( * AND", "a"] {
        knowledge.search("web", odd, 3).await?;
    }
    Ok(())
}
