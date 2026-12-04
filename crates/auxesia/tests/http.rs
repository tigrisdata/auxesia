use auxesia::server::App;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use std::{fs, sync::Arc};
use tempfile::TempDir;
use tower::ServiceExt;

fn put(root: &TempDir, path: &str, content: &str) {
    let path = root.path().join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}
async fn request(
    app: &Arc<App>,
    path: &str,
    accept: Option<&str>,
    method: &str,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::builder().uri(path).method(method);
    if let Some(accept) = accept {
        req = req.header("accept", accept);
    }
    let res = app
        .router()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let (parts, body) = res.into_parts();
    (
        parts.status,
        parts.headers,
        body.collect().await.unwrap().to_bytes().to_vec(),
    )
}

#[tokio::test]
async fn skill_pages_use_extensionless_urls_and_offer_download_buttons() {
    let root = TempDir::new().unwrap();
    let source = "---\nname: Deploy\ndescription: Deploy a service\n---\n# Deploy\nInstructions";
    put(&root, "skills/deploy/SKILL.md", source);
    put(
        &root,
        "skills/inspect.md",
        "---\nname: Inspect\n---\n# Inspect",
    );
    let app = App::open(root.path(), false).unwrap();
    for slug in ["deploy", "inspect"] {
        let path = format!("/skills/{slug}");
        let (status, _, body) = request(&app, &path, None, "GET").await;
        assert_eq!(status, StatusCode::OK);
        let html = String::from_utf8(body).unwrap();
        assert!(html.contains(&format!(
            "class=\"skill-download\" download href=\"/skills/{slug}.skill\""
        )));
        let main = html.split("<main id=\"main\">").nth(1).unwrap();
        assert!(main.find("class=\"skill-download\"").unwrap() < main.find("<h1").unwrap());
        let (status, headers, _) =
            request(&app, &format!("{path}.md?source=yes"), None, "GET").await;
        assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(headers["location"], format!("{path}?source=yes"));
        assert_eq!(
            request(&app, &format!("{path}.skill"), None, "GET").await.0,
            StatusCode::OK
        );
    }
    assert_eq!(
        request(&app, "/skills/deploy", Some("text/markdown"), "GET")
            .await
            .2,
        source.as_bytes()
    );
    let llms = String::from_utf8(request(&app, "/llms.txt", None, "GET").await.2).unwrap();
    assert!(llms.contains("[Deploy](/skills/deploy)"));
    assert!(llms.contains("\n## Skills\n"));
    assert!(!llms.contains("/skills/deploy.md"));
}

#[tokio::test]
async fn browser_title_does_not_repeat_the_site_title() {
    let root = TempDir::new().unwrap();
    put(&root, ".auxesia.yaml", "title: 'Docs & guides'\n");
    put(&root, "index.md", "---\ntitle: Docs & guides\n---\nWelcome");
    put(&root, "other.md", "---\ntitle: Other\n---\nOther");
    let app = App::open(root.path(), false).unwrap();
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    assert!(html.contains("<title>Docs &amp; guides</title>"));
    let html = String::from_utf8(request(&app, "/other.md", None, "GET").await.2).unwrap();
    assert!(html.contains("<title>Other — Docs &amp; guides</title>"));
}

#[tokio::test]
async fn footer_supports_markdown_defaults_and_removal() {
    let root = TempDir::new().unwrap();
    let source = "---\ntitle: Home\n---\nHome body";
    put(&root, "index.md", source);
    let app = App::open(root.path(), true).unwrap();
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    assert!(html.contains("Powered by <a href=\"https://github.com/tigrisdata/auxesia\">Auxesia</a>, with ❤️ from the nerds at <a href=\"https://www.tigrisdata.com\">Tigris</a>"));
    put(
        &root,
        ".auxesia.yaml",
        "footer: '**Our docs** · [Contact](/contact.md)'\n",
    );
    for path in ["/", "/index.md", "/skills/"] {
        let html = String::from_utf8(request(&app, path, None, "GET").await.2).unwrap();
        let footer = html
            .split("<footer id=\"footer\">")
            .nth(1)
            .unwrap()
            .split("</footer>")
            .next()
            .unwrap();
        assert!(footer.contains("<strong>Our docs</strong>"));
        assert!(footer.contains("<a href=\"/contact.md\">Contact</a>"));
        assert!(!footer.contains("Powered by"));
    }
    assert_eq!(
        request(&app, "/index.md", Some("text/markdown"), "GET")
            .await
            .2,
        source.as_bytes()
    );
    put(&root, ".auxesia.yaml", "footer: 42\n");
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    assert!(html.contains("<strong>Our docs</strong>"));
    assert!(html.contains("auxesia-errors"));
    put(&root, ".auxesia.yaml", "footer: ''\n");
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    assert!(!html.contains("<footer"));
    assert!(!html.contains("auxesia-errors"));
}

#[tokio::test]
async fn sidebar_shows_site_wide_links_sorted_by_title() {
    let root = TempDir::new().unwrap();
    for prefix in ["", "guide/"] {
        put(
            &root,
            &format!("{prefix}index.md"),
            "---\ntitle: Directory home\n---\nHome",
        );
        put(
            &root,
            &format!("{prefix}a.md"),
            "---\ntitle: Zebra\n---\nZebra",
        );
        put(
            &root,
            &format!("{prefix}z.md"),
            "---\ntitle: apple\n---\nApple",
        );
    }
    let app = App::open(root.path(), false).unwrap();
    for path in ["/", "/a.md", "/guide/", "/guide/a.md"] {
        let html = String::from_utf8(request(&app, path, None, "GET").await.2).unwrap();
        let nav = html
            .split("<nav ")
            .nth(1)
            .unwrap()
            .split("</nav>")
            .next()
            .unwrap();
        assert!(nav.contains(">Home</a>"));
        assert!(!nav.contains(">.</a>") && !nav.contains(">..</a>"));
        assert!(!nav.contains("index.md"));
        assert!(nav.find(">apple</a>").unwrap() < nav.find(">Zebra</a>").unwrap());
        assert!(nav.contains("href=\"/guide/a.md\""));
        assert!(nav.contains("href=\"/a.md\""));
        assert_eq!(nav.matches("aria-current=\"page\"").count(), 1);
    }
    assert_eq!(
        request(&app, "/index.md", Some("text/markdown"), "GET")
            .await
            .0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn header_groups_folders_and_uses_navbar_overrides_or_folder_names() {
    let root = TempDir::new().unwrap();
    for (path, title) in [
        ("z-folder/index.md", "Alpha & reference"),
        ("z-folder/README.md", "Unused fallback"),
        ("a-folder/README.md", "Zulu guides"),
        ("getting-started/page.md", "Child"),
        ("private-notes/index.md", "Hidden title"),
        ("private-notes/child.md", "Visible child"),
        ("z.md", "apple page"),
        ("a.md", "Zebra page"),
    ] {
        let hidden = if path == "private-notes/index.md" {
            "index: false\n"
        } else {
            ""
        };
        put(
            &root,
            path,
            &format!("---\ntitle: {title}\nnavbar: {title}\n{hidden}---\nBody"),
        );
    }
    let app = App::open(root.path(), false).unwrap();
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    let nav = html
        .split("<nav ")
        .nth(1)
        .unwrap()
        .split("</nav>")
        .next()
        .unwrap();
    let labels = [
        "Alpha &amp; reference",
        "Getting started",
        "Private notes",
        "Zulu guides",
        "apple page",
        "Zebra page",
    ];
    let positions: Vec<_> = labels
        .iter()
        .map(|label| {
            nav.find(label)
                .unwrap_or_else(|| panic!("missing {label}: {nav}"))
        })
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(!nav.contains("Hidden title"));
    assert!(nav.contains("Unused fallback"));
    assert_eq!(nav.matches("class=\"folder-icon\"").count(), 4);
    assert_eq!(nav.matches("aria-hidden=\"true\"").count(), 4);
    assert!(nav.find(">Home</a>").unwrap() < positions[0]);
}

#[tokio::test]
async fn negotiates_exact_source_and_honors_specific_rejections() {
    let root = TempDir::new().unwrap();
    let source = "---\ntitle: Example\ndescription: An example\n---\n# Hello\n<div data-trusted>embedded</div>\n";
    put(&root, "example.md", source);
    let app = App::open(root.path(), false).unwrap();
    for (accept, expected) in [
        (None, "text/html; charset=utf-8"),
        (Some("*/*"), "text/html; charset=utf-8"),
        (Some("text/markdown"), "text/markdown; charset=utf-8"),
        (
            Some("text/markdown;q=0, */*;q=1"),
            "text/html; charset=utf-8",
        ),
        (
            Some("text/html;q=0, text/*;q=1"),
            "text/markdown; charset=utf-8",
        ),
        (
            Some("text/html;q=0.5, text/markdown;q=0.9"),
            "text/markdown; charset=utf-8",
        ),
    ] {
        let (status, headers, body) = request(&app, "/example.md", accept, "GET").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["content-type"], expected);
        assert_eq!(headers["vary"], "Accept");
        if expected.starts_with("text/markdown") {
            assert_eq!(body, source.as_bytes());
        } else {
            let html = String::from_utf8(body).unwrap();
            assert!(html.contains("<div data-trusted>embedded</div>"));
            assert!(html.contains("property=\"og:title\" content=\"Example\""));
            assert!(!html.contains("title: Example"));
        }
        let (_, head_headers, head_body) = request(&app, "/example.md", accept, "HEAD").await;
        assert!(head_body.is_empty());
        assert_eq!(head_headers["content-type"], expected);
    }
    assert_eq!(
        request(&app, "/example.md", Some("application/json"), "GET")
            .await
            .0,
        StatusCode::NOT_ACCEPTABLE
    );
    assert_eq!(
        request(&app, "/example.md", None, "POST").await.0,
        StatusCode::METHOD_NOT_ALLOWED
    );
}

#[tokio::test]
async fn hides_discovery_but_not_direct_access_and_generates_indices() {
    let root = TempDir::new().unwrap();
    put(
        &root,
        ".auxesia.yaml",
        "title: 'A & B'\nignore: [plans/**]\nllms:\n  header: Custom introduction\n",
    );
    put(
        &root,
        "hidden.md",
        "---\ntitle: Secret\nindex: false\n---\nHidden body",
    );
    put(
        &root,
        "guide/start.md",
        "---\ntitle: Start\n---\nStart here",
    );
    put(&root, "plans/private.md", "no metadata");
    let app = App::open(root.path(), false).unwrap();
    let (_, _, html) = request(&app, "/", None, "GET").await;
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains("display: none"));
    assert!(html.contains("A &amp; B"));
    assert!(!html.contains("Secret"));
    assert_eq!(
        request(&app, "/hidden.md", None, "GET").await.0,
        StatusCode::OK
    );
    for path in [
        "/plans/private.md",
        "/.auxesia.yaml",
        "/%2e%2e/private",
        "/guide%2fstart.md",
    ] {
        assert_ne!(request(&app, path, None, "GET").await.0, StatusCode::OK);
    }
    let (status, headers, _) = request(&app, "/guide?hello=world", None, "GET").await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(headers["location"], "/guide/?hello=world");
    let (_, _, md) = request(&app, "/guide/", Some("text/markdown"), "GET").await;
    assert!(String::from_utf8(md).unwrap().contains("/guide/start.md"));
    let (_, _, llms) = request(&app, "/llms.txt", None, "GET").await;
    let llms = String::from_utf8(llms).unwrap();
    assert!(llms.contains("Custom introduction"));
    assert!(!llms.contains("\n## Skills\n"));
    assert!(llms.contains("Accept: text/markdown"));
    assert!(!llms.contains("hidden.md"));
}

#[tokio::test]
async fn bundles_skills_with_original_sources_and_raw_supporting_files() {
    let root = TempDir::new().unwrap();
    put(
        &root,
        "skills/deploy/SKILL.md",
        "---\nname: Deploy & run\ndescription: Deploy a service\n---\n# Deploy\n![Diagram](diagram.svg)\n<img src=\"diagram.svg\">\n[Notes](notes.md)\n[Section](#deploy)\n",
    );
    put(
        &root,
        "skills/deploy/notes.md",
        "Supporting notes without frontmatter",
    );
    put(&root, "skills/deploy/diagram.svg", "<svg/>");
    let single = "---\nname: Inspect\n---\nInspect the service\n";
    put(&root, "skills/inspect.md", single);
    let app = App::open(root.path(), false).unwrap();
    let (_, _, body) = request(&app, "/skills/deploy", None, "GET").await;
    let html = String::from_utf8(body).unwrap();
    assert!(!html.contains("<base"));
    assert!(html.contains("<img src=\"/skills/deploy/diagram.svg\">"));
    assert!(html.contains("og:title\" content=\"Deploy &amp; run\""));
    assert!(!html.contains(">notes.md</a></li>"));
    let (_, _, notes) = request(&app, "/skills/deploy/notes.md", None, "GET").await;
    assert_eq!(notes, b"Supporting notes without frontmatter");
    for path in ["/skills/deploy/", "/skills/deploy/SKILL.md"] {
        let (status, headers, _) = request(&app, path, None, "GET").await;
        assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(headers["location"], "/skills/deploy");
    }
    for (slug, count) in [("deploy", 3), ("inspect", 1)] {
        let path = format!("/skills/{slug}.skill");
        let (status, headers, bytes) = request(&app, &path, None, "GET").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["content-type"], "application/zip");
        assert!(
            headers["content-disposition"]
                .to_str()
                .unwrap()
                .contains(&format!("{slug}.skill"))
        );
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        assert_eq!(archive.len(), count);
        let mut text = String::new();
        use std::io::Read;
        archive
            .by_name(&format!("{slug}/SKILL.md"))
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        if slug == "inspect" {
            assert_eq!(text, single);
        }
        let other = App::open(root.path(), false).unwrap();
        assert_eq!(request(&other, &path, None, "GET").await.2, bytes);
    }
}

#[test]
fn ignores_complete_bundle_when_entrypoint_is_ignored_and_rejects_collisions() {
    let root = TempDir::new().unwrap();
    put(&root, ".auxesia.yaml", "ignore: [skills/deploy/SKILL.md]\n");
    put(
        &root,
        "skills/deploy/SKILL.md",
        "---\nname: Deploy\n---\nGo",
    );
    put(&root, "skills/deploy/notes.md", "No metadata");
    assert!(App::open(root.path(), false).is_ok());
    put(&root, ".auxesia.yaml", "{}");
    put(&root, "skills/deploy.md", "---\nname: Duplicate\n---\nGo");
    assert!(
        App::open(root.path(), false)
            .err()
            .unwrap()
            .errors
            .iter()
            .any(|e| e.contains("conflict"))
    );
}

#[tokio::test]
async fn invalid_update_retains_whole_snapshot_until_repaired() {
    let root = TempDir::new().unwrap();
    let valid = "---\ntitle: Original\n---\nOriginal body";
    put(&root, "index.md", valid);
    put(&root, "asset.txt", "original asset");
    put(
        &root,
        "skills/task.md",
        "---\nname: Task\n---\nOriginal skill",
    );
    let app = App::open(root.path(), true).unwrap();
    let archive = request(&app, "/skills/task.skill", None, "GET").await.2;
    put(&root, "index.md", "---\ntitle: ''\n---\nBroken body");
    put(&root, "other.md", "Missing title");
    put(&root, "asset.txt", "new asset");
    put(&root, "skills/task.md", "---\nname: Task\n---\nNew skill");
    put(&root, ".auxesia.yaml", "ignore: [asset.txt]\n");
    let (_, _, html) = request(&app, "/", None, "GET").await;
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains("Original body"));
    assert!(html.contains("auxesia-errors"));
    assert!(html.contains("index.md") && html.contains("other.md"));
    assert_eq!(
        request(&app, "/index.md", Some("text/markdown"), "GET")
            .await
            .2,
        valid.as_bytes()
    );
    assert_eq!(
        request(&app, "/asset.txt", None, "GET").await.2,
        b"original asset"
    );
    assert_eq!(
        request(&app, "/skills/task.skill", None, "GET").await.2,
        archive
    );
    put(
        &root,
        "index.md",
        "---\ntitle: Repaired\n---\nRepaired body",
    );
    put(&root, "other.md", "---\ntitle: Other\n---\nOther body");
    let (_, _, html) = request(&app, "/", None, "GET").await;
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains("Repaired body"));
    assert!(!html.contains("auxesia-errors"));
    assert_eq!(
        request(&app, "/asset.txt", None, "GET").await.0,
        StatusCode::NOT_FOUND
    );
    assert_ne!(
        request(&app, "/skills/task.skill", None, "GET").await.2,
        archive
    );
}

#[tokio::test]
async fn production_hides_diagnostics_and_warning_only_edits_publish() {
    let root = TempDir::new().unwrap();
    put(
        &root,
        "index.md",
        "---\ntitle: Original\ndescription: Original\n---\nOriginal body",
    );
    let app = App::open(root.path(), false).unwrap();
    put(&root, "index.md", "---\ntitle: Changed\n---\nChanged body");
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    assert!(html.contains("Changed body"));
    assert!(!html.contains("auxesia-errors"));
    put(&root, "index.md", "bad");
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    assert!(html.contains("Changed body"));
    assert!(!html.contains("auxesia-errors"));
}

#[tokio::test]
async fn directory_aliases_prefer_index_and_hidden_index_does_not_hide_children() {
    let root = TempDir::new().unwrap();
    put(
        &root,
        "guide/index.md",
        "---\ntitle: Index title\nindex: false\n---\nIndex body",
    );
    put(
        &root,
        "guide/README.md",
        "---\ntitle: Readme title\n---\nReadme body",
    );
    put(
        &root,
        "guide/child.md",
        "---\ntitle: Child\n---\nChild body",
    );
    let app = App::open(root.path(), false).unwrap();
    let html = String::from_utf8(request(&app, "/guide/", None, "GET").await.2).unwrap();
    assert!(html.contains("Index body"));
    assert!(!html.contains("Readme body"));
    let llms = String::from_utf8(request(&app, "/llms.txt", None, "GET").await.2).unwrap();
    assert!(llms.contains("/guide/child.md"));
    assert!(!llms.contains("/guide/index.md"));
    fs::remove_file(root.path().join("guide/index.md")).unwrap();
    assert!(
        String::from_utf8(request(&app, "/guide/", None, "GET").await.2)
            .unwrap()
            .contains("Readme body")
    );
}

#[tokio::test]
async fn bundle_links_resolve_to_the_bundle_but_fragments_stay_on_the_page() {
    let root = TempDir::new().unwrap();
    put(
        &root,
        "skills/serve-auxesia/SKILL.md",
        concat!(
            "---\nname: Serve\n---\n",
            "## Install\n\n",
            "[see](#install) [notes](notes.md) [up](../other.md) [query](?q=1)\n",
            "[root](/guide.md) [web](https://example.com/x) [mail](mailto:a@example.com)\n",
            "[net](//example.com/y) ![Diagram](img/diagram.svg)\n\n",
            "<a href='notes.md'>single</a> <a href=notes.md>bare</a> <a href=\"#install\">frag</a>\n\n",
            "<div><img alt=\"x\" SRC=\"img/diagram.svg\"><!-- <a href=\"comment.md\"> --></div>\n\n",
            "    <a href=\"code.md\">code</a>\n",
        ),
    );
    put(&root, "skills/serve-auxesia/notes.md", "Notes");
    let app = App::open(root.path(), false).unwrap();
    let html =
        String::from_utf8(request(&app, "/skills/serve-auxesia", None, "GET").await.2).unwrap();
    let main = html
        .split("<main id=\"main\">")
        .nth(1)
        .unwrap()
        .split("</main>")
        .next()
        .unwrap();
    assert!(!html.contains("<base"));
    for expected in [
        "href=\"#install\"",
        "<a href=\"#install\">see</a>",
        "<a href=\"/skills/serve-auxesia/notes.md\">notes</a>",
        "<a href=\"/skills/serve-auxesia/../other.md\">up</a>",
        "<a href=\"?q=1\">query</a>",
        "<a href=\"/guide.md\">root</a>",
        "<a href=\"https://example.com/x\">web</a>",
        "<a href=\"mailto:a@example.com\">mail</a>",
        "<a href=\"//example.com/y\">net</a>",
        "<img src=\"/skills/serve-auxesia/img/diagram.svg\" alt=\"Diagram\" />",
        "<a href='/skills/serve-auxesia/notes.md'>single</a>",
        "<a href=/skills/serve-auxesia/notes.md>bare</a>",
        "<a href=\"#install\">frag</a>",
        "<img alt=\"x\" SRC=\"/skills/serve-auxesia/img/diagram.svg\">",
        "<!-- <a href=\"comment.md\"> -->",
        "&lt;a href=&quot;code.md&quot;&gt;code&lt;/a&gt;",
    ] {
        assert!(main.contains(expected), "missing {expected}: {main}");
    }
    assert!(!main.contains("/skills/serve-auxesia/#"));
}

#[tokio::test]
async fn sidebar_hides_the_page_that_supplies_the_directory() {
    let root = TempDir::new().unwrap();
    put(
        &root,
        "guide/README.md",
        "---\ntitle: Readme title\n---\nReadme body",
    );
    put(
        &root,
        "guide/child.md",
        "---\ntitle: Child\n---\nChild body",
    );
    let app = App::open(root.path(), false).unwrap();
    let nav = |html: &str| {
        html.split("<nav ")
            .nth(1)
            .unwrap()
            .split("</nav>")
            .next()
            .unwrap()
            .to_owned()
    };
    for path in ["/guide/", "/guide/child.md", "/guide/README.md"] {
        let html = String::from_utf8(request(&app, path, None, "GET").await.2).unwrap();
        let nav = nav(&html);
        assert!(nav.contains(">Overview</a>"), "{path}: {nav}");
        assert!(nav.contains(">Child</a>"), "{path}: {nav}");
        assert!(!nav.contains("README.md"), "{path}: {nav}");
        assert!(nav.contains("Readme title"), "{path}: {nav}");
    }
    // README.md is an ordinary page when index.md supplies the directory.
    put(
        &root,
        "guide/index.md",
        "---\ntitle: Index title\n---\nIndex body",
    );
    let html = String::from_utf8(request(&app, "/guide/", None, "GET").await.2).unwrap();
    let nav = nav(&html);
    assert!(!nav.contains("index.md"), "{nav}");
    assert!(
        nav.contains("href=\"/guide/README.md\">Readme title</a>"),
        "{nav}"
    );
}

#[tokio::test]
async fn skill_ignore_hidden_archive_and_executable_permissions() {
    let root = TempDir::new().unwrap();
    put(&root, ".auxesia.yaml", "ignore: [skills/run/omit.txt]\n");
    put(
        &root,
        "skills/run/SKILL.md",
        "---\nname: Run\nindex: false\n---\n[Script](run.sh)\n[Missing](../missing.md)",
    );
    put(&root, "skills/run/run.sh", "#!/bin/sh\necho hello\n");
    put(&root, "skills/run/omit.txt", "omitted");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            root.path().join("skills/run/run.sh"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    let app = App::open(root.path(), false).unwrap();
    let llms = String::from_utf8(request(&app, "/llms.txt", None, "GET").await.2).unwrap();
    assert!(!llms.contains("/skills/run"));
    assert!(!llms.contains("\n## Skills\n"));
    let bytes = request(&app, "/skills/run.skill", None, "GET").await.2;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), 2);
    assert!(zip.by_name("run/omit.txt").is_err());
    #[cfg(unix)]
    assert_eq!(
        zip.by_name("run/run.sh").unwrap().unix_mode().unwrap() & 0o777,
        0o755
    );
    assert_eq!(
        request(&app, "/skills/run/omit.txt", None, "GET").await.0,
        StatusCode::NOT_FOUND
    );
}

#[test]
fn rejects_generated_route_conflicts() {
    for path in ["llms.txt", "_auxesia/file.txt", "skills/run.skill"] {
        let root = TempDir::new().unwrap();
        put(&root, "skills/run.md", "---\nname: Run\n---\nRun");
        put(&root, path, "conflict");
        assert!(App::open(root.path(), false).is_err(), "accepted {path}");
    }
}

#[tokio::test]
async fn generated_links_encode_markdown_delimiters_and_unicode() {
    let root = TempDir::new().unwrap();
    put(&root, "part).md", "---\ntitle: Part\n---\nPart");
    put(&root, "café #1.md", "---\ntitle: Café\n---\nCoffee");
    let app = App::open(root.path(), false).unwrap();
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    assert!(html.contains("href=\"/part%29.md\""));
    assert!(!html.contains("href=\"/part\""));
    let llms = String::from_utf8(request(&app, "/llms.txt", None, "GET").await.2).unwrap();
    assert!(llms.contains("/part%29.md"));
    assert_eq!(
        request(&app, "/part%29.md", None, "GET").await.0,
        StatusCode::OK
    );
    assert_eq!(
        request(&app, "/caf%C3%A9%20%231.md", None, "GET").await.0,
        StatusCode::OK
    );
    for path in ["/bad%", "/bad%GG", "/%00", "/%5c", "/%2f"] {
        assert_eq!(
            request(&app, path, None, "GET").await.0,
            StatusCode::BAD_REQUEST
        );
    }
}

#[tokio::test]
async fn skills_directory_page_is_not_a_skill() {
    for name in ["index.md", "README.md"] {
        let root = TempDir::new().unwrap();
        put(
            &root,
            &format!("skills/{name}"),
            "---\ntitle: Skill catalog\n---\nCatalog body",
        );
        put(&root, "skills/task.md", "---\nname: Task\n---\nTask");
        let app = App::open(root.path(), false).unwrap();
        let html = String::from_utf8(request(&app, "/skills/", None, "GET").await.2).unwrap();
        assert!(html.contains("Catalog body"), "{name}");
        let skill = format!("/skills/{}.skill", name.trim_end_matches(".md"));
        assert_eq!(
            request(&app, &skill, None, "GET").await.0,
            StatusCode::NOT_FOUND
        );
        let llms = String::from_utf8(request(&app, "/llms.txt", None, "GET").await.2).unwrap();
        let skills = llms.split("## Skills").nth(1).unwrap();
        assert!(!skills.contains(name), "{name} listed as a skill: {llms}");
        assert!(skills.contains("/skills/task.skill"));
    }
}

#[tokio::test]
async fn folders_without_published_files_have_no_directory_route() {
    let root = TempDir::new().unwrap();
    put(&root, ".auxesia.yaml", "ignore: ['plans/**', '**/*.tmp']\n");
    put(&root, "plans/draft.md", "No title");
    put(&root, "plans/deep/draft.md", "No title");
    put(&root, "scratch/notes.tmp", "temporary");
    fs::create_dir(root.path().join("empty")).unwrap();
    put(&root, "images/logo.svg", "<svg/>");
    let app = App::open(root.path(), false).unwrap();
    for path in ["/plans/", "/plans", "/plans/deep/", "/scratch/", "/empty/"] {
        assert_eq!(
            request(&app, path, None, "GET").await.0,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    assert_eq!(
        request(&app, "/images/", None, "GET").await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn skill_downloads_name_non_ascii_and_spaced_files() {
    let root = TempDir::new().unwrap();
    put(&root, "skills/my skill.md", "---\nname: Spaced\n---\nGo");
    put(
        &root,
        "skills/résumé/SKILL.md",
        "---\nname: Resume\n---\nGo",
    );
    put(&root, "skills/say \"hi\".md", "---\nname: Quote\n---\nGo");
    let app = App::open(root.path(), false).unwrap();
    for (path, expected) in [
        (
            "/skills/my%20skill.skill",
            "attachment; filename=\"my skill.skill\"; filename*=UTF-8''my%20skill.skill",
        ),
        (
            "/skills/r%C3%A9sum%C3%A9.skill",
            "attachment; filename=\"r_sum_.skill\"; filename*=UTF-8''r%C3%A9sum%C3%A9.skill",
        ),
        (
            "/skills/say%20%22hi%22.skill",
            "attachment; filename=\"say _hi_.skill\"; filename*=UTF-8''say%20%22hi%22.skill",
        ),
    ] {
        let (status, headers, _) = request(&app, path, None, "GET").await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(headers["content-disposition"], expected);
    }
}

#[tokio::test]
async fn head_matches_get_headers_without_a_body() {
    let root = TempDir::new().unwrap();
    put(&root, "index.md", "---\ntitle: Home\n---\n# Home\n");
    put(&root, "skills/deploy.md", "---\nname: Deploy\n---\nGo");
    put(&root, "notes.txt", "plain notes");
    let app = App::open(root.path(), false).unwrap();
    for (path, accept) in [
        ("/", None),
        ("/", Some("text/markdown")),
        ("/skills/deploy.skill", None),
        ("/notes.txt", None),
        ("/missing", None),
        ("/", Some("application/json")),
    ] {
        let (status, headers, body) = request(&app, path, accept, "GET").await;
        let (head_status, head_headers, head_body) = request(&app, path, accept, "HEAD").await;
        assert_eq!(head_status, status, "{path}");
        assert!(head_body.is_empty(), "{path}");
        assert!(!body.is_empty(), "{path}");
        assert_eq!(headers["content-length"], body.len().to_string(), "{path}");
        assert_eq!(head_headers["content-length"], body.len().to_string());
        assert_eq!(head_headers["content-type"], headers["content-type"]);
        assert_eq!(
            head_headers.get("content-disposition"),
            headers.get("content-disposition")
        );
    }
}

#[tokio::test]
async fn static_files_are_raw_and_have_no_directory_pages() {
    let root = TempDir::new().unwrap();
    put(&root, "static/nested/notes.md", "No frontmatter needed\n");
    put(&root, "static/index.html", "<h1>Raw HTML</h1>");
    put(&root, "static/.secret", "secret");
    put(&root, ".auxesia.yaml", "ignore: [static/ignored.txt]\n");
    put(&root, "static/ignored.txt", "ignored");
    let app = App::open(root.path(), false).unwrap();
    let (status, headers, body) =
        request(&app, "/static/nested/notes.md", Some("text/html"), "GET").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "text/markdown; charset=utf-8");
    assert_eq!(body, b"No frontmatter needed\n");
    assert_eq!(
        request(&app, "/static/index.html", None, "GET").await.2,
        b"<h1>Raw HTML</h1>"
    );
    for path in [
        "/static",
        "/static/",
        "/static/nested/",
        "/static/.secret",
        "/static/ignored.txt",
    ] {
        assert_eq!(
            request(&app, path, None, "GET").await.0,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    for path in ["/", "/llms.txt"] {
        let body = String::from_utf8(request(&app, path, None, "GET").await.2).unwrap();
        assert!(!body.contains("/static/"));
    }
}

#[test]
fn favicon_configuration_requires_an_eligible_image() {
    let root = TempDir::new().unwrap();
    for source in [
        "missing.png",
        "../outside.png",
        "/absolute.png",
        ".hidden.png",
        "static/broken.png",
    ] {
        put(&root, "static/broken.png", "not an image");
        put(&root, ".auxesia.yaml", &format!("favicon: {source}\n"));
        let error = App::open(root.path(), false).err().unwrap().to_string();
        assert!(error.contains("favicon"));
        assert!(!error.contains("unknown field"), "{error}");
    }
}

#[tokio::test]
async fn favicon_outputs_are_images_and_refresh_atomically() {
    let root = TempDir::new().unwrap();
    put(&root, ".auxesia.yaml", "favicon: static/logo.png\n");
    fs::create_dir_all(root.path().join("static")).unwrap();
    let source = root.path().join("static/logo.png");
    image::RgbaImage::from_pixel(64, 32, image::Rgba([255, 0, 0, 255]))
        .save(&source)
        .unwrap();
    let app = App::open(root.path(), true).unwrap();
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    for (name, size, mime) in [
        ("favicon.ico", 48, "image/x-icon"),
        ("favicon-16x16.png", 16, "image/png"),
        ("favicon-32x32.png", 32, "image/png"),
        ("apple-touch-icon.png", 180, "image/png"),
    ] {
        let path = format!("/_auxesia/gen/{name}");
        assert!(html.contains(&path));
        let (status, headers, body) = request(&app, &path, None, "GET").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["content-type"], mime);
        let decoded = image::load_from_memory(&body).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (size, size));
        assert_eq!(decoded.get_pixel(size / 2, size / 2).0, [255, 0, 0, 255]);
        assert_eq!(decoded.get_pixel(0, 0).0[3], 0);
        let (_, head, empty) = request(&app, &path, None, "HEAD").await;
        assert!(empty.is_empty());
        assert_eq!(head["content-length"], body.len().to_string());
    }
    let path = "/_auxesia/gen/favicon.ico";
    let original = request(&app, path, None, "GET").await.2;
    assert_eq!(&original[..6], &[0, 0, 1, 0, 3, 0]);
    fs::write(&source, b"broken").unwrap();
    assert_eq!(request(&app, path, None, "GET").await.2, original);
    image::RgbaImage::from_pixel(32, 32, image::Rgba([0, 0, 255, 255]))
        .save(&source)
        .unwrap();
    assert_ne!(request(&app, path, None, "GET").await.2, original);
    put(&root, ".auxesia.yaml", "{}");
    assert_eq!(
        request(&app, path, None, "GET").await.0,
        StatusCode::NOT_FOUND
    );
    assert!(!root.path().join("_auxesia").exists());
}

#[tokio::test]
async fn navbar_overrides_are_escaped_and_do_not_replace_metadata() {
    let root = TempDir::new().unwrap();
    for (path, metadata) in [
        ("plain.md", "title: Full page title"),
        ("custom.md", "title: Another title\nnavbar: 'Short & sweet'"),
        ("blank.md", "title: Blank override\nnavbar: '  '"),
        ("skills/task/SKILL.md", "name: Task title"),
        ("skills/other.md", "name: Other title\nnavbar: Custom skill"),
    ] {
        put(&root, path, &format!("---\n{metadata}\n---\nBody"));
    }
    let app = App::open(root.path(), false).unwrap();
    for (path, labels) in [
        (
            "/custom.md",
            vec!["Full page title", "Short &amp; sweet", "Blank override"],
        ),
        ("/skills/", vec!["Task title", "Custom skill"]),
    ] {
        let html = String::from_utf8(request(&app, path, None, "GET").await.2).unwrap();
        let nav = html
            .split("<nav ")
            .nth(1)
            .unwrap()
            .split("</nav>")
            .next()
            .unwrap();
        for label in labels {
            assert!(nav.contains(&format!(">{label}</a>")), "{nav}");
        }
        assert!(nav.contains("Full page title"));
        if path == "/custom.md" {
            assert!(html.contains("content=\"Another title\""));
        }
    }
    let llms = String::from_utf8(request(&app, "/llms.txt", None, "GET").await.2).unwrap();
    assert!(llms.contains("[Another title](/custom.md)"));
}

#[tokio::test]
async fn svg_favicons_render_with_transparency_and_refresh_atomically() {
    let root = TempDir::new().unwrap();
    put(&root, ".auxesia.yaml", "favicon: static/logo.svg\n");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 32"><rect width="64" height="32" fill="red" fill-opacity="0.5"/></svg>"#;
    put(&root, "static/logo.svg", svg);
    let app = App::open(root.path(), true).unwrap();
    for (name, size) in [
        ("favicon.ico", 48),
        ("favicon-16x16.png", 16),
        ("favicon-32x32.png", 32),
        ("apple-touch-icon.png", 180),
    ] {
        let path = format!("/_auxesia/gen/{name}");
        let (status, _, body) = request(&app, &path, None, "GET").await;
        assert_eq!(status, StatusCode::OK);
        let decoded = image::load_from_memory(&body).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (size, size));
        assert_eq!(decoded.get_pixel(size / 2, size / 2).0, [255, 0, 0, 128]);
        assert_eq!(decoded.get_pixel(size / 2, size / 8).0[3], 0);
        assert_eq!(decoded.get_pixel(size / 8, size / 2).0, [255, 0, 0, 128]);
    }
    let path = "/_auxesia/gen/favicon-32x32.png";
    let original = request(&app, path, None, "GET").await.2;
    put(&root, "static/logo.svg", "<svg");
    assert_eq!(request(&app, path, None, "GET").await.2, original);
    let error = App::open(root.path(), false).err().unwrap().to_string();
    assert!(
        error.contains("favicon") && error.contains("static/logo.svg"),
        "{error}"
    );
    put(&root, "static/logo.svg", &svg.replace("red", "blue"));
    assert_ne!(request(&app, path, None, "GET").await.2, original);
}

#[tokio::test]
async fn svg_favicons_do_not_load_external_images() {
    let outside = TempDir::new().unwrap();
    let image_path = outside.path().join("private.png");
    image::RgbaImage::from_pixel(16, 16, image::Rgba([0, 255, 0, 255]))
        .save(&image_path)
        .unwrap();
    let root = TempDir::new().unwrap();
    put(&root, ".auxesia.yaml", "favicon: static/logo.svg\n");
    put(
        &root,
        "static/logo.svg",
        &format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="red"/><image href="{}" width="16" height="16"/></svg>"#,
            image_path.display()
        ),
    );
    let app = App::open(root.path(), false).unwrap();
    let (_, _, body) = request(&app, "/_auxesia/gen/favicon-16x16.png", None, "GET").await;
    let decoded = image::load_from_memory(&body).unwrap().to_rgba8();
    assert_eq!(decoded.get_pixel(8, 8).0, [255, 0, 0, 255]);
}

#[tokio::test]
async fn svg_favicons_apply_decode_limits_to_embedded_rasters() {
    for width in [16, 4097] {
        let root = TempDir::new().unwrap();
        put(&root, ".auxesia.yaml", "favicon: static/logo.svg\n");
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(width, 16, image::Rgba([0, 255, 0, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let data =
            percent_encoding::percent_encode(png.get_ref(), percent_encoding::NON_ALPHANUMERIC);
        put(
            &root,
            "static/logo.svg",
            &format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><image href="data:image/png,{data}" width="16" height="16" preserveAspectRatio="none"/></svg>"#
            ),
        );
        let result = App::open(root.path(), false);
        if width == 4097 {
            let error = result
                .err()
                .expect("oversized embedded raster must fail")
                .to_string();
            assert!(error.contains("favicon"), "{error}");
        } else {
            let app = result.unwrap();
            let (_, _, body) = request(&app, "/_auxesia/gen/favicon-16x16.png", None, "GET").await;
            let decoded = image::load_from_memory(&body).unwrap().to_rgba8();
            assert_eq!(decoded.get_pixel(8, 8).0, [0, 255, 0, 255]);
        }
    }
}

#[tokio::test]
async fn template_values_are_escaped_but_markdown_stays_html() {
    let root = TempDir::new().unwrap();
    put(
        &root,
        ".auxesia.yaml",
        "title: 'Docs & <guide>'\nsubtitle: '<em>Subtitle</em>'\nfooter: '**Footer**'\n",
    );
    put(
        &root,
        "index.md",
        "---\ntitle: 'Page <title>'\ndescription: 'A \"quote\" & <tag>'\n---\n**Body**\n\n<span>Raw HTML</span>\n",
    );
    let app = App::open(root.path(), true).unwrap();
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    assert!(html.contains("<title>Page &lt;title&gt; — Docs &amp; &lt;guide&gt;</title>"));
    assert!(html.contains("content=\"A &quot;quote&quot; &amp; &lt;tag&gt;\""));
    assert!(html.contains("&lt;em&gt;Subtitle&lt;/em&gt;"));
    assert!(html.contains("<strong>Body</strong>"));
    assert!(html.contains("<span>Raw HTML</span>"));
    assert!(html.contains("<strong>Footer</strong>"));
    assert_eq!(html.matches("</body></html>").count(), 1);
    put(&root, "<broken>.md", "Missing metadata");
    let html = String::from_utf8(request(&app, "/", None, "GET").await.2).unwrap();
    assert!(html.contains("&lt;broken&gt;.md"));
    assert!(!html.contains("<broken>"));
    assert!(html.ends_with("</aside></body></html>"));
    assert_eq!(html.matches("</body></html>").count(), 1);
}

#[tokio::test]
async fn sidebar_expands_ancestors_and_marks_directory_aliases_current() {
    let root = TempDir::new().unwrap();
    for (path, metadata) in [
        ("index.md", "title: Home"),
        ("guide/index.md", "title: Guide"),
        ("guide/deep/README.md", "title: Deep guide"),
        ("guide/deep/page.md", "title: Read this"),
        ("guide/deep/secret.md", "title: Secret\nindex: false"),
        ("other/page.md", "title: Other page"),
        ("guidebook/page.md", "title: Different prefix"),
    ] {
        put(&root, path, &format!("---\n{metadata}\n---\nBody"));
    }
    let app = App::open(root.path(), false).unwrap();
    for (path, target) in [
        ("/guide/deep/page.md", "/guide/deep/page.md"),
        ("/guide/deep/README.md", "/guide/deep/"),
        ("/guide/deep/", "/guide/deep/"),
    ] {
        let html = String::from_utf8(request(&app, path, None, "GET").await.2).unwrap();
        let nav = html
            .split("<nav ")
            .nth(1)
            .unwrap()
            .split("</nav>")
            .next()
            .unwrap();
        assert_eq!(nav.matches("<details open>").count(), 2, "{nav}");
        assert_eq!(nav.matches("aria-current=\"page\"").count(), 1, "{nav}");
        assert!(
            nav.contains(&format!("href=\"{target}\" aria-current=\"page\"")),
            "{nav}"
        );
        assert!(nav.contains("Other page") && nav.contains("Different prefix"));
        assert!(!nav.contains("Secret"));
        assert!(!nav.contains(">.</a>") && !nav.contains(">..</a>"));
    }
}

#[tokio::test]
async fn missing_document_negotiates_markdown_and_preserves_head() {
    let root = TempDir::new().unwrap();
    let app = App::open(root.path(), false).unwrap();
    let accept = Some("text/html;q=0.2, text/markdown");
    let (status, headers, body) = request(&app, "/missing", accept, "GET").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(headers["content-type"], "text/markdown; charset=utf-8");
    assert_eq!(headers["vary"], "Accept");
    let markdown = String::from_utf8(body).unwrap();
    assert!(markdown.contains("](/llms.txt)") && markdown.contains("](/)"));
    let (status, head_headers, body) = request(&app, "/missing", accept, "HEAD").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(head_headers, headers);
    assert!(body.is_empty());
    let (_, headers, _) = request(&app, "/missing", Some("text/markdown;q=0"), "GET").await;
    assert_ne!(headers["content-type"], "text/markdown; charset=utf-8");
}

#[tokio::test]
async fn discovery_routes_serve_get_and_head_from_the_same_snapshot() {
    let root = TempDir::new().unwrap();
    put(
        &root,
        ".auxesia.yaml",
        "publicOrigin: https://docs.example.test",
    );
    let app = App::open(root.path(), false).unwrap();
    for (path, media_type) in [
        ("/.well-known/ard.json", "application/json"),
        ("/mcp/server-card.json", "application/json"),
        ("/.well-known/agent-skills/index.json", "application/json"),
        ("/_auxesia/openapi.json", "application/json"),
        ("/sitemap.xml", "application/xml"),
        ("/robots.txt", "text/plain"),
    ] {
        let (status, headers, body) = request(&app, path, None, "GET").await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(
            headers["content-type"].to_str().unwrap().split(';').next(),
            Some(media_type)
        );
        assert_eq!(headers["content-length"], body.len().to_string());
        if path == "/.well-known/ard.json" {
            assert_eq!(headers["access-control-allow-origin"], "*");
        }
        let (status, head_headers, body) = request(&app, path, None, "HEAD").await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(headers, head_headers, "{path}");
        assert!(body.is_empty());
    }
}
