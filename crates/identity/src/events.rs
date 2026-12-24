/// The sessions, state or permissions of these users changed. Open sockets must check them again.
#[derive(Debug, Clone)]
pub struct AccessChanged {
    pub user_ids: Vec<String>,
}
