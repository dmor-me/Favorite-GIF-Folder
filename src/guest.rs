//! All host calls are asynchronous. Writes are acknowledged before data changes
//! are presented as saved, and each collection occupies its own bounded key.
use crate::model::*;
use json::{Value, json};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use yapfast_pdk::prelude::*;
const PAGE: usize = 200;
fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn key(account: &str, kind: &str, id: &str) -> String {
    format!("{kind}:{}", hash(&format!("{account}\0{id}")))
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Ui {
    active: String,
    query: String,
    page: usize,
    selection_mode: bool,
    selected: BTreeSet<String>,
    destination: String,
    new_name: String,
    new_kind: String,
    parent: String,
    edit_id: String,
    edit_name: String,
    delete_id: String,
    collection_name: String,
    error: String,
}
impl Ui {
    fn fresh() -> Self {
        Self {
            active: "all".into(),
            destination: "unfiled".into(),
            new_kind: "folder".into(),
            ..Default::default()
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    version: u8,
    active_id: String,
    collections: Vec<MetaCollection>,
}
#[derive(Clone, Serialize, Deserialize)]
struct MetaCollection {
    id: String,
    name: String,
}
impl Meta {
    fn of(w: &Workspace) -> Self {
        Self {
            version: 1,
            active_id: w.active_id.clone(),
            collections: w
                .collections
                .iter()
                .map(|c| MetaCollection {
                    id: c.id.clone(),
                    name: c.name.clone(),
                })
                .collect(),
        }
    }
}
#[derive(Clone)]
struct Action {
    id: String,
    value: String,
    room: String,
}
enum Op {
    Features,
    Account,
    Verify(Action),
    Meta,
    Library(String),
    Ui,
    Setting(String),
    Watch,
    Favorite(usize),
    Import,
    Export,
    Sent,
    Commit,
    UiWrite,
}
struct Commit {
    before: Workspace,
    before_ui: Ui,
    steps: VecDeque<(String, Value)>,
    cleanup: Vec<String>,
}
struct Folders {
    account: String,
    workspace: Workspace,
    ui: Ui,
    meta_exists: bool,
    ready: bool,
    supported: bool,
    loading: usize,
    open: bool,
    pending: BTreeMap<u64, Op>,
    queue: VecDeque<Action>,
    commit: Option<Commit>,
    favorites: Vec<Favorite>,
    loading_favorites: bool,
    retry_favorites: bool,
    retries: usize,
    virtualize: bool,
    lazy: bool,
    pause: bool,
    hover: bool,
}
impl Default for Folders {
    fn default() -> Self {
        Self {
            account: String::new(),
            workspace: Workspace::default(),
            ui: Ui::fresh(),
            meta_exists: false,
            ready: false,
            supported: false,
            loading: 0,
            open: false,
            pending: BTreeMap::new(),
            queue: VecDeque::new(),
            commit: None,
            favorites: vec![],
            loading_favorites: false,
            retry_favorites: false,
            retries: 0,
            virtualize: true,
            lazy: true,
            pause: true,
            hover: false,
        }
    }
}
impl Folders {
    fn request(
        &mut self,
        method: &str,
        payload: Value,
        op: Option<Op>,
    ) -> std::result::Result<(), String> {
        let answer = call::send(method, payload).map_err(|e| e.to_string())?;
        if let HostReturn::Pending { tag } = answer {
            if let Some(op) = op {
                self.pending
                    .insert(tag.parse().map_err(|_| "Invalid pending call ID")?, op);
            }
            Ok(())
        } else if let Some(op) = op {
            self.answer(op, answer)
        } else {
            match answer {
                HostReturn::Ok(_) => Ok(()),
                other => Err(format!("{method}: {other:?}")),
            }
        }
    }
    fn notice(&mut self, text: &str) {
        let _ = self.request("ui.notice", json!({"text":text}), None);
    }
    fn buttons(&mut self) {
        for slot in ["composer", "gif_picker"] {
            let _=self.request("ui.set_slot",json!({"slot":slot,"tree":{"rows":[{"cells":[{"kind":"button","id":"open","text":"Favorite Folders","src":if slot=="composer"{"icon:gif-collections"}else{""}}]}]}}),None);
        }
    }
    fn reset_account(&mut self, id: String) {
        self.pending
            .retain(|_, op| matches!(op, Op::Features | Op::Account | Op::Setting(_) | Op::Watch));
        self.loading_favorites = false;
        self.retry_favorites = false;
        self.account = id;
        self.ready = false;
        self.workspace = Workspace::default();
        self.ui = Ui::fresh();
        self.favorites.clear();
        self.meta_exists = false;
        self.loading = 0;
        self.commit = None;
        self.open = false;
    }
    fn load_account(&mut self, id: String) -> std::result::Result<(), String> {
        self.reset_account(id);
        self.request(
            "storage.get",
            json!({"key":key(&self.account,"meta","")}),
            Some(Op::Meta),
        )
    }
    fn answer(&mut self, op: Op, answer: HostReturn) -> std::result::Result<(), String> {
        let value=match answer{HostReturn::Ok(value)=>value,HostReturn::Unsupported=>return Err("This plugin needs an Enhanced build with native media-browser support. Install the compatible Enhanced update first.".into()),HostReturn::Denied{reason}=>return self.failed(op,reason),HostReturn::Error{message}=>return self.failed(op,message),HostReturn::Pending{..}=>return Ok(())};
        match op {
            Op::Features => {
                if value["media_browser"].as_u64() != Some(1) {
                    return Err(
                        "The native media browser is unavailable in this Enhanced build.".into(),
                    );
                }
                self.supported = true;
                self.buttons();
                self.pump();
            }
            Op::Account => {
                if let Some(id) = value["id"].as_str().filter(|s| !s.is_empty()) {
                    self.load_account(id.into())?;
                }
                self.pump();
            }
            Op::Verify(action) => {
                let Some(id) = value["id"].as_str().filter(|s| !s.is_empty()) else {
                    self.queue.clear();
                    self.reset_account(String::new());
                    let _ = self.request("ui.clear_slot", json!({"slot":"dialog"}), None);
                    self.notice("Sign in before opening Favorite GIF Folders.");
                    return Ok(());
                };
                if id != self.account {
                    self.queue.clear();
                    let _ = self.request("ui.clear_slot", json!({"slot":"dialog"}), None);
                    if action.id == "open" {
                        self.queue.push_front(action);
                    } else {
                        self.notice("The account changed. Reopen Favorite GIF Folders to use this account's collections.");
                    }
                    self.load_account(id.into())?;
                } else if !self.ready {
                    self.queue.push_front(action);
                } else {
                    self.action(action)?;
                }
                self.pump();
            }
            Op::Meta => {
                if value.is_null() {
                    self.workspace = Workspace::default();
                    self.meta_exists = false;
                    self.load_ui()?;
                } else {
                    let meta: Meta = json::from_value(value).map_err(
                        |_| "Saved collection metadata could not be read. It was left untouched.",
                    )?;
                    if meta.version != 1
                        || meta.collections.is_empty()
                        || meta.collections.len() > 50
                    {
                        return Err(
                            "Saved collection metadata is invalid and was left untouched.".into(),
                        );
                    }
                    self.workspace = Workspace {
                        workspace_version: 1,
                        active_id: meta.active_id,
                        collections: meta
                            .collections
                            .into_iter()
                            .map(|c| Collection {
                                id: c.id,
                                name: c.name,
                                library: Library::default(),
                            })
                            .collect(),
                    }
                    .validate()?;
                    self.meta_exists = true;
                    self.loading = self.workspace.collections.len();
                    for id in self
                        .workspace
                        .collections
                        .iter()
                        .map(|c| c.id.clone())
                        .collect::<Vec<_>>()
                    {
                        self.request(
                            "storage.get",
                            json!({"key":key(&self.account,"lib",&id)}),
                            Some(Op::Library(id)),
                        )?;
                    }
                }
            }
            Op::Library(id) => {
                let library: Library = json::from_value(value)
                    .map_err(|_| "A saved collection could not be read. It was left untouched.")?;
                let library = library.validate()?;
                self.workspace
                    .collections
                    .iter_mut()
                    .find(|c| c.id == id)
                    .ok_or("Collection disappeared")?
                    .library = library;
                self.loading = self.loading.saturating_sub(1);
                if self.loading == 0 {
                    self.load_ui()?;
                }
            }
            Op::Ui => {
                self.ui = if value.is_null() {
                    Ui::fresh()
                } else {
                    json::from_value(value).unwrap_or_else(|_| Ui::fresh())
                };
                if self.ui.selected.len() > MAX_GIFS
                    || self.ui.query.len() > 1000
                    || self.ui.selected.iter().any(|id| id.len() != 64)
                {
                    self.ui = Ui::fresh();
                }
                self.ui.edit_id.clear();
                self.ui.delete_id.clear();
                self.ui.error.clear();
                if self.ui.active != "all"
                    && self.ui.active != "unfiled"
                    && !self
                        .workspace
                        .active()
                        .library
                        .folders
                        .iter()
                        .any(|f| f.id == self.ui.active)
                {
                    self.ui.active = "all".into();
                }
                self.ui.collection_name = self.workspace.active().name.clone();
                self.ready = true;
                self.pump();
            }
            Op::Setting(key) => {
                self.setting(&key, value);
                if self.open {
                    self.draw()?;
                }
            }
            Op::Watch => {
                if let Some(changed) = value["changed"].as_object() {
                    for (k, v) in changed {
                        self.setting(k, v.clone());
                    }
                }
                if self.open {
                    self.draw()?;
                }
            }
            Op::Favorite(offset) => {
                if !value["loaded"].as_bool().unwrap_or(false) {
                    self.retry_favorites = true;
                    self.retries += 1;
                    if self.retries > 80 {
                        self.loading_favorites = false;
                        self.retry_favorites = false;
                        self.ui.error =
                            "Favorites could not be loaded. Check your connection, then refresh."
                                .into();
                    } else {
                        timers::after(250, "favorites").map_err(|e| e.to_string())?;
                    }
                } else {
                    if offset == 0 {
                        self.favorites.clear();
                    }
                    let items: Vec<Favorite> = json::from_value(value["items"].clone())
                        .map_err(|_| "The host returned invalid favorites")?;
                    for gif in items {
                        if link(&gif.url) && link(&gif.src) {
                            self.favorites.push(gif)
                        }
                    }
                    let total = value["total"].as_u64().unwrap_or(0).min(MAX_GIFS as u64) as usize;
                    if self.favorites.len() < total && self.favorites.len() > offset {
                        self.fetch_favorites(self.favorites.len())?;
                    } else {
                        self.loading_favorites = false;
                        self.favorites.sort_by(|a, b| b.order.total_cmp(&a.order));
                    }
                }
                if self.open {
                    self.draw()?;
                }
            }
            Op::Import => {
                if let Some(text) = value.as_str() {
                    let before = self.workspace.clone();
                    let before_ui = self.ui.clone();
                    let id = self.next_id("collection");
                    self.workspace.import(text, id)?;
                    self.ui = Ui::fresh();
                    self.ui.collection_name = self.workspace.active().name.clone();
                    self.save_candidate(before, before_ui)?;
                }
            }
            Op::Sent => {
                self.open = false;
                self.request("ui.clear_slot", json!({"slot":"dialog"}), None)?;
            }
            Op::Export => {
                if !value.is_null() {
                    self.ui.error.clear();
                    if self.open {
                        self.draw()?;
                    }
                }
            }
            Op::Commit => {
                self.next_write()?;
            }
            Op::UiWrite => {}
        }
        Ok(())
    }
    fn failed(&mut self, op: Op, message: String) -> std::result::Result<(), String> {
        match op {
            Op::Commit => {
                if let Some(commit) = self.commit.take() {
                    self.workspace = commit.before;
                    self.ui = commit.before_ui;
                }
            }
            Op::Favorite(_) => {
                self.loading_favorites = false;
                self.retry_favorites = false;
            }
            Op::UiWrite => {
                log::warn(format!("View preferences were not saved: {message}"));
                return Ok(());
            }
            _ => {}
        }
        self.ui.error = message;
        if self.open {
            self.draw()?;
        } else {
            let message = self.ui.error.clone();
            self.notice(&message);
        }
        self.pump();
        Ok(())
    }
    fn load_ui(&mut self) -> std::result::Result<(), String> {
        self.request(
            "storage.get",
            json!({"key":key(&self.account,"ui",&self.workspace.active_id)}),
            Some(Op::Ui),
        )
    }
    fn setting(&mut self, key: &str, value: Value) {
        if let Some(value) = value.as_bool() {
            match key {
                "visible_only" => self.virtualize = value,
                "lazy_previews" => self.lazy = value,
                "pause_offscreen" => self.pause = value,
                "hover_only" => self.hover = value,
                _ => {}
            }
        }
    }
    fn persist_ui(&mut self) {
        if self.ready {
            let _ = self.request(
                "storage.set",
                json!({"key":key(&self.account,"ui",&self.workspace.active_id),"value":self.ui}),
                Some(Op::UiWrite),
            );
        }
    }
    fn next_id(&self, prefix: &str) -> String {
        for n in 1..1_000_000 {
            let id = format!("{prefix}-{n}");
            if self.workspace.collections.iter().all(|c| {
                c.id != id
                    && c.library.folders.iter().all(|f| f.id != id)
                    && c.library.categories.iter().all(|v| v.id != id)
            }) {
                return id;
            }
        }
        unreachable!()
    }
    fn native(&self) -> &[Favorite] {
        if self.workspace.active_id == "mine" {
            &self.favorites
        } else {
            &[]
        }
    }
    fn shown(&self) -> Vec<Favorite> {
        self.workspace
            .active()
            .library
            .visible(self.native(), &self.ui.active, &self.ui.query)
    }
    fn find_gif(&self, id: &str) -> Option<Favorite> {
        self.workspace
            .active()
            .library
            .visible(self.native(), "all", "")
            .into_iter()
            .find(|g| hash(&g.url) == id)
    }
    fn fetch_favorites(&mut self, offset: usize) -> std::result::Result<(), String> {
        self.loading_favorites = true;
        self.request(
            "gifs.favorites",
            json!({"offset":offset,"limit":200}),
            Some(Op::Favorite(offset)),
        )
    }
    fn enqueue(&mut self, action: Action) {
        if self.queue.len() >= 64 {
            self.ui.error = "Please wait for the current operation.".into();
            return;
        }
        if let Some(last) = self.queue.back_mut() {
            if last.id == action.id
                && matches!(
                    action.id.as_str(),
                    "query" | "new-name" | "edit-name" | "collection-name"
                )
            {
                *last = action;
                self.pump();
                return;
            }
        }
        self.queue.push_back(action);
        self.pump();
    }
    fn pump(&mut self) {
        // A wake-up click can arrive before startup's account reply. Keep it
        // queued until startup loads the saved view, then verify the account
        // again before acting. The pending calls are the source of truth.
        if !self.supported
            || self.commit.is_some()
            || (!self.ready && !self.account.is_empty())
            || self
                .pending
                .values()
                .any(|op| matches!(op, Op::Account | Op::Verify(_)))
        {
            return;
        }
        if let Some(action) = self.queue.pop_front() {
            if let Err(error) = self.request("account.me", json!({}), Some(Op::Verify(action))) {
                self.ui.error = error;
            }
        }
    }
    fn save_candidate(
        &mut self,
        before: Workspace,
        before_ui: Ui,
    ) -> std::result::Result<(), String> {
        if let Err(error) = self.workspace.clone().validate() {
            self.workspace = before;
            self.ui = before_ui;
            return Err(error);
        }
        let mut steps = VecDeque::new();
        for c in &self.workspace.collections {
            let changed = !self.meta_exists
                || before
                    .collections
                    .iter()
                    .find(|old| old.id == c.id)
                    .is_none_or(|old| old.library != c.library);
            if changed {
                let value = json::to_value(&c.library).map_err(|e| e.to_string())?;
                if json::to_vec(&value).map_err(|e| e.to_string())?.len() > 900_000 {
                    self.workspace = before;
                    self.ui = before_ui;
                    return Err("This collection is too large; split it before saving.".into());
                }
                steps.push_back((key(&self.account, "lib", &c.id), value));
            }
        }
        let old_meta = json::to_value(Meta::of(&before)).map_err(|e| e.to_string())?;
        let meta = json::to_value(Meta::of(&self.workspace)).map_err(|e| e.to_string())?;
        if !self.meta_exists || meta != old_meta {
            steps.push_back((key(&self.account, "meta", ""), meta));
        }
        let cleanup = before
            .collections
            .iter()
            .filter(|c| !self.workspace.collections.iter().any(|new| new.id == c.id))
            .map(|c| key(&self.account, "lib", &c.id))
            .collect();
        self.commit = Some(Commit {
            before,
            before_ui,
            steps,
            cleanup,
        });
        self.next_write()
    }
    fn next_write(&mut self) -> std::result::Result<(), String> {
        if let Some(step) = self.commit.as_mut().and_then(|c| c.steps.pop_front()) {
            self.request(
                "storage.set",
                json!({"key":step.0,"value":step.1}),
                Some(Op::Commit),
            )?;
        } else if let Some(commit) = self.commit.take() {
            self.meta_exists = true;
            for key in commit.cleanup {
                let _ = self.request("storage.delete", json!({"key":key}), None);
            }
            self.persist_ui();
            if self.open {
                self.draw()?;
            }
            self.pump();
        }
        Ok(())
    }
    fn action(&mut self, a: Action) -> std::result::Result<(), String> {
        let before = self.workspace.clone();
        let before_ui = self.ui.clone();
        let id = a.id.as_str();
        let mut changed = false;
        let mut draw = true;
        self.ui.error.clear();
        match id {
            "open" => {
                self.open = true;
                self.retries = 0;
                self.ui.collection_name = self.workspace.active().name.clone();
                self.fetch_favorites(0)?;
            }
            "query" => {
                self.ui.query = a.value.chars().take(200).collect();
                self.ui.page = 0;
            }
            "navigation" => {
                if a.value == "all"
                    || a.value == "unfiled"
                    || self
                        .workspace
                        .active()
                        .library
                        .folders
                        .iter()
                        .any(|f| f.id == a.value)
                {
                    self.ui.active = a.value;
                    self.ui.page = 0;
                }
            }
            "collection" => {
                if self.workspace.collections.iter().any(|c| c.id == a.value) {
                    self.workspace.active_id = a.value;
                    self.ui = Ui::fresh();
                    self.ui.collection_name = self.workspace.active().name.clone();
                    changed = true;
                }
            }
            "collection-name" => {
                self.ui.collection_name = a.value.chars().take(80).collect();
                draw = false;
            }
            "rename-collection" => {
                let label = name(&self.ui.collection_name, 80)?;
                if self.workspace.collections.iter().any(|c| {
                    c.id != self.workspace.active_id
                        && c.name.to_lowercase() == label.to_lowercase()
                }) {
                    return Err("That collection name is already used.".into());
                }
                self.workspace.active_mut().name = label;
                changed = true;
            }
            "delete-collection" => {
                if self.workspace.active_id != "mine" {
                    self.ui.delete_id = format!("collection:{}", self.workspace.active_id);
                }
            }
            "new-name" => {
                self.ui.new_name = a.value.chars().take(40).collect();
                draw = false;
            }
            "new-kind" => {
                self.ui.new_kind = if a.value == "category" {
                    "category"
                } else {
                    "folder"
                }
                .into()
            }
            "new-parent" => self.ui.parent = a.value,
            "create" => {
                let category = self.ui.new_kind == "category";
                let new_id = self.next_id(if category { "category" } else { "folder" });
                let parent = (!self.ui.parent.is_empty()).then(|| self.ui.parent.clone());
                self.workspace.active_mut().library.create(
                    new_id,
                    &self.ui.new_name,
                    category,
                    parent,
                )?;
                self.ui.new_name.clear();
                changed = true;
            }
            "edit-name" => {
                self.ui.edit_name = a.value.chars().take(40).collect();
                draw = false;
            }
            "save-name" => {
                self.workspace
                    .active_mut()
                    .library
                    .rename(&self.ui.edit_id, &self.ui.edit_name)?;
                self.ui.edit_id.clear();
                changed = true;
            }
            "cancel-name" => self.ui.edit_id.clear(),
            "cancel-delete" => self.ui.delete_id.clear(),
            "confirm-delete" => {
                let target = std::mem::take(&mut self.ui.delete_id);
                if let Some(id) = target.strip_prefix("collection:") {
                    if id != "mine" {
                        self.workspace.collections.retain(|c| c.id != id);
                        self.workspace.active_id = "mine".into();
                        self.ui = Ui::fresh();
                        self.ui.collection_name = self.workspace.active().name.clone();
                    }
                } else {
                    self.workspace.active_mut().library.delete(&target);
                    if self.ui.active == target {
                        self.ui.active = "all".into();
                    }
                }
                changed = true;
            }
            "selection-mode" => {
                self.ui.selection_mode = !self.ui.selection_mode;
                if !self.ui.selection_mode {
                    self.ui.selected.clear();
                }
            }
            "select-all" => {
                self.ui.selected = self.shown().iter().map(|g| hash(&g.url)).collect();
            }
            "clear-selection" => self.ui.selected.clear(),
            "destination" => self.ui.destination = a.value,
            "assign-many" => {
                let urls = self
                    .workspace
                    .active()
                    .library
                    .visible(self.native(), "all", "")
                    .iter()
                    .filter(|g| self.ui.selected.contains(&hash(&g.url)))
                    .map(|g| g.url.clone())
                    .collect();
                let dest = (self.ui.destination != "unfiled").then(|| self.ui.destination.clone());
                self.workspace
                    .active_mut()
                    .library
                    .assign(&urls, dest.as_deref())?;
                self.ui.selected.clear();
                changed = true;
            }
            "move-category" => {
                let parent = (!self.ui.parent.is_empty()).then(|| self.ui.parent.clone());
                self.workspace
                    .active_mut()
                    .library
                    .move_folder(&self.ui.active, None, parent)?;
                changed = true;
            }
            "previous-page" => self.ui.page = self.ui.page.saturating_sub(1),
            "next-page" => self.ui.page += 1,
            "refresh" => {
                self.retries = 0;
                self.fetch_favorites(0)?;
            }
            "import" => {
                self.request("files.open_text", json!({}), Some(Op::Import))?;
            }
            "export" => {
                let text = self.workspace.export(&self.favorites)?;
                if json::to_string(&text).map_err(|e| e.to_string())?.len() > 980_000 {
                    return Err(
                        "The encoded export is too large; split this collection first.".into(),
                    );
                }
                self.request(
                    "files.save_text",
                    json!({"name":"Favorite-GIF-Folders.json","text":text}),
                    Some(Op::Export),
                )?;
            }
            _ => {
                if let Some(id) = id.strip_prefix("collapse:") {
                    if let Some(c) = self
                        .workspace
                        .active_mut()
                        .library
                        .categories
                        .iter_mut()
                        .find(|c| c.id == id)
                    {
                        c.collapsed = !c.collapsed;
                        changed = true;
                    }
                } else if let Some(id) = id.strip_prefix("rename:") {
                    let lib = &self.workspace.active().library;
                    let label = lib
                        .folders
                        .iter()
                        .find(|f| f.id == id)
                        .map(|f| f.name.clone())
                        .or_else(|| {
                            lib.categories
                                .iter()
                                .find(|c| c.id == id)
                                .map(|c| c.name.clone())
                        })
                        .ok_or("The item no longer exists.")?;
                    self.ui.edit_id = id.into();
                    self.ui.edit_name = label;
                } else if let Some(id) = id.strip_prefix("delete:") {
                    self.ui.delete_id = id.into();
                } else if let Some(id) = id.strip_prefix("move:") {
                    let nav = self.navigation();
                    let from = nav
                        .iter()
                        .position(|n| n["id"] == id)
                        .ok_or("The folder no longer exists.")?;
                    let delta = a.value.parse::<i32>().unwrap_or(0).clamp(-400, 400);
                    let at =
                        (from as i32 + delta).clamp(0, nav.len().saturating_sub(1) as i32) as usize;
                    if at != from {
                        let target = &nav[at];
                        let dest = target["id"].as_str().unwrap_or_default();
                        let lib = &self.workspace.active().library;
                        let category = if target["category"] == true {
                            Some(dest.into())
                        } else {
                            lib.folders
                                .iter()
                                .find(|f| f.id == dest)
                                .and_then(|f| f.category_id.clone())
                        };
                        if let Some(pos) = lib.categories.iter().position(|c| c.id == id) {
                            let target = lib
                                .categories
                                .iter()
                                .position(|c| Some(c.id.as_str()) == category.as_deref())
                                .unwrap_or(0);
                            let item = self.workspace.active_mut().library.categories.remove(pos);
                            self.workspace
                                .active_mut()
                                .library
                                .categories
                                .insert(target, item);
                        } else {
                            let before = if delta > 0 {
                                lib.folders
                                    .iter()
                                    .position(|f| f.id == dest)
                                    .and_then(|i| {
                                        lib.folders
                                            .iter()
                                            .skip(i + 1)
                                            .find(|f| f.category_id == category && f.id != id)
                                    })
                                    .map(|f| f.id.clone())
                            } else {
                                lib.folders
                                    .iter()
                                    .find(|f| f.id == dest)
                                    .map(|f| f.id.clone())
                            };
                            self.workspace.active_mut().library.move_folder(
                                id,
                                before.as_deref(),
                                category,
                            )?;
                        }
                        changed = true;
                    }
                } else if let Some(id) = id.strip_prefix("assign:") {
                    let gif = self.find_gif(id).ok_or("The GIF no longer exists.")?;
                    let dest = (a.value != "unfiled").then_some(a.value);
                    self.workspace
                        .active_mut()
                        .library
                        .assign(&BTreeSet::from([gif.url]), dest.as_deref())?;
                    changed = true;
                } else if let Some(id) = id.strip_prefix("toggle:") {
                    if self.find_gif(id).is_some() && !self.ui.selected.remove(id) {
                        self.ui.selected.insert(id.into());
                    }
                } else if let Some((id, draft)) = id
                    .strip_prefix("pick:")
                    .map(|id| (id, false))
                    .or_else(|| id.strip_prefix("draft:").map(|id| (id, true)))
                {
                    let gif = self.find_gif(id).ok_or("The GIF no longer exists.")?;
                    if a.room.is_empty() {
                        return Err("Open a conversation before choosing a GIF.".into());
                    }
                    self.request(
                        if draft {
                            "composer.insert"
                        } else {
                            "messages.send"
                        },
                        if draft {
                            json!({"room":a.room,"text":gif.url})
                        } else {
                            json!({"room":a.room,"body":gif.url})
                        },
                        Some(Op::Sent),
                    )?;
                }
            }
        }
        if changed {
            self.save_candidate(before, before_ui)?;
        } else {
            self.persist_ui();
            if self.open && draw {
                self.draw()?;
            }
        }
        Ok(())
    }
    fn navigation(&self) -> Vec<Value> {
        let lib = &self.workspace.active().library;
        let all = lib.visible(self.native(), "all", "");
        let unfiled = lib.visible(self.native(), "unfiled", "");
        let mut nav = vec![
            json!({"id":"all","name":"All favorites","count":all.len()}),
            json!({"id":"unfiled","name":"Unfiled","count":unfiled.len()}),
        ];
        for f in lib.folders.iter().filter(|f| f.category_id.is_none()) {
            nav.push(json!({"id":f.id,"name":f.name,"count":all.iter().filter(|g|f.urls.contains(&g.url)).count(),"editable":true}));
        }
        for c in &lib.categories {
            nav.push(json!({"id":c.id,"name":c.name,"category":true,"collapsed":c.collapsed,"editable":true}));
            if !c.collapsed {
                for f in lib
                    .folders
                    .iter()
                    .filter(|f| f.category_id.as_deref() == Some(c.id.as_str()))
                {
                    nav.push(json!({"id":f.id,"name":f.name,"count":all.iter().filter(|g|f.urls.contains(&g.url)).count(),"indent":true,"editable":true}));
                }
            }
        }
        nav
    }
    fn draw(&mut self) -> std::result::Result<(), String> {
        if !self.open || !self.ready {
            return Ok(());
        }
        let shown = self.shown();
        let pages = shown.len().div_ceil(PAGE).max(1);
        self.ui.page = self.ui.page.min(pages - 1);
        let lib = &self.workspace.active().library;
        let mut folders = vec![json!({"id":"unfiled","name":"Unfiled"})];
        folders.extend(lib.folders.iter().map(|f| json!({"id":f.id,"name":f.name})));
        let mut categories = vec![json!({"id":"","name":"No category"})];
        categories.extend(
            lib.categories
                .iter()
                .map(|c| json!({"id":c.id,"name":c.name})),
        );
        let cards:Vec<_>=shown.iter().skip(self.ui.page*PAGE).take(PAGE).map(|gif|{let id=hash(&gif.url);let folder=lib.folders.iter().find(|f|f.urls.contains(&gif.url)).map_or("unfiled",|f|f.id.as_str());json!({"id":id,"src":if gif.src.starts_with("https://"){gif.src.as_str()}else{""},"label":if gif.name.is_empty(){"Favorite GIF"}else{&gif.name},"folder":folder,"selected":self.ui.selected.contains(&id)})}).collect();
        let confirm = if self.ui.delete_id.is_empty() {
            String::new()
        } else if self.ui.delete_id.starts_with("collection:") {
            "Delete this imported collection? Your Discord favorites are kept.".into()
        } else {
            "Delete this folder/category? GIFs are kept; affected folders become uncategorized."
                .into()
        };
        let browser = json!({"version":1,"title":"Favorite GIF Folders","query":self.ui.query,"collections":self.workspace.collections.iter().map(|c|json!({"id":c.id,"name":c.name})).collect::<Vec<_>>(),"collection":self.workspace.active_id,"collection_name":self.ui.collection_name,"navigation":self.navigation(),"active":self.ui.active,"cards":cards,"folders":folders,"categories":categories,"destination":self.ui.destination,"total":shown.len(),"page":self.ui.page,"pages":pages,"selection_mode":self.ui.selection_mode,"selected_count":self.ui.selected.len(),"form_name":self.ui.new_name,"form_kind":self.ui.new_kind,"form_parent":self.ui.parent,"edit_id":self.ui.edit_id,"edit_name":self.ui.edit_name,"confirm_text":confirm,"error":self.ui.error,"status":if self.loading_favorites{"Loading your favorites…"}else{"Shift-click a GIF to insert its link. Performance options are in plugin settings."},"virtualize":self.virtualize,"lazy":self.lazy,"pause_offscreen":self.pause,"hover_only":self.hover});
        self.request(
            "ui.open_dialog",
            json!({"tree":{"media_browser":browser}}),
            None,
        )
    }
    fn report(&mut self, error: String) {
        self.ui.error = error.clone();
        if self.open && self.ready {
            if let Err(reason) = self.draw() {
                log::error(reason)
            }
        } else {
            self.notice(&error)
        }
        self.pump();
    }
}
impl Plugin for Folders {
    fn activate(&mut self, _: &Context<'_>, _: Activation) -> yapfast_pdk::Result<()> {
        if let Err(error) = (|| {
            self.request("ui.features", json!({}), Some(Op::Features))?;
            self.request("account.me", json!({}), Some(Op::Account))?;
            for key in [
                "visible_only",
                "lazy_previews",
                "pause_offscreen",
                "hover_only",
            ] {
                self.request(
                    "settings.get",
                    json!({"key":key}),
                    Some(Op::Setting(key.into())),
                )?;
            }
            self.request("settings.on_change", json!({}), Some(Op::Watch))
        })() {
            self.report(error)
        }
        Ok(())
    }
    fn answered(&mut self, ctx: &Context<'_>) {
        for result in ctx.results() {
            if let Some(op) = self.pending.remove(&result.call) {
                let watch = matches!(op, Op::Watch);
                if let Err(error) = self.answer(op, result.answer.clone()) {
                    self.report(error)
                }
                if watch {
                    self.pending.insert(result.call, Op::Watch);
                }
            }
        }
    }
    fn batch(&mut self, ctx: &Context<'_>) {
        if ctx.results().is_empty() && self.retry_favorites {
            self.retry_favorites = false;
            if let Err(error) = self.fetch_favorites(0) {
                self.report(error)
            }
        }
    }
    fn input(&mut self, _: &Context<'_>, input: Input) {
        match input {
            Input::Menu { action, target } => self.enqueue(Action {
                id: action,
                value: String::new(),
                room: target,
            }),
            Input::Widget {
                id, value, subject, ..
            } => self.enqueue(Action {
                id,
                value,
                room: subject,
            }),
            Input::Dismissed { slot } => {
                if slot == "dialog" {
                    self.open = false;
                    self.ui.selected.clear();
                    self.ui.selection_mode = false;
                    self.persist_ui();
                }
            }
        }
    }
}
yapfast_plugin!(Folders);
