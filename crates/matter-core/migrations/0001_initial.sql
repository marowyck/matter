-- Timestamps are Unix milliseconds. Paths compare case-insensitively, as on Windows.

CREATE TABLE application_settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE indexing_roots (
  id            INTEGER PRIMARY KEY,
  path          TEXT NOT NULL COLLATE NOCASE UNIQUE,
  added_at      INTEGER NOT NULL,
  last_scan_at  INTEGER,
  available     INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE objects (
  id                INTEGER PRIMARY KEY,
  root_id           INTEGER NOT NULL REFERENCES indexing_roots(id) ON DELETE CASCADE,
  kind              TEXT NOT NULL CHECK (kind IN ('file','directory','repository','project')),
  path              TEXT NOT NULL COLLATE NOCASE UNIQUE,
  parent            TEXT NOT NULL COLLATE NOCASE,
  name              TEXT NOT NULL,
  ext               TEXT NOT NULL DEFAULT '',
  mime              TEXT,
  category          TEXT NOT NULL,
  size              INTEGER NOT NULL DEFAULT 0,
  created_at        INTEGER,
  modified_at       INTEGER,
  indexed_at        INTEGER NOT NULL,
  hash              TEXT,
  -- Volume and file index: survives renames and moves on the same volume.
  file_key          TEXT,
  extraction_status TEXT NOT NULL DEFAULT 'pending',
  description       TEXT,
  -- Vanished files are kept for a while so a returning file keeps its tags and links.
  deleted_at        INTEGER
);
CREATE INDEX objects_parent    ON objects(parent);
CREATE INDEX objects_root      ON objects(root_id);
CREATE INDEX objects_kind      ON objects(kind, deleted_at);
CREATE INDEX objects_category  ON objects(category, modified_at);
CREATE INDEX objects_ext       ON objects(ext);
CREATE INDEX objects_modified  ON objects(modified_at);
CREATE INDEX objects_created   ON objects(created_at);
CREATE INDEX objects_indexed   ON objects(indexed_at);
CREATE INDEX objects_size      ON objects(size);
CREATE INDEX objects_hash      ON objects(hash) WHERE hash IS NOT NULL;
CREATE INDEX objects_file_key  ON objects(file_key) WHERE file_key IS NOT NULL;

CREATE TABLE object_metadata (
  object_id INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  key       TEXT NOT NULL,
  value     TEXT NOT NULL,
  PRIMARY KEY (object_id, key)
) WITHOUT ROWID;

CREATE TABLE extracted_content (
  object_id    INTEGER PRIMARY KEY REFERENCES objects(id) ON DELETE CASCADE,
  text         TEXT NOT NULL,
  truncated    INTEGER NOT NULL DEFAULT 0,
  extracted_at INTEGER NOT NULL
);

CREATE TABLE object_terms (
  object_id INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  term      TEXT NOT NULL,
  count     INTEGER NOT NULL,
  PRIMARY KEY (object_id, term)
) WITHOUT ROWID;
CREATE INDEX object_terms_term ON object_terms(term);

CREATE TABLE relationships (
  id         INTEGER PRIMARY KEY,
  source_id  INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  target_id  INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  type       TEXT NOT NULL,
  confidence REAL NOT NULL CHECK (confidence BETWEEN 0 AND 1),
  method     TEXT NOT NULL,
  origin     TEXT NOT NULL CHECK (origin IN ('inferred','user')),
  created_at INTEGER NOT NULL,
  CHECK (source_id <> target_id),
  UNIQUE (source_id, target_id, type)
);
CREATE INDEX relationships_target ON relationships(target_id);
CREATE INDEX relationships_type   ON relationships(type);

CREATE TABLE relationship_evidence (
  id              INTEGER PRIMARY KEY,
  relationship_id INTEGER NOT NULL REFERENCES relationships(id) ON DELETE CASCADE,
  strategy        TEXT NOT NULL,
  detail          TEXT NOT NULL,
  weight          REAL NOT NULL
);
CREATE INDEX relationship_evidence_rel ON relationship_evidence(relationship_id);

-- What the user decided about a pair, kept apart so re-indexing cannot undo it.
CREATE TABLE relationship_decisions (
  source_id  INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  target_id  INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  type       TEXT NOT NULL,
  decision   TEXT NOT NULL CHECK (decision IN ('accepted','rejected')),
  decided_at INTEGER NOT NULL,
  PRIMARY KEY (source_id, target_id, type)
) WITHOUT ROWID;

CREATE TABLE spaces (
  id               INTEGER PRIMARY KEY,
  name             TEXT NOT NULL,
  description      TEXT NOT NULL DEFAULT '',
  icon             TEXT NOT NULL,
  color            TEXT NOT NULL,
  created_at       INTEGER NOT NULL,
  last_accessed_at INTEGER
);

CREATE TABLE space_objects (
  space_id  INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
  object_id INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  added_at  INTEGER NOT NULL,
  PRIMARY KEY (space_id, object_id)
) WITHOUT ROWID;
CREATE INDEX space_objects_object ON space_objects(object_id);

CREATE TABLE collections (
  id         INTEGER PRIMARY KEY,
  space_id   INTEGER REFERENCES spaces(id) ON DELETE CASCADE,
  name       TEXT NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('manual','smart')),
  match_all  INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL
);

CREATE TABLE collection_objects (
  collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  object_id     INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  added_at      INTEGER NOT NULL,
  PRIMARY KEY (collection_id, object_id)
) WITHOUT ROWID;
CREATE INDEX collection_objects_object ON collection_objects(object_id);

CREATE TABLE collection_rules (
  id            INTEGER PRIMARY KEY,
  collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  field         TEXT NOT NULL,
  operator      TEXT NOT NULL,
  value         TEXT NOT NULL
);

CREATE TABLE tags (
  id    INTEGER PRIMARY KEY,
  name  TEXT NOT NULL COLLATE NOCASE UNIQUE,
  color TEXT
);

CREATE TABLE object_tags (
  object_id INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  tag_id    INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
  PRIMARY KEY (object_id, tag_id)
) WITHOUT ROWID;
CREATE INDEX object_tags_tag ON object_tags(tag_id);

-- The queue lives in the database, so interrupted work resumes on the next start.
CREATE TABLE indexing_jobs (
  id         INTEGER PRIMARY KEY,
  kind       TEXT NOT NULL CHECK (kind IN ('scan','content')),
  root_id    INTEGER REFERENCES indexing_roots(id) ON DELETE CASCADE,
  object_id  INTEGER REFERENCES objects(id) ON DELETE CASCADE,
  status     TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued','running','failed')),
  attempts   INTEGER NOT NULL DEFAULT 0,
  not_before INTEGER NOT NULL DEFAULT 0,
  queued_at  INTEGER NOT NULL
);
CREATE UNIQUE INDEX indexing_jobs_scan    ON indexing_jobs(root_id)   WHERE kind = 'scan';
CREATE UNIQUE INDEX indexing_jobs_content ON indexing_jobs(object_id) WHERE kind = 'content';
CREATE INDEX indexing_jobs_next ON indexing_jobs(status, kind, not_before);

CREATE TABLE indexing_errors (
  id          INTEGER PRIMARY KEY,
  root_id     INTEGER REFERENCES indexing_roots(id) ON DELETE CASCADE,
  object_id   INTEGER REFERENCES objects(id) ON DELETE CASCADE,
  path        TEXT NOT NULL COLLATE NOCASE,
  stage       TEXT NOT NULL,
  message     TEXT NOT NULL,
  occurred_at INTEGER NOT NULL,
  UNIQUE (path, stage)
);

CREATE TABLE object_events (
  id        INTEGER PRIMARY KEY,
  object_id INTEGER REFERENCES objects(id) ON DELETE CASCADE,
  kind      TEXT NOT NULL,
  detail    TEXT,
  at        INTEGER NOT NULL
);
CREATE INDEX object_events_at     ON object_events(at);
CREATE INDEX object_events_object ON object_events(object_id, at);

CREATE VIRTUAL TABLE names_fts USING fts5(
  name, content='', contentless_delete=1, tokenize="trigram remove_diacritics 1"
);
CREATE TRIGGER objects_name_insert AFTER INSERT ON objects BEGIN
  INSERT INTO names_fts(rowid, name) VALUES (new.id, new.name);
END;
CREATE TRIGGER objects_name_update AFTER UPDATE OF name ON objects WHEN old.name IS NOT new.name BEGIN
  DELETE FROM names_fts WHERE rowid = old.id;
  INSERT INTO names_fts(rowid, name) VALUES (new.id, new.name);
END;
CREATE TRIGGER objects_name_delete AFTER DELETE ON objects BEGIN
  DELETE FROM names_fts WHERE rowid = old.id;
END;

CREATE VIRTUAL TABLE content_fts USING fts5(
  text, content='extracted_content', content_rowid='object_id',
  tokenize="unicode61 remove_diacritics 2"
);
CREATE TRIGGER content_insert AFTER INSERT ON extracted_content BEGIN
  INSERT INTO content_fts(rowid, text) VALUES (new.object_id, new.text);
END;
CREATE TRIGGER content_delete AFTER DELETE ON extracted_content BEGIN
  INSERT INTO content_fts(content_fts, rowid, text) VALUES ('delete', old.object_id, old.text);
END;
CREATE TRIGGER content_update AFTER UPDATE ON extracted_content BEGIN
  INSERT INTO content_fts(content_fts, rowid, text) VALUES ('delete', old.object_id, old.text);
  INSERT INTO content_fts(rowid, text) VALUES (new.object_id, new.text);
END;
