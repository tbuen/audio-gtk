use backend::Error;

pub enum Update {
    Connected,
    Disconnected,
    Volume(Option<i32>),
    FileSync(bool),
    TagSync(bool),
    Progress(Progress),
    FileList {
        header: Option<String>,
        list: Vec<String>,
    },
    TagList {
        header: Option<String>,
        list: Vec<String>,
    },
    Error(Error),
    Quit,
}

pub enum Progress {
    None,
    Pulse,
    Fraction(f64),
}
