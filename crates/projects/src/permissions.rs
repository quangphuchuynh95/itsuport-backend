use itsuport_core::auth::Permission;

/// Only for the projects that the user is a member of; admins manage every project.
pub const PROJECT_MANAGE: Permission = "project.manage";

pub const PERMISSIONS: &[Permission] = &[PROJECT_MANAGE];
