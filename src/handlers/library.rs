use askama::Template;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;

use crate::db::annotations::Annotation;
use crate::db::books::Book;
use crate::db::members::{CurrentMember, Member};
use crate::db::progress::{ProgressData, ProgressEntry};
use crate::error::AppError;
use crate::i18n::translations::Translations;
use crate::pagination::{self, Page};
use crate::state::AppState;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

// ── Templates ──────────────────────────────────────────────

#[derive(Template)]
#[template(path = "index.html")]
struct IndexTemplate<'a> {
    books: Page<&'a Book>,
    total: usize,
    tabs: [(&'static str, &'static str, usize); 4],
    progress: &'a ProgressData,
    q: &'a str,
    filter_query: String,
    numbers: Vec<usize>,
    t: &'a Translations,
    theme: &'a str,
    recent: Option<Resume<'a>>,
    sort: &'a str,
    status: &'a str,
}

#[derive(Default)]
pub struct Counts {
    reading: usize,
    unread: usize,
    finished: usize,
}

impl Counts {
    fn all(&self) -> usize {
        self.reading + self.unread + self.finished
    }
}

struct Resume<'a> {
    book: &'a Book,
    position: Position,
}

struct Position {
    chapter: String,
    within: String,
}

impl Position {
    fn new(entry: &ProgressEntry, first: u32, t: &Translations) -> Self {
        Self {
            chapter: chapter_label(entry.chapter, first, t),
            within: t
                .get("library.within")
                .replace("{}", &format!("{:.0}", entry.position * 100.0)),
        }
    }
}

fn chapter_label(chapter: u32, first: u32, t: &Translations) -> String {
    let number = chapter.saturating_sub(first).saturating_add(1);
    t.get("annotation.chapter_label")
        .replace("{}", &number.to_string())
}

// Stored coordinates refer to the original spine. An empty cover may be absent
// from the reader's chapter numbering. Keep details accessible for damaged EPUBs.
async fn first_chapter(state: &AppState, id: &str) -> u32 {
    state
        .toc(id)
        .await
        .ok()
        .and_then(|toc| toc.first().map(|ch| ch.index as u32))
        .unwrap_or(0)
}

// Keep the same illustrated fallback on the shelf, in the resume strip and in details.
fn cover_design(book: &Book) -> (u32, u32) {
    // FNV-1a gives a stable palette and illustration across releases.
    let hash = book
        .title
        .chars()
        .chain(book.author.chars())
        .fold(2_166_136_261u32, |h, c| {
            (h ^ c as u32).wrapping_mul(16_777_619)
        });
    (hash % 6, (hash >> 7) % 4)
}

#[derive(Template)]
#[template(path = "upload.html")]
struct UploadTemplate<'a> {
    t: &'a Translations,
    theme: &'a str,
}

/// Keep dates in UTC until the browser formats them for the reader.
struct AnnotationDisplay {
    id: String,
    chapter: u32,
    chapter_label: String,
    selected_text: String,
    note: Option<String>,
    position_start: f64,
    created_at: String,
    needs_review: bool,
    color: String,
}

impl AnnotationDisplay {
    fn new(a: Annotation, first: u32, t: &Translations) -> Self {
        Self {
            id: a.id,
            chapter: a.chapter,
            chapter_label: chapter_label(a.chapter, first, t),
            selected_text: a.selected_text,
            note: a.note,
            position_start: a.position_start,
            created_at: a.created_at.to_rfc3339(),
            needs_review: a.needs_review,
            color: a.color,
        }
    }
}

#[derive(Template)]
#[template(path = "book_detail.html")]
struct BookDetailTemplate<'a> {
    book: &'a Book,
    annotations: Page<AnnotationDisplay>,
    position: Option<Position>,
    first_chapter: u32,
    bookmark_page: usize,
    annotations_active: bool,
    file_size_display: String,
    t: &'a Translations,
    theme: &'a str,
}

// ── Handlers ───────────────────────────────────────────────

fn load_translations(query: &HashMap<String, String>) -> (Translations, String) {
    let lang = query
        .get("lang")
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("zh");
    let theme = query
        .get("theme")
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("light")
        .to_string();
    (Translations::load(lang), theme)
}

/// GET / — library home page
pub async fn home(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response, AppError> {
    let (t, theme) = load_translations(&query);
    let library = state.load_books().await?;
    let current = current.map(|value| value.0).unwrap_or(CurrentMember {
        member: Member::owner(),
        authenticated: false,
    });
    let progress = state.load_member_progress(&current.member.id).await?;
    let mut visible = Vec::new();
    for book in &library.items {
        let policy = state.book_policy(&book.id).await?;
        if policy.audience.allows(&current.member, &policy.owner_id) {
            visible.push(book.clone());
        }
    }
    let sort = query.get("sort").map(String::as_str).unwrap_or("uploaded");
    let status = query.get("status").map(String::as_str).unwrap_or("all");
    let q = query.get("q").map(String::as_str).unwrap_or("").trim();
    let (matches, counts) = filtered_books(&visible, &progress, sort, status, q)?;
    let books = Page::with_size(matches, pagination::number(query.get("page"))?, 30);
    let first = books
        .page
        .saturating_sub(2)
        .min(books.pages.saturating_sub(4))
        .max(1);
    let numbers = (first..=(first + 4).min(books.pages)).collect();
    let filter_query = format!(
        "lang={}&theme={theme}&sort={sort}&q={}",
        t.lang(),
        utf8_percent_encode(q, NON_ALPHANUMERIC)
    );
    // Keep searches and filtered results focused on the requested books.
    let recent = if q.is_empty() && books.page == 1 && matches!(status, "all" | "reading") {
        let latest = progress
            .entries
            .values()
            .filter_map(|entry| {
                library
                    .get(&entry.book_id)
                    .filter(|b| !b.finished)
                    .map(|b| (b, entry))
            })
            .max_by_key(|(_, entry)| entry.updated_at);
        if let Some((book, entry)) = latest {
            let first = if entry.chapter == 0 {
                0
            } else {
                first_chapter(&state, &book.id).await
            };
            Some(Resume {
                book,
                position: Position::new(entry, first, &t),
            })
        } else {
            None
        }
    } else {
        None
    };
    let tmpl = IndexTemplate {
        books,
        tabs: [
            ("all", "library.all", counts.all()),
            ("reading", "library.reading", counts.reading),
            ("unread", "library.unread", counts.unread),
            ("finished", "library.finished", counts.finished),
        ],
        q,
        filter_query,
        numbers,
        progress: &progress,
        total: visible.len(),
        t: &t,
        theme: &theme,
        recent,
        sort,
        status,
    };
    tmpl.render()
        .map(|html| axum::response::Html(html).into_response())
        .map_err(|e| AppError::Internal(e.to_string()))
}

/// GET /upload — upload form
pub async fn upload_form(Query(query): Query<HashMap<String, String>>) -> impl IntoResponse {
    let (t, theme) = load_translations(&query);
    let tmpl = UploadTemplate {
        t: &t,
        theme: &theme,
    };
    tmpl.render()
        .map(axum::response::Html)
        .map_err(|e| AppError::Internal(e.to_string()))
}

/// GET /book/:id — book detail page
pub async fn book_detail(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response, AppError> {
    crate::validation::id(&id)?;
    let current = current.map(|value| value.0).unwrap_or(CurrentMember {
        member: Member::owner(),
        authenticated: false,
    });
    let existing = state.visible_book(&id, &current).await?;
    crate::epub::migration::upgrade(&state, &existing).await?;
    let books = state.load_books().await?;
    let book = books
        .get(&id)
        .ok_or_else(|| AppError::NotFound("Book not found".into()))?;

    let annot_store = state.annotations_store(&id);
    let mut annot_data = annot_store.load().await?;
    let access = state.access.load().await?;
    annot_data.annotations.retain(|annotation| {
        let policy = access
            .annotations
            .get(&annotation.id)
            .cloned()
            .unwrap_or_default();
        policy.audience.allows(&current.member, &policy.owner_id)
    });
    annot_data.annotations.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.id.cmp(&left.id))
    });
    let (t, theme) = load_translations(&query);

    let file_size_display = if book.file_size < 1024 {
        format!("{} B", book.file_size)
    } else if book.file_size < 1048576 {
        format!("{:.1} KB", book.file_size as f64 / 1024.0)
    } else {
        format!("{:.1} MB", book.file_size as f64 / 1048576.0)
    };

    let progress = state.load_progress().await?;
    let first_chapter = if book.chapter_count > 1 {
        first_chapter(&state, &id).await
    } else {
        0
    };
    let tmpl = BookDetailTemplate {
        book,
        first_chapter,
        position: progress
            .entries
            .get(&id)
            .map(|entry| Position::new(entry, first_chapter, &t)),
        bookmark_page: pagination::number(query.get("bookmark_page"))?,
        annotations_active: query.get("tab").is_some_and(|tab| tab == "annotations"),
        annotations: Page::new(
            annot_data
                .annotations
                .into_iter()
                .map(|a| AnnotationDisplay::new(a, first_chapter, &t))
                .collect(),
            pagination::number(query.get("annotation_page"))?,
        ),
        file_size_display,
        t: &t,
        theme: &theme,
    };
    tmpl.render()
        .map(|html| axum::response::Html(html).into_response())
        .map_err(|e| AppError::Internal(e.to_string()))
}

/// GET /covers/:id — serve cover image
pub async fn cover_image(
    State(state): State<AppState>,
    current: Option<Extension<CurrentMember>>,
    Path(id): Path<String>,
) -> Result<Response, AppError> {
    crate::validation::id(&id)?;
    let books = state.load_books().await?;
    let book = books
        .get(&id)
        .ok_or_else(|| AppError::NotFound("Book not found".into()))?;
    let current = current.map(|value| value.0).unwrap_or(CurrentMember {
        member: Member::owner(),
        authenticated: false,
    });
    let policy = state.book_policy(&id).await?;
    if !policy.audience.allows(&current.member, &policy.owner_id) {
        return Err(AppError::NotFound("Cover not found".into()));
    }

    let ext = book.cover_ext.as_deref().unwrap_or("jpg");
    let cover_path = state.covers_dir().join(format!("{id}.{ext}"));

    let bytes = tokio::fs::read(&cover_path).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::NotFound("Cover not found".into())
        } else {
            AppError::Io(e)
        }
    })?;

    let mime = match ext {
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "image/jpeg",
    };

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", mime)
        .header("Cache-Control", "public, max-age=86400")
        .body(axum::body::Body::from(bytes))
        .unwrap())
}

/// Share status and ordering semantics with REST/MCP. Only the web UI supplies a search term.
pub fn filtered_books<'a>(
    books: &'a [Book],
    progress: &ProgressData,
    sort: &str,
    status: &str,
    q: &str,
) -> Result<(Vec<&'a Book>, Counts), AppError> {
    if !["uploaded", "last_read", "title", "author"].contains(&sort)
        || !["all", "unread", "reading", "finished"].contains(&status)
    {
        return Err(AppError::BadRequest("Unsupported library filter".into()));
    }
    let q = q.to_lowercase();
    let mut counts = Counts::default();
    let mut matches = Vec::new();
    for book in books {
        if !q.is_empty()
            && !book.title.to_lowercase().contains(&q)
            && !book.author.to_lowercase().contains(&q)
        {
            continue;
        }
        let state = if book.finished {
            counts.finished += 1;
            "finished"
        } else if progress.entries.contains_key(&book.id) {
            counts.reading += 1;
            "reading"
        } else {
            counts.unread += 1;
            "unread"
        };
        if status == "all" || status == state {
            matches.push(book);
        }
    }
    use std::cmp::Reverse;
    match sort {
        "title" => matches.sort_by_cached_key(|book| (book.title.to_lowercase(), &book.id)),
        "author" => matches.sort_by_cached_key(|book| (book.author.to_lowercase(), &book.id)),
        "last_read" => matches.sort_by_cached_key(|book| {
            (
                Reverse(progress.entries.get(&book.id).map(|e| e.updated_at)),
                &book.id,
            )
        }),
        _ => matches.sort_unstable_by_key(|book| (Reverse(book.uploaded_at), &book.id)),
    }
    Ok((matches, counts))
}
