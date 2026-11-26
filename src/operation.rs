pub enum Operation {
    BackendStart,
    BackendStop,
    VolumeUp,
    VolumeDown,
    FileGoUp,
    FileActivated(usize),
    SyncFiles,
}
