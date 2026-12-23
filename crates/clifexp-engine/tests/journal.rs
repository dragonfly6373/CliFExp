use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clifexp_engine::journal::{FsOp, Journal, NodeKind, Transaction, TrashItemId};

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

#[test]
fn empty_journal_log() {
    let journal = Journal::new();
    assert!(journal.is_empty());
    assert_eq!(journal.render_log(0), vec!["journal is empty"]);
}

#[test]
fn record_assigns_increasing_ids() {
    let mut journal = Journal::new();
    let first = journal.record(Transaction::new("mkdir a", Vec::new(), at(0)));
    let second = journal.record(Transaction::new("mkdir b", Vec::new(), at(1)));
    assert_eq!((first, second), (1, 2));
    assert_eq!(journal.len(), 2);
    let ids: Vec<_> = journal.transactions().iter().map(|tx| tx.id).collect();
    assert_eq!(ids, vec![1, 2]);
    assert_eq!(journal.transactions()[1].command_line, "mkdir b");
}

#[test]
fn log_lists_transactions_and_ops() {
    let mut journal = Journal::new();
    journal.record(Transaction::new(
        "mkdir -p d && touch d/f",
        vec![
            FsOp::Create {
                path: PathBuf::from("/w/d"),
                kind: NodeKind::Dir,
            },
            FsOp::Create {
                path: PathBuf::from("/w/d/f"),
                kind: NodeKind::File,
            },
        ],
        at(3661),
    ));
    journal.record(Transaction::new(
        "cp a b",
        vec![FsOp::Copy {
            from: PathBuf::from("/w/a"),
            to: PathBuf::from("/w/b"),
        }],
        at(3662),
    ));
    journal.record(Transaction::new(
        "mv b c",
        vec![FsOp::Move {
            from: PathBuf::from("/w/b"),
            to: PathBuf::from("/w/c"),
        }],
        at(86_399),
    ));
    journal.record(Transaction::new(
        "rm c; rm -f a",
        vec![
            FsOp::Trash {
                original: PathBuf::from("/w/c"),
                trash_id: TrashItemId("t-1".to_owned()),
            },
            FsOp::DeletePermanent {
                path: PathBuf::from("/w/a"),
            },
        ],
        at(86_400),
    ));
    assert_eq!(
        journal.render_log(0),
        vec![
            "#1 01:01:01  mkdir -p d && touch d/f",
            "    create  dir /w/d",
            "    create  file /w/d/f",
            "#2 01:01:02  cp a b",
            "    copy    /w/a -> /w/b",
            "#3 23:59:59  mv b c",
            "    move    /w/b -> /w/c",
            "#4 00:00:00  rm c; rm -f a",
            "    trash   /w/c",
            "    delete  /w/a (permanent)",
        ]
    );
    assert_eq!(
        journal.render_log(7 * 3600)[0],
        "#1 08:01:01  mkdir -p d && touch d/f"
    );
}

#[test]
fn only_permanent_delete_is_irreversible() {
    let path = PathBuf::from("/x");
    assert!(
        FsOp::Create {
            path: path.clone(),
            kind: NodeKind::File
        }
        .is_reversible()
    );
    assert!(!FsOp::DeletePermanent { path }.is_reversible());
}
