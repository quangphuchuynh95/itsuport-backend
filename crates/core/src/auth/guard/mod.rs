//! Every route declares who may call it (rules/B02 §5). The router keeps the list for the RBAC matrix test.

use axum::Router;
use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;

use super::{CurrentUser, Permission};
use crate::error::{AppError, ErrorCode};

/// Who may call a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guard {
    /// No session needed.
    Public,
    /// Any active user.
    SignedIn,
    /// An active user with at least one of these permissions.
    AnyOf(&'static [Permission]),
}

impl Guard {
    /// # Errors
    /// `unauthorized` without a user, `forbidden` without the permission.
    pub fn check(self, user: Option<&CurrentUser>) -> Result<(), ErrorCode> {
        match (self, user) {
            (Self::Public, _) | (Self::SignedIn, Some(_)) => Ok(()),
            (_, None) => Err(ErrorCode::Unauthorized),
            (Self::AnyOf(permissions), Some(user)) => permissions
                .iter()
                .any(|permission| user.can(permission))
                .then_some(())
                .ok_or(ErrorCode::Forbidden),
        }
    }
}

/// One registered route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteInfo {
    pub method: Method,
    pub path: &'static str,
    pub guard: Guard,
}

/// A router whose routes cannot be added without a guard.
#[derive(Debug)]
pub struct GuardedRouter<S> {
    router: Router<S>,
    routes: Vec<RouteInfo>,
}

impl<S: Clone + Send + Sync + 'static> Default for GuardedRouter<S> {
    fn default() -> Self {
        Self {
            router: Router::new(),
            routes: Vec::new(),
        }
    }
}

impl<S: Clone + Send + Sync + 'static> GuardedRouter<S> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `method path`, served by `handler`, which must be a `MethodRouter` of that method.
    #[must_use]
    pub fn route(mut self, method: Method, path: &'static str, guard: Guard, handler: MethodRouter<S>) -> Self {
        self.routes.push(RouteInfo { method, path, guard });
        let guarded = handler.route_layer(from_fn_with_state(guard, enforce));
        self.router = self.router.route(path, guarded);
        self
    }

    /// Fixes the state, so routers of different modules can be merged.
    pub fn with_state(self, state: S) -> GuardedRouter<()> {
        GuardedRouter {
            router: self.router.with_state(state),
            routes: self.routes,
        }
    }

    #[must_use]
    pub fn merge(mut self, other: Self) -> Self {
        self.router = self.router.merge(other.router);
        self.routes.extend(other.routes);
        self
    }

    pub fn into_parts(self) -> (Router<S>, Vec<RouteInfo>) {
        (self.router, self.routes)
    }
}

async fn enforce(State(guard): State<Guard>, request: Request, next: Next) -> Response {
    match guard.check(request.extensions().get::<CurrentUser>()) {
        Ok(()) => next.run(request).await,
        Err(code) => AppError::from(code).into_response(),
    }
}

#[cfg(test)]
mod tests;
