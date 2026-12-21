use axum::{
    Json, Router,
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, patch},
};
use serde::Serialize;
use utoipa::{OpenApi, ToSchema};

use crate::{
    db::bookmarks::Bookmark,
    db::members::CurrentMember,
    error::AppError,
    handlers::{
        api_annotations::{self, AnnotationOutput, CreateAnnotationInput, EditAnnotationInput},
        api_bookmarks::{self, CreateInput, RenameInput},
        api_books::{self, StatusInput},
        api_progress,
        api_recent::RecentBookOutput,
    },
    pagination::Page,
    services::{
        self, AnnotationQuery, BookListQuery, BookOutput, ChapterOutput, LanguageQuery, PageQuery,
        PositionInput, ProgressOutput, StatusOutput, TocEntry,
    },
    state::AppState,
};

#[derive(Serialize, ToSchema)]
pub struct ErrorOutput {
    pub error: String,
}

pub struct ApiError(AppError);

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        Self(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        tracing::error!("{}", self.0);
        let error = if status.is_server_error() {
            "Unable to complete the request. Check the server log.".into()
        } else {
            self.0.to_string()
        };
        (status, Json(ErrorOutput { error })).into_response()
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/books", get(list_books))
        .route("/recent", get(recent))
        .route("/books/{id}", get(book))
        .route("/books/{id}/toc", get(toc))
        .route("/books/{id}/chapters/{chapter}", get(chapter))
        .route("/books/{id}/progress", get(progress).put(save_progress))
        .route("/books/{id}/status", patch(set_status))
        .route(
            "/books/{id}/bookmarks",
            get(bookmarks).post(create_bookmark),
        )
        .route(
            "/books/{id}/bookmarks/{bid}",
            patch(rename_bookmark).delete(delete_bookmark),
        )
        .route(
            "/books/{id}/annotations",
            get(annotations).post(create_annotation),
        )
        .route(
            "/books/{id}/annotations/{aid}",
            patch(edit_annotation).delete(delete_annotation),
        )
}

#[utoipa::path(get, path = "/api/v1/books", tag = "Books", params(BookListQuery), responses((status = 200, body = Page<BookOutput>), (status = 400, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn list_books(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Query(query): Query<BookListQuery>,
) -> Result<Json<Page<BookOutput>>, ApiError> {
    let mut output = services::books(&state, query).await?;
    if current.authenticated {
        let mut visible_items = Vec::new();
        for book in std::mem::take(&mut output.items) {
            let policy = state.book_policy(&book.id).await?;
            if policy.audience.allows(&current.member, &policy.owner_id) {
                visible_items.push(book);
            }
        }
        output.items = visible_items;
        output.total = output.items.len();
        output.pages = if output.total == 0 {
            0
        } else {
            output.total.div_ceil(output.page_size)
        };
    }
    Ok(Json(output))
}

#[utoipa::path(get, path = "/api/v1/recent", tag = "Books", responses((status = 200, body = RecentBookOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn recent(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
) -> Result<Json<RecentBookOutput>, ApiError> {
    let recent = services::recent(&state).await?;
    let id = recent.reader_url.rsplit('/').nth(1).unwrap_or_default();
    let policy = state.book_policy(id).await?;
    if !policy.audience.allows(&current.member, &policy.owner_id) {
        return Err(AppError::NotFound("No visible recent book".into()).into());
    }
    Ok(Json(recent))
}

#[utoipa::path(get, path = "/api/v1/books/{id}", tag = "Books", params(("id" = String, Path, description = "Book UUID")), responses((status = 200, body = BookOutput), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn book(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
) -> Result<Json<BookOutput>, ApiError> {
    state.visible_book(&id, &current).await?;
    Ok(Json(services::book(&state, &id).await?))
}

#[utoipa::path(get, path = "/api/v1/books/{id}/toc", tag = "Reading", params(("id" = String, Path), LanguageQuery), responses((status = 200, body = Vec<TocEntry>), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn toc(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
    Query(query): Query<LanguageQuery>,
) -> Result<Json<Vec<TocEntry>>, ApiError> {
    state.visible_book(&id, &current).await?;
    Ok(Json(services::toc(&state, &id, query.language()?).await?))
}

#[utoipa::path(get, path = "/api/v1/books/{id}/chapters/{chapter}", tag = "Reading", params(("id" = String, Path), ("chapter" = u32, Path, description = "Original EPUB spine index, starting at zero"), LanguageQuery), responses((status = 200, body = ChapterOutput), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn chapter(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path((id, chapter)): Path<(String, u32)>,
    Query(query): Query<LanguageQuery>,
) -> Result<Json<ChapterOutput>, ApiError> {
    state.visible_book(&id, &current).await?;
    Ok(Json(
        services::chapter(&state, &id, chapter, query.language()?).await?,
    ))
}

#[utoipa::path(get, path = "/api/v1/books/{id}/progress", tag = "Reading", params(("id" = String, Path)), responses((status = 200, body = Option<ProgressOutput>, description = "null when no progress has been saved"), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn progress(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
) -> Result<Json<Option<ProgressOutput>>, ApiError> {
    state.visible_book(&id, &current).await?;
    Ok(Json(services::progress(&state, &id).await?))
}

#[utoipa::path(put, path = "/api/v1/books/{id}/progress", tag = "Reading", params(("id" = String, Path)), request_body = PositionInput, responses((status = 200, body = ProgressOutput), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn save_progress(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
    Json(input): Json<PositionInput>,
) -> Result<Json<Option<ProgressOutput>>, ApiError> {
    api_progress::save_as(
        &state,
        api_progress::ProgressInput {
            book_id: id.clone(),
            chapter: input.chapter,
            position: input.position,
        },
        &current,
    )
    .await?;
    Ok(Json(services::progress(&state, &id).await?))
}

#[utoipa::path(patch, path = "/api/v1/books/{id}/status", tag = "Reading", params(("id" = String, Path)), request_body = StatusInput, responses((status = 200, body = StatusOutput), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn set_status(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
    Json(input): Json<StatusInput>,
) -> Result<Json<StatusOutput>, ApiError> {
    state.visible_book(&id, &current).await?;
    api_books::update_status(&state, &id, input).await?;
    Ok(Json(StatusOutput {
        finished: input.finished,
    }))
}

#[utoipa::path(get, path = "/api/v1/books/{id}/bookmarks", tag = "Bookmarks", params(("id" = String, Path), PageQuery), responses((status = 200, body = Page<Bookmark>), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn bookmarks(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page<Bookmark>>, ApiError> {
    Ok(Json(
        api_bookmarks::list_bookmarks_as(&state, &id, services::page(query.page)?, &current)
            .await?,
    ))
}

#[utoipa::path(post, path = "/api/v1/books/{id}/bookmarks", tag = "Bookmarks", params(("id" = String, Path), LanguageQuery), request_body = CreateInput, responses((status = 201, body = Bookmark), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn create_bookmark(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
    Query(query): Query<LanguageQuery>,
    Json(input): Json<CreateInput>,
) -> Result<(StatusCode, Json<Bookmark>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(
            api_bookmarks::create_bookmark_as(&state, &id, input, query.language()?, &current)
                .await?,
        ),
    ))
}

#[utoipa::path(patch, path = "/api/v1/books/{id}/bookmarks/{bid}", tag = "Bookmarks", params(("id" = String, Path), ("bid" = String, Path), LanguageQuery), request_body = RenameInput, responses((status = 200, body = Bookmark), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn rename_bookmark(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path((id, bid)): Path<(String, String)>,
    Query(query): Query<LanguageQuery>,
    Json(input): Json<RenameInput>,
) -> Result<Json<Bookmark>, ApiError> {
    Ok(Json(
        api_bookmarks::rename_bookmark_as(&state, &id, &bid, input, query.language()?, &current)
            .await?,
    ))
}

#[utoipa::path(delete, path = "/api/v1/books/{id}/bookmarks/{bid}", tag = "Bookmarks", params(("id" = String, Path), ("bid" = String, Path)), responses((status = 204), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn delete_bookmark(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path((id, bid)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    api_bookmarks::delete_bookmark_as(&state, &id, &bid, &current).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/v1/books/{id}/annotations", tag = "Annotations", params(("id" = String, Path), AnnotationQuery), responses((status = 200, body = Page<AnnotationOutput>), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn annotations(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
    Query(query): Query<AnnotationQuery>,
) -> Result<Json<Page<AnnotationOutput>>, ApiError> {
    if let Some(chapter) = query.chapter {
        let book = state.book(&id).await?;
        if chapter >= book.chapter_count {
            return Err(AppError::BadRequest("Chapter out of range".into()).into());
        }
    }
    let mut params = std::collections::HashMap::new();
    if let Some(chapter) = query.chapter {
        params.insert("chapter".into(), chapter.to_string());
    }
    let mut annotations = api_annotations::list_as(&state, &id, &params, &current).await?;
    annotations.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.id.cmp(&left.id))
    });
    Ok(Json(Page::new(annotations, services::page(query.page)?)))
}

#[utoipa::path(post, path = "/api/v1/books/{id}/annotations", tag = "Annotations", params(("id" = String, Path)), request_body = CreateAnnotationInput, responses((status = 201, body = AnnotationOutput), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn create_annotation(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
    Json(input): Json<CreateAnnotationInput>,
) -> Result<(StatusCode, Json<AnnotationOutput>), ApiError> {
    Ok((
        StatusCode::CREATED,
        Json(api_annotations::create_as(&state, &id, input, &current).await?),
    ))
}

#[utoipa::path(patch, path = "/api/v1/books/{id}/annotations/{aid}", tag = "Annotations", params(("id" = String, Path), ("aid" = String, Path)), request_body = EditAnnotationInput, responses((status = 200, body = AnnotationOutput), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn edit_annotation(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path((id, aid)): Path<(String, String)>,
    Json(input): Json<EditAnnotationInput>,
) -> Result<Json<AnnotationOutput>, ApiError> {
    Ok(Json(
        api_annotations::edit_as(&state, &id, &aid, input, &current).await?,
    ))
}

#[utoipa::path(delete, path = "/api/v1/books/{id}/annotations/{aid}", tag = "Annotations", params(("id" = String, Path), ("aid" = String, Path)), responses((status = 204), (status = 400, body = ErrorOutput), (status = 404, body = ErrorOutput), (status = 500, body = ErrorOutput)))]
pub async fn delete_annotation(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path((id, aid)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    api_annotations::delete_as(&state, &id, &aid, &current).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(OpenApi)]
#[openapi(
    info(title = "FNine API", description = "No authentication. Use a trusted private network or authenticating proxy. Lists use 10 items per page; pages start at 1 and clamp to the last page. Book sort: uploaded (default), last_read, title, author. Status filter: all (default), unread, reading, finished. Language: zh (default) or en. Chapter indices are original zero-based EPUB spine indices. Positions are normalized UTF-16 offsets in canonical chapter text, from 0 to 1. Malformed JSON returns 400/422, unsupported media type 415, oversized bodies 413, cross-origin writes 403, unsupported methods 405; all errors use ErrorOutput."),
    paths(list_books, recent, book, toc, chapter, progress, save_progress, set_status, bookmarks, create_bookmark, rename_bookmark, delete_bookmark, annotations, create_annotation, edit_annotation, delete_annotation),
    components(schemas(ErrorOutput)),
    servers((url = "/", description = "Current FNine server"))
)]
pub struct ApiDoc;
