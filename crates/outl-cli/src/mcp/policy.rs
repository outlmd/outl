//! Which tools one `outl mcp serve` session exposes (`--read-only`,
//! `--tools`).
//!
//! The policy is applied to the messages, not to the handlers: a request for
//! something hidden is answered here ([`ToolPolicy::refuse`]) and a list reply
//! is trimmed on its way out ([`ToolPolicy::trim`]). Working on messages is
//! what lets both kinds of session use the same check. The standalone server
//! runs it around its own dispatcher, and the bridge to a running `outl serve`
//! runs it around the socket, so the flags hold whichever one the user gets.
//!
//! # Resources and prompts follow the tool behind them
//!
//! `outl://daily/today` and `outl-summarize-day` run the same handlers as
//! `outl_daily_today` and `outl_daily_get`, and create the journal the same
//! way. Hiding only the tool would leave a read-only session able to write.
//! So each resource and prompt names the tool it stands on and is available
//! exactly when that tool is ([`resource_tool`], [`prompt_tool`]).
//!
//! # Unknown names are refused
//!
//! With a policy set, a tool, resource or prompt this binary does not know is
//! refused rather than passed on: the daemon behind the bridge can be a
//! different build.

use std::collections::BTreeSet;

use serde_json::Value;

use super::protocol::{JsonRpcError, JsonRpcRequest};
use super::tools;
use crate::output::{codes, ApiError};

/// Tools that change nothing in the workspace but write a file somewhere
/// else, so they are not in `MUTATING` and still have no place in a
/// read-only session.
const WRITES_FILES: &[&str] = &["outl_export_hugo"];

/// The flags of `outl mcp serve` that narrow what a session can reach.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct ToolPolicyArgs {
    /// Expose only the tools that cannot write. The others are left out of
    /// `tools/list` and refused if called.
    #[arg(long)]
    pub read_only: bool,
    /// Expose only these tools, comma-separated (`outl_search,outl_page_get`).
    /// With `--read-only`, a tool must pass both.
    #[arg(long, value_name = "TOOLS", value_delimiter = ',')]
    pub tools: Option<Vec<String>>,
}

/// What a session may use. The default exposes everything.
#[derive(Debug, Clone, Default)]
pub(crate) struct ToolPolicy {
    /// `None` is no restriction at all, the behaviour without flags.
    allowed: Option<BTreeSet<String>>,
}

impl ToolPolicy {
    /// Resolve the flags against the tool registry. A name in `--tools` that
    /// is not a tool is an error, so a typo fails at startup instead of
    /// looking like a tool that went missing.
    pub(crate) fn from_args(args: &ToolPolicyArgs) -> anyhow::Result<Self> {
        if !args.read_only && args.tools.is_none() {
            return Ok(Self::default());
        }
        let mut allowed: BTreeSet<String> = tools::list()
            .iter()
            .filter_map(|t| t["name"].as_str().map(str::to_string))
            .collect();
        if let Some(wanted) = &args.tools {
            let wanted: BTreeSet<String> = wanted.iter().map(|n| n.trim().to_string()).collect();
            let unknown: Vec<String> = wanted
                .difference(&allowed)
                .map(|name| format!("`{name}`"))
                .collect();
            if !unknown.is_empty() {
                anyhow::bail!("--tools: no such tool: {}", unknown.join(", "));
            }
            allowed = wanted;
        }
        if args.read_only {
            allowed.retain(|name| !writes(name));
        }
        if allowed.is_empty() {
            anyhow::bail!("--tools and --read-only together leave no tool to expose");
        }
        Ok(Self {
            allowed: Some(allowed),
        })
    }

    pub(crate) fn is_restricted(&self) -> bool {
        self.allowed.is_some()
    }

    fn allows(&self, tool: &str) -> bool {
        self.allowed.as_ref().is_none_or(|set| set.contains(tool))
    }

    /// The answer to a request for something this session does not expose, or
    /// `None` when the request may go ahead.
    ///
    /// A request with no usable name also goes ahead: the server already has
    /// an error for it.
    pub(crate) fn refuse(&self, request: &JsonRpcRequest) -> Option<Result<Value, JsonRpcError>> {
        if !self.is_restricted() {
            return None;
        }
        let param = |key: &str| request.params.as_ref()?.get(key)?.as_str();
        match request.method.as_str() {
            "tools/call" => {
                let name = param("name").filter(|name| !self.allows(name))?;
                let err = ApiError::new(
                    codes::TOOL_NOT_ALLOWED,
                    format!("`{name}` is not exposed by this server (started with --read-only or --tools)"),
                );
                Some(Ok(tools::tool_error_payload(&err)))
            }
            "resources/read" => {
                let uri = param("uri").filter(|uri| !self.allows_backed(resource_tool(uri)))?;
                Some(Err(not_exposed("resource", uri)))
            }
            "prompts/get" => {
                let name = param("name").filter(|name| !self.allows_backed(prompt_tool(name)))?;
                Some(Err(not_exposed("prompt", name)))
            }
            _ => None,
        }
    }

    /// Drop what this session does not expose from a list result.
    ///
    /// Recognised by shape rather than by the request it answers, because the
    /// bridge reads replies without tracking ids. Only the four list methods
    /// return these keys: a tool call returns `content`, a resource `contents`,
    /// a prompt `messages`.
    pub(crate) fn trim(&self, result: &mut Value) {
        if !self.is_restricted() {
            return;
        }
        let backed_by = |tool_of: fn(&str) -> Option<&'static str>| {
            move |name: &str| self.allows_backed(tool_of(name))
        };
        retain(result, "tools", "name", |name| self.allows(name));
        retain(result, "resources", "uri", backed_by(resource_tool));
        retain(
            result,
            "resourceTemplates",
            "uriTemplate",
            backed_by(resource_tool),
        );
        retain(result, "prompts", "name", backed_by(prompt_tool));
    }

    fn allows_backed(&self, tool: Option<&str>) -> bool {
        tool.is_some_and(|tool| self.allows(tool))
    }
}

/// Keep the entries of `result[list]` whose `key` passes. No name, no entry.
fn retain(result: &mut Value, list: &str, key: &str, keep: impl Fn(&str) -> bool) {
    if let Some(items) = result.get_mut(list).and_then(Value::as_array_mut) {
        items.retain(|item| item[key].as_str().is_some_and(&keep));
    }
}

/// Whether a tool can write anything, in the workspace or outside it.
fn writes(tool: &str) -> bool {
    tools::is_mutating(tool) || WRITES_FILES.contains(&tool)
}

/// The tool a resource stands on. `None` for a URI this build does not serve.
fn resource_tool(uri: &str) -> Option<&'static str> {
    match uri {
        "outl://workspace/info" => Some("outl_workspace_info"),
        "outl://daily/today" => Some("outl_daily_today"),
        _ if uri.starts_with("outl://page/") => Some("outl_page_render"),
        _ => None,
    }
}

/// The tool a prompt stands on. `None` for a prompt this build does not have.
fn prompt_tool(name: &str) -> Option<&'static str> {
    match name {
        "outl-summarize-day" => Some("outl_daily_get"),
        "outl-blog-from-block" => Some("outl_block_tree"),
        _ => None,
    }
}

fn not_exposed(kind: &str, name: &str) -> JsonRpcError {
    JsonRpcError::invalid_params(format!(
        "{kind} `{name}` is not exposed by this server (started with --read-only or --tools)"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use serde_json::json;

    fn policy(flags: &[&str]) -> anyhow::Result<ToolPolicy> {
        let argv = [&["outl", "mcp", "serve"], flags].concat();
        match crate::cli::Cli::try_parse_from(argv)?.command {
            Some(crate::cli::Command::Mcp {
                sub: crate::cli::McpSubcommand::Serve { policy, .. },
            }) => ToolPolicy::from_args(&policy),
            other => panic!("not `mcp serve`: {other:?}"),
        }
    }

    fn exposed(policy: &ToolPolicy) -> Vec<String> {
        let mut result = json!({ "tools": tools::list() });
        policy.trim(&mut result);
        let mut names: Vec<String> = result["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .map(|t| t["name"].as_str().expect("name").to_string())
            .collect();
        names.sort();
        names
    }

    fn request(method: &str, params: Value) -> JsonRpcRequest {
        serde_json::from_value(json!({
            "jsonrpc": "2.0", "id": 1, "method": method, "params": params
        }))
        .expect("request")
    }

    #[test]
    fn without_flags_everything_is_exposed() {
        let open = policy(&[]).expect("no flags");
        assert_eq!(exposed(&open).len(), tools::list().len());
        let delete = request("tools/call", json!({ "name": "outl_page_delete" }));
        assert!(open.refuse(&delete).is_none());
    }

    /// The whole read-only surface, by name. A tool added to the registry and
    /// not to `MUTATING` lands in this list, so whoever adds one that writes
    /// is stopped here instead of shipping it to read-only sessions.
    #[test]
    fn read_only_exposes_exactly_the_tools_that_cannot_write() {
        assert_eq!(
            exposed(&policy(&["--read-only"]).expect("read-only")),
            [
                "outl_backlinks",
                "outl_block_embed",
                "outl_block_get",
                "outl_block_prop_get",
                "outl_block_prop_list",
                "outl_block_refs",
                "outl_block_tree",
                "outl_daily_range",
                "outl_export_json",
                "outl_export_md",
                "outl_page_get",
                "outl_page_list",
                "outl_page_prop_get",
                "outl_page_prop_list",
                "outl_page_render",
                "outl_query",
                "outl_search",
                "outl_tag_list",
                "outl_tag_pages",
                "outl_template_list",
                "outl_template_resolve",
                "outl_trash_list",
                "outl_workspace_doctor",
                "outl_workspace_info",
            ]
        );
    }

    #[test]
    fn the_two_flags_intersect() {
        let both = policy(&["--read-only", "--tools", "outl_search,outl_page_delete"])
            .expect("one tool is left");
        assert_eq!(exposed(&both), ["outl_search"]);
        let only = policy(&["--tools", "outl_search, outl_page_delete"]).expect("allowlist");
        assert_eq!(exposed(&only), ["outl_page_delete", "outl_search"]);
    }

    #[test]
    fn a_list_that_cannot_work_fails_at_startup() {
        let typo = policy(&["--tools", "outl_search,outl_serach"]).expect_err("typo");
        assert!(typo.to_string().contains("`outl_serach`"), "{typo}");
        assert!(policy(&["--tools", ""]).is_err());
        assert!(policy(&["--read-only", "--tools", "outl_page_delete"]).is_err());
    }

    /// Every resource and prompt the server lists has a tool behind it, and
    /// that tool exists. A new one without a row would be hidden from every
    /// restricted session.
    #[test]
    fn every_resource_and_prompt_stands_on_a_real_tool() {
        use crate::mcp::{prompts, resources};
        let open = ToolPolicy {
            allowed: Some(exposed(&ToolPolicy::default()).into_iter().collect()),
        };
        let all = json!({
            "resources": resources::list(),
            "resourceTemplates": resources::templates(),
            "prompts": prompts::list(),
        });
        let mut trimmed = all.clone();
        open.trim(&mut trimmed);
        assert_eq!(trimmed, all);
    }

    #[test]
    fn a_name_this_build_does_not_know_is_refused() {
        let restricted = policy(&["--read-only"]).expect("read-only");
        for (method, params) in [
            ("tools/call", json!({ "name": "outl_from_a_newer_build" })),
            ("resources/read", json!({ "uri": "outl://newer" })),
            ("prompts/get", json!({ "name": "outl-newer" })),
        ] {
            let req = request(method, params);
            assert!(restricted.refuse(&req).is_some(), "{method} went through");
        }
    }
}
