use std::sync::Mutex;

use async_trait::async_trait;
use itsuport_core::clock::FakeClock;
use itsuport_core::config::{DatabaseConfig, RateLimitConfig};
use itsuport_core::error::ErrorCode;
use itsuport_core::http::ClientIp;
use itsuport_core::mail::{Mail, MailError};

use super::*;
use crate::dto::{ForgotPasswordRequest, InviteRequest, LoginRequest, SetPasswordRequest, UserState, UserUpdate};
use crate::repository::tokens::TokenKind;

const PASSWORD: &str = "a long password";
const NO_IP: ClientIp = ClientIp(None);
const EMPLOYEE: &str = "00000000-0000-7000-8000-000000000002";

/// Pretends not to deliver, so bootstrap answers the link.
#[derive(Debug, Default)]
struct Outbox(Mutex<Vec<Mail>>);

#[async_trait]
impl Mailer for Outbox {
    async fn send(&self, mail: Mail) -> Result<(), MailError> {
        self.0
            .lock()
            .map_err(|_| MailError::Refused("poisoned".to_owned()))?
            .push(mail);
        Ok(())
    }

    async fn check(&self) -> Result<(), MailError> {
        Ok(())
    }

    fn delivers(&self) -> bool {
        false
    }
}

struct Setup {
    services: IdentityServices,
    clock: Arc<FakeClock>,
    _folder: tempfile::TempDir,
}

impl Setup {
    async fn new() -> anyhow::Result<Self> {
        let folder = tempfile::tempdir()?;
        let db = Db::open(&DatabaseConfig::at(folder.path().join("app.db"))).await?;
        itsuport_migration::up(db.writer()).await?;
        let start = Timestamp::parse("2026-12-24T04:00:00.000Z").ok_or_else(|| anyhow::anyhow!("bad time"))?;
        let clock = Arc::new(FakeClock::new(start));
        let services = IdentityServices::new(IdentityContext {
            db,
            clock: clock.clone(),
            jobs: JobQueue::new(clock.clone(), 1),
            mailer: Arc::new(Outbox::default()),
            limiter: Arc::new(RateLimiter::new(RateLimitConfig::default(), clock.clone())),
            app: Arc::new(AppInfoConfig::default()),
            config: AuthConfig::default(),
            catalog: vec!["user.manage", "user.invite", "report.create"],
            access_changed: Publisher::default(),
        });
        Ok(Self {
            services,
            clock,
            _folder: folder,
        })
    }

    /// Creates an admin with [`PASSWORD`] and answers its link token.
    async fn admin(&self, email: &str) -> anyhow::Result<String> {
        let link = self.services.bootstrap().run(email).await?;
        let link = link.ok_or_else(|| anyhow::anyhow!("no link"))?;
        let token = link.rsplit('/').next().unwrap_or_default().to_owned();
        self.set_password(TokenKind::Invite, &token).await?;
        Ok(token)
    }

    async fn set_password(&self, kind: TokenKind, token: &str) -> Result<(), itsuport_core::error::AppError> {
        let request = SetPasswordRequest {
            token: token.to_owned(),
            password: PASSWORD.to_owned(),
        };
        self.services.auth.set_password(kind, request, NO_IP).await
    }

    async fn login(&self, email: &str, password: &str) -> Result<String, ErrorCode> {
        let request = LoginRequest {
            email: email.to_owned(),
            password: password.to_owned(),
        };
        self.services
            .auth
            .login(request, NO_IP)
            .await
            .map_err(|error| error.code())
    }

    async fn caller(&self, token: &str) -> anyhow::Result<itsuport_core::auth::CurrentUser> {
        let user = self.services.authenticator().authenticate(token).await?;
        user.ok_or_else(|| anyhow::anyhow!("no session"))
    }
}

#[tokio::test]
async fn an_invite_link_works_once_and_then_the_password_signs_in() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let token = setup.admin("Admin@Example.com").await?;
    let again = setup.set_password(TokenKind::Invite, &token).await;
    assert_eq!(again.map_err(|error| error.code()), Err(ErrorCode::InvalidPayload));
    let session = setup.login("admin@example.com ", PASSWORD).await;
    let caller = setup
        .caller(&session.map_err(|code| anyhow::anyhow!("{code:?}"))?)
        .await?;
    assert_eq!(caller.permissions.len(), 3, "admins have the whole catalog");
    assert_eq!(
        setup.login("admin@example.com", "wrong").await,
        Err(ErrorCode::Unauthorized)
    );
    assert_eq!(
        setup.login("nobody@example.com", PASSWORD).await,
        Err(ErrorCode::Unauthorized)
    );
    Ok(())
}

#[tokio::test]
async fn links_expire_and_a_newer_one_replaces_the_older() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let token = |link: Option<String>| {
        let link = link.unwrap_or_default();
        link.rsplit('/').next().unwrap_or_default().to_owned()
    };
    let first = token(setup.services.bootstrap().run("a@example.com").await?);
    let second = token(setup.services.bootstrap().run("a@example.com").await?);
    assert!(setup.set_password(TokenKind::Invite, &first).await.is_err());
    assert!(
        setup.set_password(TokenKind::Reset, &second).await.is_err(),
        "wrong kind"
    );
    setup.clock.advance(Duration::hours(73));
    assert!(setup.set_password(TokenKind::Invite, &second).await.is_err());
    Ok(())
}

#[tokio::test]
async fn sessions_end_when_idle_and_when_the_password_changes() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    setup.admin("a@example.com").await?;
    let sign_in = || async {
        setup
            .login("a@example.com", PASSWORD)
            .await
            .map_err(|code| anyhow::anyhow!("{code:?}"))
    };
    let session = sign_in().await?;
    setup.clock.advance(Duration::days(6));
    let caller = setup.caller(&session).await?;
    setup.clock.advance(Duration::days(6));
    setup.caller(&session).await?;
    setup.clock.advance(Duration::days(8));
    assert!(setup.caller(&session).await.is_err());

    let session = sign_in().await?;
    let mut tx = setup.services.context.db.begin_write().await?;
    let link = setup
        .services
        .context
        .create_link(&mut tx, &caller.id, TokenKind::Reset)
        .await?;
    tx.commit().await?;
    setup
        .set_password(TokenKind::Reset, link.rsplit('/').next().unwrap_or_default())
        .await?;
    assert!(setup.caller(&session).await.is_err());
    Ok(())
}

#[tokio::test]
async fn the_last_admin_stays_and_disabling_ends_sessions() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    setup.admin("a@example.com").await?;
    let session = setup
        .login("a@example.com", PASSWORD)
        .await
        .map_err(|code| anyhow::anyhow!("{code:?}"))?;
    let caller = setup.caller(&session).await?;
    let disable = || UserUpdate {
        state: Some(UserState::Disabled),
        ..UserUpdate::default()
    };
    let demote = UserUpdate {
        role_id: Some(EMPLOYEE.to_owned()),
        ..UserUpdate::default()
    };
    let users = &setup.services.users;
    for change in [disable(), demote] {
        let refused = users.update(&caller, &caller.id, change).await.map(|_| ());
        assert_eq!(refused.map_err(|error| error.code()), Err(ErrorCode::Conflict));
    }
    // An admin who never accepted the invite cannot take over.
    setup.services.bootstrap().run("b@example.com").await?;
    assert!(users.update(&caller, &caller.id, disable()).await.is_err());
    setup.admin("b@example.com").await?;
    users.update(&caller, &caller.id, disable()).await?;
    assert!(setup.caller(&session).await.is_err());
    assert_eq!(
        setup.login("a@example.com", PASSWORD).await,
        Err(ErrorCode::Unauthorized)
    );
    Ok(())
}

#[tokio::test]
async fn only_admins_hand_out_the_admin_role() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    setup.admin("a@example.com").await?;
    let session = setup
        .login("a@example.com", PASSWORD)
        .await
        .map_err(|code| anyhow::anyhow!("{code:?}"))?;
    let mut caller = setup.caller(&session).await?;
    caller.permissions.remove("report.create");
    let invite = |role_id: &str| InviteRequest {
        email: "new@example.com".to_owned(),
        display_name: "New".to_owned(),
        role_id: role_id.to_owned(),
    };
    let admin_role = "00000000-0000-7000-8000-000000000001";
    let refused = setup
        .services
        .users
        .invite(&caller, invite(admin_role))
        .await
        .map(|_| ());
    assert_eq!(refused.map_err(|error| error.code()), Err(ErrorCode::Forbidden));
    let user = setup.services.users.invite(&caller, invite(EMPLOYEE)).await?;
    assert!(user.invite_pending);
    let twice = setup.services.users.invite(&caller, invite(EMPLOYEE)).await.map(|_| ());
    assert_eq!(twice.map_err(|error| error.code()), Err(ErrorCode::Conflict));
    Ok(())
}

#[tokio::test]
async fn forgot_password_never_tells_and_is_throttled() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let ask = || ForgotPasswordRequest {
        email: "nobody@example.com".to_owned(),
    };
    for _ in 0..5 {
        setup.services.auth.forgot_password(ask(), NO_IP).await?;
    }
    let refused = setup.services.auth.forgot_password(ask(), NO_IP).await;
    assert_eq!(refused.map_err(|error| error.code()), Err(ErrorCode::RateLimited));
    Ok(())
}
