//! The web application's production build, embedded by `build.rs`, and what to serve when the
//! binary was built without one.

include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));

/// Served as the page when the binary holds no web build.
const NO_BUILD_PAGE: &[u8] = b"<!doctype html>
<meta charset=\"utf-8\">
<title>spikke monitor</title>
<body style=\"font-family: monospace; background: #080b09; color: #d9d9d9; padding: 24px\">
<h1>spikke monitor</h1>
<p>This spikke binary was built without the web application.</p>
<p>Run <code>npm install &amp;&amp; npm run build</code> in <code>web/</code>, then build spikke
again. The API under <code>/api/</code> works without it.</p>
";

/// An embedded file and the content type to serve it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asset {
    /// The file's bytes.
    pub bytes: &'static [u8],
    /// Its `Content-Type`.
    pub content_type: &'static str,
}

/// The asset served at `path` (as in a URL: `/`, `/static/js/index.js`), if there is one.
#[must_use]
pub fn find(path: &str) -> Option<Asset> {
    find_in(ASSETS, path)
}

fn find_in(assets: &'static [(&'static str, &'static [u8])], path: &str) -> Option<Asset> {
    let name = match path.trim_start_matches('/') {
        "" => "index.html",
        name => name,
    };
    if let Some(&(_, bytes)) = assets.iter().find(|(served, _)| *served == name) {
        return Some(Asset {
            bytes,
            content_type: content_type(name),
        });
    }
    (name == "index.html").then_some(Asset {
        bytes: NO_BUILD_PAGE,
        content_type: content_type(name),
    })
}

/// The content type of a file, by its extension.
fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static BUILD: &[(&str, &[u8])] = &[
        ("index.html", b"<html>"),
        ("static/js/index.js", b"js"),
        ("static/css/index.css", b"css"),
    ];

    #[test]
    fn root_is_the_page() {
        let asset = find_in(BUILD, "/").expect("the page");
        assert_eq!(asset.bytes, b"<html>");
        assert_eq!(asset.content_type, "text/html; charset=utf-8");
    }

    #[test]
    fn files_are_found_by_their_path_with_their_type() {
        let script = find_in(BUILD, "/static/js/index.js").expect("the script");
        assert_eq!(script.bytes, b"js");
        assert_eq!(script.content_type, "text/javascript; charset=utf-8");
        let style = find_in(BUILD, "/static/css/index.css").expect("the style sheet");
        assert_eq!(style.content_type, "text/css; charset=utf-8");
    }

    #[test]
    fn unknown_paths_are_not_found() {
        assert_eq!(find_in(BUILD, "/static/js/other.js"), None);
        assert_eq!(find_in(BUILD, "/../Cargo.toml"), None);
    }

    #[test]
    fn without_a_build_the_page_says_how_to_make_one() {
        let asset = find_in(&[], "/").expect("the fallback page");
        let text = String::from_utf8_lossy(asset.bytes);
        assert!(text.contains("npm run build"), "fallback page: {text}");
        assert_eq!(find_in(&[], "/static/js/index.js"), None);
    }
}
