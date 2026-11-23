use favorite_gif_folders::model::*;
use std::collections::BTreeSet;
fn gif(n: usize) -> Favorite {
    Favorite {
        url: format!("https://media.tenor.com/{n}.gif"),
        src: format!("https://media.tenor.com/{n}.gif"),
        name: format!("Cat {n}"),
        video: false,
        order: n as f64,
    }
}
fn setup() -> Library {
    let mut l = Library::default();
    l.create("cats".into(), "Cats", true, None).unwrap();
    l.create("a".into(), "Funny", false, Some("cats".into()))
        .unwrap();
    l.create("b".into(), "Replies", false, None).unwrap();
    l
}
#[test]
fn bulk_move_and_delete_preserve_gifs() {
    let native: Vec<_> = (0..20).map(gif).collect();
    let mut l = setup();
    let urls = native[..10].iter().map(|g| g.url.clone()).collect();
    l.assign(&urls, Some("a")).unwrap();
    assert_eq!(l.visible(&native, "a", "").len(), 10);
    l.assign(&urls, Some("b")).unwrap();
    assert_eq!(l.visible(&native, "a", "").len(), 0);
    assert_eq!(l.visible(&native, "unfiled", "").len(), 10);
    l.delete("b");
    assert_eq!(l.visible(&native, "all", "").len(), 20);
    assert_eq!(l.visible(&native, "unfiled", "").len(), 20);
    l.delete("cats");
    assert_eq!(l.folders[0].category_id, None);
}
#[test]
fn bad_assignment_and_move_are_atomic() {
    let mut l = setup();
    l.assign(&BTreeSet::from([gif(1).url]), Some("a")).unwrap();
    let before = l.clone();
    assert!(
        l.assign(&BTreeSet::from([gif(1).url]), Some("missing"))
            .is_err()
    );
    assert_eq!(l, before);
    assert!(l.move_folder("a", Some("missing"), None).is_err());
    assert_eq!(l, before);
    assert!(l.move_folder("a", None, Some("missing".into())).is_err());
    assert_eq!(l, before);
}
#[test]
fn import_errors_preserve_workspace() {
    let mut w = Workspace::default();
    let before = w.clone();
    for text in [
        "{}",
        "not json",
        r#"{"format":"FavoriteGifFolders","version":3,"name":"Bad","library":{"version":3,"folders":[{"id":"x","name":"x","urls":["file:///secret"]}]}}"#,
    ] {
        assert!(w.import(text, "imported".into()).is_err());
        assert_eq!(w, before);
    }
}
#[test]
fn legacy_v1_and_v2_migrate() {
    for version in [1, 2] {
        let l:Library=serde_json::from_value(serde_json::json!({"version":version,"folders":[{"id":"folder","name":"Old","urls":[gif(1).url]}]})).unwrap();
        let l = l.validate().unwrap();
        assert_eq!(l.version, 3);
        assert!(l.saved.is_empty());
        assert!(l.categories.is_empty());
    }
}
#[test]
fn duplicate_membership_and_cross_type_ids_rejected() {
    let mut l = setup();
    l.folders[0].urls.push(gif(1).url);
    l.folders[1].urls.push(gif(1).url);
    assert!(l.validate().is_err());
    let mut l = setup();
    l.folders[0].id = "cats".into();
    assert!(l.validate().is_err());
}
#[test]
fn category_and_folder_reorder() {
    let mut l = setup();
    l.move_folder("a", Some("b"), None).unwrap();
    assert_eq!(l.folders[0].id, "a");
    assert_eq!(l.folders[0].category_id, None);
    l.move_folder("a", None, None).unwrap();
    assert_eq!(l.folders[1].id, "a");
    l.move_folder("b", None, Some("cats".into())).unwrap();
    assert_eq!(
        l.folders
            .iter()
            .find(|f| f.id == "b")
            .unwrap()
            .category_id
            .as_deref(),
        Some("cats")
    );
}
#[test]
fn export_round_trip_and_import_isolation() {
    let native: Vec<_> = (0..30).map(gif).collect();
    let mut w = Workspace::default();
    w.active_mut().library = setup();
    w.active_mut()
        .library
        .assign(
            &native[..5].iter().map(|g| g.url.clone()).collect(),
            Some("a"),
        )
        .unwrap();
    let text = w.export(&native).unwrap();
    w.import(&text, "shared".into()).unwrap();
    assert_eq!(w.active().name, "My favorites (2)");
    assert_eq!(w.active().library.saved.len(), 30);
    let only = w.export(&[gif(999)]).unwrap();
    let exported: Export = serde_json::from_str(&only).unwrap();
    assert_eq!(exported.library.saved.len(), 30);
    assert!(!exported.library.saved.iter().any(|g| g.url == gif(999).url));
    w.collections.retain(|c| c.id != "shared");
    w.active_id = "mine".into();
    assert_eq!(w.active().library.visible(&native, "all", "").len(), 30);
}
#[test]
fn stress_2400_favorites_filter_and_deduplicate() {
    let native: Vec<_> = (0..2400).map(gif).collect();
    let mut l = setup();
    l.saved = native[..100].to_vec();
    l.assign(
        &native.iter().step_by(2).map(|g| g.url.clone()).collect(),
        Some("a"),
    )
    .unwrap();
    assert_eq!(l.visible(&native, "all", "").len(), 2400);
    assert_eq!(l.visible(&native, "a", "").len(), 1200);
    assert_eq!(l.visible(&native, "unfiled", "").len(), 1200);
    assert_eq!(l.visible(&native, "a", "Cat 24").len(), 6);
}
#[test]
fn names_and_urls_are_checked() {
    assert!(!link("file:///x"));
    assert!(!link("https://user:pass@example.org/x"));
    assert!(name("\n", 40).is_err());
    let mut l = setup();
    assert!(l.create("c".into(), "funny", false, None).is_err());
    assert!(l.create("__proto__".into(), "Other", false, None).is_err());
    assert!(l.create("cats".into(), "Other", false, None).is_err());
}

#[test]
fn unicode_collection_names_get_distinct_import_names() {
    let mut w = Workspace::default();
    w.active_mut().name = "Änimals".into();
    let text = w.export(&[]).unwrap().replace("Änimals", "änimals");
    w.import(&text, "shared".into()).unwrap();
    assert_eq!(w.active().name, "änimals (2)");
    assert!(w.validate().is_ok());
}
