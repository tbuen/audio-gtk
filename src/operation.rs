pub enum Operation {
    BackendStart,
    BackendStop,
    VolumeUp,
    VolumeDown,
    FileGoUp,
    FileActivated(usize),
    TagGoUp,
    TagActivated(usize),
    SyncFiles,
    SyncTags,
}
