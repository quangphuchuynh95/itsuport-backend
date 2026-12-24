use itsuport_core::auth::Permission;

pub const USER_VIEW: Permission = "user.view";
pub const USER_INVITE: Permission = "user.invite";
pub const USER_MANAGE: Permission = "user.manage";
pub const ROLE_MANAGE: Permission = "role.manage";

pub const PERMISSIONS: &[Permission] = &[USER_VIEW, USER_INVITE, USER_MANAGE, ROLE_MANAGE];
