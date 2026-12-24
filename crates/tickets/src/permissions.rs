use itsuport_core::auth::Permission;

pub const TICKET_VIEW_ALL: Permission = "ticket.view_all";
pub const TICKET_EDIT_FIELDS: Permission = "ticket.edit_fields";
pub const TICKET_CHANGE_STATUS: Permission = "ticket.change_status";
pub const TICKET_VIEW_ACTIVITY: Permission = "ticket.view_activity";

/// Owned by `chat`; it lets reporters read their own tickets.
pub const REPORT_VIEW_OWN: Permission = "report.view_own";

pub const PERMISSIONS: &[Permission] = &[
    TICKET_VIEW_ALL,
    TICKET_EDIT_FIELDS,
    TICKET_CHANGE_STATUS,
    TICKET_VIEW_ACTIVITY,
];
