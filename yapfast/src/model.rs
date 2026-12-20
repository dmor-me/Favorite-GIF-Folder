//! Account-scoped collection data. Adapted from the original Favorite GIF Folders
//! model (GPL-3.0-or-later); host UI and Discord credentials do not live here.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};

pub const MAX_GIFS: usize = 10_000;
pub const MAX_FILE_BYTES: usize = 900_000;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Favorite {
    pub url: String,
    pub src: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub video: bool,
    #[serde(default)]
    pub order: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub category_id: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub version: u8,
    pub folders: Vec<Folder>,
    #[serde(default)]
    pub categories: Vec<Category>,
    #[serde(default)]
    pub saved: Vec<Favorite>,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            version: 3,
            folders: vec![],
            categories: vec![],
            saved: vec![],
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub library: Library,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub workspace_version: u8,
    pub active_id: String,
    pub collections: Vec<Collection>,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            workspace_version: 1,
            active_id: "mine".into(),
            collections: vec![Collection {
                id: "mine".into(),
                name: "My favorites".into(),
                library: Library::default(),
            }],
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Export {
    pub format: String,
    pub version: u8,
    pub name: String,
    pub library: Library,
}

pub fn name(value: &str, max: usize) -> Result<String> {
    let s = value.trim();
    if s.is_empty() || s.chars().count() > max || s.chars().any(char::is_control) {
        Err(format!("Use a name between 1 and {max} characters."))
    } else {
        Ok(s.into())
    }
}
fn id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && !matches!(
            value,
            "all" | "unfiled" | "prototype" | "__proto__" | "constructor"
        )
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b':'))
}
pub fn link(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|u| {
        matches!(u.scheme(), "https" | "http")
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && value.len() <= 4096
    })
}
impl Library {
    pub fn validate(mut self) -> Result<Self> {
        if !(1..=3).contains(&self.version)
            || self.folders.len() > 250
            || self.categories.len() > 100
            || self.saved.len() > MAX_GIFS
        {
            return Err("Collection format or size is unsupported.".into());
        }
        if self.version < 3 {
            self.categories.clear();
            for f in &mut self.folders {
                f.category_id = None
            }
        }
        if self.version == 1 {
            self.saved.clear()
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for c in &mut self.categories {
            c.name = name(&c.name, 40)?;
            if !id(&c.id) || !ids.insert(c.id.clone()) || !names.insert(c.name.to_lowercase()) {
                return Err("Category names or IDs are duplicated or invalid.".into());
            }
        }
        let cats = ids;
        let mut ids = cats.clone();
        let mut names = HashSet::new();
        let mut urls = HashSet::new();
        for f in &mut self.folders {
            f.name = name(&f.name, 40)?;
            if !id(&f.id) || !ids.insert(f.id.clone()) || !names.insert(f.name.to_lowercase()) {
                return Err("Folder names or IDs are duplicated or invalid.".into());
            }
            if f.category_id.as_ref().is_some_and(|c| !cats.contains(c)) {
                return Err("A folder refers to a missing category.".into());
            }
            for u in &f.urls {
                if !link(u) || !urls.insert(u.clone()) || urls.len() > MAX_GIFS {
                    return Err("A GIF link is invalid or belongs to more than one folder.".into());
                }
            }
        }
        let mut saved = HashSet::new();
        for g in &self.saved {
            if !link(&g.url)
                || !link(&g.src)
                || g.name.len() > 1000
                || !g.order.is_finite()
                || !saved.insert(&g.url)
            {
                return Err("Saved GIF metadata is invalid.".into());
            }
        }
        self.version = 3;
        Ok(self)
    }
    pub fn assign(&mut self, urls: &BTreeSet<String>, folder: Option<&str>) -> Result<()> {
        if urls.iter().any(|u| !link(u)) {
            return Err("Invalid GIF link.".into());
        }
        if folder.is_some_and(|id| !self.folders.iter().any(|f| f.id == id)) {
            return Err("The destination folder no longer exists.".into());
        }
        for f in &mut self.folders {
            f.urls.retain(|u| !urls.contains(u));
            if Some(f.id.as_str()) == folder {
                f.urls.extend(urls.iter().cloned())
            }
        }
        Ok(())
    }
    pub fn create(
        &mut self,
        id: String,
        label: &str,
        category: bool,
        parent: Option<String>,
    ) -> Result<()> {
        let label = name(label, 40)?;
        if !self.unique_name(&label, category, None) {
            return Err("That name is already used.".into());
        }
        if !self.unique_id(&id) {
            return Err("The new ID is already used.".into());
        }
        if category {
            if self.categories.len() >= 100 {
                return Err("Category limit reached.".into());
            }
            self.categories.push(Category {
                id,
                name: label,
                collapsed: false,
            })
        } else {
            if self.folders.len() >= 250 {
                return Err("Folder limit reached.".into());
            }
            if parent
                .as_ref()
                .is_some_and(|p| !self.categories.iter().any(|c| c.id == *p))
            {
                return Err("The category no longer exists.".into());
            }
            self.folders.push(Folder {
                id,
                name: label,
                urls: vec![],
                category_id: parent,
            })
        }
        Ok(())
    }
    fn unique_id(&self, id_value: &str) -> bool {
        id(id_value)
            && !self.folders.iter().any(|f| f.id == id_value)
            && !self.categories.iter().any(|c| c.id == id_value)
    }
    fn unique_name(&self, label: &str, category: bool, except: Option<&str>) -> bool {
        if category {
            self.categories.iter().all(|c| {
                Some(c.id.as_str()) == except || c.name.to_lowercase() != label.to_lowercase()
            })
        } else {
            self.folders.iter().all(|f| {
                Some(f.id.as_str()) == except || f.name.to_lowercase() != label.to_lowercase()
            })
        }
    }
    pub fn rename(&mut self, id: &str, label: &str) -> Result<()> {
        let category = self.categories.iter().any(|c| c.id == id);
        let label = name(label, 40)?;
        if !self.unique_name(&label, category, Some(id)) {
            return Err("That name is already used.".into());
        }
        if category {
            self.categories
                .iter_mut()
                .find(|c| c.id == id)
                .unwrap()
                .name = label
        } else {
            self.folders
                .iter_mut()
                .find(|f| f.id == id)
                .ok_or("The folder no longer exists.")?
                .name = label
        }
        Ok(())
    }
    pub fn delete(&mut self, id: &str) {
        self.categories.retain(|c| c.id != id);
        self.folders.retain(|f| f.id != id);
        for f in &mut self.folders {
            if f.category_id.as_deref() == Some(id) {
                f.category_id = None
            }
        }
    }
    pub fn move_folder(
        &mut self,
        id: &str,
        before: Option<&str>,
        category: Option<String>,
    ) -> Result<()> {
        if category
            .as_ref()
            .is_some_and(|p| !self.categories.iter().any(|c| c.id == *p))
        {
            return Err("The category no longer exists.".into());
        }
        let pos = self
            .folders
            .iter()
            .position(|f| f.id == id)
            .ok_or("The folder no longer exists.")?;
        if before == Some(id) {
            return Ok(());
        }
        let mut next = self.folders.clone();
        let mut folder = next.remove(pos);
        folder.category_id = category.clone();
        let insert = match before {
            Some(other) => next
                .iter()
                .position(|f| f.id == other && f.category_id == category)
                .ok_or("Invalid folder destination.")?,
            None => next
                .iter()
                .rposition(|f| f.category_id == category)
                .map_or(next.len(), |i| i + 1),
        };
        next.insert(insert, folder);
        self.folders = next;
        Ok(())
    }
    pub fn visible(&self, native: &[Favorite], folder: &str, query: &str) -> Vec<Favorite> {
        let mut seen = HashSet::new();
        let combined = native
            .iter()
            .chain(self.saved.iter())
            .filter(|g| seen.insert(g.url.clone()));
        let included: HashSet<&str> = if folder == "all" {
            HashSet::new()
        } else {
            self.folders
                .iter()
                .filter(|f| folder == "unfiled" || f.id == folder)
                .flat_map(|f| f.urls.iter().map(String::as_str))
                .collect()
        };
        let q = query.to_lowercase();
        combined
            .filter(|g| {
                (folder == "all"
                    || (folder == "unfiled" && !included.contains(g.url.as_str()))
                    || included.contains(g.url.as_str()) && folder != "unfiled")
                    && (q.is_empty()
                        || g.name.to_lowercase().contains(&q)
                        || g.url.to_lowercase().contains(&q))
            })
            .cloned()
            .collect()
    }
}
impl Workspace {
    pub fn validate(mut self) -> Result<Self> {
        if self.workspace_version != 1 || self.collections.is_empty() || self.collections.len() > 50
        {
            return Err("Collection workspace is invalid.".into());
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for c in &mut self.collections {
            c.name = name(&c.name, 80)?;
            if !id(&c.id) || !ids.insert(c.id.clone()) || !names.insert(c.name.to_lowercase()) {
                return Err("Collection IDs or names are duplicated.".into());
            }
            c.library = c.library.clone().validate()?
        }
        if !ids.contains("mine") || !ids.contains(&self.active_id) {
            return Err("The selected collection is missing.".into());
        }
        Ok(self)
    }
    pub fn active(&self) -> &Collection {
        self.collections
            .iter()
            .find(|c| c.id == self.active_id)
            .expect("validated active collection")
    }
    pub fn active_mut(&mut self) -> &mut Collection {
        self.collections
            .iter_mut()
            .find(|c| c.id == self.active_id)
            .expect("validated active collection")
    }
    pub fn import(&mut self, text: &str, new_id: String) -> Result<()> {
        if text.len() > MAX_FILE_BYTES {
            return Err("The import exceeds 900 KB.".into());
        }
        let export: Export =
            serde_json::from_str(text).map_err(|_| "Choose a Favorite GIF Folders JSON export.")?;
        if export.format != "FavoriteGifFolders" || !matches!(export.version, 2 | 3) {
            return Err("Choose a supported Favorite GIF Folders export.".into());
        }
        let library = export.library.validate()?;
        let base = name(&export.name, 80)?;
        let mut label = base.clone();
        let mut suffix = 2;
        while self
            .collections
            .iter()
            .any(|c| c.name.to_lowercase() == label.to_lowercase())
        {
            label = format!("{} ({suffix})", base.chars().take(70).collect::<String>());
            suffix += 1;
        }
        if self.collections.len() >= 50
            || !id(&new_id)
            || self.collections.iter().any(|c| c.id == new_id)
        {
            return Err("Collection limit or duplicate ID.".into());
        }
        self.collections.push(Collection {
            id: new_id.clone(),
            name: label,
            library,
        });
        self.active_id = new_id;
        Ok(())
    }
    pub fn export(&self, native: &[Favorite]) -> Result<String> {
        let c = self.active();
        let mut lib = c.library.clone();
        lib.saved = lib.visible(if c.id == "mine" { native } else { &[] }, "all", "");
        let mut seen: HashSet<String> = lib.saved.iter().map(|g| g.url.clone()).collect();
        for f in &lib.folders {
            for u in &f.urls {
                if seen.insert(u.clone()) {
                    lib.saved.push(Favorite {
                        url: u.clone(),
                        src: u.clone(),
                        name: "Shared GIF".into(),
                        video: false,
                        order: 0.0,
                    })
                }
            }
        }
        let value = serde_json::to_string_pretty(&Export {
            format: "FavoriteGifFolders".into(),
            version: 3,
            name: c.name.clone(),
            library: lib.validate()?,
        })
        .map_err(|e| e.to_string())?;
        if value.len() > MAX_FILE_BYTES {
            return Err("The export exceeds 900 KB; split this collection first.".into());
        }
        Ok(value)
    }
}
