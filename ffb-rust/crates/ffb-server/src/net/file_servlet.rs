/// 1:1 translation of com.fumbbl.ffb.server.net.FileServlet.
///
/// Java: extends Jetty's `DefaultServlet` (static file serving off
/// `resourceBase`/`httpDir`), overriding `doGet` only to add a TRACE log line
/// after delegating to the default file-serving behavior. Mounted at `/*`
/// (`FantasyFootballServer.start()`). Rust has no `DefaultServlet`; this reads
/// the requested file from `root_dir` directly and returns 404 when absent —
/// the file-serving behavior Jetty's default handler provides for a plain
/// static asset request (directory listings / welcome-file resolution are out
/// of scope; nothing in this server serves a directory).
use std::path::{Path, PathBuf};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

pub struct FileServlet;

impl FileServlet {
    pub fn new() -> Self {
        Self
    }

    /// Java:
    /// ```java
    /// protected void doGet(HttpServletRequest pRequest, HttpServletResponse pResponse)
    ///         throws ServletException, IOException {
    ///     super.doGet(pRequest, pResponse);
    ///     if (fServer.getDebugLog().isLogging(IServerLogLevel.TRACE)) {
    ///         fServer.getDebugLog().logWithOutGameId(IServerLogLevel.TRACE, "get " + pRequest.getRequestURL());
    ///     }
    /// }
    /// ```
    /// `root_dir` is the Rust stand-in for the servlet's `resourceBase` init
    /// parameter (`httpDir`, set from `IServerProperty.SERVER_BASE_DIR`);
    /// `request_url` is the requested path. Reads and returns the file's bytes
    /// with a 200, or 404 if it doesn't exist — the observable behavior of
    /// `super.doGet()` for a plain file request. The TRACE log always fires
    /// here (this crate's `log` crate doesn't expose a level-is-enabled check
    /// per request the way `DebugLog.isLogging` does, so the `log::trace!`
    /// macro's own level filtering plays that role instead).
    pub async fn do_get(&self, root_dir: &Path, request_url: &str) -> Response {
        self.do_get_logged(root_dir, request_url, request_url, None).await
    }

    /// As `do_get`, the TRACE line to the server's DebugLog (Java :24-26, `"get " +
    /// pRequest.getRequestURL()`, the full URL) when it logs TRACE.
    pub async fn do_get_logged(
        &self,
        root_dir: &Path,
        request_path: &str,
        request_url: &str,
        debug_log: Option<&crate::debug_log::DebugLog>,
    ) -> Response {
        let response = match Self::resolve_path(root_dir, request_path) {
            Some(path) => match tokio::fs::read(&path).await {
                // Jetty's DefaultServlet sets the Content-Type it maps the name to (MimeTypes);
                // a name it cannot map gets none.
                Ok(bytes) => match Self::get_mime_by_extension(&path.to_string_lossy()) {
                    Some(mime) => (StatusCode::OK, [(axum::http::header::CONTENT_TYPE, mime)], bytes).into_response(),
                    None => (StatusCode::OK, bytes).into_response(),
                },
                Err(_) => StatusCode::NOT_FOUND.into_response(),
            },
            // Jetty's DefaultServlet canonicalises the path (`URIUtil.canonicalPath`) and serves
            // nothing outside its resource base.
            None => StatusCode::NOT_FOUND.into_response(),
        };
        use ffb_engine::i_server_log_level::IServerLogLevel;
        match debug_log {
            Some(log) => {
                if log.is_logging(IServerLogLevel::TRACE) {
                    log.log_with_out_game_id(IServerLogLevel::TRACE, &format!("get {request_url}"));
                }
            }
            None => log::trace!("get {}", request_url),
        }
        response
    }

    /// Jetty 9.4.0 `MimeTypes.getMimeByExtension(String)`: from each '.' left to right, the rest
    /// of the name in lower case is looked up until one maps; else the "*" entry (none in the
    /// default table).
    pub(crate) fn get_mime_by_extension(filename: &str) -> Option<&'static str> {
        let lookup = |ext: &str| super::jetty_mime_types::JETTY_MIME_TYPES.iter()
            .find(|(k, _)| *k == ext).map(|(_, v)| *v);
        let mut from = 0;
        while let Some(i) = filename[from..].find('.').map(|i| from + i) {
            if let Some(mime) = lookup(&filename[i + 1..].to_ascii_lowercase()) {
                return Some(mime);
            }
            from = i + 1;
        }
        lookup("*")
    }

    /// Java: implicit in `DefaultServlet` — resolves the request path against
    /// `resourceBase`. `request_url`'s leading `/` is stripped so `Path::join`
    /// treats it as relative to `root_dir` rather than replacing it outright.
    /// A path that would leave `root_dir` (a `..` segment, an absolute or drive-prefixed part, a
    /// backslash) resolves to nothing, as Jetty refuses it.
    fn resolve_path(root_dir: &Path, request_url: &str) -> Option<PathBuf> {
        use std::path::Component;
        let relative = Path::new(request_url.trim_start_matches('/'));
        if request_url.contains('\\')
            || relative.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return None;
        }
        Some(root_dir.join(relative))
    }
}

impl Default for FileServlet {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_path_strips_leading_slash() {
        let root = Path::new("/var/www");
        let resolved = FileServlet::resolve_path(root, "/index.html").unwrap();
        assert_eq!(resolved, Path::new("/var/www/index.html"));
    }

    #[test]
    fn resolve_path_nested() {
        let root = Path::new("/var/www");
        let resolved = FileServlet::resolve_path(root, "/assets/app.js").unwrap();
        assert_eq!(resolved, Path::new("/var/www/assets/app.js"));
    }

    /// Jetty DefaultServlet serves nothing outside its resource base.
    #[test]
    fn a_path_leaving_the_root_resolves_to_nothing() {
        let root = Path::new("/var/www");
        for url in ["/../server.ini", "/assets/../../x", "/a\\..\\b"] {
            assert!(FileServlet::resolve_path(root, url).is_none(), "{url}");
        }
        // Extra leading slashes stay inside the root.
        assert_eq!(FileServlet::resolve_path(root, "//etc/passwd").unwrap(), Path::new("/var/www/etc/passwd"));
    }

    #[tokio::test]
    async fn do_get_existing_file_returns_200_with_body() {
        let dir = std::env::temp_dir().join(format!("ffb_file_servlet_test_{}", std::process::id()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let file_path = dir.join("hello.txt");
        tokio::fs::write(&file_path, b"hello world").await.unwrap();

        let servlet = FileServlet::new();
        let response = servlet.do_get(&dir, "/hello.txt").await;
        assert_eq!(response.status(), StatusCode::OK);

        let body = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], b"hello world");

        tokio::fs::remove_dir_all(&dir).await.unwrap();
    }

    /// Jetty MimeTypes.getMimeByExtension over its mime.properties: the extension in lower case,
    /// the first dot that maps, nothing for an unknown one.
    #[test]
    fn content_types_follow_jetty_mime_types() {
        assert_eq!(FileServlet::get_mime_by_extension("/x/icons/Block.PNG"), Some("image/png"));
        assert_eq!(FileServlet::get_mime_by_extension("/x/ffb.d/app.js"), Some("application/javascript"));
        assert_eq!(FileServlet::get_mime_by_extension("/x/page.html"), Some("text/html"));
        assert_eq!(FileServlet::get_mime_by_extension("/x/noext"), None);
        assert_eq!(FileServlet::get_mime_by_extension("/x/a.unknownext"), None);
    }

    #[tokio::test]
    async fn do_get_sets_the_content_type() {
        let dir = std::env::temp_dir().join(format!("ffb_file_servlet_ct_{}", std::process::id()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(dir.join("i.png"), b"png").await.unwrap();
        let response = FileServlet::new().do_get(&dir, "/i.png").await;
        assert_eq!(response.headers().get(axum::http::header::CONTENT_TYPE).unwrap(), "image/png");
        tokio::fs::remove_dir_all(&dir).await.unwrap();
    }

    #[tokio::test]
    async fn do_get_missing_file_returns_404() {
        let dir = std::env::temp_dir().join(format!("ffb_file_servlet_test_missing_{}", std::process::id()));
        let servlet = FileServlet::new();
        let response = servlet.do_get(&dir, "/does-not-exist.txt").await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
