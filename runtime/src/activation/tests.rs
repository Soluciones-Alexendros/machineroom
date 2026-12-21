use super::*;
use std::os::unix::fs::symlink;

const SLOT_A: &str = "0123456789abcdef0123456789abcdef";
const SLOT_B: &str = "fedcba9876543210fedcba9876543210";

fn err(result: Result<impl std::fmt::Debug>) -> String {
    result.expect_err("must fail").to_string()
}

/// A runtime parent with `current` and its activation store.
struct Layout {
    _dir: tempfile::TempDir,
    current: PathBuf,
    store: PathBuf,
}

fn layout() -> Layout {
    let dir = tempfile::tempdir().unwrap();
    let current = dir.path().join("current");
    let store = store_path(&current).unwrap();
    fs::create_dir(&store).unwrap();
    Layout {
        _dir: dir,
        current,
        store,
    }
}

fn journal(store: &Path) -> Value {
    serde_json::from_slice(&fs::read(store.join("state.json")).unwrap()).unwrap()
}

fn pending(slot: &str, inode: u64, had_runtime: bool) -> Value {
    json!({
        "retained": [],
        "pending": {"slot": slot, "inode": inode, "had_runtime": had_runtime}
    })
}

#[test]
fn directory_distinguishes_missing_real_and_other_entries() {
    let dir = tempfile::tempdir().unwrap();
    assert!(directory(&dir.path().join("absent")).unwrap().is_none());
    assert!(directory(dir.path()).unwrap().is_some());
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    assert!(err(directory(&file)).contains("expected a real runtime directory"));
    let link = dir.path().join("link");
    symlink(dir.path(), &link).unwrap();
    assert!(err(directory(&link)).contains("expected a real runtime directory"));
}

#[test]
fn explicit_destination_must_exist() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("absent");
    assert!(err(destination(Some(&missing))).contains("runtime directory is missing"));
    assert_eq!(
        destination(Some(dir.path())).unwrap(),
        dir.path().canonicalize().unwrap()
    );
}

#[test]
fn slot_names_must_be_32_lowercase_hex() {
    let store = Path::new("/store");
    assert_eq!(slot(store, &json!(SLOT_A)).unwrap(), store.join(SLOT_A));
    for bad in [
        json!("short"),
        json!(SLOT_A.to_uppercase()),
        json!("../0123456789abcdef0123456789ab"),
        json!(7),
    ] {
        assert!(err(slot(store, &bad)).contains("invalid slot"), "{bad}");
    }
}

#[test]
fn store_path_is_a_hidden_sibling() {
    assert_eq!(
        store_path(Path::new("/data/machineroom/current")).unwrap(),
        PathBuf::from("/data/machineroom/.activation-current")
    );
    assert!(err(store_path(Path::new("/"))).contains("invalid runtime directory"));
}

#[test]
fn write_state_replaces_the_journal_atomically() {
    let layout = layout();
    write_state(&layout.store, &json!({"retained": [SLOT_A]})).unwrap();
    write_state(&layout.store, &json!({"retained": [SLOT_B]})).unwrap();
    assert_eq!(journal(&layout.store), json!({"retained": [SLOT_B]}));
    let leftovers: Vec<_> = fs::read_dir(&layout.store)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name != "state.json")
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn read_state_defaults_and_validates_the_journal() {
    let layout = layout();
    assert_eq!(
        read_state(&layout.current, &layout.store).unwrap(),
        json!({"retained": []})
    );
    let cases = [
        (json!({"retained": "x"}), "invalid retained releases"),
        (
            json!({"retained": [SLOT_A, SLOT_B, SLOT_A]}),
            "invalid retained releases",
        ),
        (json!({"retained": ["nope"]}), "invalid slot"),
    ];
    for (state, message) in cases {
        fs::write(layout.store.join("state.json"), state.to_string()).unwrap();
        let error = err(read_state(&layout.current, &layout.store));
        assert!(error.contains(message), "{state}: {error}");
    }
    fs::write(layout.store.join("state.json"), "{not json").unwrap();
    assert!(read_state(&layout.current, &layout.store).is_err());
}

#[test]
fn recover_without_pending_entry_changes_nothing() {
    let layout = layout();
    recover(&layout.current, &layout.store, &json!({"retained": []})).unwrap();
    assert!(!layout.store.join("state.json").exists());
}

#[test]
fn recover_rejects_malformed_pending_entries() {
    let layout = layout();
    let cases = [
        (json!({"pending": {"slot": "x"}}), "invalid slot"),
        (
            json!({"pending": {"slot": SLOT_A, "inode": "1"}}),
            "pending inode is invalid",
        ),
        (
            json!({"pending": {"slot": SLOT_A, "inode": 1}}),
            "pending flag is invalid",
        ),
    ];
    for (state, message) in cases {
        let error = err(recover(&layout.current, &layout.store, &state));
        assert!(error.contains(message), "{state}: {error}");
    }
}

#[test]
fn recover_before_the_swap_only_clears_the_journal() {
    let layout = layout();
    fs::create_dir(&layout.current).unwrap();
    fs::write(layout.current.join("marker"), "old").unwrap();
    let state = pending(SLOT_A, u64::MAX, true);
    recover(&layout.current, &layout.store, &state).unwrap();
    assert_eq!(
        fs::read_to_string(layout.current.join("marker")).unwrap(),
        "old"
    );
    assert_eq!(journal(&layout.store), json!({"retained": []}));
}

#[test]
fn recover_after_a_first_install_moves_current_back_to_its_slot() {
    let layout = layout();
    fs::create_dir(&layout.current).unwrap();
    let inode = fs::metadata(&layout.current).unwrap().ino();
    recover(
        &layout.current,
        &layout.store,
        &pending(SLOT_A, inode, false),
    )
    .unwrap();
    assert!(!layout.current.exists());
    assert!(layout.store.join(SLOT_A).is_dir());
}

#[test]
fn recover_after_a_first_install_refuses_an_occupied_slot() {
    let layout = layout();
    fs::create_dir(&layout.current).unwrap();
    fs::create_dir(layout.store.join(SLOT_A)).unwrap();
    let inode = fs::metadata(&layout.current).unwrap().ino();
    let error = err(recover(
        &layout.current,
        &layout.store,
        &pending(SLOT_A, inode, false),
    ));
    assert!(error.contains("recovery slot is occupied"), "{error}");
    assert!(layout.current.is_dir());
}

#[test]
fn recover_after_a_swap_needs_the_previous_slot() {
    let layout = layout();
    fs::create_dir(&layout.current).unwrap();
    let inode = fs::metadata(&layout.current).unwrap().ino();
    let error = err(recover(
        &layout.current,
        &layout.store,
        &pending(SLOT_A, inode, true),
    ));
    assert!(error.contains("recovery slot is missing"), "{error}");
}

#[test]
fn recover_after_a_swap_exchanges_the_trees_back() {
    let layout = layout();
    fs::create_dir(&layout.current).unwrap();
    fs::write(layout.current.join("marker"), "new").unwrap();
    let previous = layout.store.join(SLOT_A);
    fs::create_dir(&previous).unwrap();
    fs::write(previous.join("marker"), "old").unwrap();
    let inode = fs::metadata(&layout.current).unwrap().ino();
    recover(
        &layout.current,
        &layout.store,
        &pending(SLOT_A, inode, true),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(layout.current.join("marker")).unwrap(),
        "old"
    );
    assert_eq!(fs::read_to_string(previous.join("marker")).unwrap(), "new");
}

#[test]
fn exchange_reports_missing_entries() {
    let dir = tempfile::tempdir().unwrap();
    let error = err(exchange(&dir.path().join("a"), &dir.path().join("b")));
    assert!(error.contains("No such file"), "{error}");
}

#[test]
fn verify_names_the_first_missing_payload_entry() {
    let dir = tempfile::tempdir().unwrap();
    let error = err(verify(dir.path()));
    assert!(
        error.contains(&format!("directory is missing: {}", PATHS[0])),
        "{error}"
    );
    for path in PATHS {
        fs::create_dir_all(dir.path().join(path)).unwrap();
    }
    fs::create_dir_all(dir.path().join(FILES[0])).unwrap();
    let error = err(verify(dir.path()));
    assert!(
        error.contains(&format!("payload file: {}", FILES[0])),
        "{error}"
    );
}

#[test]
fn lock_refuses_a_symlinked_or_non_regular_lock() {
    let layout = layout();
    let target = layout.store.join("target");
    fs::write(&target, "").unwrap();
    symlink(&target, layout.store.join("lock")).unwrap();
    assert!(lock(&layout.store).is_err());

    let other = self::layout();
    fs::create_dir(other.store.join("lock")).unwrap();
    assert!(lock(&other.store).is_err());

    let fresh = self::layout();
    let held = lock(&fresh.store).unwrap();
    assert!(held.metadata().unwrap().is_file());
}

#[test]
fn rollback_without_a_store_has_nothing_to_restore() {
    let dir = tempfile::tempdir().unwrap();
    let error = err(rollback(Some(dir.path())));
    assert!(error.contains("no previous runtime release"), "{error}");
}

#[test]
fn rollback_with_an_empty_journal_has_nothing_to_restore() {
    let layout = layout();
    fs::create_dir(&layout.current).unwrap();
    let error = err(rollback(Some(&layout.current)));
    assert!(error.contains("no previous runtime release"), "{error}");
}
