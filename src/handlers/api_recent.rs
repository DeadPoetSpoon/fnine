use crate::db::members::CurrentMember;
use axum::Json;
use axum::extract::{Extension, State};
use serde::Serialize;

use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct RecentBookOutput {
    pub title: String,
    pub author: String,
    pub cover_url: String,
    pub progress: Option<RecentProgress>,
    pub reader_url: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct RecentProgress {
    pub chapter: u32,
    pub position: f64, // 0.0 ~ 1.0
    pub updated_at: String,
    pub last_chapter: u32,
    pub last_position: f64,
}

/// GET /api/recent — return the last-read book as JSON
pub async fn recent_book(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
) -> Result<Json<RecentBookOutput>, AppError> {
    Ok(Json(recent(&state, &current).await?))
}

pub async fn recent(
    state: &AppState,
    current: &CurrentMember,
) -> Result<RecentBookOutput, AppError> {
    let progress_data = state.load_member_progress(&current.member.id).await?;

    let books = state.visible_books(&current.member).await?;

    // Find the most recently updated progress entry
    let latest = books
        .iter()
        .filter_map(|book| {
            progress_data
                .entries
                .get(&book.id)
                .map(|entry| (book, entry))
        })
        .max_by_key(|(_, e)| e.updated_at);

    match latest {
        Some((book, entry)) => Ok(RecentBookOutput {
            title: book.title.clone(),
            author: book.author.clone(),
            cover_url: format!("/covers/{}", book.id),
            progress: Some(RecentProgress {
                chapter: entry.chapter,
                position: entry.position,
                updated_at: entry.updated_at.to_rfc3339(),
                last_chapter: entry.last_chapter,
                last_position: entry.last_position,
            }),
            reader_url: format!("/book/{}/read", book.id),
        }),
        None => {
            // No reading progress yet – return the most recently uploaded book instead
            let latest_book = books.iter().max_by_key(|b| b.uploaded_at);

            match latest_book {
                Some(book) => Ok(RecentBookOutput {
                    title: book.title.clone(),
                    author: book.author.clone(),
                    cover_url: format!("/covers/{}", book.id),
                    progress: None,
                    reader_url: format!("/book/{}/read", book.id),
                }),
                None => Err(AppError::NotFound("No books in library".into())),
            }
        }
    }
}
