use backend::Error;

pub enum Update {
    Connected,
    Disconnected,
    Volume(Option<i32>),
    Progress(Progress),
    Error(Error),
    Quit,
}

pub enum Progress {
    None,
    Pulse,
    Fraction(f64),
}
