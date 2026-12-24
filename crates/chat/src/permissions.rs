use itsuport_core::auth::Permission;

pub const REPORT_CREATE: Permission = "report.create";
pub const REPORT_VIEW_OWN: Permission = "report.view_own";

/// Owned by `tickets`; it lets handlers read the conversation of a ticket.
pub const TICKET_VIEW_ALL: Permission = "ticket.view_all";

pub const PERMISSIONS: &[Permission] = &[REPORT_CREATE, REPORT_VIEW_OWN];
