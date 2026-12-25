use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    db::{books::Book, members::CurrentMember, progress::ProgressEntry},
    error::AppError,
    handlers::{api_annotations, api_recent, library},
    i18n::translations::Translations,
    pagination::Page,
    state::AppState,
};

#[derive(Default, Deserialize, IntoParams, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct BookListQuery {
    /// Page number, starting at 1; 10 items per page.
    #[param(minimum = 1, default = 1)]
    #[schemars(range(min = 1))]
    pub page: Option<usize>,
    /// uploaded (default), last_read, title, author.
    #[param(default = "uploaded")]
    #[schemars(description = "uploaded (default), last_read, title, author")]
    pub sort: Option<String>,
    /// all (default), unread, reading, finished.
    #[param(default = "all")]
    #[schemars(description = "all (default), unread, reading, finished")]
    pub status: Option<String>,
}

#[derive(Default, Deserialize, IntoParams, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct PageQuery {
    /// Page number, starting at 1; 10 items per page.
    #[param(minimum = 1, default = 1)]
    #[schemars(range(min = 1))]
    pub page: Option<usize>,
}

#[derive(Default, Deserialize, IntoParams, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct AnnotationQuery {
    /// Page number, starting at 1; 10 items per page.
    #[param(minimum = 1)]
    #[schemars(range(min = 1))]
    pub page: Option<usize>,
    /// Original zero-based EPUB spine index.
    pub chapter: Option<u32>,
}

#[derive(Default, Deserialize, IntoParams, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct LanguageQuery {
    /// zh (default) or en, independent of web settings.
    #[param(default = "zh")]
    #[schemars(description = "zh (default) or en")]
    pub lang: Option<String>,
}

impl LanguageQuery {
    pub fn language(&self) -> Result<&str, AppError> {
        match self.lang.as_deref().unwrap_or("zh") {
            lang @ ("en" | "zh") => Ok(lang),
            _ => Err(AppError::BadRequest("Unsupported language".into())),
        }
    }
}

pub fn page(value: Option<usize>) -> Result<usize, AppError> {
    match value.unwrap_or(1) {
        0 => Err(AppError::BadRequest("Invalid page number".into())),
        page => Ok(page),
    }
}

#[derive(Serialize, ToSchema)]
pub struct BookOutput {
    pub id: String,
    pub title: String,
    pub author: String,
    pub chapter_count: u32,
    pub file_name: String,
    pub file_size: u64,
    pub uploaded_at: String,
    pub finished: bool,
    pub cover_url: String,
    pub reader_url: String,
}

impl From<Book> for BookOutput {
    fn from(book: Book) -> Self {
        Self {
            cover_url: format!("/covers/{}", book.id),
            reader_url: format!("/book/{}/read", book.id),
            id: book.id,
            title: book.title,
            author: book.author,
            chapter_count: book.chapter_count,
            file_name: book.file_name,
            file_size: book.file_size,
            uploaded_at: book.uploaded_at.to_rfc3339(),
            finished: book.finished,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct TocEntry {
    pub index: usize,
    pub label: String,
    pub is_cover: bool,
}

#[derive(Serialize, ToSchema)]
pub struct NoteOutput {
    pub key: String,
    pub label: String,
    pub text: String,
    pub available: bool,
}

#[derive(Serialize, ToSchema)]
pub struct ChapterOutput {
    pub book_id: String,
    pub chapter: u32,
    pub label: String,
    /// Canonical plain text; position ratios use UTF-16 code units in this text.
    pub text: String,
    pub notes: Vec<NoteOutput>,
}

#[derive(Serialize, ToSchema)]
pub struct ProgressOutput {
    pub book_id: String,
    pub chapter: u32,
    pub position: f64,
    pub updated_at: String,
}

impl From<ProgressEntry> for ProgressOutput {
    fn from(progress: ProgressEntry) -> Self {
        Self {
            book_id: progress.book_id,
            chapter: progress.chapter,
            position: progress.position,
            updated_at: progress.updated_at.to_rfc3339(),
        }
    }
}

#[derive(Deserialize, ToSchema, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct PositionInput {
    /// Original zero-based EPUB spine index returned by the TOC.
    pub chapter: u32,
    /// Normalized UTF-16 offset in canonical chapter text, from 0 to 1.
    #[schema(minimum = 0, maximum = 1)]
    #[schemars(range(min = 0, max = 1))]
    pub position: f64,
}

#[derive(Serialize, ToSchema)]
pub struct StatusOutput {
    pub finished: bool,
}

pub async fn books(
    state: &AppState,
    query: BookListQuery,
    current: &CurrentMember,
) -> Result<Page<BookOutput>, AppError> {
    let library = state.visible_books(&current.member).await?;
    let progress = state.load_member_progress(&current.member.id).await?;
    let (books, _) = library::filtered_books(
        &library,
        &progress,
        query.sort.as_deref().unwrap_or("uploaded"),
        query.status.as_deref().unwrap_or("all"),
        "",
    )?;
    let page = Page::new(books, page(query.page)?);
    Ok(Page {
        items: page.items.into_iter().cloned().map(Into::into).collect(),
        page: page.page,
        pages: page.pages,
        page_size: page.page_size,
        total: page.total,
    })
}

pub async fn book(
    state: &AppState,
    id: &str,
    current: &CurrentMember,
) -> Result<BookOutput, AppError> {
    Ok(state.visible_book(id, current).await?.into())
}

pub async fn recent(
    state: &AppState,
    current: &CurrentMember,
) -> Result<api_recent::RecentBookOutput, AppError> {
    api_recent::recent(state, current).await
}

pub async fn toc(
    state: &AppState,
    id: &str,
    lang: &str,
    current: &CurrentMember,
) -> Result<Vec<TocEntry>, AppError> {
    let book = state.visible_book(id, current).await?;
    crate::epub::migration::upgrade(state, &book).await?;
    let translations = Translations::load(lang);
    Ok(state
        .toc(id)
        .await?
        .into_iter()
        .map(|mut entry| {
            if entry.is_cover {
                entry.label = translations.get("reader.cover");
            }
            TocEntry {
                index: entry.index,
                label: entry.display_label(&translations.get("reader.continued")),
                is_cover: entry.is_cover,
            }
        })
        .collect())
}

pub async fn chapter(
    state: &AppState,
    id: &str,
    chapter: u32,
    lang: &str,
    current: &CurrentMember,
) -> Result<ChapterOutput, AppError> {
    let entry = toc(state, id, lang, current)
        .await?
        .into_iter()
        .find(|entry| entry.index == chapter as usize)
        .ok_or_else(|| AppError::NotFound("Chapter not found".into()))?;
    let content = state.chapter(id, chapter as usize).await?;
    Ok(ChapterOutput {
        book_id: id.into(),
        chapter,
        label: entry.label,
        text: content.text(),
        notes: content
            .notes
            .iter()
            .map(|note| NoteOutput {
                key: note.key.clone(),
                label: note.label.clone(),
                text: note.text.clone(),
                available: note.available,
            })
            .collect(),
    })
}

pub async fn progress(
    state: &AppState,
    id: &str,
    current: &CurrentMember,
) -> Result<Option<ProgressOutput>, AppError> {
    let book = state.visible_book(id, current).await?;
    crate::epub::migration::upgrade(state, &book).await?;
    Ok(state
        .load_member_progress(&current.member.id)
        .await?
        .entries
        .get(id)
        .cloned()
        .map(Into::into))
}

pub async fn annotations(
    state: &AppState,
    id: &str,
    query: AnnotationQuery,
) -> Result<Page<api_annotations::AnnotationOutput>, AppError> {
    let mut params = HashMap::new();
    if let Some(chapter) = query.chapter {
        let book = state.book(id).await?;
        if chapter >= book.chapter_count {
            return Err(AppError::BadRequest("Chapter out of range".into()));
        }
        params.insert("chapter".into(), chapter.to_string());
    }
    let mut annotations = api_annotations::list(state, id, &params).await?;
    annotations.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.id.cmp(&left.id))
    });
    Ok(Page::new(annotations, page(query.page)?))
}
