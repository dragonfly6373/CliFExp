use std::fmt;
use std::path::PathBuf;
use std::time::SystemTime;

use clifexp_platform::meta::format_mtime_with_offset;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKind {
    File,
    Dir,
}

impl fmt::Display for NodeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::File => "file",
            Self::Dir => "dir",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrashItemId(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsOp {
    Create {
        path: PathBuf,
        kind: NodeKind,
    },
    Copy {
        from: PathBuf,
        to: PathBuf,
    },
    Move {
        from: PathBuf,
        to: PathBuf,
    },
    Trash {
        original: PathBuf,
        trash_id: TrashItemId,
    },
    DeletePermanent {
        path: PathBuf,
    },
}

impl FsOp {
    #[must_use]
    pub const fn is_reversible(&self) -> bool {
        !matches!(self, Self::DeletePermanent { .. })
    }
}

impl fmt::Display for FsOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Create { path, kind } => write!(f, "create  {kind} {}", path.display()),
            Self::Copy { from, to } => write!(f, "copy    {} -> {}", from.display(), to.display()),
            Self::Move { from, to } => write!(f, "move    {} -> {}", from.display(), to.display()),
            Self::Trash { original, .. } => write!(f, "trash   {}", original.display()),
            Self::DeletePermanent { path } => write!(f, "delete  {} (permanent)", path.display()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub id: u64,
    pub command_line: String,
    pub ops: Vec<FsOp>,
    pub at: SystemTime,
}

impl Transaction {
    #[must_use]
    pub fn new(command_line: impl Into<String>, ops: Vec<FsOp>, at: SystemTime) -> Self {
        Self {
            id: 0,
            command_line: command_line.into(),
            ops,
            at,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Journal {
    next_id: u64,
    transactions: Vec<Transaction>,
}

impl Journal {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, mut transaction: Transaction) -> u64 {
        self.next_id += 1;
        transaction.id = self.next_id;
        self.transactions.push(transaction);
        self.next_id
    }

    #[must_use]
    pub fn transactions(&self) -> &[Transaction] {
        &self.transactions
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.transactions.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.transactions.len()
    }

    #[must_use]
    pub fn render_log(&self, utc_offset_secs: i64) -> Vec<String> {
        if self.transactions.is_empty() {
            return vec!["journal is empty".to_owned()];
        }
        let mut lines = Vec::new();
        for tx in &self.transactions {
            let time = format_mtime_with_offset(Some(tx.at), utc_offset_secs, "%H:%M:%S");
            lines.push(format!("#{} {time}  {}", tx.id, tx.command_line));
            lines.extend(tx.ops.iter().map(|op| format!("    {op}")));
        }
        lines
    }
}
