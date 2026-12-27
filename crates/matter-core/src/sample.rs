//! A small set of invented files for trying Matter. They are written to their
//! own folder and indexed into their own database, apart from the user's.

use crate::{Error, Result};
use std::path::{Path, PathBuf};

const FILES: &[(&str, &str)] = &[
    ("atlas-api/.git/HEAD", "ref: refs/heads/main\n"),
    ("atlas-api/README.md", "# Atlas API\n\nA sample service that stores sessions in Postgres.\n\nSee [architecture](docs/architecture.svg) and [connection pooling](docs/connection-pooling.md).\nRoutes live in src/routes.rs.\n"),
    ("atlas-api/Cargo.toml", "[package]\nname = \"atlas-api\"\nversion = \"0.3.0\"\n"),
    ("atlas-api/config.toml", "[database]\nmax_connections = 40\nidle_timeout = 30\n"),
    ("atlas-api/src/main.rs", "mod auth;\nmod database;\nmod routes;\n\nfn main() {\n    let pool = database::open();\n    routes::serve(pool);\n}\n"),
    ("atlas-api/src/database.rs", "// Reads limits from config.toml\npub struct Pool { connections: usize }\n\npub fn open() -> Pool {\n    // One postgres connection per transaction, returned to the pool afterwards.\n    Pool { connections: 40 }\n}\n"),
    ("atlas-api/src/routes.rs", "use crate::{auth, database};\n\npub fn serve(pool: database::Pool) {\n    // session routes check the token first\n    auth::check();\n}\n"),
    ("atlas-api/src/auth.rs", "// Session tokens are stored by migrations/0004_sessions.sql\npub fn check() {}\n"),
    ("atlas-api/migrations/0004_sessions.sql", "CREATE TABLE sessions (token TEXT PRIMARY KEY, account BIGINT, expires TIMESTAMPTZ);\n"),
    ("atlas-api/docs/connection-pooling.md", "# Connection pooling\n\nEvery postgres backend is a process, so each connection costs memory. A pooler such as pgbouncer keeps few backends busy.\n\nWith transaction pooling a connection returns to the pool after each transaction. Prepared statements need care.\n\nThe limits come from config.toml and the numbers from benchmarks.csv. The pool itself is in database.rs.\n\nTracked as ATLAS-118.\n"),
    ("atlas-api/docs/architecture.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"640\" height=\"360\"><text>Client</text><text>Pool</text><text>Postgres</text></svg>\n"),
    ("atlas-web/package.json", "{ \"name\": \"atlas-web\", \"version\": \"0.1.0\" }\n"),
    ("atlas-web/src/index.ts", "import { client } from \"./client\";\nimport { renderSessions } from \"./sessions\";\n\nrenderSessions(client);\n"),
    ("atlas-web/src/client.ts", "import { endpoint } from \"./settings\";\n\nexport const client = { endpoint };\n"),
    ("atlas-web/src/sessions.ts", "import { client } from \"./client\";\nimport \"./sessions.css\";\n\nexport function renderSessions(api: typeof client) { return api.endpoint; }\n"),
    ("atlas-web/src/sessions.css", ".session { display: grid; }\n"),
    ("atlas-web/src/settings.ts", "export const endpoint = \"/api/sessions\";\n"),
    ("Thesis/outline.md", "# Thesis outline\n\n1. Introduction\n2. Storage, in chapter-2-storage.md\n3. Concurrency, in chapter-3-concurrency.md\n\nReferences are collected in references.bib.\n"),
    ("Thesis/chapter-2-storage.md", "# Storage\n\nHeap pages, tuples and the write-ahead log. A checkpoint flushes dirty pages so recovery can start from it. Vacuum reclaims dead tuples and keeps the index small.\n\nFollows the description in references.bib.\n"),
    ("Thesis/chapter-3-concurrency.md", "# Concurrency\n\nSnapshot isolation gives each transaction its own view. Locks are taken by the backend that owns the transaction. A pooler such as pgbouncer limits how many backends compete, which the measurements in benchmarks.csv show.\n\nOpen question from ATLAS-118: prepared statements under transaction pooling.\n"),
    ("Thesis/chapter-3-concurrency v1.md", "# Concurrency\n\nFirst draft. Snapshot isolation and locks.\n"),
    ("Thesis/benchmarks.csv", "clients,direct_ms,pooled_ms\n10,4,4\n50,11,6\n200,58,9\n"),
    ("Thesis/references.bib", "@book{storage, title={A sample book on storage}}\n@article{isolation, title={A sample article on snapshot isolation}}\n"),
    ("Meetings/2026-11-26-kickoff.md", "# Kickoff\n\nScope of Atlas: sessions, accounts and one public endpoint. The milestone plan is in roadmap.csv. Budget is in Finance/budget-2027.csv.\n"),
    ("Meetings/2026-12-14-review.md", "# Review\n\nWe agreed on transaction pooling after reading connection-pooling.md. Follow-up in ATLAS-118. The roadmap.csv milestone moves by one week.\n"),
    ("Meetings/roadmap.csv", "milestone,week\nsessions,3\naccounts,5\npublic endpoint,8\n"),
    ("Finance/budget-2027.csv", "item,cost\nhosting,1200\ndatabase,900\n"),
    ("Finance/invoice-0412.txt", "Invoice INV-0412\nHosting for November\nTotal 100\n"),
    ("Finance/invoice-0413.txt", "Invoice INV-0413\nHosting for December\nReplaces a wrong total on INV-0412\nTotal 110\n"),
    ("Downloads/connection-pooling (1).md", ""),
    ("Downloads/vacuum-cheatsheet.txt", "Vacuum reclaims dead tuples. Heap pages are reused. Autovacuum follows the index size and the checkpoint rate.\n"),
];

/// Writes the sample files if they are missing and returns their folder.
pub fn create(dir: &Path) -> Result<PathBuf> {
    let base = dir.join("Matter sample");
    let now = std::time::SystemTime::now();
    for (i, (rel, body)) in FILES.iter().enumerate() {
        let p = base.join(rel);
        if p.exists() {
            continue;
        }
        let parent = p.parent().expect("sample files are inside a folder");
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        let body = if body.is_empty() {
            // The download is an exact copy of the document in the repository.
            FILES.iter().find(|f| f.0 == "atlas-api/docs/connection-pooling.md").map_or("", |f| f.1)
        } else {
            body
        };
        std::fs::write(&p, body).map_err(|e| Error::io(&p, e))?;
        // Spread over two months, so the timeline of the sample has something to show.
        let modified = now - std::time::Duration::from_secs((i as u64 * 37 % 60) * 86_400 + i as u64 * 2_500 + 600);
        date(&p, modified).map_err(|e| Error::io(&p, e))?;
    }
    Ok(base)
}

fn date(p: &Path, modified: std::time::SystemTime) -> std::io::Result<()> {
    let times = std::fs::FileTimes::new().set_modified(modified);
    #[cfg(windows)]
    let times = {
        use std::os::windows::fs::FileTimesExt;
        times.set_created(modified - std::time::Duration::from_secs(5 * 86_400))
    };
    std::fs::File::options().write(true).open(p)?.set_times(times)
}
