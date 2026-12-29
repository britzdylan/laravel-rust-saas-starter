use laravel::event::Event;

#[derive(Event, Clone, Debug)]
pub struct EmailChanged {
    pub user_id: u64,
    pub old_email: String,
    pub new_email: String,
}
