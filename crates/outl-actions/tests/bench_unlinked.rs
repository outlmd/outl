//! Unlinked references on a 64k-block workspace. Not a correctness test.
//!
//! ```sh
//! cargo test -p outl-actions --release --test bench_unlinked -- --ignored --nocapture
//! ```

use std::time::Instant;

use outl_actions::{
    append_block, apply_all_pages_md, build_backlink_index_from_disk,
    build_backlink_index_from_disk_with_unlinked, list_pages, open_or_create_page, page_meta,
    PageKind,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;

const PAGES: usize = 640;
const BLOCKS_PER_PAGE: usize = 100;
/// Samples per timed operation; the median is reported.
const SAMPLES: usize = 7;

fn median_ms(mut run: impl FnMut()) -> f64 {
    let mut samples: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            let started = Instant::now();
            run();
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    samples[SAMPLES / 2]
}

#[test]
#[ignore = "benchmark; run with --release --ignored"]
fn bench_unlinked_64k_blocks() {
    let actor = ActorId::new();
    let mut ws = Workspace::open_in_memory(actor).expect("workspace");
    let hlc = HlcGenerator::new(actor);
    let root = tempfile::TempDir::new().expect("tempdir");

    let mut batch = ws.begin_batch();
    let mut ids = Vec::new();
    for p in 0..PAGES {
        let slug = format!("topic-{p}");
        let title = format!("Topic {p}");
        let page =
            open_or_create_page(&mut batch, &hlc, &slug, &title, PageKind::Page).expect("page");
        ids.push(page);
        for b in 0..BLOCKS_PER_PAGE {
            let text = if b % 10 == 0 {
                format!("notes on topic {} for **later** review", (p + b) % PAGES)
            } else {
                format!("ordinary prose block {b} with `code` and a [[topic-1]] link")
            };
            append_block(&mut batch, &hlc, Some(page), Some(&text)).expect("block");
        }
    }
    batch.commit().expect("commit");
    apply_all_pages_md(&ws, root.path());
    let metas = list_pages(&ws);

    let plain = median_ms(|| {
        std::hint::black_box(build_backlink_index_from_disk(&metas, root.path()));
    });
    let full = median_ms(|| {
        std::hint::black_box(build_backlink_index_from_disk_with_unlinked(
            &metas,
            root.path(),
        ));
    });

    let mut index = build_backlink_index_from_disk_with_unlinked(&metas, root.path());
    let meta = page_meta(&ws, ids[2]).expect("meta");
    let lookup = median_ms(|| {
        std::hint::black_box(index.unlinked_for_page(&ws, &meta));
    });
    let reindex = median_ms(|| index.reindex_page_from_disk(&meta, root.path()));
    let mut renamed = meta.clone();
    let mut n = 0;
    let rename = median_ms(|| {
        n += 1;
        renamed.title = format!("Renamed {n}");
        index.reindex_page_from_disk(&renamed, root.path());
    });

    println!("{PAGES} pages, {} blocks", PAGES * BLOCKS_PER_PAGE);
    println!("build without unlinked  {plain:>9.2} ms");
    println!("build with unlinked     {full:>9.2} ms");
    println!("lookup one page         {lookup:>9.2} ms");
    println!("reindex one page        {reindex:>9.2} ms");
    println!("title change (rebuild)  {rename:>9.2} ms");
}
