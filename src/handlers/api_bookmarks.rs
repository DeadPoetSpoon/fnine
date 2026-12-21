use crate::{
    db::{
        access::{AccessPolicy, Audience},
        bookmarks::Bookmark,
        members::{CurrentMember, Member},
    },
    error::AppError,
    i18n::translations::Translations,
    pagination::{self, Page},
    state::AppState,
};
use axum::{
    Json,
    extract::{Extension, Path, Query, State},
    http::StatusCode,
};
use chrono::Utc;
use serde::Deserialize;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Deserialize, utoipa::ToSchema, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct CreateInput {
    /// Original zero-based EPUB spine index returned by the TOC.
    pub chapter: u32,
    /// Normalized UTF-16 offset in canonical chapter text.
    #[schema(minimum = 0, maximum = 1)]
    pub position: f64,
    /// Empty or omitted names use the chapter label and position.
    #[serde(default)]
    #[schema(max_length = 200)]
    pub name: String,
}

#[derive(Deserialize, utoipa::ToSchema, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct RenameInput {
    /// Empty names restore the generated chapter label and position.
    #[schema(max_length = 200)]
    pub name: String,
}

pub fn sort(bookmarks: &mut [Bookmark]) {
    bookmarks.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.id.cmp(&left.id))
    });
}

fn name(value: &str, fallback: String) -> Result<String, AppError> {
    let value = value.trim();
    if value.chars().count() > 200 {
        return Err(AppError::BadRequest(
            "Bookmark name exceeds 200 characters".into(),
        ));
    }
    Ok(if value.is_empty() {
        fallback
    } else {
        value.to_string()
    })
}

async fn default_name(
    state: &AppState,
    book_id: &str,
    chapter: u32,
    position: f64,
    lang: &str,
) -> Result<String, AppError> {
    let mut entry = state
        .toc(book_id)
        .await?
        .into_iter()
        .find(|entry| entry.index == chapter as usize)
        .ok_or_else(|| AppError::BadRequest("Chapter is not readable".into()))?;
    let t = Translations::load(lang);
    if entry.is_cover {
        entry.label = t.get("reader.cover");
    }
    let suffix = format!(" · {:.0}%", position * 100.0);
    let label = entry
        .display_label(&t.get("reader.continued"))
        .chars()
        .take(200 - suffix.chars().count())
        .collect::<String>();
    Ok(format!("{label}{suffix}"))
}

pub async fn list(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Page<Bookmark>>, AppError> {
    Ok(Json(
        list_bookmarks_as(
            &state,
            &id,
            pagination::number(query.get("page"))?,
            &current.map(|value| value.0).unwrap_or(CurrentMember {
                member: Member::owner(),
                authenticated: false,
            }),
        )
        .await?,
    ))
}

pub async fn list_bookmarks(
    state: &AppState,
    id: &str,
    page: usize,
) -> Result<Page<Bookmark>, AppError> {
    list_bookmarks_as(
        state,
        id,
        page,
        &CurrentMember {
            member: Member::owner(),
            authenticated: false,
        },
    )
    .await
}

pub async fn list_bookmarks_as(
    state: &AppState,
    id: &str,
    page: usize,
    current: &CurrentMember,
) -> Result<Page<Bookmark>, AppError> {
    state.visible_book(id, current).await?;
    let mut data = state.bookmarks_store(id).load().await?;
    let access = state.access.load().await?;
    let policies = access.bookmarks;
    data.bookmarks.retain(|bookmark| {
        let policy = policies.get(&bookmark.id).cloned().unwrap_or_default();
        policy.audience.allows(&current.member, &policy.owner_id)
    });
    sort(&mut data.bookmarks);
    Ok(Page::new(data.bookmarks, page))
}

pub async fn create(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    Json(input): Json<CreateInput>,
) -> Result<(StatusCode, Json<Bookmark>), AppError> {
    let current = current.map(|value| value.0).unwrap_or(CurrentMember {
        member: Member::owner(),
        authenticated: false,
    });
    let bookmark = create_bookmark_as(
        &state,
        &id,
        input,
        query.get("lang").map(String::as_str).unwrap_or("zh"),
        &current,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(bookmark)))
}

pub async fn create_bookmark(
    state: &AppState,
    id: &str,
    input: CreateInput,
    lang: &str,
) -> Result<Bookmark, AppError> {
    create_bookmark_as(
        state,
        id,
        input,
        lang,
        &CurrentMember {
            member: Member::owner(),
            authenticated: false,
        },
    )
    .await
}

pub async fn create_bookmark_as(
    state: &AppState,
    id: &str,
    input: CreateInput,
    lang: &str,
    current: &CurrentMember,
) -> Result<Bookmark, AppError> {
    let book = state.visible_book(id, current).await?;
    crate::epub::migration::upgrade(state, &book).await?;
    crate::validation::position(input.position)?;
    let fallback = default_name(state, id, input.chapter, input.position, lang).await?;
    let bookmark = Bookmark {
        id: Uuid::new_v4().to_string(),
        book_id: id.to_string(),
        chapter: input.chapter,
        position: input.position,
        name: name(&input.name, fallback)?,
        created_at: Utc::now(),
    };
    let store = state.bookmarks_store(id);
    let mut data = store.load().await?;
    data.bookmarks.push(bookmark.clone());
    store.save(&data).await?;
    state
        .set_record_policy(
            "bookmark",
            &bookmark.id,
            AccessPolicy {
                owner_id: current.member.id.clone(),
                audience: Audience::Adults,
            },
        )
        .await?;
    Ok(bookmark)
}

pub async fn rename(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path((id, bid)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
    Json(input): Json<RenameInput>,
) -> Result<Json<Bookmark>, AppError> {
    Ok(Json(
        rename_bookmark_as(
            &state,
            &id,
            &bid,
            input,
            query.get("lang").map(String::as_str).unwrap_or("zh"),
            &current.map(|value| value.0).unwrap_or(CurrentMember {
                member: Member::owner(),
                authenticated: false,
            }),
        )
        .await?,
    ))
}

pub async fn rename_bookmark(
    state: &AppState,
    id: &str,
    bid: &str,
    input: RenameInput,
    lang: &str,
) -> Result<Bookmark, AppError> {
    rename_bookmark_as(
        state,
        id,
        bid,
        input,
        lang,
        &CurrentMember {
            member: Member::owner(),
            authenticated: false,
        },
    )
    .await
}

pub async fn rename_bookmark_as(
    state: &AppState,
    id: &str,
    bid: &str,
    input: RenameInput,
    lang: &str,
    current: &CurrentMember,
) -> Result<Bookmark, AppError> {
    state.visible_book(id, current).await?;
    crate::validation::id(bid)?;
    let policy = state.record_policy("bookmark", bid).await?;
    if policy.owner_id != current.member.id {
        return Err(AppError::NotFound("Bookmark not found".into()));
    }
    let store = state.bookmarks_store(id);
    let mut data = store.load().await?;
    let bookmark = data
        .bookmarks
        .iter_mut()
        .find(|bookmark| bookmark.id == bid)
        .ok_or_else(|| AppError::NotFound("Bookmark not found".into()))?;
    let fallback = default_name(state, id, bookmark.chapter, bookmark.position, lang).await?;
    bookmark.name = name(&input.name, fallback)?;
    let output = bookmark.clone();
    store.save(&data).await?;
    Ok(output)
}

pub async fn delete(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path((id, bid)): Path<(String, String)>,
) -> Result<StatusCode, AppError> {
    delete_bookmark_as(
        &state,
        &id,
        &bid,
        &current.map(|value| value.0).unwrap_or(CurrentMember {
            member: Member::owner(),
            authenticated: false,
        }),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_bookmark(state: &AppState, id: &str, bid: &str) -> Result<(), AppError> {
    delete_bookmark_as(
        state,
        id,
        bid,
        &CurrentMember {
            member: Member::owner(),
            authenticated: false,
        },
    )
    .await
}

pub async fn delete_bookmark_as(
    state: &AppState,
    id: &str,
    bid: &str,
    current: &CurrentMember,
) -> Result<(), AppError> {
    state.visible_book(id, current).await?;
    crate::validation::id(bid)?;
    let policy = state.record_policy("bookmark", bid).await?;
    if policy.owner_id != current.member.id {
        return Err(AppError::NotFound("Bookmark not found".into()));
    }
    let store = state.bookmarks_store(id);
    let mut data = store.load().await?;
    let index = data
        .bookmarks
        .iter()
        .position(|bookmark| bookmark.id == bid)
        .ok_or_else(|| AppError::NotFound("Bookmark not found".into()))?;
    data.bookmarks.remove(index);
    store.save(&data).await?;
    let mut access = state.access.load().await?;
    access.bookmarks.remove(bid);
    state.access.save(&access).await?;
    Ok(())
}
