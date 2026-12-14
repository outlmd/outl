//! HTML to clean Markdown, via the Readability port.

use dom_smoothie::{Config, Readability, TextMode};

/// Pages with more elements than this are refused rather than scored.
const MAX_ELEMENTS: usize = 200_000;

/// What the extractor found.
pub(super) struct Article {
    pub(super) title: Option<String>,
    pub(super) byline: Option<String>,
    pub(super) site_name: Option<String>,
    pub(super) excerpt: Option<String>,
    pub(super) markdown: String,
    pub(super) word_count: u64,
}

/// Extract the article from `html`. `base_url` resolves relative links.
pub(super) fn extract(html: &str, base_url: &str) -> Result<Article, String> {
    let config = Config {
        text_mode: TextMode::Markdown,
        max_elements_to_parse: MAX_ELEMENTS,
        ..Default::default()
    };
    let mut readability = Readability::new(html, Some(base_url), Some(config))
        .map_err(|e| format!("could not read the page: {e}"))?;
    let article = readability
        .parse()
        .map_err(|e| format!("could not extract an article: {e}"))?;

    let markdown = article.text_content.trim().to_string();
    if markdown.is_empty() {
        return Err("no readable content found".to_string());
    }
    let word_count = word_count(&markdown);
    Ok(Article {
        title: non_empty(Some(article.title)),
        byline: non_empty(article.byline),
        site_name: non_empty(article.site_name),
        excerpt: non_empty(article.excerpt),
        markdown,
        word_count,
    })
}

/// Words, not markup: a token with no letter or digit (`#`, `-`, `>`, `---`)
/// is syntax.
fn word_count(markdown: &str) -> u64 {
    markdown
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count() as u64
}

fn non_empty(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// A small article page shared by the extraction and end-to-end tests.
#[cfg(test)]
pub(super) const SAMPLE_ARTICLE: &str = r#"<!DOCTYPE html>
<html lang="en"><head><title>Rust lifetimes explained</title>
<meta name="author" content="Ada Example">
<meta property="og:site_name" content="Example Blog">
</head><body>
<nav><a href="/">Home</a> <a href="/about">About</a></nav>
<article>
<h1>Rust lifetimes explained</h1>
<h2>Why they exist</h2>
<p>Lifetimes describe how long a reference stays valid, and the compiler uses them to prove that no reference outlives the value it points to. This is the whole point of the borrow checker, and it is worth reading slowly.</p>
<p>A second paragraph keeps the extractor honest: it needs enough prose to decide this is the article and not the navigation, so here are several more sentences about borrowing, ownership, and the stack.</p>
<p>Third paragraph with a <a href="/docs/lifetimes">relative link</a> and some more words to push the score past the threshold comfortably.</p>
</article>
<footer>Copyright</footer>
</body></html>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_article_becomes_markdown_with_metadata() {
        let a = extract(SAMPLE_ARTICLE, "https://blog.example/post").expect("extracts");
        assert!(a.markdown.contains("# "), "no heading: {}", a.markdown);
        assert!(
            a.markdown
                .contains("Lifetimes describe how long a reference"),
            "paragraph text missing: {}",
            a.markdown
        );
        assert!(
            !a.markdown.contains("Copyright"),
            "page chrome leaked: {}",
            a.markdown
        );
        assert!(a.word_count > 40, "word count: {}", a.word_count);
        assert_eq!(a.title.as_deref(), Some("Rust lifetimes explained"));
        assert_eq!(a.byline.as_deref(), Some("Ada Example"));
        assert_eq!(a.site_name.as_deref(), Some("Example Blog"));
        assert!(a.excerpt.is_some());
    }

    #[test]
    fn relative_links_are_resolved_against_the_final_url() {
        let a = extract(SAMPLE_ARTICLE, "https://blog.example/post").expect("extracts");
        assert!(
            a.markdown.contains("https://blog.example/docs/lifetimes"),
            "got: {}",
            a.markdown
        );
    }

    #[test]
    fn markup_only_tokens_do_not_count_as_words() {
        assert_eq!(word_count("# Title\n\n- one two\n\n---\n"), 3);
    }

    #[test]
    fn a_page_with_nothing_to_read_is_an_error() {
        let err = extract("<html><body></body></html>", "https://x.example/")
            .err()
            .expect("nothing to extract");
        assert!(!err.is_empty());
    }
}
