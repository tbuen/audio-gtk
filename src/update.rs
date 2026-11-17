pub enum Update {
    Connected,
    Disconnected,
    Volume(Option<i32>),
    Quit,
}
