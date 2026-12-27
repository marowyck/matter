-- Objects whose connections must be worked out again.
ALTER TABLE objects ADD COLUMN relate_pending INTEGER NOT NULL DEFAULT 1;
CREATE INDEX objects_relate ON objects(id) WHERE relate_pending = 1 AND deleted_at IS NULL;
CREATE INDEX objects_name ON objects(name COLLATE NOCASE);

-- File names mentioned inside a file, resolved to objects when both sides are known.
CREATE TABLE object_refs (
  object_id INTEGER NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
  how       TEXT NOT NULL CHECK (how IN ('import','link','mention')),
  raw       TEXT NOT NULL,
  base      TEXT NOT NULL COLLATE NOCASE,
  PRIMARY KEY (object_id, raw)
) WITHOUT ROWID;
CREATE INDEX object_refs_base ON object_refs(base);

-- Files indexed before text extraction existed are processed again.
INSERT INTO indexing_jobs(kind, object_id, queued_at)
  SELECT 'content', id, indexed_at FROM objects
  WHERE kind = 'file' AND deleted_at IS NULL AND extraction_status <> 'cloud_only'
  ON CONFLICT DO NOTHING;
