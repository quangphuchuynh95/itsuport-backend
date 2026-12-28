//! Lists, the board, details and activity.

use std::collections::{BTreeSet, HashMap};

use itsuport_core::auth::CurrentUser;
use itsuport_core::clock::Timestamp;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::page::{self, Cursor, Page};
use itsuport_identity::UserName;
use itsuport_taxonomy::{TaxonomyEntry, TaxonomyKind};
use serde_json::Value;

use super::TicketServices;
use crate::dto::{
    ActivityActor, BoardColumn, BoardQuery, SortOrder, Ticket, TicketActivity, TicketBoard, TicketFilter, TicketHeader,
    TicketQuery, TicketSort, TicketStatus, TicketSummary,
};
use crate::permissions::{REPORT_VIEW_OWN, TICKET_VIEW_ALL};
use crate::repository::list::{self, Ordering};
use crate::repository::{self, TicketRow, activity};

/// Reporters offered by the filter.
const MAX_REPORTERS: usize = 20;

/// Names for the ids in tickets.
struct Names {
    users: HashMap<String, UserName>,
    projects: HashMap<String, String>,
    taxonomy: HashMap<String, TaxonomyEntry>,
}

impl Names {
    fn user(&self, id: &str) -> String {
        self.users.get(id).map_or_default(|user| user.display_name.clone())
    }

    fn entry(&self, id: Option<&str>) -> Option<&TaxonomyEntry> {
        id.and_then(|id| self.taxonomy.get(id))
    }

    fn header(&self, row: &TicketRow) -> TicketHeader {
        let name = |id: &Option<String>| self.entry(id.as_deref()).map(|entry| entry.name.clone());
        let priority = self.entry(row.content.priority_id.as_deref());
        TicketHeader {
            id: row.id.clone(),
            reference: row.reference.clone(),
            conversation_id: row.conversation_id.clone(),
            status: row.status,
            resolution_outcome: row.resolution_outcome,
            project_id: row.project_id.clone(),
            project_name: self.projects.get(&row.project_id).cloned().unwrap_or_default(),
            reporter_id: row.reporter_id.clone(),
            reporter_name: self.user(&row.reporter_id),
            area_name: name(&row.content.area_id),
            category_name: name(&row.content.category_id),
            priority_name: name(&row.content.priority_id),
            is_urgent: priority.is_some_and(|priority| priority.is_urgent),
            revision: row.revision,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

impl TicketServices {
    /// In their projects, handlers see every ticket and reporters their own. For anyone else it does not exist.
    pub(super) async fn check_visible(&self, caller: &CurrentUser, row: &TicketRow) -> Result<(), AppError> {
        let own = row.reporter_id == caller.id && caller.can(REPORT_VIEW_OWN);
        if (own || caller.can(TICKET_VIEW_ALL)) && self.projects.scope(caller).await?.contains(&row.project_id) {
            Ok(())
        } else {
            Err(ErrorCode::NotFound.into())
        }
    }

    async fn names(&self, user_ids: BTreeSet<&str>) -> Result<Names, AppError> {
        let ids: Vec<&str> = user_ids.into_iter().collect();
        let users = self.identity.user_names(&ids).await?;
        let mut taxonomy = HashMap::new();
        for kind in TaxonomyKind::ALL {
            let entries = self.taxonomy.list(kind, None, false).await?;
            taxonomy.extend(entries.into_iter().map(|entry| (entry.id.clone(), entry)));
        }
        let projects = self.projects.all().await?;
        Ok(Names {
            projects: projects.into_iter().map(|project| (project.id, project.name)).collect(),
            users: users.into_iter().map(|user| (user.id.clone(), user)).collect(),
            taxonomy,
        })
    }

    async fn summaries(&self, page: Page<TicketRow>) -> Result<Page<TicketSummary>, AppError> {
        let users = page.items.iter().map(|row| row.reporter_id.as_str()).collect();
        let names = self.names(users).await?;
        Ok(page.map(|row| TicketSummary {
            header: names.header(&row),
            title: row.content.title,
        }))
    }

    async fn page(
        &self,
        filter: &TicketFilter,
        (sort, order): (TicketSort, SortOrder),
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<Page<TicketSummary>, AppError> {
        let after = cursor.map(Cursor::decode).transpose()?;
        let priorities = self.taxonomy.list(TaxonomyKind::Priorities, None, false).await?;
        let ranks: Vec<(String, i32)> = priorities.into_iter().map(|entry| (entry.id, entry.rank)).collect();
        let ordering = Ordering {
            sort,
            order,
            ranks: &ranks,
        };
        let rows = list::list(self.db.reader(), filter, ordering, after, limit).await?;
        let page = Page::from_rows(rows, limit, |row| Cursor {
            key: ordering.key(row),
            id: row.id.clone(),
        });
        self.summaries(page).await
    }

    pub(crate) async fn list(&self, caller: &CurrentUser, query: TicketQuery) -> Result<Page<TicketSummary>, AppError> {
        let limit = page::limit(query.limit)?;
        let filter = query.filter(self.projects.scope(caller).await?)?;
        self.page(&filter, (query.sort, query.order), query.cursor.as_deref(), limit)
            .await
    }

    /// The caller's own tickets in their projects, newest first, `collecting` ones included.
    ///
    /// # Errors
    /// The cursor or the limit is invalid, or the query fails.
    pub async fn list_own(
        &self,
        caller: &CurrentUser,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<TicketSummary>, AppError> {
        let mut statuses = vec![TicketStatus::Collecting];
        statuses.extend(TicketStatus::BOARD);
        let filter = TicketFilter {
            statuses,
            reporter_id: Some(caller.id.clone()),
            scope: self.projects.scope(caller).await?,
            ..TicketFilter::default()
        };
        let order = (TicketSort::CreatedAt, SortOrder::Desc);
        self.page(&filter, order, cursor, page::limit(limit)?).await
    }

    pub(crate) async fn board(&self, caller: &CurrentUser, query: BoardQuery) -> Result<TicketBoard, AppError> {
        let limit = page::limit(query.limit)?;
        let scope = self.projects.scope(caller).await?;
        let mut columns = Vec::with_capacity(TicketStatus::BOARD.len());
        for status in TicketStatus::BOARD {
            let filter = TicketFilter {
                statuses: vec![status],
                scope: scope.clone(),
                project_id: query.project_id.clone(),
                area_id: query.area_id.clone(),
                category_id: query.category_id.clone(),
                priority_id: query.priority_id.clone(),
                ..TicketFilter::default()
            };
            let order = (TicketSort::UpdatedAt, SortOrder::Desc);
            let page = self.page(&filter, order, None, limit).await?;
            columns.push(BoardColumn {
                status,
                items: page.items,
                next_cursor: page.next_cursor,
                total: list::count(self.db.reader(), &filter).await?,
            });
        }
        Ok(TicketBoard { columns })
    }

    /// People whose name or address contains `text`, for the reporter filter.
    pub(crate) async fn reporters(&self, caller: &CurrentUser, text: Option<&str>) -> Result<Vec<UserName>, AppError> {
        let scope = self.projects.scope(caller).await?;
        let ids = list::reporter_ids(self.db.reader(), &scope).await?;
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let text = text.unwrap_or_default().trim().to_lowercase();
        let mut users = self.identity.user_names(&ids).await?;
        users.retain(|user| user.display_name.to_lowercase().contains(&text) || user.email.contains(&text));
        users.sort_by(|a, b| a.display_name.cmp(&b.display_name));
        users.truncate(MAX_REPORTERS);
        Ok(users)
    }

    /// The whole ticket, if the caller may see it.
    ///
    /// # Errors
    /// `not_found` when it does not exist or belongs to someone else.
    pub async fn get(&self, caller: &CurrentUser, id: &str) -> Result<Ticket, AppError> {
        let row = repository::find(self.db.reader(), id)
            .await?
            .ok_or(ErrorCode::NotFound)?;
        self.check_visible(caller, &row).await?;
        self.view(row).await
    }

    /// The ticket of a conversation. The caller has checked access.
    ///
    /// # Errors
    /// The query fails.
    pub async fn of_conversation(&self, conversation_id: &str) -> Result<Option<Ticket>, AppError> {
        match repository::find_by_conversation(self.db.reader(), conversation_id).await? {
            Some(row) => self.view(row).await.map(Some),
            None => Ok(None),
        }
    }

    async fn view(&self, row: TicketRow) -> Result<Ticket, AppError> {
        let names = self.names(BTreeSet::from([row.reporter_id.as_str()])).await?;
        let reporter = names.users.get(&row.reporter_id);
        Ok(Ticket {
            header: names.header(&row),
            reporter_email: reporter.map_or_default(|user| user.email.clone()),
            locked_fields: repository::locked_fields(self.db.reader(), &row.id).await?,
            content: row.content,
        })
    }

    pub(crate) async fn activity(
        &self,
        caller: &CurrentUser,
        id: &str,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<TicketActivity>, AppError> {
        let row = repository::find(self.db.reader(), id)
            .await?
            .ok_or(ErrorCode::NotFound)?;
        self.check_visible(caller, &row).await?;
        let limit = page::limit(limit)?;
        let before = cursor.map(Cursor::decode).transpose()?.map(|cursor| cursor.id);
        let rows = activity::list(self.db.reader(), id, before.as_deref(), limit).await?;
        let page = Page::from_rows(rows, limit, |row| Cursor {
            key: String::new(),
            id: row.id.clone(),
        });
        let users: BTreeSet<String> = page.items.iter().filter_map(|row| row.actor_id.clone()).collect();
        let names = self.names(users.iter().map(String::as_str).collect()).await?;
        // An id says nothing to a reader; a name does.
        let readable = |field: &str, value: Value| match value.as_str() {
            Some(id) if field.ends_with("_id") => names
                .entry(Some(id))
                .map_or(Value::Null, |entry| Value::from(entry.name.clone())),
            _ => value,
        };
        Ok(page.map(|row| TicketActivity {
            id: row.id,
            actor: ActivityActor {
                kind: row.actor_kind,
                name: row.actor_id.map(|id| names.user(&id)),
            },
            action: row.action,
            changes: row
                .changes
                .into_iter()
                .map(|mut change| {
                    change.from = readable(&change.field, change.from);
                    change.to = readable(&change.field, change.to);
                    change
                })
                .collect(),
            created_at: row.created_at,
        }))
    }

    /// Conversations whose ticket was closed before `before`, for retention.
    ///
    /// # Errors
    /// The query fails.
    pub async fn closed_before(&self, before: Timestamp, limit: u32) -> Result<Vec<String>, AppError> {
        Ok(repository::closed_before(self.db.reader(), before, limit).await?)
    }
}
