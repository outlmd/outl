//! `outl plugin view <plugin-id> <slug>` — print a plugin's text view of a
//! page.
//!
//! The same host entry point the TUI and the GUI clients call
//! (`PluginHost::render_page_view`); this is glue. Only the `text` kind
//! has a meaning in a terminal, so a rich-only view, or a page the plugin
//! renders no view for, is a one-line refusal on stderr and a non-zero
//! exit, never an empty stdout that a script would read as "the view is
//! blank".

use std::path::Path;

use anyhow::Result;
use outl_plugins::{load_installed, plugins_dir, PageViewResult, PluginHost};

use super::plugin::cli_capabilities;
use crate::ws;

/// What the host produced for the page.
enum Rendered {
    Text(String),
    RichOnly,
    NoView,
}

/// Print the text view on stdout, or fail with one line.
pub fn run(path: &Path, plugin_id: &str, slug: &str) -> Result<()> {
    match render(path, plugin_id, slug)? {
        Rendered::Text(content) => {
            print!("{content}");
            if !content.ends_with('\n') {
                println!();
            }
            Ok(())
        }
        Rendered::RichOnly => anyhow::bail!(
            "{plugin_id} renders `{slug}` as a rich view; open it in the desktop or mobile app"
        ),
        Rendered::NoView => {
            anyhow::bail!(
                "{plugin_id} has no view for `{slug}` (no page, or a `type::` it does not render)"
            )
        }
    }
}

/// Read-only: a view never writes, so this opens like `outl page get`
/// and mints no actor.
fn render(path: &Path, plugin_id: &str, slug: &str) -> Result<Rendered> {
    let wc = ws::open_read(path).map_err(|e| anyhow::anyhow!("{}: {}", e.code, e.message))?;
    let mut host = PluginHost::new(cli_capabilities());
    let report = load_installed(&mut host, &plugins_dir(&wc.root));
    for (id, err) in &report.failed {
        eprintln!("warning: plugin `{id}` failed to load: {err}");
    }
    let view = host
        .render_page_view(&wc.workspace, plugin_id, slug)
        .map_err(|e| anyhow::anyhow!("rendering {plugin_id} for `{slug}`: {e}"))?;
    Ok(match view {
        Some(PageViewResult::Text { content }) => Rendered::Text(content),
        Some(PageViewResult::Rich { .. }) => Rendered::RichOnly,
        None => Rendered::NoView,
    })
}
