//! `outl backlinks page <slug> --unlinked` and `--link <block-id>`.

use serde_json::Value;
use std::process::{Command, Output};
use tempfile::TempDir;

struct Lab {
    ws: TempDir,
    cfg: TempDir,
}

impl Lab {
    fn new() -> Self {
        let lab = Lab {
            ws: TempDir::new().unwrap(),
            cfg: TempDir::new().unwrap(),
        };
        let status = lab
            .command()
            .arg("init")
            .arg(lab.ws.path())
            .status()
            .expect("init failed");
        assert!(status.success(), "outl init must succeed");
        lab
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_outl"));
        cmd.env("XDG_CONFIG_HOME", self.cfg.path())
            .env("OUTL_DEVICE_DIR", self.cfg.path().join("device"));
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command()
            .arg("--workspace")
            .arg(self.ws.path())
            .args(args)
            .output()
            .expect("spawn outl")
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.run(&[args, &["--json"]].concat());
        serde_json::from_slice(&out.stdout).expect("non-JSON stdout")
    }

    fn human(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Pages `data` and `notes`, one block on `notes`; returns its id.
    fn seed(&self, text: &str) -> String {
        for slug in ["data", "notes"] {
            assert_eq!(self.json(&["page", "create", slug])["ok"], true);
        }
        let env = self.json(&["block", "append", "--page", "notes", "--text", text]);
        env["data"]["id"].as_str().expect("block id").to_string()
    }

    fn notes_md(&self) -> String {
        std::fs::read_to_string(self.ws.path().join("pages/notes.md")).expect("notes.md")
    }

    fn op_log_bytes(&self) -> u64 {
        fn size(dir: &std::path::Path) -> u64 {
            std::fs::read_dir(dir)
                .expect("ops dir")
                .map(|e| e.expect("entry"))
                .map(|e| {
                    if e.path().is_dir() {
                        size(&e.path())
                    } else if e.path().extension().is_some_and(|x| x == "jsonl") {
                        e.metadata().expect("metadata").len()
                    } else {
                        0
                    }
                })
                .sum()
        }
        size(&self.ws.path().join("ops"))
    }
}

#[test]
fn unlinked_lists_plain_mentions_in_both_formats() {
    let lab = Lab::new();
    let id = lab.seed("raw DATA here");

    let env = lab.json(&["backlinks", "page", "data", "--unlinked"]);
    let rows = env["data"]["unlinked"].as_array().expect("unlinked");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["block_id"], id.as_str());
    assert_eq!(rows[0]["matched"], "DATA");
    assert_eq!(rows[0]["source_page"]["slug"], "notes");
    assert!(env["data"].get("backlinks").is_none());

    let human = lab.human(&["backlinks", "page", "data", "--unlinked"]);
    assert_eq!(human, "unlinked → data\n  [notes] raw DATA here\n");
    // Without the flag, a plain mention is still not a backlink.
    let plain = lab.human(&["backlinks", "page", "data"]);
    assert_eq!(plain, "backlinks → data\n");
}

#[test]
fn link_rewrites_the_block_and_its_markdown() {
    let lab = Lab::new();
    let id = lab.seed("raw data here");

    let env = lab.json(&["backlinks", "page", "data", "--link", &id]);
    assert_eq!(env["data"]["text"], "raw [[data]] here");
    assert_eq!(env["data"]["source_page"]["slug"], "notes");
    assert!(lab.notes_md().contains("raw [[data]] here"));
    let linked = lab.json(&["backlinks", "page", "data"]);
    assert_eq!(linked["data"]["backlinks"][0]["block_id"], id.as_str());

    let again = lab.json(&["backlinks", "page", "data", "--link", &id]);
    assert_eq!(again["error"]["code"], "INVALID_ARG");
}

#[test]
fn link_prints_the_new_text_for_humans() {
    let lab = Lab::new();
    let id = lab.seed("TODO data");
    let human = lab.human(&["backlinks", "page", "data", "--link", &id]);
    assert_eq!(human, format!("linked {id}\n  TODO [[data]]\n"));
}

#[test]
fn link_refuses_bad_input() {
    let lab = Lab::new();
    let id = lab.seed("data");
    let bad = lab.json(&["backlinks", "page", "data", "--link", "nope"]);
    assert_eq!(bad["error"]["code"], "INVALID_BLOCK_ID");
    let missing = lab.json(&["backlinks", "page", "ghost", "--link", &id]);
    assert_eq!(missing["error"]["code"], "PAGE_NOT_FOUND");
    let unknown = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let gone = lab.json(&["backlinks", "page", "data", "--link", unknown]);
    assert_eq!(gone["error"]["code"], "BLOCK_NOT_FOUND");
    let both = lab.run(&["backlinks", "page", "data", "--unlinked", "--link", &id]);
    assert_eq!(both.status.code(), Some(2));
}

#[test]
fn link_writes_no_op_when_the_markdown_is_ahead_of_the_log() {
    let lab = Lab::new();
    let id = lab.seed("data");
    let md = lab.notes_md() + "- typed in another editor\n";
    std::fs::write(lab.ws.path().join("pages/notes.md"), &md).expect("edit notes.md");
    let before = lab.op_log_bytes();

    let env = lab.json(&["backlinks", "page", "data", "--link", &id]);
    assert_eq!(env["error"]["code"], "PAGE_MARKDOWN_AHEAD_OF_LOG");
    assert_eq!(lab.op_log_bytes(), before);
    assert_eq!(lab.notes_md(), md);
}
