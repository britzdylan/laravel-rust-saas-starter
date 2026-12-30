use laravel::event::Event;

#[derive(Event, Clone, Debug)]
pub struct MemberRemoved {
    pub team_id: u64,
    pub user_id: u64,
}
