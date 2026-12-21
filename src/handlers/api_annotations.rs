use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::response::Redirect;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use std::collections::HashMap;

use crate::db::access::{AccessPolicy, Audience};
use crate::db::annotations::Annotation;
use crate::db::members::{CurrentMember, Member};
use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Deserialize, utoipa::ToSchema, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct CreateAnnotationInput {
    /// Original zero-based EPUB spine index returned by the TOC.
    pub chapter: u32,
    /// Selection in canonical chapter text. A mismatch sets needs_review.
    #[schema(max_length = 16384)]
    pub selected_text: String,
    #[serde(default)]
    pub note: Option<String>,
    /// Normalized UTF-16 selection start; must be less than position_end.
    #[schema(minimum = 0, maximum = 1)]
    pub position_start: f64,
    /// Normalized UTF-16 selection end in canonical chapter text.
    #[schema(minimum = 0, maximum = 1)]
    pub position_end: f64,
    /// One of #ffee77, #a8e6a3, #a6d8ff, #ffb3c6.
    #[serde(default = "default_color")]
    pub color: String,
}

fn default_color() -> String {
    "#ffee77".into()
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AnnotationOutput {
    pub id: String,
    pub book_id: String,
    pub chapter: u32,
    pub selected_text: String,
    pub note: Option<String>,
    pub position_start: f64,
    pub position_end: f64,
    pub color: String,
    pub created_at: String,
    pub needs_review: bool,
}

impl From<Annotation> for AnnotationOutput {
    fn from(a: Annotation) -> Self {
        Self {
            id: a.id,
            book_id: a.book_id,
            chapter: a.chapter,
            selected_text: a.selected_text,
            note: a.note,
            position_start: a.position_start,
            position_end: a.position_end,
            color: a.color,
            created_at: a.created_at.to_rfc3339(),
            needs_review: a.needs_review,
        }
    }
}

pub async fn list_annotations(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path(book_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Vec<AnnotationOutput>>, AppError> {
    let current = current.map(|value| value.0).unwrap_or(CurrentMember {
        member: Member::owner(),
        authenticated: false,
    });
    Ok(Json(list_as(&state, &book_id, &query, &current).await?))
}

pub async fn list(
    state: &AppState,
    book_id: &str,
    query: &HashMap<String, String>,
) -> Result<Vec<AnnotationOutput>, AppError> {
    list_as(
        state,
        book_id,
        query,
        &CurrentMember {
            member: Member::owner(),
            authenticated: false,
        },
    )
    .await
}

pub async fn list_as(
    state: &AppState,
    book_id: &str,
    query: &HashMap<String, String>,
    current: &CurrentMember,
) -> Result<Vec<AnnotationOutput>, AppError> {
    let book = state.visible_book(book_id, current).await?;
    crate::epub::migration::upgrade(state, &book).await?;
    let store = state.annotations_store(book_id);
    let data = store.load().await?;
    let chapter = query
        .get("chapter")
        .map(|value| {
            value
                .parse::<u32>()
                .map_err(|_| AppError::BadRequest("Invalid chapter".into()))
        })
        .transpose()?;
    let access = state.access.load().await?;
    let list: Vec<AnnotationOutput> = data
        .annotations
        .into_iter()
        .filter(|annotation| chapter.is_none_or(|chapter| annotation.chapter == chapter))
        .filter(|annotation| {
            let policy = access
                .annotations
                .get(&annotation.id)
                .cloned()
                .unwrap_or_default();
            policy.audience.allows(&current.member, &policy.owner_id)
        })
        .map(Into::into)
        .collect();
    Ok(list)
}

pub async fn create_annotation(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path(book_id): Path<String>,
    Json(input): Json<CreateAnnotationInput>,
) -> Result<Json<AnnotationOutput>, AppError> {
    let current = current.map(|value| value.0).unwrap_or(CurrentMember {
        member: Member::owner(),
        authenticated: false,
    });
    Ok(Json(create_as(&state, &book_id, input, &current).await?))
}

pub async fn create(
    state: &AppState,
    book_id: &str,
    input: CreateAnnotationInput,
) -> Result<AnnotationOutput, AppError> {
    create_as(
        state,
        book_id,
        input,
        &CurrentMember {
            member: Member::owner(),
            authenticated: false,
        },
    )
    .await
}

pub async fn create_as(
    state: &AppState,
    book_id: &str,
    input: CreateAnnotationInput,
    current: &CurrentMember,
) -> Result<AnnotationOutput, AppError> {
    let book = state.visible_book(book_id, current).await?;
    crate::epub::migration::upgrade(state, &book).await?;
    if input.chapter >= book.chapter_count {
        return Err(AppError::BadRequest("Chapter out of range".into()));
    }
    crate::validation::position(input.position_start)?;
    crate::validation::position(input.position_end)?;
    crate::validation::color(&input.color)?;
    crate::validation::text(&input.selected_text)?;
    if input.position_start >= input.position_end || input.selected_text.trim().is_empty() {
        return Err(AppError::BadRequest("Invalid annotation selection".into()));
    }
    if let Some(note) = &input.note {
        crate::validation::text(note)?;
    }
    let canonical = state.chapter(book_id, input.chapter as usize).await?.text();
    let total = canonical.encode_utf16().count();
    let start_units = (input.position_start * total as f64).round() as usize;
    let end_units = (input.position_end * total as f64).round() as usize;
    let mut units = 0;
    let mut start = canonical.len();
    let mut end = canonical.len();
    for (offset, character) in canonical.char_indices() {
        if units >= start_units && start == canonical.len() {
            start = offset;
        }
        if units >= end_units {
            end = offset;
            break;
        }
        units += character.len_utf16();
    }
    let needs_review = canonical.get(start..end) != Some(input.selected_text.as_str());
    let prefix = canonical[..start]
        .chars()
        .rev()
        .take(24)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let suffix = canonical[end..].chars().take(24).collect();
    let annotation = Annotation {
        id: Uuid::new_v4().to_string(),
        book_id: book_id.to_string(),
        chapter: input.chapter,
        selected_text: input.selected_text,
        note: input.note,
        position_start: input.position_start,
        position_end: input.position_end,
        color: input.color,
        created_at: Utc::now(),
        needs_review,
        prefix,
        suffix,
    };

    let output = AnnotationOutput::from(annotation.clone());

    let store = state.annotations_store(book_id);
    let mut data = store.load().await?;
    data.annotations.push(annotation);
    store.save(&data).await?;
    state
        .set_record_policy(
            "annotation",
            &output.id,
            AccessPolicy {
                owner_id: current.member.id.clone(),
                audience: Audience::Adults,
            },
        )
        .await?;

    Ok(output)
}

pub async fn delete_annotation(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path((book_id, aid)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Redirect, AppError> {
    let current = current.map(|value| value.0).unwrap_or(CurrentMember {
        member: Member::owner(),
        authenticated: false,
    });
    state.visible_book(&book_id, &current).await?;
    crate::validation::id(&aid)?;
    let lang = query.get("lang").map(|s| s.as_str()).unwrap_or("zh");
    let theme = query.get("theme").map(|s| s.as_str()).unwrap_or("light");
    let page = crate::pagination::number(query.get("annotation_page"))?;
    let bookmark_page = crate::pagination::number(query.get("bookmark_page"))?;
    delete_as(&state, &book_id, &aid, &current).await?;

    Ok(Redirect::to(&format!(
        "/book/{book_id}?lang={lang}&theme={theme}&annotation_page={page}&bookmark_page={bookmark_page}&tab=annotations"
    )))
}

#[derive(Deserialize, utoipa::ToSchema, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct EditAnnotationInput {
    pub note: Option<String>,
    pub color: String,
}

pub async fn edit_annotation(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path((book_id, aid)): Path<(String, String)>,
    Json(input): Json<EditAnnotationInput>,
) -> Result<Json<AnnotationOutput>, AppError> {
    let current = current.map(|value| value.0).unwrap_or(CurrentMember {
        member: Member::owner(),
        authenticated: false,
    });
    Ok(Json(
        edit_as(&state, &book_id, &aid, input, &current).await?,
    ))
}

pub async fn edit(
    state: &AppState,
    book_id: &str,
    aid: &str,
    input: EditAnnotationInput,
) -> Result<AnnotationOutput, AppError> {
    edit_as(
        state,
        book_id,
        aid,
        input,
        &CurrentMember {
            member: Member::owner(),
            authenticated: false,
        },
    )
    .await
}

pub async fn edit_as(
    state: &AppState,
    book_id: &str,
    aid: &str,
    input: EditAnnotationInput,
    current: &CurrentMember,
) -> Result<AnnotationOutput, AppError> {
    let book = state.visible_book(book_id, current).await?;
    crate::epub::migration::upgrade(state, &book).await?;
    crate::validation::id(aid)?;
    let policy = state.record_policy("annotation", aid).await?;
    if policy.owner_id != current.member.id {
        return Err(AppError::NotFound("Annotation not found".into()));
    }
    crate::validation::color(&input.color)?;
    if let Some(note) = &input.note {
        crate::validation::text(note)?;
    }
    let store = state.annotations_store(book_id);
    let mut data = store.load().await?;
    let annotation = data
        .annotations
        .iter_mut()
        .find(|annotation| annotation.id == aid)
        .ok_or_else(|| AppError::NotFound("Annotation not found".into()))?;
    annotation.note = input.note;
    annotation.color = input.color;
    let output = annotation.clone().into();
    store.save(&data).await?;
    Ok(output)
}

pub async fn delete(state: &AppState, book_id: &str, aid: &str) -> Result<(), AppError> {
    delete_as(
        state,
        book_id,
        aid,
        &CurrentMember {
            member: Member::owner(),
            authenticated: false,
        },
    )
    .await
}

pub async fn delete_as(
    state: &AppState,
    book_id: &str,
    aid: &str,
    current: &CurrentMember,
) -> Result<(), AppError> {
    state.visible_book(book_id, current).await?;
    crate::validation::id(aid)?;
    let policy = state.record_policy("annotation", aid).await?;
    if policy.owner_id != current.member.id {
        return Err(AppError::NotFound("Annotation not found".into()));
    }
    let store = state.annotations_store(book_id);
    let mut data = store.load().await?;
    if !data
        .annotations
        .iter()
        .any(|annotation| annotation.id == aid)
    {
        return Err(AppError::NotFound("Annotation not found".into()));
    }
    data.annotations.retain(|a| a.id != aid);
    store.save(&data).await?;
    let mut access = state.access.load().await?;
    access.annotations.remove(aid);
    state.access.save(&access).await?;
    Ok(())
}
