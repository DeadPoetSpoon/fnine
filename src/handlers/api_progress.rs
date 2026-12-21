use axum::Json;
use axum::extract::{Extension, State};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::db::members::{CurrentMember, Member};
use crate::db::progress::ProgressEntry;
use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Deserialize, utoipa::ToSchema, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ProgressInput {
    pub book_id: String,
    pub chapter: u32,
    pub position: f64,
}

#[derive(Debug, Serialize)]
pub struct ProgressOutput {
    pub ok: bool,
}

/// POST /api/progress — save reading progress
pub async fn save_progress(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Json(input): Json<ProgressInput>,
) -> Result<Json<ProgressOutput>, AppError> {
    let current = current.map(|value| value.0).unwrap_or(CurrentMember {
        member: Member::owner(),
        authenticated: false,
    });
    save_as(&state, input, &current).await?;
    Ok(Json(ProgressOutput { ok: true }))
}

pub async fn save(state: &AppState, input: ProgressInput) -> Result<(), AppError> {
    save_as(
        state,
        input,
        &CurrentMember {
            member: Member::owner(),
            authenticated: false,
        },
    )
    .await
}

pub async fn save_as(
    state: &AppState,
    input: ProgressInput,
    current: &CurrentMember,
) -> Result<(), AppError> {
    let book = state.visible_book(&input.book_id, current).await?;
    crate::epub::migration::upgrade(state, &book).await?;
    if input.chapter >= book.chapter_count {
        return Err(AppError::BadRequest("Chapter out of range".into()));
    }
    crate::validation::position(input.position)?;
    let mut data = state.progress.load().await?;

    let now = Utc::now();

    data.entries.insert(
        AppState::progress_key(&current.member.id, &input.book_id),
        ProgressEntry {
            book_id: input.book_id,
            chapter: input.chapter,
            position: input.position,
            updated_at: now,
            last_chapter: 0,
            last_position: 0.0,
            last_updated_at: None,
        },
    );

    state.progress.save(&data).await?;
    state.invalidate_progress_cache();

    Ok(())
}
