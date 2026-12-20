//! All host calls are asynchronous. Writes are acknowledged before data changes
//! are presented as saved, and each collection occupies its own bounded key.
use crate::model::*;
use json::{Value, json};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use yapfast_pdk::prelude::*;
pub(crate) const PAGE: usize = 20;

pub(crate) fn gif_id(url: &str) -> String {
    hash(url)[..48].to_owned()
}
fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn key(account: &str, kind: &str, id: &str) -> String {
    format!("{kind}:{}", hash(&format!("{account}\0{id}")))
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Ui {
    pub(crate) active: String,
    pub(crate) query: String,
    pub(crate) page: usize,
    pub(crate) selection_mode: bool,
    pub(crate) selected: BTreeSet<String>,
    pub(crate) destination: String,
    pub(crate) new_name: String,
    pub(crate) new_kind: String,
    pub(crate) parent: String,
    pub(crate) edit_id: String,
    pub(crate) edit_name: String,
    pub(crate) delete_id: String,
    pub(crate) collection_name: String,
    pub(crate) error: String,
    #[serde(skip)]
    pub(crate) new_url: String,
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
    Account,
    Verify(Action),
    Meta,
    Library(String),
    Ui,
    Import(String),
    ImportRead {
        account: String,
        body: u64,
        size: usize,
        data: Vec<u8>,
    },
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
    loading: usize,
    open: bool,
    pending: BTreeMap<u64, Op>,
    queue: VecDeque<Action>,
    commit: Option<Commit>,
}
impl Default for Folders {
    fn default() -> Self {
        Self {
            account: String::new(),
            workspace: Workspace::default(),
            ui: Ui::fresh(),
            meta_exists: false,
            ready: false,
            loading: 0,
            open: false,
            pending: BTreeMap::new(),
            queue: VecDeque::new(),
            commit: None,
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
        let _ = self.request("ui.set_slot", json!({
            "slot":"composer","tree":{"rows":[{"cells":[
                {"kind":"button","id":"open","text":"Favorite GIF Folders","src":"asset:folders"}
            ]}]}
        }), None);
    }
    fn reset_account(&mut self, id: String) {
        self.pending
            .retain(|_, op| matches!(op, Op::Account | Op::Import(_) | Op::ImportRead { .. }));
        self.account = id;
        self.ready = false;
        self.workspace = Workspace::default();
        self.ui = Ui::fresh();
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
        let value = match answer {
            HostReturn::Ok(value) => value,
            HostReturn::Unsupported => {
                return self.failed(
                    op,
                    "This action is unavailable in this Yapfast build.".into(),
                );
            }
            HostReturn::Denied { reason } => return self.failed(op, reason),
            HostReturn::Error { message } => return self.failed(op, message),
            HostReturn::Pending { .. } => return Ok(()),
        };
        match op {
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
            Op::Import(account) => {
                if value["opened"].as_bool() == Some(true) {
                    let body = value["body"]
                        .as_u64()
                        .ok_or("The file picker returned no file.")?;
                    let size = value["bytes"].as_u64().unwrap_or(u64::MAX);
                    if size > MAX_FILE_BYTES as u64 || account != self.account {
                        self.release_file(body);
                        if account == self.account {
                            return Err("Choose a collection JSON file under 900 KB.".into());
                        }
                    } else {
                        self.read_file(account, body, size as usize, Vec::new())?;
                    }
                }
            }
            Op::ImportRead {
                account,
                body,
                size,
                mut data,
            } => {
                let piece = value["data_base64"]
                    .as_str()
                    .and_then(yapfast_pdk::wire::base64::decode);
                let Some(piece) = piece.filter(|piece| {
                    account == self.account
                        && value["offset"].as_u64() == Some(data.len() as u64)
                        && data.len() + piece.len() <= size
                }) else {
                    self.release_file(body);
                    return Err("The selected file could not be read.".into());
                };
                data.extend(piece);
                if value["eof"].as_bool() == Some(true) {
                    self.release_file(body);
                    if data.len() != size {
                        return Err("The selected file ended early.".into());
                    }
                    let text =
                        String::from_utf8(data).map_err(|_| "The file must contain UTF-8 JSON.")?;
                    self.enqueue(Action {
                        id: "import-result".into(),
                        value: text,
                        room: account,
                    });
                } else if data.len() >= size
                    || data.len() == value["offset"].as_u64().unwrap_or(0) as usize
                {
                    self.release_file(body);
                    return Err("The selected file could not be read completely.".into());
                } else {
                    self.read_file(account, body, size, data)?;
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
            Op::ImportRead { body, .. } => self.release_file(body),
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
    fn shown(&self) -> Vec<Favorite> {
        self.workspace
            .active()
            .library
            .visible(&[], &self.ui.active, &self.ui.query)
    }
    fn find_gif(&self, id: &str) -> Option<Favorite> {
        self.workspace
            .active()
            .library
            .saved
            .iter()
            .find(|gif| gif_id(&gif.url) == id)
            .cloned()
    }
    fn release_file(&mut self, body: u64) {
        let _ = self.request("http.release", json!({"body": body}), None);
    }
    fn read_file(
        &mut self,
        account: String,
        body: u64,
        size: usize,
        data: Vec<u8>,
    ) -> crate::model::Result<()> {
        self.request(
            "http.read",
            json!({"body":body,"offset":data.len(),"length":262144}),
            Some(Op::ImportRead {
                account,
                body,
                size,
                data,
            }),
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
                    "query" | "new-name" | "edit-name" | "collection-name" | "new-url"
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
        if self.commit.is_some()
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
    fn action(&mut self, mut a: Action) -> std::result::Result<(), String> {
        let before = self.workspace.clone();
        let before_ui = self.ui.clone();
        let lib = &self.workspace.active().library;
        match a.id.as_str() {
            id if id.starts_with("rename:") || id.starts_with("delete:") => {
                let (action, key) = id.split_once(':').expect("matched an action prefix");
                let item = lib
                    .folders
                    .iter()
                    .map(|item| &item.id)
                    .chain(lib.categories.iter().map(|item| &item.id))
                    .find(|id| gif_id(id) == key);
                let Some(item) = item else {
                    return Ok(());
                };
                a.id = format!("{action}:{item}");
            }
            "collection-label" => {
                let Some(item) = self
                    .workspace
                    .collections
                    .iter()
                    .find(|item| item.name == a.value)
                else {
                    return Ok(());
                };
                a.value = item.id.clone();
                a.id = "collection".into();
            }
            "show-all" | "show-unfiled" => {
                a.value = a.id.trim_start_matches("show-").into();
                a.id = "navigation".into();
            }
            "no-category" | "dest-unfiled" => {
                let unfiled = a.id == "dest-unfiled";
                a.id = if unfiled { "destination" } else { "new-parent" }.into();
                a.value = if unfiled { "unfiled" } else { "" }.into();
            }
            "create-folder" | "create-category" => {
                self.ui.new_kind = a.id.trim_start_matches("create-").into();
                a.id = "create".into();
            }
            id if id.starts_with("folder-label:") || id.starts_with("dest-label:") => {
                let Some(item) = lib.folders.iter().find(|item| item.name == a.value) else {
                    return Ok(());
                };
                a.value = item.id.clone();
                a.id = if id.starts_with("dest-label:") {
                    "destination"
                } else {
                    "navigation"
                }
                .into();
            }
            id if id.starts_with("category-label:") => {
                let Some(item) = lib.categories.iter().find(|item| item.name == a.value) else {
                    return Ok(());
                };
                a.value = item.id.clone();
                a.id = "new-parent".into();
            }
            _ => {}
        }
        let id = a.id.as_str();
        let mut changed = false;
        let mut draw = true;
        self.ui.error.clear();
        match id {
            "open" => {
                self.open = true;
                self.ui.collection_name = self.workspace.active().name.clone();
            }
            "query" => {
                self.ui.query = a.value.chars().take(200).collect();
                self.ui.page = 0;
                draw = false;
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
                self.ui.selected = self.shown().iter().map(|g| gif_id(&g.url)).collect();
            }
            "clear-selection" => self.ui.selected.clear(),
            "destination" => self.ui.destination = a.value,
            "assign-many" => {
                let urls = self
                    .workspace
                    .active()
                    .library
                    .visible(&[], "all", "")
                    .iter()
                    .filter(|g| self.ui.selected.contains(&gif_id(&g.url)))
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
            "import" => {
                self.request(
                    "files.open",
                    json!({"title":"Import GIF collection","extensions":["json"]}),
                    Some(Op::Import(self.account.clone())),
                )?;
            }
            "import-result" if a.room == self.account => {
                let id = self.next_id("collection");
                self.workspace.import(&a.value, id)?;
                self.ui = Ui::fresh();
                self.ui.collection_name = self.workspace.active().name.clone();
                changed = true;
            }
            "new-url" => {
                self.ui.new_url = a.value.chars().take(2048).collect();
                draw = false;
            }
            "add-url" => {
                let url = self.ui.new_url.trim().to_owned();
                if !url.starts_with("https://") || !link(&url) {
                    return Err("Enter a valid HTTPS GIF link.".into());
                }
                let folder = (self.ui.active != "all" && self.ui.active != "unfiled")
                    .then(|| self.ui.active.clone());
                let lib = &mut self.workspace.active_mut().library;
                if lib.saved.iter().any(|gif| gif.url == url) {
                    return Err("This link is already in the collection.".into());
                }
                lib.saved.push(Favorite {
                    url: url.clone(),
                    src: url.clone(),
                    name: "Saved GIF".into(),
                    video: false,
                    order: 0.0,
                });
                if let Some(folder) = folder {
                    lib.assign(&BTreeSet::from([url]), Some(&folder))?;
                }
                self.ui.new_url.clear();
                changed = true;
            }
            "export" => {
                let text = self.workspace.export(&[])?;
                if json::to_string(&text).map_err(|e| e.to_string())?.len() > 980_000 {
                    return Err(
                        "The encoded export is too large; split this collection first.".into(),
                    );
                }
                self.request(
                    "files.save",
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
                } else if let Some(id) = id.strip_prefix("toggle:") {
                    if self.find_gif(id).is_some() && !self.ui.selected.remove(id) {
                        self.ui.selected.insert(id.into());
                    }
                } else if let Some(id) = id.strip_prefix("draft:") {
                    let gif = self.find_gif(id).ok_or("The GIF no longer exists.")?;
                    if a.room.is_empty() {
                        return Err("Open a conversation before choosing a GIF.".into());
                    }
                    self.request(
                        "composer.insert",
                        json!({"room":a.room,"text":gif.url}),
                        Some(Op::Sent),
                    )?;
                } else if let Some(id) = id.strip_prefix("remove-gif:") {
                    let gif = self.find_gif(id).ok_or("The GIF no longer exists.")?;
                    let lib = &mut self.workspace.active_mut().library;
                    lib.saved.retain(|item| item.url != gif.url);
                    lib.assign(&BTreeSet::from([gif.url]), None)?;
                    self.ui.selected.remove(id);
                    changed = true;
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
    fn draw(&mut self) -> crate::model::Result<()> {
        if !self.open || !self.ready {
            return Ok(());
        }
        let shown = self.shown();
        let tree = crate::nightly_ui::gallery(&self.workspace, &mut self.ui, shown);
        self.request("ui.open_dialog", json!({"tree":tree}), None)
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
        self.buttons();
        if let Err(error) = self.request("account.me", json!({}), Some(Op::Account)) {
            self.report(error);
        }
        Ok(())
    }

    fn answered(&mut self, ctx: &Context<'_>) {
        for result in ctx.results() {
            if let Some(op) = self.pending.remove(&result.call) {
                if let Err(error) = self.answer(op, result.answer.clone()) {
                    self.report(error);
                }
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
