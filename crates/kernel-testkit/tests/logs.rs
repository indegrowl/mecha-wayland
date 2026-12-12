use kernel_testkit::logs;
use log::Level;

#[test]
fn captures_this_threads_lines_in_order() {
    let cap = logs::capture();
    log::warn!("quota hit for {}", "demo");
    log::info!("installed");
    assert_eq!(
        cap.records(),
        vec![
            (Level::Warn, "quota hit for demo".into()),
            (Level::Info, "installed".into())
        ]
    );
    assert!(cap.contains(Level::Warn, "quota"));
    assert!(!cap.contains(Level::Error, "quota"));
}

#[test]
fn other_threads_are_not_seen() {
    let cap = logs::capture();
    std::thread::spawn(|| log::error!("elsewhere"))
        .join()
        .unwrap();
    assert!(cap.records().is_empty());
}

#[test]
fn trace_level_is_captured() {
    let cap = logs::capture();
    log::trace!("fine detail");
    assert!(cap.contains(Level::Trace, "fine detail"));
}

#[test]
fn a_new_capture_starts_empty() {
    let first = logs::capture();
    log::info!("one");
    drop(first);
    let second = logs::capture();
    assert!(second.records().is_empty());
}
