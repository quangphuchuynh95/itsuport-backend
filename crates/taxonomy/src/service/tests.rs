use itsuport_core::clock::SystemClock;
use itsuport_core::config::DatabaseConfig;

use super::*;

async fn setup() -> anyhow::Result<(TaxonomyServices, CurrentUser, tempfile::TempDir)> {
    let folder = tempfile::tempdir()?;
    let db = Db::open(&DatabaseConfig::at(folder.path().join("app.db"))).await?;
    itsuport_migration::up(db.writer()).await?;
    let caller = CurrentUser {
        id: "admin".to_owned(),
        session_id: String::new(),
        permissions: std::collections::BTreeSet::new(),
    };
    Ok((TaxonomyServices::new(db, Arc::new(SystemClock)), caller, folder))
}

fn named(name: &str) -> TaxonomyInput {
    TaxonomyInput {
        name: name.to_owned(),
        description: String::new(),
        sort_order: None,
        is_default: None,
        rank: None,
        is_urgent: None,
    }
}

fn code<T>(result: Result<T, AppError>) -> Option<ErrorCode> {
    result.err().map(|error| error.code())
}

#[tokio::test]
async fn the_default_moves_but_cannot_be_given_up() -> anyhow::Result<()> {
    let (taxonomy, caller, _folder) = setup().await?;
    let kind = TaxonomyKind::Priorities;
    let seeded = taxonomy.list(kind, true).await?.remove(0);
    let off = || TaxonomyUpdate {
        active: Some(false),
        ..TaxonomyUpdate::default()
    };
    assert_eq!(
        code(taxonomy.update(&caller, kind, &seeded.id, off()).await),
        Some(ErrorCode::Conflict)
    );
    assert_eq!(
        code(taxonomy.delete(&caller, kind, &seeded.id).await),
        Some(ErrorCode::Conflict)
    );

    let input = TaxonomyInput {
        is_default: Some(true),
        rank: Some(5),
        ..named("High")
    };
    let high = taxonomy.create(&caller, kind, input).await?;
    let mut tx = taxonomy.db.begin_write().await?;
    assert_eq!(taxonomy.default_entry(&mut tx, kind).await?, high);
    tx.rollback().await?;
    taxonomy.update(&caller, kind, &seeded.id, off()).await?;
    assert_eq!(taxonomy.list(kind, true).await?, [high]);
    assert_eq!(taxonomy.list(kind, false).await?.len(), 2);
    taxonomy.delete(&caller, kind, &seeded.id).await?;
    Ok(())
}

#[tokio::test]
async fn areas_have_no_default_and_names_are_unique() -> anyhow::Result<()> {
    let (taxonomy, caller, _folder) = setup().await?;
    let kind = TaxonomyKind::Areas;
    let web = taxonomy.create(&caller, kind, named(" Web ")).await?;
    assert_eq!((web.name.as_str(), web.sort_order), ("Web", 0));
    assert_eq!(taxonomy.create(&caller, kind, named("Admin")).await?.sort_order, 1);
    assert_eq!(
        code(taxonomy.create(&caller, kind, named("web")).await),
        Some(ErrorCode::Conflict)
    );
    let default_area = TaxonomyInput {
        is_default: Some(true),
        ..named("App")
    };
    assert_eq!(
        code(taxonomy.create(&caller, kind, default_area).await),
        Some(ErrorCode::InvalidPayload)
    );
    Ok(())
}
