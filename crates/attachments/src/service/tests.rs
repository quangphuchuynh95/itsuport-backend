use futures_util::TryStreamExt;
use itsuport_core::clock::{FakeClock, Timestamp};
use itsuport_core::config::{DatabaseConfig, RateLimitConfig};
use itsuport_core::storage::LocalStorage;
use rstest::rstest;

use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

#[derive(Debug)]
struct OwnedByAnn;

#[async_trait]
impl ConversationAccess for OwnedByAnn {
    async fn check_upload(&self, _conversation_id: &str, caller: &CurrentUser) -> Result<(), AppError> {
        if caller.id == "ann" {
            Ok(())
        } else {
            Err(ErrorCode::NotFound.into())
        }
    }

    /// Eve is in another project.
    async fn check_project(&self, _conversation_id: &str, caller: &CurrentUser) -> Result<(), AppError> {
        if caller.id == "eve" {
            Err(ErrorCode::NotFound.into())
        } else {
            Ok(())
        }
    }
}

struct Setup {
    files: AttachmentServices,
    clock: Arc<FakeClock>,
    folder: tempfile::TempDir,
}

impl Setup {
    /// Users ann and bob, and conversation c1 with message m1.
    async fn new() -> anyhow::Result<Self> {
        let folder = tempfile::tempdir()?;
        let db = Db::open(&DatabaseConfig::at(folder.path().join("app.db"))).await?;
        itsuport_migration::up(db.writer()).await?;
        sqlx::raw_sql(
            "INSERT INTO users SELECT value, value, value, '00000000-0000-7000-8000-000000000002', 'active', '', ''
             FROM json_each('[\"ann\", \"bob\"]');
             INSERT INTO projects VALUES ('p1', 'web', 'Web', '', '', 0, 1, '', '');
             INSERT INTO conversations (id, owner_id, project_id, idempotency_key, created_at, last_message_at)
             VALUES ('c1', 'ann', 'p1', 'k', '', '');
             INSERT INTO messages (id, conversation_id, seq, role, text, created_at)
             VALUES ('m1', 'c1', 1, 'employee', '', '');",
        )
        .execute(db.writer())
        .await?;
        let start = Timestamp::parse("2026-12-24T04:00:00.000Z").ok_or_else(|| anyhow::anyhow!("bad time"))?;
        let clock = Arc::new(FakeClock::new(start));
        let config = AttachmentsConfig {
            max_upload_bytes: 100,
            max_conversation_bytes: 150,
            orphan_retention_hours: 24,
        };
        let files = AttachmentServices::new(
            db,
            clock.clone(),
            Arc::new(LocalStorage::new(folder.path().join("objects"))),
            Arc::new(RateLimiter::new(RateLimitConfig::default(), clock.clone())),
            Arc::new(OwnedByAnn),
            config,
        );
        Ok(Self { files, clock, folder })
    }

    async fn upload(&self, user: &str, content: &'static [u8]) -> Result<Attachment, AppError> {
        let content = Bytes::from_static(content);
        let user = user_with(user, &[]);
        self.files
            .upload(&user, ClientIp(None), "c1", "C:\\logs\\a.log", content)
            .await
    }

    async fn attach(&self, id: &str, owner: &str) -> anyhow::Result<bool> {
        let mut tx = self.files.db.begin_write().await?;
        let attached = self.files.attach(&mut tx, &[id.to_owned()], "c1", owner, "m1").await;
        tx.commit().await?;
        Ok(attached.is_ok())
    }

    fn stored_objects(&self) -> usize {
        std::fs::read_dir(self.folder.path().join("objects/attachments")).map_or(0, Iterator::count)
    }
}

fn user_with(id: &str, permissions: &[&str]) -> CurrentUser {
    CurrentUser {
        id: id.to_owned(),
        session_id: String::new(),
        permissions: permissions.iter().map(|&key| key.to_owned()).collect(),
        is_admin: false,
    }
}

#[rstest]
#[case::png(PNG, Some("image/png"))]
#[case::log(b"2026-12-24 error", Some("text/plain"))]
#[case::script_is_only_text(b"plain <script>", Some("text/plain"))]
#[case::binary(b"MZ\x90\0\x03", None)]
#[case::nul(b"a\0b", None)]
#[case::empty(b"", None)]
#[case::pdf(b"%PDF-1.7", None)]
fn types_come_from_the_content(#[case] bytes: &[u8], #[case] expected: Option<&str>) {
    assert_eq!(content::detect(bytes), expected);
}

#[tokio::test]
async fn owners_and_handlers_download_and_others_learn_nothing() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let file = setup.upload("ann", PNG).await?;
    assert_eq!(
        (file.file_name.as_str(), file.content_type.as_str()),
        ("a.log", "image/png")
    );
    for (user, permission, allowed) in [
        ("ann", REPORT_VIEW_OWN, true),
        ("bob", TICKET_VIEW_ALL, true),
        ("eve", TICKET_VIEW_ALL, false),
        ("bob", REPORT_VIEW_OWN, false),
        ("ann", "report.create", false),
    ] {
        match setup.files.download(&user_with(user, &[permission]), &file.id).await {
            Ok((_, stream)) => {
                assert!(allowed);
                assert_eq!(stream.try_collect::<Vec<_>>().await?.concat(), PNG);
            }
            Err(error) => assert_eq!((allowed, error.code()), (false, ErrorCode::NotFound)),
        }
    }
    Ok(())
}

#[tokio::test]
async fn refused_uploads_store_nothing() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let code = |result: Result<Attachment, AppError>| result.err().map(|error| error.code());
    assert_eq!(code(setup.upload("bob", PNG).await), Some(ErrorCode::NotFound));
    assert_eq!(code(setup.upload("ann", b"\0").await), Some(ErrorCode::InvalidPayload));
    assert_eq!(
        code(setup.upload("ann", &[b'a'; 101]).await),
        Some(ErrorCode::PayloadTooLarge)
    );
    assert_eq!(setup.stored_objects(), 0);
    setup.upload("ann", &[b'a'; 100]).await?;
    assert_eq!(
        code(setup.upload("ann", &[b'a'; 51]).await),
        Some(ErrorCode::PayloadTooLarge)
    );
    assert_eq!(setup.stored_objects(), 1);
    Ok(())
}

#[tokio::test]
async fn unused_files_are_cleaned_up_and_used_ones_stay() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let used = setup.upload("ann", b"used").await?;
    setup.upload("ann", b"unused").await?;
    assert!(!setup.attach(&used.id, "bob").await?, "someone else's");
    assert!(setup.attach(&used.id, "ann").await?);
    assert!(!setup.attach(&used.id, "ann").await?, "already used");
    setup.clock.advance(Duration::hours(25));
    setup.files.clean_up().await?;
    assert_eq!(setup.stored_objects(), 1);
    assert_eq!(
        setup.files.in_conversation("c1").await?,
        [("m1".to_owned(), used.clone())]
    );
    setup.files.delete_conversation_files("c1").await?;
    assert_eq!(setup.stored_objects(), 0);
    assert!(setup.files.content(&used.id).await.is_err());
    Ok(())
}
