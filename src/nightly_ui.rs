use crate::guest::{Ui, gif_id};
use crate::model::{Favorite, Workspace};
use serde_json::{Value, json};

fn row(cells: Vec<Value>) -> Value {
    json!({"cells": cells})
}

fn button(id: &str, text: &str) -> Value {
    json!({"kind":"button","id":id,"text":text,"small":true})
}

fn input(id: &str, label: &str, value: &str) -> Value {
    json!({"kind":"input","id":id,"text":label,"value":value})
}

fn dropdown(id: &str, label: &str, options: Vec<&str>, value: &str) -> Value {
    json!({"kind":"dropdown","id":id,"text":label,"options":options,"value":value})
}

pub(crate) fn gallery(workspace: &Workspace, ui: &mut Ui, gifs: Vec<Favorite>) -> Value {
    let collection = workspace.active();
    let lib = &collection.library;
    let mut rows = vec![
        row(vec![json!({"kind":"title","text":"Favorite GIF Folders"})]),
        row(vec![
            dropdown(
                "collection-label",
                "Collection",
                workspace
                    .collections
                    .iter()
                    .map(|item| item.name.as_str())
                    .collect(),
                &collection.name,
            ),
            button("import", "Import JSON"),
            button("export", "Export JSON"),
        ]),
        row(vec![
            input("collection-name", "Collection name", &ui.collection_name),
            button("rename-collection", "Rename"),
        ]),
    ];
    if collection.id != "mine" {
        rows.push(row(vec![button("delete-collection", "Delete collection")]));
    }

    let active = lib.folders.iter().find(|folder| folder.id == ui.active);
    let category = lib
        .categories
        .iter()
        .find(|category| category.id == ui.parent);
    for (i, group) in lib.folders.chunks(60).enumerate() {
        rows.push(row(vec![dropdown(
            &format!("folder-label:{i}"),
            "Folders",
            group.iter().map(|folder| folder.name.as_str()).collect(),
            active
                .filter(|folder| group.iter().any(|item| item.id == folder.id))
                .map_or("", |folder| &folder.name),
        )]));
    }
    rows.push(row(vec![
        button("show-all", "All GIFs"),
        button("show-unfiled", "Unfiled"),
    ]));
    if let Some(folder) = active {
        let group = lib
            .categories
            .iter()
            .find(|category| Some(category.id.as_str()) == folder.category_id.as_deref())
            .map_or("Uncategorized", |category| category.name.as_str());
        rows.push(row(vec![
            json!({"kind":"text","text": format!("{} › {}", group, folder.name)}),
        ]));
        rows.push(row(vec![
            button(&format!("rename:{}", gif_id(&folder.id)), "Rename folder"),
            button(&format!("delete:{}", gif_id(&folder.id)), "Delete folder"),
        ]));
    }
    for (i, group) in lib.categories.chunks(60).enumerate() {
        rows.push(row(vec![dropdown(
            &format!("category-label:{i}"),
            "Category",
            group.iter().map(|item| item.name.as_str()).collect(),
            category
                .filter(|current| group.iter().any(|item| item.id == current.id))
                .map_or("", |current| &current.name),
        )]));
    }
    if let Some(category) = category {
        rows.push(row(vec![
            button("no-category", "Clear category selection"),
            button(
                &format!("rename:{}", gif_id(&category.id)),
                "Rename category",
            ),
            button(
                &format!("delete:{}", gif_id(&category.id)),
                "Delete category",
            ),
        ]));
    }
    rows.push(row(vec![
        input("new-name", "Folder or category name", &ui.new_name),
        button("create-folder", "New folder"),
        button("create-category", "New category"),
    ]));
    if active.is_some() {
        rows.push(row(vec![button(
            "move-category",
            "Move folder to selected category",
        )]));
    }
    if !ui.edit_id.is_empty() {
        rows.push(row(vec![
            input("edit-name", "New name", &ui.edit_name),
            button("save-name", "Save"),
            button("cancel-name", "Cancel"),
        ]));
    }
    if !ui.delete_id.is_empty() {
        rows.push(row(vec![
            json!({"kind":"text","text":"Remove the selected folder, category, or collection?"}),
            button("confirm-delete", "Delete"),
            button("cancel-delete", "Cancel"),
        ]));
    }
    if !ui.error.is_empty() {
        rows.push(row(vec![
            json!({"kind":"text","text":ui.error,"tone":"danger"}),
        ]));
    }
    rows.push(row(vec![
        input("new-url", "HTTPS GIF link", &ui.new_url),
        button("add-url", "Save link"),
    ]));
    rows.push(row(vec![
        input("query", "Search GIFs", &ui.query),
        button("apply-search", "Search"),
    ]));
    rows.push(row(vec![button(
        "selection-mode",
        if ui.selection_mode {
            "Done selecting"
        } else {
            "Select GIFs"
        },
    )]));
    if ui.selection_mode {
        rows.push(row(vec![
            button("select-all", "Select results"),
            button("clear-selection", "Clear"),
            button("assign-many", "Move selected"),
        ]));
        rows.push(row(vec![button("dest-unfiled", "Choose Unfiled")]));
        for (i, group) in lib.folders.chunks(60).enumerate() {
            rows.push(row(vec![dropdown(
                &format!("dest-label:{i}"),
                "Move to folder",
                group.iter().map(|folder| folder.name.as_str()).collect(),
                group
                    .iter()
                    .find(|item| item.id == ui.destination)
                    .map_or("", |item| &item.name),
            )]));
        }
    }
    let pages = gifs.len().div_ceil(super::guest::PAGE).max(1);
    ui.page = ui.page.min(pages - 1);
    if gifs.is_empty() {
        rows.push(row(vec![
            json!({"kind":"empty","icon":"gif","text":"No GIFs here",
            "description":"Import a Favorite GIF Folders collection or save a GIF link."}),
        ]));
    }
    let mut page_controls = vec![json!({"kind":"text","text": format!(
        "{} GIFs · Page {} of {}", gifs.len(), ui.page + 1, pages)})];
    if ui.page > 0 {
        page_controls.push(button("previous-page", "Previous"));
    }
    if ui.page + 1 < pages {
        page_controls.push(button("next-page", "Next"));
    }
    rows.push(row(page_controls));
    for gif in gifs
        .iter()
        .skip(ui.page * super::guest::PAGE)
        .take(super::guest::PAGE)
    {
        let id = gif_id(&gif.url);
        let text = if gif.name.is_empty() {
            "Saved GIF"
        } else {
            &gif.name
        };
        let preview = if gif.src.starts_with("https://") {
            &gif.src
        } else {
            ""
        };
        let action = if ui.selection_mode { "toggle" } else { "draft" };
        let mut cells = vec![
            json!({"kind":"tile","id":format!("{action}:{id}"),"text":text,
            "tooltip":if ui.selection_mode {"Toggle selection"} else {"Insert link into draft"},
            "src":preview,"selected": ui.selected.contains(&id)}),
        ];
        if !ui.selection_mode {
            cells.push(button(&format!("remove-gif:{id}"), "Remove"));
        }
        rows.push(row(cells));
    }
    json!({"rows":rows})
}
