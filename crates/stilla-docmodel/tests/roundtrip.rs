//! The GFM corpus (doc 13, M2 DoD): Markdown in Stilla's canonical style
//! survives Markdown → ProseMirror → Yjs → ProseMirror → Markdown byte for
//! byte; anything else is normalised once and then stable.

use stilla_docmodel::{markdown, ydoc};

fn through_yjs(md: &str) -> String {
    let pm = markdown::to_prosemirror(md);
    let y = ydoc::new_doc();
    ydoc::write(&y, &pm);
    markdown::from_prosemirror(&ydoc::read(&y))
}

#[test]
fn canonical_corpus_round_trips_exactly() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    assert!(files.len() >= 5);
    for path in files {
        let md = std::fs::read_to_string(&path).unwrap();
        let direct = markdown::from_prosemirror(&markdown::to_prosemirror(&md));
        assert_eq!(direct, md, "{} (direct)", path.display());
        assert_eq!(through_yjs(&md), md, "{} (through yjs)", path.display());
    }
}

#[test]
fn other_styles_normalise_once() {
    let inputs = [
        "Title\n=====\n\nSub\n---\n\n* star bullets\n* more\n\n+ plus\n\n__strong__ and _em_\n\n1) paren list\n2) two\n",
        "Soft\nwrapped\nparagraph.\n\n    indented code\n\n<https://auto.link>\n\n***\n",
        "- tight\n- list\n  continued line\n\n> quote\ncontinued lazily\n\nTrailing spaces for a break  \nnext\n",
        "| a | b |\n|:--|--:|\n| 1 | 2 |\n\n- [X] capital X\n\n# Heading with `code` and *em* #\n",
    ];
    for input in inputs {
        let once = markdown::from_prosemirror(&markdown::to_prosemirror(input));
        let twice = markdown::from_prosemirror(&markdown::to_prosemirror(&once));
        assert_eq!(once, twice, "not stable for {input:?}");
        assert_eq!(
            markdown::to_prosemirror(&once),
            markdown::to_prosemirror(&twice),
            "meaning changed for {input:?}"
        );
    }
}
