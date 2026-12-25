use crate::{
    db::members::{CurrentMember, Member},
    error::AppError,
    handlers::{api_annotations, api_bookmarks, api_books, api_progress},
    services::{self, AnnotationQuery, BookListQuery, LanguageQuery, PageQuery, PositionInput},
    state::AppState,
};
use rmcp::{
    ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig},
    schemars, tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

// Middleware restricts MCP to the original library account.
fn owner() -> CurrentMember {
    CurrentMember {
        member: Member::owner(),
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct BookId {
    pub book_id: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct LocalizedBook {
    pub book_id: String,
    #[serde(flatten)]
    pub language: LanguageQuery,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ChapterParams {
    pub book_id: String,
    pub chapter: u32,
    #[serde(flatten)]
    pub language: LanguageQuery,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct BookmarksParams {
    pub book_id: String,
    #[serde(flatten)]
    pub query: PageQuery,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct AnnotationsParams {
    pub book_id: String,
    #[serde(flatten)]
    pub query: AnnotationQuery,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct SaveProgress {
    pub book_id: String,
    pub input: PositionInput,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct SetStatus {
    pub book_id: String,
    pub input: api_books::StatusInput,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct CreateBookmark {
    pub book_id: String,
    pub input: api_bookmarks::CreateInput,
    #[serde(flatten)]
    pub language: LanguageQuery,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct RenameBookmark {
    pub book_id: String,
    pub bookmark_id: String,
    pub input: api_bookmarks::RenameInput,
    #[serde(flatten)]
    pub language: LanguageQuery,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct DeleteBookmark {
    pub book_id: String,
    pub bookmark_id: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct CreateAnnotation {
    pub book_id: String,
    pub input: api_annotations::CreateAnnotationInput,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct EditAnnotation {
    pub book_id: String,
    pub annotation_id: String,
    pub input: api_annotations::EditAnnotationInput,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct DeleteAnnotation {
    pub book_id: String,
    pub annotation_id: String,
}

#[derive(Clone)]
pub struct LibraryMcp {
    state: AppState,
    tool_router: ToolRouter<Self>,
}

fn result(output: Result<impl Serialize, AppError>) -> CallToolResult {
    match output.and_then(|output| {
        serde_json::to_value(output).map_err(|error| AppError::Internal(error.to_string()))
    }) {
        Ok(output) => CallToolResult::structured(output),
        Err(error) => {
            tracing::error!("{error}");
            let message = match error {
                AppError::BadRequest(_) | AppError::NotFound(_) | AppError::TooLarge => {
                    error.to_string()
                }
                _ => "Unable to complete the request. Check the server log.".into(),
            };
            CallToolResult::error(vec![ContentBlock::text(message)])
        }
    }
}

#[tool_router]
impl LibraryMcp {
    pub fn new(state: AppState) -> Self {
        Self {
            state,
            tool_router: Self::tool_router(),
        }
    }
    #[tool(
        description = "Get the most recently read book, falling back to latest upload.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn get_recent(&self) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(services::recent(&self.state, &owner()).await)
    }
    #[tool(
        description = "List books: sort uploaded/last_read/title/author; status all/unread/reading/finished; page starts at 1, 10 items per page.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn list_books(&self, Parameters(params): Parameters<BookListQuery>) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(async { services::books(&self.state, params, &owner()).await }.await)
    }
    #[tool(
        description = "Get book metadata and relative cover/reader URLs.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn get_book(&self, Parameters(params): Parameters<BookId>) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(async { services::book(&self.state, &params.book_id, &owner()).await }.await)
    }
    #[tool(
        description = "Get readable chapters with original zero-based EPUB spine indices. lang is zh (default) or en.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn get_toc(&self, Parameters(params): Parameters<LocalizedBook>) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                services::toc(
                    &self.state,
                    &params.book_id,
                    params.language.language()?,
                    &owner(),
                )
                .await
            }
            .await,
        )
    }
    #[tool(
        description = "Get canonical chapter text and notes. Positions use normalized UTF-16 offsets in this text.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn get_chapter(&self, Parameters(params): Parameters<ChapterParams>) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                services::chapter(
                    &self.state,
                    &params.book_id,
                    params.chapter,
                    params.language.language()?,
                    &owner(),
                )
                .await
            }
            .await,
        )
    }
    #[tool(
        description = "Get saved reading progress; null if none has been saved.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn get_progress(&self, Parameters(params): Parameters<BookId>) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(async { services::progress(&self.state, &params.book_id, &owner()).await }.await)
    }
    #[tool(
        description = "Save reading progress: chapter is the original spine index; position is a normalized UTF-16 offset from 0 to 1.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn save_progress(&self, Parameters(params): Parameters<SaveProgress>) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                {
                    api_progress::save(
                        &self.state,
                        api_progress::ProgressInput {
                            book_id: params.book_id.clone(),
                            chapter: params.input.chapter,
                            position: params.input.position,
                        },
                    )
                    .await?;
                    services::progress(&self.state, &params.book_id, &owner()).await
                }
            }
            .await,
        )
    }
    #[tool(
        description = "Set finished status without changing saved reading position.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn set_status(&self, Parameters(params): Parameters<SetStatus>) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                {
                    api_books::update_status(&self.state, &params.book_id, params.input, &owner())
                        .await?;
                    Ok(services::StatusOutput {
                        finished: params.input.finished,
                    })
                }
            }
            .await,
        )
    }
    #[tool(
        description = "List bookmarks, newest first; 10 items per page.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn list_bookmarks(
        &self,
        Parameters(params): Parameters<BookmarksParams>,
    ) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                api_bookmarks::list_bookmarks(
                    &self.state,
                    &params.book_id,
                    services::page(params.query.page)?,
                )
                .await
            }
            .await,
        )
    }
    #[tool(
        description = "Create bookmark. Empty name uses chapter label and position; lang defaults to zh.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn create_bookmark(
        &self,
        Parameters(params): Parameters<CreateBookmark>,
    ) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                api_bookmarks::create_bookmark(
                    &self.state,
                    &params.book_id,
                    params.input,
                    params.language.language()?,
                )
                .await
            }
            .await,
        )
    }
    #[tool(
        description = "Rename a bookmark. Empty name restores the default label.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn rename_bookmark(
        &self,
        Parameters(params): Parameters<RenameBookmark>,
    ) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                api_bookmarks::rename_bookmark(
                    &self.state,
                    &params.book_id,
                    &params.bookmark_id,
                    params.input,
                    params.language.language()?,
                )
                .await
            }
            .await,
        )
    }
    #[tool(
        description = "Delete a bookmark permanently. Ask the user to confirm before calling.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false
        )
    )]
    async fn delete_bookmark(
        &self,
        Parameters(params): Parameters<DeleteBookmark>,
    ) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                {
                    api_bookmarks::delete_bookmark(
                        &self.state,
                        &params.book_id,
                        &params.bookmark_id,
                    )
                    .await?;
                    Ok(serde_json::json!({"ok":true}))
                }
            }
            .await,
        )
    }
    #[tool(
        description = "List annotations, newest first; optional chapter filter, 10 items per page.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn list_annotations(
        &self,
        Parameters(params): Parameters<AnnotationsParams>,
    ) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async { services::annotations(&self.state, &params.book_id, params.query).await }.await,
        )
    }
    #[tool(
        description = "Create annotation on canonical chapter text. Offsets are normalized UTF-16 positions; selected_text must match that range to avoid needs_review.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn create_annotation(
        &self,
        Parameters(params): Parameters<CreateAnnotation>,
    ) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async { api_annotations::create(&self.state, &params.book_id, params.input).await }
                .await,
        )
    }
    #[tool(
        description = "Edit annotation note and highlight color.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    async fn edit_annotation(
        &self,
        Parameters(params): Parameters<EditAnnotation>,
    ) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                api_annotations::edit(
                    &self.state,
                    &params.book_id,
                    &params.annotation_id,
                    params.input,
                )
                .await
            }
            .await,
        )
    }
    #[tool(
        description = "Delete an annotation permanently. Ask the user to confirm before calling.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false
        )
    )]
    async fn delete_annotation(
        &self,
        Parameters(params): Parameters<DeleteAnnotation>,
    ) -> CallToolResult {
        let _guard = self.state.coordinator.lock().await;
        result(
            async {
                {
                    api_annotations::delete(&self.state, &params.book_id, &params.annotation_id)
                        .await?;
                    Ok(serde_json::json!({"ok":true}))
                }
            }
            .await,
        )
    }
}
#[tool_handler(router = self.tool_router)]
impl ServerHandler for LibraryMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions("FNine private EPUB library. Requires the primary owner session. Use get_toc for original chapter indices and get_chapter for canonical text before choosing UTF-16 positions. Lists have 10 items per page. Confirm deletion with the user before deleting bookmarks or annotations.")
    }
}

pub fn service(state: AppState) -> StreamableHttpService<LibraryMcp, LocalSessionManager> {
    let mut config = StreamableHttpServerConfig::default().disable_allowed_hosts();
    config.json_response = true;
    config.legacy_session_mode = false;
    config.max_request_body_bytes = 256 * 1024;
    StreamableHttpService::new(
        move || Ok(LibraryMcp::new(state.clone())),
        Arc::new(LocalSessionManager::default()),
        config,
    )
}
